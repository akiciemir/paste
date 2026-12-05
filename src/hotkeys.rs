use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;

use crate::config::parse_hotkey;
use crate::shortcut_hook::ShortcutHook;

/// The open shortcut: a registered hotkey, or a keyboard hook when another program owns it.
pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    current: Option<HotKey>,
    hook: Option<ShortcutHook>,
    pub ok: bool,
}

impl Hotkeys {
    pub fn new(log: &dyn Fn(&str)) -> Hotkeys {
        Hotkeys {
            manager: GlobalHotKeyManager::new()
                .inspect_err(|err| log(&format!("hotkey manager failed: {err}")))
                .ok(),
            current: None,
            hook: None,
            ok: false,
        }
    }

    /// Replaces the current shortcut. Returns false when the text is not a valid shortcut,
    /// in which case the old one stays active.
    pub fn set(&mut self, shortcut: &str, log: &dyn Fn(&str)) -> bool {
        let Some(hotkey) = parse_hotkey(shortcut) else {
            return false;
        };
        if let (Some(manager), Some(old)) = (&self.manager, self.current.take()) {
            let _ = manager.unregister(old);
        }
        // Only one low-level hook may exist; drop the old one before installing another.
        self.hook = None;
        let registered = match &self.manager {
            Some(manager) => manager
                .register(hotkey)
                .inspect_err(|err| log(&format!("registering {shortcut} failed: {err}")))
                .is_ok(),
            None => false,
        };
        if registered {
            self.current = Some(hotkey);
        } else {
            self.hook = ShortcutHook::install(hotkey)
                .inspect_err(|err| log(&format!("shortcut hook failed: {err}")))
                .ok();
        }
        self.ok = registered || self.hook.is_some();
        true
    }
}
