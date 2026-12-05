use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, Frame, Id, Key, Layout, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::clipboard::{self, ReadOptions};
use crate::config::{
    AppPaths, Config, MAX_ITEMS_LIMIT, MAX_TTL_MINUTES, MIN_SIZE, append_line, clean_apps,
    parse_color, parse_hotkey,
};
use crate::history::{Content, Filter, History, Item, Kind, age, parse_tags};
use crate::hotkeys::Hotkeys;
use crate::{instance, storage, tray};

const STARTUP_FRAMES: u8 = 3;
const ROW_HEIGHT: f32 = 56.0;
const THUMB: f32 = 40.0;
const OPEN_ANIMATION: f32 = 0.18;
const SELECT_ANIMATION: f32 = 0.12;
const PREVIEW_ANIMATION: f32 = 0.15;
const EXPIRY_CHECK: Duration = Duration::from_secs(5);
/// Longer text is cut in the preview; laying out megabytes every frame would stall the popup.
const PREVIEW_CHARS: usize = 20_000;
const WARN: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
const STAR: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Settings,
}

/// The settings form edits a copy; nothing changes until Save.
struct Draft {
    config: Config,
    ignore_text: String,
    error: Option<String>,
}

pub struct PasteApp {
    config: Config,
    paths: AppPaths,
    history: History,
    dirty: bool,
    hotkey_rx: Receiver<GlobalHotKeyEvent>,
    hotkeys: Hotkeys,
    listener_ok: bool,
    load_error: Option<String>,
    visible: bool,
    shown_at: Instant,
    startup_frames: u8,
    quitting: bool,
    /// The window that had focus before Paste opened; pasting goes back there.
    target: isize,
    view: View,
    draft: Option<Draft>,
    query: String,
    filter: Filter,
    sel: usize,
    scroll_to_sel: bool,
    preview: bool,
    editing_tags: Option<(u64, String)>,
    revealed: Option<u64>,
    confirm_clear: bool,
    textures: HashMap<u64, TextureHandle>,
    previews: HashMap<u64, TextureHandle>,
    toast: Option<(String, Instant)>,
    last_expiry: Instant,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn migrate_images_in_background(paths: &AppPaths, encrypt: bool) {
    let paths = paths.clone();
    std::thread::spawn(move || {
        if let Err(err) = storage::migrate_images(&paths, encrypt) {
            let _ = append_line(&paths.log_file, &format!("converting images failed: {err}"));
        }
    });
}

impl PasteApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        paths: AppPaths,
        hotkeys: Hotkeys,
        show_on_start: bool,
    ) -> PasteApp {
        let (tx, hotkey_rx) = std::sync::mpsc::channel();
        let tx = Arc::new(Mutex::new(tx));
        let ctx = cc.egui_ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event| {
            if let Ok(tx) = tx.lock() {
                let _ = tx.send(event);
            }
            ctx.request_repaint();
        }));
        let ctx = cc.egui_ctx.clone();
        let listener_ok = clipboard::start_listener(move || ctx.request_repaint())
            .inspect_err(|err| {
                let _ = append_line(
                    &paths.log_file,
                    &format!("clipboard listener failed: {err}"),
                );
            })
            .is_ok();
        apply_style(&cc.egui_ctx, &config);
        let loaded = storage::load_history(&paths, config.encrypt_history);
        if let Some(err) = &loaded.error {
            let _ = append_line(&paths.log_file, err);
        }
        migrate_images_in_background(&paths, config.encrypt_history);
        if config.tray_icon && listener_ok {
            tray::set_visible(true);
        }
        // Private items left on disk by an earlier save_sensitive run are dropped on the next save.
        let dirty = loaded.migrate
            || (!config.save_sensitive && loaded.history.items.iter().any(|i| i.sensitive));
        if show_on_start {
            instance::request_show();
        }
        PasteApp {
            config,
            paths,
            history: loaded.history,
            dirty,
            hotkey_rx,
            hotkeys,
            listener_ok,
            load_error: loaded.error,
            visible: false,
            shown_at: Instant::now(),
            startup_frames: 0,
            quitting: false,
            target: 0,
            view: View::List,
            draft: None,
            query: String::new(),
            filter: Filter::All,
            sel: 0,
            scroll_to_sel: false,
            preview: false,
            editing_tags: None,
            revealed: None,
            confirm_clear: false,
            textures: HashMap::new(),
            previews: HashMap::new(),
            toast: None,
            last_expiry: Instant::now(),
        }
    }

    fn log(&self, message: &str) {
        let _ = append_line(&self.paths.log_file, message);
    }

    fn show(&mut self, ctx: &egui::Context) {
        self.target = clipboard::foreground();
        if let Some(pos) = popup_position(ctx.pixels_per_point(), &self.config) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.visible = true;
        self.shown_at = Instant::now();
        self.view = View::List;
        self.draft = None;
        self.query.clear();
        self.filter = Filter::All;
        self.sel = 0;
        self.scroll_to_sel = true;
        self.editing_tags = None;
        self.confirm_clear = false;
    }

    fn hide(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.visible = false;
        self.revealed = None;
        self.editing_tags = None;
    }

    fn open_settings(&mut self, ctx: &egui::Context) {
        if !self.visible {
            self.show(ctx);
        }
        self.draft = Some(Draft {
            ignore_text: self.config.ignore_apps.join("\n"),
            config: self.config.clone(),
            error: None,
        });
        self.view = View::Settings;
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn toggle_pause(&mut self) {
        let paused = !clipboard::paused();
        clipboard::set_paused(paused);
        self.toast(if paused {
            "Capture paused"
        } else {
            "Capture resumed"
        });
    }

    fn capture(&mut self) {
        if clipboard::paused() {
            return;
        }
        let config = &self.config;
        let ignore = |app: &str| config.ignores(app);
        let options = ReadOptions {
            capture_sensitive: config.capture_sensitive,
            keep_formatting: config.keep_formatting,
            ignore: &ignore,
        };
        let Some(clip) = clipboard::read(&options) else {
            return;
        };
        let sensitive = clip.sensitive;
        let (width, height) = match clip.content {
            Content::Image { width, height } => (width, height),
            _ => (0, 0),
        };
        let added = self.history.add(clip, now());
        if let Some(hash) = added.new_image
            && (!sensitive || self.config.save_sensitive)
            && let Some(rgba) = self.history.pixels.get(&hash).cloned()
        {
            let paths = self.paths.clone();
            let encrypt = self.config.encrypt_history;
            std::thread::spawn(move || {
                if let Err(err) = storage::save_image(&paths, hash, width, height, &rgba, encrypt) {
                    let _ = append_line(&paths.log_file, &format!("saving image failed: {err}"));
                }
            });
        }
        let orphans = self.history.prune(self.config.max_items);
        self.forget_images(orphans);
        self.dirty = true;
    }

    fn expire(&mut self) {
        if self.config.sensitive_ttl_minutes == 0 || self.last_expiry.elapsed() < EXPIRY_CHECK {
            return;
        }
        self.last_expiry = Instant::now();
        let ttl = u64::from(self.config.sensitive_ttl_minutes) * 60;
        let (count, orphans) = self.history.expire_sensitive(now(), ttl);
        if count > 0 {
            self.forget_images(orphans);
            if self
                .revealed
                .is_some_and(|id| self.history.get(id).is_none())
            {
                self.revealed = None;
            }
            self.dirty = true;
        }
    }

    fn forget_images(&mut self, hashes: Vec<u64>) {
        for hash in hashes {
            self.textures.remove(&hash);
            self.previews.remove(&hash);
            storage::remove_image(&self.paths, hash);
        }
    }

    fn pixels(&mut self, hash: u64) -> Option<Arc<Vec<u8>>> {
        if let Some(px) = self.history.pixels.get(&hash) {
            return Some(px.clone());
        }
        let px = Arc::new(storage::load_image(&self.paths, hash)?);
        self.history.pixels.insert(hash, px.clone());
        Some(px)
    }

    /// A texture of the item's image no larger than `max` pixels on its long side.
    fn texture(&mut self, ctx: &egui::Context, item: &Item, max: u32) -> Option<TextureHandle> {
        let Content::Image { width, height } = item.content else {
            return None;
        };
        let cache = if max > 160 {
            &self.previews
        } else {
            &self.textures
        };
        if let Some(tex) = cache.get(&item.hash) {
            return Some(tex.clone());
        }
        let px = self.pixels(item.hash)?;
        let full = image::RgbaImage::from_raw(width, height, px.to_vec())?;
        let scale = (max as f32 / width.max(height) as f32).min(1.0);
        let fitted = image::imageops::thumbnail(
            &full,
            ((width as f32 * scale) as u32).max(1),
            ((height as f32 * scale) as u32).max(1),
        );
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [fitted.width() as usize, fitted.height() as usize],
            fitted.as_raw(),
        );
        let tex = ctx.load_texture(
            format!("image-{}-{max}", item.hash),
            image,
            Default::default(),
        );
        let cache = if max > 160 {
            &mut self.previews
        } else {
            &mut self.textures
        };
        cache.insert(item.hash, tex.clone());
        Some(tex)
    }

    /// Puts the item on the clipboard and, when `paste` is set, pastes it into the previous window.
    /// `plain` leaves out HTML and RTF.
    fn choose(&mut self, ctx: &egui::Context, id: u64, paste: bool, plain: bool) {
        let Some(item) = self.history.get(id).cloned() else {
            return;
        };
        let px = match item.content {
            Content::Image { .. } => match self.pixels(item.hash) {
                Some(px) => Some(px),
                None => {
                    self.toast("Image file is missing");
                    return;
                }
            },
            _ => None,
        };
        if !clipboard::write(
            &item.content,
            px.as_deref().map(|v| v.as_slice()),
            item.sensitive,
            plain,
        ) {
            self.toast("Clipboard is busy, try again");
            return;
        }
        self.history.touch(id, now());
        self.dirty = true;
        self.hide(ctx);
        if paste && self.config.paste_on_select {
            clipboard::paste_into(self.target);
        }
    }

    fn toast(&mut self, text: &str) {
        self.toast = Some((text.to_string(), Instant::now()));
    }

    fn remove(&mut self, id: u64) {
        let orphans = self.history.remove(id);
        self.forget_images(orphans);
        self.dirty = true;
    }

    fn toggle_favorite(&mut self, id: u64) {
        if let Some(item) = self.history.get_mut(id) {
            item.favorite = !item.favorite;
            self.dirty = true;
        }
    }

    fn selected_id(&self, results: &[usize]) -> Option<u64> {
        results.get(self.sel).map(|&i| self.history.items[i].id)
    }

    fn keys(&mut self, ctx: &egui::Context, results: &[usize]) {
        use egui::Modifiers as M;
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if self.view == View::Settings {
            if pressed(M::COMMAND, Key::S) {
                self.save_settings(ctx);
            } else if pressed(M::NONE, Key::Escape) {
                self.view = View::List;
                self.draft = None;
            }
            return;
        }
        if let Some((id, text)) = &self.editing_tags {
            if pressed(M::NONE, Key::Escape) {
                self.editing_tags = None;
            } else if pressed(M::NONE, Key::Enter) {
                let (id, tags) = (*id, parse_tags(text));
                if let Some(item) = self.history.get_mut(id) {
                    item.tags = tags;
                    self.dirty = true;
                }
                self.editing_tags = None;
            }
            return;
        }
        if pressed(M::NONE, Key::Escape) {
            if self.query.is_empty() {
                self.hide(ctx);
            } else {
                self.query.clear();
            }
            return;
        }
        if pressed(M::COMMAND, Key::Comma) {
            self.open_settings(ctx);
            return;
        }
        if pressed(M::COMMAND, Key::P) {
            self.preview = !self.preview;
        }
        let count = results.len();
        if pressed(M::NONE, Key::ArrowDown) && count > 0 {
            self.sel = (self.sel + 1).min(count - 1);
            self.scroll_to_sel = true;
        }
        if pressed(M::NONE, Key::ArrowUp) {
            self.sel = self.sel.saturating_sub(1);
            self.scroll_to_sel = true;
        }
        if pressed(M::NONE, Key::PageDown) && count > 0 {
            self.sel = (self.sel + 6).min(count - 1);
            self.scroll_to_sel = true;
        }
        if pressed(M::NONE, Key::PageUp) {
            self.sel = self.sel.saturating_sub(6);
            self.scroll_to_sel = true;
        }
        let Some(id) = self.selected_id(results) else {
            return;
        };
        // Most specific first: egui ignores extra Shift when matching a shortcut.
        if pressed(M::COMMAND, Key::Enter) {
            self.choose(ctx, id, false, false);
        } else if pressed(M::SHIFT, Key::Enter) {
            self.choose(ctx, id, true, true);
        } else if pressed(M::NONE, Key::Enter) {
            self.choose(ctx, id, true, false);
        } else if pressed(M::COMMAND, Key::D) {
            self.toggle_favorite(id);
        } else if pressed(M::COMMAND, Key::T) {
            self.start_tags(id);
        } else if pressed(M::COMMAND, Key::R) {
            self.toggle_reveal(id);
        } else if pressed(M::SHIFT, Key::Delete) {
            self.remove(id);
        }
    }

    fn start_tags(&mut self, id: u64) {
        if let Some(item) = self.history.get(id) {
            self.editing_tags = Some((id, item.tags.join(", ")));
        }
    }

    fn toggle_reveal(&mut self, id: u64) {
        if self.history.get(id).is_some_and(|i| i.sensitive) {
            self.revealed = if self.revealed == Some(id) {
                None
            } else {
                Some(id)
            };
        }
    }

    fn save_settings(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let mut new = draft.config.clone();
        new.ignore_apps = clean_apps(draft.ignore_text.lines().flat_map(|l| l.split(',')));
        new.shortcut = new.shortcut.trim().to_string();
        if parse_hotkey(&new.shortcut).is_none() {
            draft.error = Some(format!(
                "\"{}\" is not a valid shortcut. Use modifiers plus one key, for example Ctrl+Shift+V.",
                new.shortcut
            ));
            return;
        }
        let old = std::mem::replace(&mut self.config, new.clone());
        let log_file = self.paths.log_file.clone();
        let log = move |m: &str| {
            let _ = append_line(&log_file, m);
        };
        if new.shortcut != old.shortcut {
            self.hotkeys.set(&new.shortcut, &log);
        }
        if new.tray_icon != old.tray_icon {
            tray::set_visible(new.tray_icon);
        }
        if new.encrypt_history != old.encrypt_history {
            migrate_images_in_background(&self.paths, new.encrypt_history);
        }
        if old.capture_sensitive && !new.capture_sensitive {
            let orphans = self.history.drop_sensitive();
            self.forget_images(orphans);
        }
        let orphans = self.history.prune(new.max_items);
        self.forget_images(orphans);
        if (new.width, new.height) != (old.width, old.height) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(new.width, new.height)));
        }
        apply_style(ctx, &new);
        self.dirty = true;
        match new.save(&self.paths.config_file) {
            Ok(()) => self.toast("Settings saved"),
            Err(err) => {
                self.log(&format!("saving config failed: {err}"));
                self.toast("Could not save config.json, see paste.log");
            }
        }
        self.view = View::List;
        self.draft = None;
    }

    fn header(&mut self, ui: &mut Ui) {
        if self.view == View::Settings {
            ui.horizontal(|ui| {
                if ui.button("← Back").clicked() {
                    self.view = View::List;
                    self.draft = None;
                }
                ui.label(RichText::new("Settings").size(16.0).strong());
            });
            return;
        }
        ui.horizontal(|ui| {
            let search = ui.add(
                TextEdit::singleline(&mut self.query)
                    .id_salt("search")
                    .hint_text("Search, #tag or app name")
                    .desired_width(ui.available_width() - 40.0)
                    .margin(vec2(10.0, 7.0)),
            );
            if search.changed() {
                self.sel = 0;
                self.scroll_to_sel = true;
            }
            if self.editing_tags.is_none() && !search.has_focus() {
                search.request_focus();
            }
            ui.menu_button(RichText::new("⋯").size(18.0), |ui| self.menu(ui));
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let mut chips = vec![
                (Filter::All, "All".to_string()),
                (Filter::Favorites, "Favorites".to_string()),
            ];
            for kind in Kind::ALL {
                if self.history.items.iter().any(|i| i.kind == kind) {
                    chips.push((Filter::Kind(kind), kind.name().to_string()));
                }
            }
            for (filter, name) in chips {
                if ui.selectable_label(self.filter == filter, name).clicked() {
                    self.filter = filter;
                    self.sel = 0;
                    self.scroll_to_sel = true;
                }
            }
        });
    }

    fn menu(&mut self, ui: &mut Ui) {
        if ui.button("Settings").clicked() {
            let ctx = ui.ctx().clone();
            self.open_settings(&ctx);
            ui.close();
        }
        let pause = if clipboard::paused() {
            "Resume capture"
        } else {
            "Pause capture"
        };
        if ui.button(pause).clicked() {
            self.toggle_pause();
            ui.close();
        }
        let preview = if self.preview {
            "Hide preview"
        } else {
            "Show preview"
        };
        if ui.button(preview).clicked() {
            self.preview = !self.preview;
            ui.close();
        }
        ui.separator();
        if ui.button("Open config file").clicked() {
            if !self.paths.config_file.exists() {
                let _ = Config::save_default(&self.paths.config_file);
            }
            open(&self.paths.config_file);
            ui.close();
        }
        if ui.button("Open data folder").clicked() {
            let _ = std::fs::create_dir_all(&self.paths.data_dir);
            open(&self.paths.data_dir);
            ui.close();
        }
        ui.separator();
        let label = if self.confirm_clear {
            RichText::new("Click again to clear").color(DANGER)
        } else {
            RichText::new("Clear history (keeps favorites)")
        };
        if ui.button(label).clicked() {
            if self.confirm_clear {
                let orphans = self.history.clear();
                self.forget_images(orphans);
                self.dirty = true;
                self.confirm_clear = false;
                ui.close();
            } else {
                self.confirm_clear = true;
            }
        }
        ui.separator();
        if ui.button("Quit Paste").clicked() {
            let ctx = ui.ctx().clone();
            self.quit(&ctx);
        }
    }

    fn banners(&mut self, ui: &mut Ui) {
        if !self.history.notice_seen {
            let storage = if self.config.encrypt_history {
                "encrypted with your Windows account (DPAPI). Other Windows users cannot read it; \
                 programs running under your account can."
            } else {
                "without encryption."
            };
            let expiry = match self.config.sensitive_ttl_minutes {
                0 => "until Paste exits".to_string(),
                1 => "for 1 minute after their last use, at most until Paste exits".to_string(),
                m => format!("for {m} minutes after their last use, at most until Paste exits"),
            };
            banner(ui, WARN, |ui| {
                ui.label(format!(
                    "Paste keeps what you copy (text, images, file paths) in {}, {storage} \
                     Copies that password managers mark as private are masked and kept in memory \
                     only, {expiry}. Passwords copied from other apps are not detected.",
                    self.paths.data_dir.display()
                ));
                if ui.button("Got it").clicked() {
                    self.history.notice_seen = true;
                    self.dirty = true;
                }
            });
        }
        if let Some(err) = &self.load_error {
            let text = format!("The saved history could not be read and was set aside: {err}");
            let mut dismiss = false;
            banner(ui, DANGER, |ui| {
                ui.label(text);
                dismiss = ui.button("OK").clicked();
            });
            if dismiss {
                self.load_error = None;
            }
        }
        if clipboard::paused() {
            let mut resume = false;
            banner(ui, WARN, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Capture is paused. New copies are not kept.");
                    resume = ui.button("Resume").clicked();
                });
            });
            if resume {
                self.toggle_pause();
            }
        }
        if !self.config.encrypt_history {
            banner(ui, DANGER, |ui| {
                ui.label("encrypt_history is off: history is stored without encryption.");
            });
        }
        if self.config.save_sensitive {
            let (color, text) = if self.config.encrypt_history {
                (
                    WARN,
                    "save_sensitive is on: private copies such as passwords are written to disk, encrypted with DPAPI.",
                )
            } else {
                (
                    DANGER,
                    "save_sensitive is on: private copies such as passwords are written to disk without encryption.",
                )
            };
            banner(ui, color, |ui| {
                ui.label(text);
            });
        }
        if !self.config.capture_sensitive {
            banner(ui, WARN, |ui| {
                ui.label("capture_sensitive is off: copies marked as private are not kept at all.");
            });
        }
        if !self.hotkeys.ok {
            banner(ui, WARN, |ui| {
                ui.label(format!(
                    "The shortcut {} could not be registered. Change it in Settings.",
                    self.config.shortcut
                ));
            });
        }
        if !self.listener_ok {
            banner(ui, DANGER, |ui| {
                ui.label("Paste could not watch the clipboard. See paste.log.");
            });
        }
    }

    fn footer(&mut self, ui: &mut Ui) {
        if self.view == View::Settings {
            let mut save = false;
            let mut cancel = false;
            ui.horizontal(|ui| {
                save = ui
                    .button(RichText::new("Save").color(self.config.accent()))
                    .clicked();
                cancel = ui.button("Cancel").clicked();
                ui.label(RichText::new("Ctrl+S save · Esc cancel").small().weak());
            });
            if save {
                let ctx = ui.ctx().clone();
                self.save_settings(&ctx);
            } else if cancel {
                self.view = View::List;
                self.draft = None;
            }
            return;
        }
        if let Some((_, text)) = &mut self.editing_tags {
            ui.horizontal(|ui| {
                ui.label("Tags");
                let edit = ui.add(
                    TextEdit::singleline(text)
                        .id_salt("tags")
                        .hint_text("work, snippet")
                        .desired_width(ui.available_width()),
                );
                edit.request_focus();
            });
            ui.label(RichText::new("Enter save · Esc cancel").small().weak());
            return;
        }
        let paste = if self.config.paste_on_select {
            "paste"
        } else {
            "copy"
        };
        ui.label(
            RichText::new(format!(
                "Enter {paste} · Shift+Enter plain text · Ctrl+Enter copy · Ctrl+P preview · \
                 Ctrl+D favorite · Ctrl+T tags · Ctrl+R reveal · Shift+Del delete · Ctrl+, settings"
            ))
            .small()
            .weak(),
        );
    }

    fn settings(&mut self, ui: &mut Ui) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let c = &mut draft.config;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if let Some(err) = &draft.error {
                    banner(ui, DANGER, |ui| {
                        ui.label(err.as_str());
                    });
                }
                section(ui, "General");
                ui.horizontal(|ui| {
                    ui.label("Shortcut");
                    ui.add(TextEdit::singleline(&mut c.shortcut).desired_width(160.0));
                });
                ui.checkbox(
                    &mut c.paste_on_select,
                    "Paste into the previous window (off: only copy)",
                );
                ui.horizontal(|ui| {
                    ui.label("Items kept");
                    ui.add(egui::DragValue::new(&mut c.max_items).range(1..=MAX_ITEMS_LIMIT));
                    ui.label(RichText::new("favorites do not count").small().weak());
                });
                ui.checkbox(&mut c.keep_formatting, "Keep formatting (HTML and RTF)");
                ui.checkbox(&mut c.tray_icon, "Show tray icon");

                section(ui, "Privacy");
                ui.checkbox(
                    &mut c.encrypt_history,
                    "Encrypt history and images with my Windows account",
                );
                ui.checkbox(
                    &mut c.capture_sensitive,
                    "Keep passwords marked private by password managers (masked)",
                );
                ui.add_enabled_ui(c.capture_sensitive, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Forget them after");
                        ui.add(
                            egui::DragValue::new(&mut c.sensitive_ttl_minutes)
                                .range(0..=MAX_TTL_MINUTES)
                                .suffix(" min"),
                        );
                        ui.label(RichText::new("0 = until Paste exits").small().weak());
                    });
                    ui.checkbox(&mut c.save_sensitive, "Also write them to disk");
                    if c.save_sensitive {
                        let text = if c.encrypt_history {
                            "Passwords will be stored on disk, encrypted with DPAPI."
                        } else {
                            "Passwords will be stored on disk WITHOUT encryption."
                        };
                        ui.label(RichText::new(text).color(DANGER).small());
                    }
                });
                ui.label("Never keep copies from these programs (one .exe name per line):");
                ui.add(
                    TextEdit::multiline(&mut draft.ignore_text)
                        .hint_text("keepass.exe")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );

                section(ui, "Appearance");
                ui.horizontal(|ui| {
                    ui.label("Size");
                    ui.add(egui::DragValue::new(&mut c.width).range(MIN_SIZE[0]..=3000.0));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut c.height).range(MIN_SIZE[1]..=3000.0));
                });
                for (label, value) in [
                    ("Background", &mut c.background_color),
                    ("Surface", &mut c.surface_color),
                    ("Accent", &mut c.accent_color),
                ] {
                    color_row(ui, label, value);
                }
                ui.horizontal(|ui| {
                    let mut custom = c.text_color.is_some();
                    if ui.checkbox(&mut custom, "Custom text color").changed() {
                        c.text_color = custom.then(|| "#e4e4e7".to_string());
                    }
                    if let Some(text) = &mut c.text_color {
                        color_row(ui, "", text);
                    }
                });
            });
    }

    fn list(&mut self, ui: &mut Ui, results: &[usize]) {
        if results.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let text = if self.history.items.is_empty() {
                    "Nothing copied yet."
                } else {
                    "No matches."
                };
                ui.label(RichText::new(text).weak());
            });
            return;
        }
        let ctx = ui.ctx().clone();
        let scroll_to = std::mem::take(&mut self.scroll_to_sel).then_some(self.sel);
        let mut area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        let offset_id = Id::unique("paste-scroll");
        if let Some(sel) = scroll_to {
            // Keep the selected row in view without jumping when it already is.
            let top = sel as f32 * ROW_HEIGHT;
            let view = ui.available_height();
            let offset = ctx.data(|d| d.get_temp::<f32>(offset_id)).unwrap_or(0.0);
            let target = if top < offset {
                top
            } else if top + ROW_HEIGHT > offset + view {
                top + ROW_HEIGHT - view
            } else {
                offset
            };
            area = area.vertical_scroll_offset(target.max(0.0));
        }
        let selected_y =
            ctx.animate_value_with_time(Id::unique("selection"), self.sel as f32, SELECT_ANIMATION);
        let output = area.show_rows(ui, ROW_HEIGHT, results.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // The highlight slides between rows instead of jumping.
            let first_top = ui.cursor().top() - range.start as f32 * ROW_HEIGHT;
            let left = ui.cursor().left();
            let highlight = egui::Rect::from_min_size(
                pos2(left, first_top + selected_y * ROW_HEIGHT),
                vec2(ui.available_width(), ROW_HEIGHT),
            )
            .shrink2(vec2(2.0, 3.0));
            ui.painter()
                .rect_filled(highlight, 8.0, self.config.accent().gamma_multiply(0.35));
            ui.painter().rect_stroke(
                highlight,
                8.0,
                Stroke::new(1.0, self.config.accent()),
                StrokeKind::Inside,
            );
            for n in range {
                let item = self.history.items[results[n]].clone();
                self.row(ui, &ctx, &item, n);
            }
        });
        ctx.data_mut(|d| d.insert_temp(offset_id, output.state.clamped_offset().y));
    }

    fn row(&mut self, ui: &mut Ui, ctx: &egui::Context, item: &Item, n: usize) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        let inner = rect.shrink2(vec2(2.0, 3.0));
        if response.hovered() && n != self.sel {
            ui.painter()
                .rect_filled(inner, 8.0, Color32::from_white_alpha(10));
        }

        let revealed = self.revealed == Some(item.id);
        let hidden = item.sensitive && !revealed;
        let texture = if hidden {
            None
        } else {
            self.texture(ctx, item, 160)
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner.shrink2(vec2(10.0, 6.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(10.0, 2.0);
        let badge_rect = child
            .allocate_exact_size(vec2(THUMB, THUMB), Sense::hover())
            .0;
        match &texture {
            Some(tex) => {
                let size = tex.size_vec2();
                let scale = (THUMB / size.x).min(THUMB / size.y);
                let r = egui::Rect::from_center_size(badge_rect.center(), size * scale);
                egui::Image::new(egui::load::SizedTexture::new(tex.id(), size * scale))
                    .corner_radius(4.0)
                    .paint_at(&child, r);
            }
            None => {
                child
                    .painter()
                    .rect_filled(badge_rect, 6.0, self.config.surface());
                let (glyph, color) = if item.sensitive {
                    ("***", WARN)
                } else {
                    (badge(item.kind), child.visuals().weak_text_color())
                };
                child.painter().text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::monospace(11.0),
                    color,
                );
            }
        }
        child.vertical(|ui| {
            ui.set_width(ui.available_width());
            let (title, more) = preview_line(item, hidden);
            ui.add(egui::Label::new(RichText::new(title).size(14.0)).truncate());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if item.favorite {
                    ui.label(RichText::new("favorite").color(STAR).small());
                }
                if item.sensitive {
                    let note = if revealed {
                        "private · shown"
                    } else {
                        "private · memory only"
                    };
                    ui.label(RichText::new(note).color(WARN).small());
                }
                let mut meta = vec![age(now(), item.used)];
                if !more.is_empty() {
                    meta.push(more);
                }
                if item.content.has_formatting() {
                    meta.push("rich".to_string());
                }
                if let Some(source) = &item.source {
                    meta.push(source.clone());
                }
                ui.label(RichText::new(meta.join(" · ")).small().weak());
                for tag in &item.tags {
                    ui.label(
                        RichText::new(format!("#{tag}"))
                            .small()
                            .color(self.config.accent()),
                    );
                }
            });
        });

        if response.clicked() {
            self.sel = n;
            self.choose(ctx, item.id, true, false);
        }
        response.context_menu(|ui| {
            self.sel = n;
            if ui.button("Paste").clicked() {
                self.choose(ctx, item.id, true, false);
                ui.close();
            }
            if item.content.has_formatting() && ui.button("Paste as plain text").clicked() {
                self.choose(ctx, item.id, true, true);
                ui.close();
            }
            if ui.button("Copy").clicked() {
                self.choose(ctx, item.id, false, false);
                ui.close();
            }
            if ui.button("Preview").clicked() {
                self.preview = true;
                ui.close();
            }
            let star = if item.favorite {
                "Remove favorite"
            } else {
                "Add to favorites"
            };
            if ui.button(star).clicked() {
                self.toggle_favorite(item.id);
                ui.close();
            }
            if ui.button("Edit tags").clicked() {
                self.start_tags(item.id);
                ui.close();
            }
            if item.sensitive {
                let label = if revealed { "Hide" } else { "Reveal" };
                if ui.button(label).clicked() {
                    self.toggle_reveal(item.id);
                    ui.close();
                }
            }
            if let Some(source) = &item.source
                && !self.config.ignores(source)
                && ui
                    .button(format!("Never keep copies from {source}"))
                    .clicked()
            {
                self.config.ignore_apps.push(source.clone());
                if let Err(err) = self.config.save(&self.paths.config_file) {
                    self.log(&format!("saving config failed: {err}"));
                }
                self.toast(&format!("{source} is ignored from now on"));
                ui.close();
            }
            if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
                self.remove(item.id);
                ui.close();
            }
        });
    }

    fn preview_panel(&mut self, ui: &mut Ui, item: &Item) {
        let ctx = ui.ctx().clone();
        let hidden = item.sensitive && self.revealed != Some(item.id);
        let mut meta = vec![item.kind.name().trim_end_matches('s').to_string()];
        if let Some(source) = &item.source {
            meta.push(format!("from {source}"));
        }
        meta.push(format!("copied {} ago", age(now(), item.created)));
        if let Content::Text { html, rtf, .. } = &item.content {
            let formats: Vec<&str> = [("HTML", html.is_some()), ("RTF", rtf.is_some())]
                .iter()
                .filter(|(_, on)| *on)
                .map(|(name, _)| *name)
                .collect();
            if !formats.is_empty() {
                meta.push(formats.join(" + "));
            }
        }
        ui.label(RichText::new(meta.join(" · ")).small().weak());
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("preview-scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| match &item.content {
                Content::Text { .. } if hidden => {
                    ui.label(RichText::new("Hidden. Ctrl+R shows it.").color(WARN));
                }
                Content::Text { text, .. } => {
                    let shown: String = text.chars().take(PREVIEW_CHARS).collect();
                    let mut rich = RichText::new(shown);
                    if item.kind == Kind::Code {
                        rich = rich.monospace();
                    }
                    ui.add(egui::Label::new(rich).wrap());
                    let total = text.chars().count();
                    if total > PREVIEW_CHARS {
                        ui.label(
                            RichText::new(format!("… {} more characters", total - PREVIEW_CHARS))
                                .weak(),
                        );
                    }
                }
                Content::Image { .. } if hidden => {
                    ui.label(RichText::new("Hidden. Ctrl+R shows it.").color(WARN));
                }
                Content::Image { width, height } => {
                    ui.label(RichText::new(format!("{width} × {height}")).small().weak());
                    if let Some(tex) = self.texture(&ctx, item, 1024) {
                        let size = tex.size_vec2();
                        let avail = ui.available_size();
                        let scale = (avail.x / size.x).min(avail.y.max(80.0) / size.y).min(1.0);
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                            tex.id(),
                            size * scale,
                        )));
                    } else {
                        ui.label(RichText::new("Image file is missing.").color(DANGER));
                    }
                }
                Content::Files { .. } if hidden => {
                    ui.label(RichText::new("Hidden. Ctrl+R shows it.").color(WARN));
                }
                Content::Files { paths } => {
                    for path in paths.iter().take(200) {
                        let exists = std::path::Path::new(path).exists();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(path).monospace());
                            if !exists {
                                ui.label(RichText::new("missing").color(DANGER).small());
                            }
                        });
                    }
                    if paths.len() > 200 {
                        ui.label(RichText::new(format!("… {} more", paths.len() - 200)).weak());
                    }
                }
            });
    }

    fn open_fraction(&self) -> f32 {
        ease_out(self.shown_at.elapsed().as_secs_f32() / OPEN_ANIMATION)
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().size(15.0));
    ui.separator();
}

fn color_row(ui: &mut Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        if !label.is_empty() {
            ui.label(label);
        }
        let mut color = parse_color(value).unwrap_or(Color32::BLACK);
        if egui::color_picker::color_edit_button_srgba(
            ui,
            &mut color,
            egui::color_picker::Alpha::OnlyBlend,
        )
        .changed()
        {
            *value = hex(color);
        }
        ui.label(RichText::new(value.as_str()).monospace().small());
    });
}

fn badge(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "Aa",
        Kind::Link => "URL",
        Kind::Email => "@",
        Kind::Color => "#",
        Kind::Number => "123",
        Kind::Path => "C:\\",
        Kind::Code => "</>",
        Kind::Image => "IMG",
        Kind::Files => "FILE",
    }
}

/// First line of the item, plus a short note such as `+3 lines` or `2 files`.
fn preview_line(item: &Item, hidden: bool) -> (String, String) {
    match &item.content {
        Content::Text { text, .. } if hidden => (
            "•".repeat(text.chars().count().clamp(6, 16)),
            format!("{} chars", text.chars().count()),
        ),
        Content::Text { text, .. } => {
            let trimmed = text.trim();
            let first: String = trimmed
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            let lines = trimmed.lines().count();
            let more = if lines > 1 {
                format!("+{} lines", lines - 1)
            } else {
                String::new()
            };
            (first, more)
        }
        Content::Image { width, height } => {
            let title = if hidden { "Private image" } else { "Image" };
            (title.to_string(), format!("{width}×{height}"))
        }
        Content::Files { paths } => {
            if hidden {
                return (
                    "Private files".to_string(),
                    format!("{} files", paths.len()),
                );
            }
            let name = |p: &String| {
                PathBuf::from(p)
                    .file_name()
                    .map_or(p.clone(), |n| n.to_string_lossy().into_owned())
            };
            let names: Vec<String> = paths.iter().take(4).map(name).collect();
            let more = if paths.len() > 1 {
                format!("{} files", paths.len())
            } else {
                paths[0].clone()
            };
            (names.join(", "), more)
        }
    }
}

fn banner(ui: &mut Ui, color: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    ui.add_space(4.0);
}

fn open(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// Places the popup at the cursor, kept inside the work area of the cursor's monitor.
fn popup_position(pixels_per_point: f32, config: &Config) -> Option<egui::Pos2> {
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return None;
    }
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let work = info.rcWork;
    let ppp = pixels_per_point.max(0.1);
    let (w, h) = ((config.width * ppp) as i32, (config.height * ppp) as i32);
    let x = pt.x.min(work.right - w).max(work.left);
    let y = pt.y.min(work.bottom - h).max(work.top);
    Some(pos2(x as f32 / ppp, y as f32 / ppp))
}

impl Drop for PasteApp {
    fn drop(&mut self) {
        tray::remove_now();
    }
}

impl eframe::App for PasteApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.config.background().to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(200));
        // eframe shows the window after its first frames; undo that unless it was shown on purpose.
        if self.startup_frames < STARTUP_FRAMES {
            self.startup_frames += 1;
            if !self.visible {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
        }
        let mut toggle = false;
        while let Ok(event) = self.hotkey_rx.try_recv() {
            toggle |= event.state == HotKeyState::Pressed;
        }
        toggle |= crate::shortcut_hook::take_pressed();
        if toggle {
            if self.visible {
                self.hide(ctx);
            } else {
                self.show(ctx);
            }
        }
        if instance::take_show_request() && !self.visible {
            self.show(ctx);
        }
        match tray::take_action() {
            Some(tray::Action::Show) if !self.visible => self.show(ctx),
            Some(tray::Action::TogglePause) => self.toggle_pause(),
            Some(tray::Action::Settings) => self.open_settings(ctx),
            Some(tray::Action::Quit) => self.quit(ctx),
            _ => {}
        }
        // Capture lives here because eframe skips ui() while the window is hidden.
        if clipboard::take_changed() {
            self.capture();
        }
        self.expire();
        if self.dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.dirty = false;
            if let Err(err) = storage::save_history(
                &self.paths,
                &self.history,
                self.config.encrypt_history,
                self.config.save_sensitive,
            ) {
                self.log(&format!("saving history failed: {err}"));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide(&ctx);
        }
        // A popup closes when the user clicks elsewhere.
        if self.visible
            && self.shown_at.elapsed() > Duration::from_millis(400)
            && ctx.input(|i| i.viewport().focused == Some(false))
        {
            self.hide(&ctx);
        }

        let results = self.history.search(&self.query, self.filter);
        self.sel = self.sel.min(results.len().saturating_sub(1));
        if self.visible {
            self.keys(&ctx, &results);
        }
        let results = self.history.search(&self.query, self.filter);
        self.sel = self.sel.min(results.len().saturating_sub(1));

        let window = ui.max_rect();
        ui.painter()
            .rect_filled(window, 0.0, self.config.background());
        ui.painter().rect_stroke(
            window,
            0.0,
            Stroke::new(1.0, Color32::from_white_alpha(24)),
            StrokeKind::Inside,
        );

        // Content fades in and settles into place when the popup opens.
        let open = self.open_fraction();
        if open < 1.0 {
            ui.multiply_opacity(open);
            ctx.request_repaint();
        }

        egui::Panel::top("header")
            .frame(Frame::NONE.fill(self.config.surface()).inner_margin(12.0))
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("footer")
            .frame(
                Frame::NONE
                    .fill(self.config.surface())
                    .inner_margin(vec2(12.0, 8.0)),
            )
            .show(ui, |ui| self.footer(ui));

        let selected = (self.view == View::List)
            .then(|| {
                results
                    .get(self.sel)
                    .map(|&i| self.history.items[i].clone())
            })
            .flatten();
        let preview_open = ctx.animate_bool_with_time(
            Id::unique("preview-open"),
            self.preview && selected.is_some(),
            PREVIEW_ANIMATION,
        );
        if preview_open > 0.0
            && let Some(item) = &selected
        {
            let height = (window.height() * 0.34 * ease_out(preview_open)).max(1.0);
            egui::Panel::bottom("preview")
                .resizable(false)
                .exact_size(height)
                .frame(
                    Frame::NONE
                        .fill(self.config.surface().gamma_multiply(0.85))
                        .inner_margin(vec2(12.0, 8.0)),
                )
                .show(ui, |ui| self.preview_panel(ui, item));
        }

        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(vec2(8.0, 8.0)))
            .show(ui, |ui| {
                ui.add_space(10.0 * (1.0 - open));
                match self.view {
                    View::Settings => self.settings(ui),
                    View::List => {
                        // Warnings never take more than about a fifth of the window, so the list stays usable.
                        egui::ScrollArea::vertical()
                            .id_salt("banners")
                            .max_height(window.height() * 0.22)
                            .auto_shrink([false, true])
                            .show(ui, |ui| self.banners(ui));
                        self.list(ui, &results);
                    }
                }
            });

        if let Some((text, at)) = &self.toast {
            let t = at.elapsed().as_secs_f32();
            if t > 1.8 {
                self.toast = None;
            } else {
                let alpha = (t / 0.15).min(1.0).min((1.8 - t) / 0.3);
                egui::Area::new(Id::unique("toast"))
                    .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -48.0))
                    .show(&ctx, |ui| {
                        ui.multiply_opacity(alpha);
                        Frame::popup(ui.style()).show(ui, |ui| ui.label(text.as_str()));
                    });
                ctx.request_repaint();
            }
        }
    }
}

fn apply_style(ctx: &egui::Context, config: &Config) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = config.surface();
    visuals.extreme_bg_color = Color32::from_rgb(0x10, 0x10, 0x13);
    visuals.selection.bg_fill = config.accent();
    visuals.override_text_color = config.text();
    visuals.window_corner_radius = 10.into();
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
        &mut visuals.widgets.noninteractive,
    ] {
        w.corner_radius = 6.into();
    }
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        // Row clicks must reach the row, not start a text selection in its labels.
        style.interaction.selectable_labels = false;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(hex(Color32::from_rgb(0x3b, 0x82, 0xf6)), "#3b82f6");
        assert_eq!(
            hex(Color32::from_rgba_unmultiplied(255, 0, 0, 128)),
            "#ff000080"
        );
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(2.0), 1.0);
        assert!(ease_out(0.5) > 0.5);
    }
}
