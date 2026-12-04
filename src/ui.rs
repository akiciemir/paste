use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, Frame, Key, Layout, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::clipboard;
use crate::config::{AppPaths, Config, append_line};
use crate::history::{Content, Filter, History, Item, Kind, age, image_file_name, parse_tags};
use crate::instance;

const STARTUP_FRAMES: u8 = 3;
const ROW_HEIGHT: f32 = 56.0;
const THUMB: f32 = 40.0;
const WARN: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
const STAR: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);

pub struct PasteApp {
    config: Config,
    paths: AppPaths,
    history: History,
    dirty: bool,
    hotkey_rx: Receiver<GlobalHotKeyEvent>,
    hotkey_ok: bool,
    listener_ok: bool,
    visible: bool,
    shown_at: Instant,
    startup_frames: u8,
    quitting: bool,
    /// The window that had focus before Paste opened; pasting goes back there.
    target: isize,
    query: String,
    filter: Filter,
    sel: usize,
    scroll_to_sel: bool,
    editing_tags: Option<(u64, String)>,
    revealed: Option<u64>,
    confirm_clear: bool,
    textures: HashMap<u64, TextureHandle>,
    toast: Option<(String, Instant)>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl PasteApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        paths: AppPaths,
        hotkey_ok: bool,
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
        let history = History::load(&paths.history_file);
        // Private items left on disk by an earlier save_sensitive run are dropped on the next save.
        let dirty = !config.save_sensitive && history.items.iter().any(|i| i.sensitive);
        if show_on_start {
            instance::request_show();
        }
        PasteApp {
            config,
            paths,
            history,
            dirty,
            hotkey_rx,
            hotkey_ok,
            listener_ok,
            visible: false,
            shown_at: Instant::now(),
            startup_frames: 0,
            quitting: false,
            target: 0,
            query: String::new(),
            filter: Filter::All,
            sel: 0,
            scroll_to_sel: false,
            editing_tags: None,
            revealed: None,
            confirm_clear: false,
            textures: HashMap::new(),
            toast: None,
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

    fn capture(&mut self) {
        let Some(clip) = clipboard::read(self.config.capture_sensitive) else {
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
            let path = self.paths.images_dir.join(image_file_name(hash));
            let log = self.paths.log_file.clone();
            std::thread::spawn(move || {
                let result = std::fs::create_dir_all(path.parent().unwrap_or(&path))
                    .map_err(|e| e.to_string())
                    .and_then(|_| {
                        image::RgbaImage::from_raw(width, height, rgba.to_vec())
                            .ok_or_else(|| "bad image size".to_string())?
                            .save(&path)
                            .map_err(|e| e.to_string())
                    });
                if let Err(err) = result {
                    let _ = append_line(&log, &format!("saving {} failed: {err}", path.display()));
                }
            });
        }
        let orphans = self.history.prune(self.config.max_items);
        self.forget_images(orphans);
        self.dirty = true;
    }

    fn forget_images(&mut self, hashes: Vec<u64>) {
        for hash in hashes {
            self.textures.remove(&hash);
            let _ = std::fs::remove_file(self.paths.images_dir.join(image_file_name(hash)));
        }
    }

    fn pixels(&mut self, hash: u64) -> Option<Arc<Vec<u8>>> {
        if let Some(px) = self.history.pixels.get(&hash) {
            return Some(px.clone());
        }
        let path = self.paths.images_dir.join(image_file_name(hash));
        let px = Arc::new(image::open(&path).ok()?.to_rgba8().into_raw());
        self.history.pixels.insert(hash, px.clone());
        Some(px)
    }

    fn texture(&mut self, ctx: &egui::Context, item: &Item) -> Option<TextureHandle> {
        let Content::Image { width, height } = item.content else {
            return None;
        };
        if let Some(tex) = self.textures.get(&item.hash) {
            return Some(tex.clone());
        }
        let px = self.pixels(item.hash)?;
        let full = image::RgbaImage::from_raw(width, height, px.to_vec())?;
        let scale = (160.0 / width.max(height) as f32).min(1.0);
        let fitted = image::imageops::thumbnail(
            &full,
            ((width as f32 * scale) as u32).max(1),
            ((height as f32 * scale) as u32).max(1),
        );
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [fitted.width() as usize, fitted.height() as usize],
            fitted.as_raw(),
        );
        let tex = ctx.load_texture(format!("thumb-{}", item.hash), image, Default::default());
        self.textures.insert(item.hash, tex.clone());
        Some(tex)
    }

    /// Puts the item on the clipboard and, when `paste` is set, pastes it into the previous window.
    fn choose(&mut self, ctx: &egui::Context, id: u64, paste: bool) {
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

    fn selected_id(&self, results: &[usize]) -> Option<u64> {
        results.get(self.sel).map(|&i| self.history.items[i].id)
    }

    fn keys(&mut self, ctx: &egui::Context, results: &[usize]) {
        use egui::Modifiers as M;
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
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
        if pressed(M::COMMAND, Key::Enter) {
            self.choose(ctx, id, false);
        } else if pressed(M::NONE, Key::Enter) {
            self.choose(ctx, id, true);
        } else if pressed(M::COMMAND, Key::D) {
            if let Some(item) = self.history.get_mut(id) {
                item.favorite = !item.favorite;
                self.dirty = true;
            }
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

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let search = ui.add(
                TextEdit::singleline(&mut self.query)
                    .id_salt("search")
                    .hint_text("Search, or #tag")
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
        if ui.button("Open config").clicked() {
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
            self.quitting = true;
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn banners(&mut self, ui: &mut Ui) {
        if !self.history.notice_seen {
            banner(ui, WARN, |ui| {
                ui.label(format!(
                    "Paste keeps what you copy (text, images, file paths) in {} without encryption. \
                     Copies that password managers mark as private are masked and kept in memory only; \
                     they are gone when Paste exits. Passwords copied from other apps are not detected.",
                    self.paths.data_dir.display()
                ));
                if ui.button("Got it").clicked() {
                    self.history.notice_seen = true;
                    self.dirty = true;
                }
            });
        }
        if self.config.save_sensitive {
            banner(ui, DANGER, |ui| {
                ui.label("save_sensitive is on: private copies such as passwords are written to history.json without encryption.");
            });
        }
        if !self.config.capture_sensitive {
            banner(ui, WARN, |ui| {
                ui.label("capture_sensitive is off: copies marked as private are not kept at all.");
            });
        }
        if !self.hotkey_ok {
            banner(ui, WARN, |ui| {
                ui.label(format!(
                    "The shortcut {} could not be registered. Change \"shortcut\" in config.json.",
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
                "Enter {paste} · Ctrl+Enter copy · Ctrl+D favorite · Ctrl+T tags · Ctrl+R reveal · Shift+Del delete"
            ))
            .small()
            .weak(),
        );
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
        if let Some(sel) = scroll_to {
            // Keep the selected row in view without jumping when it already is.
            let top = sel as f32 * ROW_HEIGHT;
            let view = ui.available_height();
            let offset = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(egui::Id::unique("paste-scroll")))
                .unwrap_or(0.0);
            let target = if top < offset {
                top
            } else if top + ROW_HEIGHT > offset + view {
                top + ROW_HEIGHT - view
            } else {
                offset
            };
            area = area.vertical_scroll_offset(target.max(0.0));
        }
        let output = area.show_rows(ui, ROW_HEIGHT, results.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for n in range {
                let item = self.history.items[results[n]].clone();
                self.row(ui, &ctx, &item, n);
            }
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("paste-scroll"),
                output.state.clamped_offset().y,
            )
        });
    }

    fn row(&mut self, ui: &mut Ui, ctx: &egui::Context, item: &Item, n: usize) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        let selected = n == self.sel;
        let inner = rect.shrink2(vec2(2.0, 3.0));
        let fill = if selected {
            self.config.accent().gamma_multiply(0.35)
        } else if response.hovered() {
            Color32::from_white_alpha(10)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(inner, 8.0, fill);
        if selected {
            ui.painter().rect_stroke(
                inner,
                8.0,
                Stroke::new(1.0, self.config.accent()),
                StrokeKind::Inside,
            );
        }

        let revealed = self.revealed == Some(item.id);
        let hidden = item.sensitive && !revealed;
        let texture = if hidden {
            None
        } else {
            self.texture(ctx, item)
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
            let (title, more) = preview(item, hidden);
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
            self.choose(ctx, item.id, true);
        }
        response.context_menu(|ui| {
            self.sel = n;
            if ui.button("Paste").clicked() {
                self.choose(ctx, item.id, true);
                ui.close();
            }
            if ui.button("Copy").clicked() {
                self.choose(ctx, item.id, false);
                ui.close();
            }
            let star = if item.favorite {
                "Remove favorite"
            } else {
                "Add to favorites"
            };
            if ui.button(star).clicked() {
                if let Some(i) = self.history.get_mut(item.id) {
                    i.favorite = !i.favorite;
                    self.dirty = true;
                }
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
            if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
                self.remove(item.id);
                ui.close();
            }
        });
    }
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
fn preview(item: &Item, hidden: bool) -> (String, String) {
    match &item.content {
        Content::Text { text } if hidden => (
            "•".repeat(text.chars().count().clamp(6, 16)),
            format!("{} chars", text.chars().count()),
        ),
        Content::Text { text } => {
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
            let title = if hidden {
                "Private image".to_string()
            } else {
                "Image".to_string()
            };
            (title, format!("{width}×{height}"))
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
        // Capture lives here because eframe skips ui() while the window is hidden.
        if clipboard::take_changed() {
            self.capture();
        }
        if self.dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.dirty = false;
            if let Err(err) = self
                .history
                .save(&self.paths.history_file, self.config.save_sensitive)
            {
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
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(vec2(8.0, 8.0)))
            .show(ui, |ui| {
                self.banners(ui);
                self.list(ui, &results);
            });

        if let Some((text, at)) = &self.toast {
            if at.elapsed() > Duration::from_millis(1600) {
                self.toast = None;
            } else {
                egui::Area::new(egui::Id::unique("toast"))
                    .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -48.0))
                    .show(&ctx, |ui| {
                        Frame::popup(ui.style()).show(ui, |ui| ui.label(text.as_str()));
                    });
                ctx.request_repaint_after(Duration::from_millis(100));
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
