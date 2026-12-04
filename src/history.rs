use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Link,
    Email,
    Color,
    Number,
    Path,
    Code,
    Image,
    Files,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Text,
        Kind::Link,
        Kind::Code,
        Kind::Image,
        Kind::Files,
        Kind::Path,
        Kind::Email,
        Kind::Color,
        Kind::Number,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "Text",
            Kind::Link => "Links",
            Kind::Email => "Emails",
            Kind::Color => "Colors",
            Kind::Number => "Numbers",
            Kind::Path => "Paths",
            Kind::Code => "Code",
            Kind::Image => "Images",
            Kind::Files => "Files",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Content {
    Text { text: String },
    Image { width: u32, height: u32 },
    Files { paths: Vec<String> },
}

/// What the clipboard held at one moment. Image pixels are RGBA, row by row, top first.
#[derive(Clone, Debug)]
pub struct Clip {
    pub content: Content,
    pub rgba: Option<Arc<Vec<u8>>>,
    pub sensitive: bool,
}

impl Clip {
    pub fn text(text: impl Into<String>) -> Clip {
        Clip {
            content: Content::Text { text: text.into() },
            rgba: None,
            sensitive: false,
        }
    }

    pub fn hash(&self) -> u64 {
        let mut h = Fnv::new();
        match &self.content {
            Content::Text { text } => {
                h.write(b"t");
                h.write(text.as_bytes());
            }
            Content::Image { width, height } => {
                h.write(b"i");
                h.write(&width.to_le_bytes());
                h.write(&height.to_le_bytes());
                if let Some(rgba) = &self.rgba {
                    h.write(rgba);
                }
            }
            Content::Files { paths } => {
                h.write(b"f");
                for p in paths {
                    h.write(p.as_bytes());
                    h.write(&[0]);
                }
            }
        }
        h.0
    }
}

/// FNV-1a: stable across Rust versions, so stored hashes and image file names stay valid.
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub hash: u64,
    pub content: Content,
    pub kind: Kind,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub sensitive: bool,
    pub created: u64,
    pub used: u64,
}

impl Item {
    pub fn image_file(&self) -> Option<String> {
        matches!(self.content, Content::Image { .. }).then(|| image_file_name(self.hash))
    }

    /// Text that search may look at. Private items expose only their tags.
    fn haystack(&self) -> String {
        let mut s = String::new();
        if !self.sensitive {
            match &self.content {
                Content::Text { text } => s.push_str(text),
                Content::Files { paths } => s.push_str(&paths.join("\n")),
                Content::Image { width, height } => s.push_str(&format!("{width}x{height}")),
            }
        }
        s.push('\n');
        s.push_str(self.kind.name());
        s.to_lowercase()
    }
}

pub fn image_file_name(hash: u64) -> String {
    format!("{hash:016x}.png")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    Kind(Kind),
}

#[derive(Default, Serialize, Deserialize)]
struct Disk {
    #[serde(default)]
    notice_seen: bool,
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    items: Vec<Item>,
}

/// Newest first. Image pixels are cached by hash; files on disk are handled by the caller.
#[derive(Default)]
pub struct History {
    pub items: Vec<Item>,
    pub notice_seen: bool,
    next_id: u64,
    pub pixels: HashMap<u64, Arc<Vec<u8>>>,
}

pub struct Added {
    pub id: u64,
    /// Set when this is a new image whose pixels are not on disk yet.
    pub new_image: Option<u64>,
}

impl History {
    pub fn load(path: &Path) -> History {
        let disk: Disk = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let next_id = disk
            .items
            .iter()
            .map(|i| i.id + 1)
            .max()
            .unwrap_or(0)
            .max(disk.next_id);
        History {
            items: disk.items,
            notice_seen: disk.notice_seen,
            next_id,
            pixels: HashMap::new(),
        }
    }

    pub fn to_json(&self, save_sensitive: bool) -> String {
        let disk = Disk {
            notice_seen: self.notice_seen,
            next_id: self.next_id,
            items: self
                .items
                .iter()
                .filter(|i| save_sensitive || !i.sensitive)
                .cloned()
                .collect(),
        };
        serde_json::to_string_pretty(&disk).unwrap_or_default()
    }

    pub fn save(&self, path: &Path, save_sensitive: bool) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Write then rename, so a crash mid-write never leaves a truncated history.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json(save_sensitive))?;
        std::fs::rename(&tmp, path)
    }

    pub fn add(&mut self, clip: Clip, now: u64) -> Added {
        let hash = clip.hash();
        if let Some(pos) = self.items.iter().position(|i| i.hash == hash) {
            let mut item = self.items.remove(pos);
            item.used = now;
            item.sensitive |= clip.sensitive;
            let id = item.id;
            self.items.insert(0, item);
            if let Some(rgba) = clip.rgba {
                self.pixels.entry(hash).or_insert(rgba);
            }
            return Added {
                id,
                new_image: None,
            };
        }
        let kind = match &clip.content {
            Content::Text { text } => categorize(text),
            Content::Image { .. } => Kind::Image,
            Content::Files { .. } => Kind::Files,
        };
        let id = self.next_id;
        self.next_id += 1;
        let new_image = clip.rgba.map(|rgba| {
            self.pixels.insert(hash, rgba);
            hash
        });
        self.items.insert(
            0,
            Item {
                id,
                hash,
                content: clip.content,
                kind,
                tags: Vec::new(),
                favorite: false,
                sensitive: clip.sensitive,
                created: now,
                used: now,
            },
        );
        Added { id, new_image }
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn touch(&mut self, id: u64, now: u64) {
        if let Some(pos) = self.items.iter().position(|i| i.id == id) {
            let mut item = self.items.remove(pos);
            item.used = now;
            self.items.insert(0, item);
        }
    }

    /// Drops the oldest non-favorites beyond `max`. Returns image hashes nothing uses any more.
    pub fn prune(&mut self, max: usize) -> Vec<u64> {
        let mut kept = 0;
        let mut removed = Vec::new();
        self.items.retain(|i| {
            if i.favorite {
                return true;
            }
            kept += 1;
            if kept > max {
                removed.push(i.hash);
                false
            } else {
                true
            }
        });
        self.orphans(removed)
    }

    pub fn remove(&mut self, id: u64) -> Vec<u64> {
        let mut removed = Vec::new();
        self.items.retain(|i| {
            let hit = i.id == id;
            if hit {
                removed.push(i.hash);
            }
            !hit
        });
        self.orphans(removed)
    }

    /// Removes everything except favorites.
    pub fn clear(&mut self) -> Vec<u64> {
        let removed = self
            .items
            .iter()
            .filter(|i| !i.favorite)
            .map(|i| i.hash)
            .collect();
        self.items.retain(|i| i.favorite);
        self.orphans(removed)
    }

    fn orphans(&mut self, hashes: Vec<u64>) -> Vec<u64> {
        let mut out: Vec<u64> = hashes
            .into_iter()
            .filter(|h| !self.items.iter().any(|i| i.hash == *h))
            .collect();
        out.sort_unstable();
        out.dedup();
        for h in &out {
            self.pixels.remove(h);
        }
        out
    }

    /// Indices of matching items. `#word` matches tags by prefix; other words match content.
    pub fn search(&self, query: &str, filter: Filter) -> Vec<usize> {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| match filter {
                Filter::All => true,
                Filter::Favorites => i.favorite,
                Filter::Kind(k) => i.kind == k,
            })
            .filter(|(_, i)| {
                if words.is_empty() {
                    return true;
                }
                let hay = i.haystack();
                words.iter().all(|w| match w.strip_prefix('#') {
                    Some(tag) => i.tags.iter().any(|t| t.to_lowercase().starts_with(tag)),
                    None => hay.contains(w) || i.tags.iter().any(|t| t.to_lowercase().contains(w)),
                })
            })
            .map(|(n, _)| n)
            .collect()
    }
}

pub fn parse_tags(s: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for t in s
        .split([',', ' '])
        .map(|t| t.trim().trim_start_matches('#'))
    {
        if !t.is_empty() && !tags.iter().any(|x| x == t) {
            tags.push(t.to_string());
        }
    }
    tags
}

pub fn categorize(text: &str) -> Kind {
    let t = text.trim();
    if t.is_empty() {
        return Kind::Text;
    }
    let one_line = !t.contains('\n');
    let lower = t.to_ascii_lowercase();
    if one_line && !t.contains(' ') {
        if ["http://", "https://", "ftp://", "www."]
            .iter()
            .any(|p| lower.starts_with(p))
        {
            return Kind::Link;
        }
        if let Some((user, domain)) = t.split_once('@')
            && !user.is_empty()
            && domain.contains('.')
            && !domain.contains('@')
            && !domain.ends_with('.')
        {
            return Kind::Email;
        }
        if crate::config::parse_color(t).is_some() {
            return Kind::Color;
        }
    }
    if one_line
        && ["rgb(", "rgba(", "hsl(", "hsla("]
            .iter()
            .any(|p| lower.starts_with(p))
        && t.ends_with(')')
    {
        return Kind::Color;
    }
    if one_line
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars()
            .all(|c| c.is_ascii_digit() || " .,_+-%".contains(c))
    {
        return Kind::Number;
    }
    let b = t.as_bytes();
    if one_line
        && ((b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
            || t.starts_with("\\\\")
            || t.starts_with("~/"))
    {
        return Kind::Path;
    }
    let signals = [
        ";\n",
        "{",
        "}",
        "=>",
        "->",
        "();",
        "fn ",
        "def ",
        "function ",
        "class ",
        "import ",
        "return ",
        "const ",
        "let ",
        "</",
        "#include",
        "select ",
        "\n    ",
        "\n\t",
    ];
    let score = signals.iter().filter(|s| lower.contains(*s)).count();
    if score >= 2 {
        return Kind::Code;
    }
    Kind::Text
}

/// Short age such as `now`, `5m`, `3h`, `2d`.
pub fn age(now: u64, then: u64) -> String {
    let s = now.saturating_sub(then);
    match s {
        0..60 => "now".to_string(),
        60..3600 => format!("{}m", s / 60),
        3600..86400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories() {
        let cases = [
            ("https://example.com/a?b=1", Kind::Link),
            ("www.example.com", Kind::Link),
            ("me@example.com", Kind::Email),
            ("#1f1f25", Kind::Color),
            ("rgb(1, 2, 3)", Kind::Color),
            ("1,250.50", Kind::Number),
            ("-42", Kind::Number),
            ("C:\\Users\\me\\file.txt", Kind::Path),
            ("\\\\server\\share", Kind::Path),
            ("fn main() {\n    println!(\"hi\");\n}", Kind::Code),
            ("const x = () => 1;", Kind::Code),
            ("Meeting at 5, bring the notes.", Kind::Text),
            ("a@b", Kind::Text),
            ("", Kind::Text),
        ];
        for (text, kind) in cases {
            assert_eq!(categorize(text), kind, "{text:?}");
        }
    }

    #[test]
    fn add_dedupes_and_moves_to_front() {
        let mut h = History::default();
        let a = h.add(Clip::text("a"), 1).id;
        h.add(Clip::text("b"), 2);
        let again = h.add(Clip::text("a"), 3);
        assert_eq!(again.id, a);
        assert_eq!(h.items.len(), 2);
        assert_eq!(h.items[0].id, a);
        assert_eq!(h.items[0].used, 3);
        assert_eq!(h.items[0].created, 1);
    }

    #[test]
    fn prune_keeps_favorites_and_reports_orphan_images() {
        let mut h = History::default();
        let img = Clip {
            content: Content::Image {
                width: 1,
                height: 1,
            },
            rgba: Some(Arc::new(vec![1, 2, 3, 255])),
            sensitive: false,
        };
        let hash = img.hash();
        let added = h.add(img, 1);
        assert_eq!(added.new_image, Some(hash));
        let fav = h.add(Clip::text("fav"), 2).id;
        h.get_mut(fav).unwrap().favorite = true;
        h.add(Clip::text("x"), 3);
        h.add(Clip::text("y"), 4);
        let orphans = h.prune(2);
        assert_eq!(orphans, vec![hash]);
        assert!(h.pixels.is_empty());
        let texts: Vec<_> = h.items.iter().map(|i| i.content.clone()).collect();
        assert_eq!(
            texts,
            ["y", "x", "fav"]
                .map(|t| Content::Text { text: t.into() })
                .to_vec()
        );
        h.clear();
        assert_eq!(h.items.len(), 1);
        assert!(h.items[0].favorite);
    }

    #[test]
    fn sensitive_items_stay_off_disk_unless_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let mut h = History::default();
        h.add(Clip::text("public"), 1);
        let mut secret = Clip::text("hunter2");
        secret.sensitive = true;
        h.add(secret, 2);
        h.save(&path, false).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("hunter2"));
        assert_eq!(History::load(&path).items.len(), 1);
        h.save(&path, true).unwrap();
        let loaded = History::load(&path);
        assert_eq!(loaded.items.len(), 2);
        assert!(loaded.items[0].sensitive);
        assert_eq!(loaded.next_id, 2);
    }

    #[test]
    fn search_hides_secret_content_and_matches_tags() {
        let mut h = History::default();
        h.add(Clip::text("deploy script"), 1);
        let mut secret = Clip::text("deploy-password");
        secret.sensitive = true;
        let s = h.add(secret, 2).id;
        h.get_mut(s).unwrap().tags = vec!["work".into()];
        assert_eq!(h.search("deploy", Filter::All), vec![1]);
        assert_eq!(h.search("#wo", Filter::All), vec![0]);
        assert_eq!(h.search("work", Filter::All), vec![0]);
        assert_eq!(h.search("", Filter::Kind(Kind::Text)).len(), 2);
        assert!(h.search("", Filter::Favorites).is_empty());
        assert_eq!(parse_tags("#a, b  a"), vec!["a", "b"]);
    }

    #[test]
    fn ages() {
        assert_eq!(age(100, 90), "now");
        assert_eq!(age(1000, 100), "15m");
        assert_eq!(age(10_000, 0), "2h");
        assert_eq!(age(200_000, 0), "2d");
    }
}
