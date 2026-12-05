#![windows_subsystem = "windows"]

use paste::config::{AppPaths, Config, DEFAULT_SHORTCUT, MIN_SIZE, append_line};
use paste::hotkeys::Hotkeys;
use paste::instance::{self, BACKGROUND_ARG};
use paste::ui::PasteApp;

fn main() {
    let background = std::env::args().any(|arg| arg == BACKGROUND_ARG);
    if !instance::claim(background) {
        return;
    }

    let paths = AppPaths::from_env();
    if !paths.config_file.exists() {
        let _ = Config::save_default(&paths.config_file);
    }
    let config = Config::load(&paths.config_file);
    let log_file = paths.log_file.clone();
    let log = move |message: &str| {
        let _ = append_line(&log_file, message);
    };

    let mut hotkeys = Hotkeys::new(&log);
    if !hotkeys.set(&config.shortcut, &log) {
        log(&format!(
            "invalid shortcut {:?}, using {DEFAULT_SHORTCUT}",
            config.shortcut
        ));
        hotkeys.set(DEFAULT_SHORTCUT, &log);
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("Paste")
        .with_app_id("paste")
        .with_visible(false)
        .with_decorations(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_inner_size([config.width, config.height])
        .with_min_inner_size(MIN_SIZE)
        // eframe shows the window after its first frame; off-screen keeps that frame unseen.
        .with_position([-32000.0, -32000.0]);
    let viewport = match eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        Ok(icon) => viewport.with_icon(icon),
        Err(_) => viewport,
    };
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Paste",
        options,
        Box::new(move |cc| {
            Ok(Box::new(PasteApp::new(
                cc,
                config,
                paths,
                hotkeys,
                !background,
            )))
        }),
    );
}
