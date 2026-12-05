use std::collections::HashMap;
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
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        html: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rtf: Option<String>,
    },
    Image {
        width: u32,
        height: u32,
    },
    Files {
        paths: Vec<String>,
    },
}

impl Content {
    pub fn plain(text: impl Into<String>) -> Content {
        Content::Text {
            text: text.into(),
            html: None,
            rtf: None,
        }
    }

    pub fn has_formatting(&self) -> bool {
        matches!(self, Content::Text { html, rtf, .. } if html.is_some() || rtf.is_some())
    }
}

/// What the clipboard held at one moment. Image pixels are RGBA, row by row, top first.
#[derive(Clone, Debug)]
pub struct Clip {
    pub content: Content,
    pub rgba: Option<Arc<Vec<u8>>>,
    pub sensitive: bool,
    /// Executable name of the program that copied it, lowercase.
    pub source: Option<String>,
}

impl Clip {
    pub fn text(text: impl Into<String>) -> Clip {
        Clip {
            content: Content::plain(text),
            rgba: None,
            sensitive: false,
            source: None,
        }
    }

    pub fn hash(&self) -> u64 {
        let mut h = Fnv::new();
        match &self.content {
            // Formatting is left out, so the same text copied from two programs is one item.
            Content::Text { text, .. } => {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Item {
    /// Text that search may look at. Private items expose only their tags and source.
    fn haystack(&self) -> String {
        let mut s = String::new();
        if !self.sensitive {
            match &self.content {
                Content::Text { text, .. } => s.push_str(text),
                Content::Files { paths } => s.push_str(&paths.join("\n")),
                Content::Image { width, height } => s.push_str(&format!("{width}x{height}")),
            }
        }
        s.push('\n');
        s.push_str(self.kind.name());
        if let Some(source) = &self.source {
            s.push('\n');
            s.push_str(source);
        }
        s.to_lowercase()
    }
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
    pub fn from_json(json: &str) -> serde_json::Result<History> {
        let disk: Disk = serde_json::from_str(json)?;
        let next_id = disk
            .items
            .iter()
            .map(|i| i.id + 1)
            .max()
            .unwrap_or(0)
            .max(disk.next_id);
        Ok(History {
            items: disk.items,
            notice_seen: disk.notice_seen,
            next_id,
            pixels: HashMap::new(),
        })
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

    pub fn add(&mut self, clip: Clip, now: u64) -> Added {
        let hash = clip.hash();
        if let Some(pos) = self.items.iter().position(|i| i.hash == hash) {
            let mut item = self.items.remove(pos);
            item.used = now;
            item.sensitive |= clip.sensitive;
            // Same text, possibly new formatting: keep the latest copy's formats and source.
            if matches!(clip.content, Content::Text { .. }) {
                item.content = clip.content;
            }
            if clip.source.is_some() {
                item.source = clip.source;
            }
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
            Content::Text { text, .. } => categorize(text),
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
                source: clip.source,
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

    /// Forgets private items unused for `ttl` seconds. Favorites stay.
    /// Returns how many went, and image hashes nothing uses any more.
    pub fn expire_sensitive(&mut self, now: u64, ttl: u64) -> (usize, Vec<u64>) {
        let before = self.items.len();
        let mut removed = Vec::new();
        self.items.retain(|i| {
            let expired = i.sensitive && !i.favorite && now.saturating_sub(i.used) >= ttl;
            if expired {
                removed.push(i.hash);
            }
            !expired
        });
        let count = before - self.items.len();
        (count, self.orphans(removed))
    }

    /// Drops every private item, for when the user stops capturing them.
    pub fn drop_sensitive(&mut self) -> Vec<u64> {
        let removed = self
            .items
            .iter()
            .filter(|i| i.sensitive)
            .map(|i| i.hash)
            .collect();
        self.items.retain(|i| !i.sensitive);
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
            source: None,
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
        assert_eq!(texts, ["y", "x", "fav"].map(Content::plain).to_vec());
        h.clear();
        assert_eq!(h.items.len(), 1);
        assert!(h.items[0].favorite);
    }

    #[test]
    fn sensitive_items_stay_out_of_json_unless_allowed() {
        let mut h = History::default();
        h.add(Clip::text("public"), 1);
        let mut secret = Clip::text("hunter2");
        secret.sensitive = true;
        h.add(secret, 2);
        let json = h.to_json(false);
        assert!(!json.contains("hunter2"));
        assert_eq!(History::from_json(&json).unwrap().items.len(), 1);
        let loaded = History::from_json(&h.to_json(true)).unwrap();
        assert_eq!(loaded.items.len(), 2);
        assert!(loaded.items[0].sensitive);
        assert_eq!(loaded.next_id, 2);
    }

    #[test]
    fn reads_v1_json() {
        let v1 = r#"{"notice_seen":true,"next_id":3,"items":[{"id":2,"hash":7,
            "content":{"type":"text","text":"hi"},"kind":"text","tags":["a"],
            "favorite":true,"sensitive":false,"created":1,"used":2}]}"#;
        let h = History::from_json(v1).unwrap();
        assert!(h.notice_seen);
        assert_eq!(h.items[0].content, Content::plain("hi"));
        assert_eq!(h.items[0].source, None);
        assert!(!h.to_json(false).contains("html"));
    }

    #[test]
    fn same_text_keeps_one_item_with_latest_formatting() {
        let mut h = History::default();
        h.add(Clip::text("hello"), 1);
        let mut rich = Clip::text("hello");
        rich.content = Content::Text {
            text: "hello".into(),
            html: Some("<b>hello</b>".into()),
            rtf: None,
        };
        rich.source = Some("winword.exe".into());
        h.add(rich, 2);
        assert_eq!(h.items.len(), 1);
        assert!(h.items[0].content.has_formatting());
        assert_eq!(h.search("winword", Filter::All), vec![0]);
    }

    #[test]
    fn private_items_expire_unless_favorite() {
        let mut h = History::default();
        let mut a = Clip::text("old-secret");
        a.sensitive = true;
        h.add(a, 0);
        let mut b = Clip::text("fav-secret");
        b.sensitive = true;
        let fav = h.add(b, 0).id;
        h.get_mut(fav).unwrap().favorite = true;
        h.add(Clip::text("public"), 0);
        assert_eq!(h.expire_sensitive(50, 60).0, 0);
        assert_eq!(h.expire_sensitive(60, 60).0, 1);
        assert_eq!(h.items.len(), 2);
        h.drop_sensitive();
        assert_eq!(h.items.len(), 1);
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
