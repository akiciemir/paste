use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use egui::Color32;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::shortcut_hook::virtual_key;

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+V";
pub const MIN_SIZE: [f32; 2] = [380.0, 360.0];
const MAX_SIDE: f32 = 3000.0;
pub const MAX_ITEMS_LIMIT: usize = 5000;
pub const MAX_TTL_MINUTES: u32 = 7 * 24 * 60;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Config {
    pub shortcut: String,
    pub max_items: usize,
    /// Paste into the previous window after choosing an item, instead of only copying it.
    pub paste_on_select: bool,
    /// Keep copies that password managers mark as private (masked, in memory only).
    pub capture_sensitive: bool,
    /// Also write those private copies to disk.
    pub save_sensitive: bool,
    /// Private items are forgotten this many minutes after their last use. 0 keeps them until exit.
    pub sensitive_ttl_minutes: u32,
    /// Encrypt history and images with the Windows account (DPAPI).
    pub encrypt_history: bool,
    /// Keep HTML and RTF next to plain text so formatting survives a paste.
    pub keep_formatting: bool,
    /// Executable names whose copies are never kept, for example `keepass.exe`.
    pub ignore_apps: Vec<String>,
    pub tray_icon: bool,
    pub width: f32,
    pub height: f32,
    pub background_color: String,
    pub surface_color: String,
    pub accent_color: String,
    pub text_color: Option<String>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            shortcut: DEFAULT_SHORTCUT.to_string(),
            max_items: 500,
            paste_on_select: true,
            capture_sensitive: true,
            save_sensitive: false,
            sensitive_ttl_minutes: 15,
            encrypt_history: true,
            keep_formatting: true,
            ignore_apps: Vec::new(),
            tray_icon: true,
            width: 460.0,
            height: 560.0,
            background_color: "#16161a".to_string(),
            surface_color: "#1f1f25".to_string(),
            accent_color: "#3b82f6".to_string(),
            text_color: None,
        }
    }
}

fn field<T: DeserializeOwned>(obj: &Map<String, Value>, key: &str) -> Option<T> {
    obj.get(key)
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
}

impl Config {
    /// Each key is read on its own, so one bad value falls back to its default without resetting the rest.
    pub fn load(path: &Path) -> Config {
        let d = Config::default();
        let obj: Map<String, Value> = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let color = |key: &str| field::<String>(&obj, key).filter(|s| parse_color(s).is_some());
        let number = |key: &str| field::<f32>(&obj, key).filter(|v| v.is_finite());
        Config {
            shortcut: field(&obj, "shortcut").unwrap_or(d.shortcut),
            max_items: field::<usize>(&obj, "max_items")
                .map_or(d.max_items, |v| v.clamp(1, MAX_ITEMS_LIMIT)),
            paste_on_select: field(&obj, "paste_on_select").unwrap_or(d.paste_on_select),
            capture_sensitive: field(&obj, "capture_sensitive").unwrap_or(d.capture_sensitive),
            save_sensitive: field(&obj, "save_sensitive").unwrap_or(d.save_sensitive),
            sensitive_ttl_minutes: field::<u32>(&obj, "sensitive_ttl_minutes")
                .map_or(d.sensitive_ttl_minutes, |v| v.min(MAX_TTL_MINUTES)),
            encrypt_history: field(&obj, "encrypt_history").unwrap_or(d.encrypt_history),
            keep_formatting: field(&obj, "keep_formatting").unwrap_or(d.keep_formatting),
            ignore_apps: field::<Vec<String>>(&obj, "ignore_apps").map_or(d.ignore_apps, |apps| {
                clean_apps(apps.iter().map(String::as_str))
            }),
            tray_icon: field(&obj, "tray_icon").unwrap_or(d.tray_icon),
            width: number("width").map_or(d.width, |v| v.clamp(MIN_SIZE[0], MAX_SIDE)),
            height: number("height").map_or(d.height, |v| v.clamp(MIN_SIZE[1], MAX_SIDE)),
            background_color: color("background_color").unwrap_or(d.background_color),
            surface_color: color("surface_color").unwrap_or(d.surface_color),
            accent_color: color("accent_color").unwrap_or(d.accent_color),
            text_color: color("text_color"),
        }
    }

    pub fn save_default(path: &Path) -> std::io::Result<()> {
        Config::default().save(path)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    pub fn ignores(&self, app: &str) -> bool {
        self.ignore_apps.iter().any(|a| a.eq_ignore_ascii_case(app))
    }

    pub fn background(&self) -> Color32 {
        parse_color(&self.background_color).unwrap_or(Color32::from_rgb(0x16, 0x16, 0x1A))
    }

    pub fn surface(&self) -> Color32 {
        parse_color(&self.surface_color).unwrap_or(Color32::from_rgb(0x1F, 0x1F, 0x25))
    }

    pub fn accent(&self) -> Color32 {
        parse_color(&self.accent_color).unwrap_or(Color32::from_rgb(0x3B, 0x82, 0xF6))
    }

    pub fn text(&self) -> Option<Color32> {
        self.text_color.as_deref().and_then(parse_color)
    }
}

/// Lowercase executable names, one per entry, without blanks or duplicates.
pub fn clean_apps<'a>(apps: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for app in apps
        .map(|a| a.trim().to_lowercase())
        .filter(|a| !a.is_empty())
    {
        if !out.contains(&app) {
            out.push(app);
        }
    }
    out
}

/// Parses `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(s: &str) -> Option<Color32> {
    let hex = s.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex.to_string(),
        _ => return None,
    };
    let v = u32::from_str_radix(&full, 16).ok()?;
    let [a, b, c, d] = v.to_be_bytes();
    Some(if full.len() == 6 {
        Color32::from_rgb(b, c, d)
    } else {
        Color32::from_rgba_unmultiplied(a, b, c, d)
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub history_file: PathBuf,
    pub history_encrypted_file: PathBuf,
    pub images_dir: PathBuf,
    pub log_file: PathBuf,
}

impl AppPaths {
    pub fn from_env() -> AppPaths {
        let data_dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(".config")
            .join("aea")
            .join(".paste");
        AppPaths::in_dir(data_dir)
    }

    pub fn in_dir(data_dir: PathBuf) -> AppPaths {
        AppPaths {
            config_file: data_dir.join("config.json"),
            history_file: data_dir.join("history.json"),
            history_encrypted_file: data_dir.join("history.dat"),
            images_dir: data_dir.join("images"),
            log_file: data_dir.join("paste.log"),
            data_dir,
        }
    }
}

pub fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{line}")
}

pub fn parse_hotkey(s: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;
    for raw in s.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return None;
        }
        match token.to_ascii_lowercase().as_str() {
            "win" | "windows" | "super" | "meta" => mods |= Modifiers::META,
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(HotKey::from_str(token).ok()?.key);
            }
        }
    }
    let key = key?;
    // A bare letter or digit would swallow normal typing everywhere; only F-keys may stand alone.
    if mods.is_empty() && !virtual_key(key).is_some_and(|vk| vk >= 0x70) {
        return None;
    }
    Some(HotKey::new(Some(mods), key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_parsing() {
        assert_eq!(
            parse_hotkey("Ctrl+Shift+V"),
            Some(HotKey::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::KeyV
            ))
        );
        assert_eq!(parse_hotkey("Win+"), None);
        assert_eq!(parse_hotkey("v"), None);
    }

    #[test]
    fn config_falls_back_one_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        assert_eq!(Config::load(&path), Config::default());
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        std::fs::write(
            &path,
            r##"{"max_items":0,"save_sensitive":true,"capture_sensitive":"no","width":"wide","accent_color":"#f00"}"##,
        )
        .unwrap();
        let c = Config::load(&path);
        let d = Config::default();
        assert_eq!(c.max_items, 1);
        assert!(c.save_sensitive);
        assert_eq!(c.capture_sensitive, d.capture_sensitive);
        assert_eq!(c.width, d.width);
        assert_eq!(c.accent(), Color32::from_rgb(255, 0, 0));
        std::fs::write(
            &path,
            r#"{"sensitive_ttl_minutes":999999,"ignore_apps":[" KeePass.exe ","keepass.exe",""],"encrypt_history":false}"#,
        )
        .unwrap();
        let c = Config::load(&path);
        assert_eq!(c.sensitive_ttl_minutes, MAX_TTL_MINUTES);
        assert_eq!(c.ignore_apps, vec!["keepass.exe"]);
        assert!(c.ignores("KEEPASS.EXE") && !c.ignores("chrome.exe"));
        assert!(!c.encrypt_history);
        let saved = dir.path().join("sub").join("c.json");
        Config::save_default(&saved).unwrap();
        assert_eq!(Config::load(&saved), Config::default());
    }
}
