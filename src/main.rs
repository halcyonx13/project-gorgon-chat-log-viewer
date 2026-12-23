//! Gorgon Chat — a Project Gorgon chat log viewer.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gorgon_chat::{app, ui};

fn main() -> eframe::Result {
    // Developer runs (screenshots, demo states) never touch the saved window position.
    let dev = ["PGCHAT_SHOT", "PGCHAT_OPEN", "PGCHAT_DEMO"]
        .iter()
        .any(|k| std::env::var(k).map(|v| !v.is_empty()).unwrap_or(false));
    let size = std::env::var("PGCHAT_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once(',')?;
            Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
        })
        .unwrap_or([1280.0, 820.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gorgon Chat — Project Gorgon chat log viewer")
            .with_inner_size(size)
            .with_min_inner_size([640.0, 400.0])
            .with_icon(ui::icon::app_icon()),
        persist_window: !dev,
        // Their window state goes elsewhere, too.
        persistence_path: dev.then(|| std::env::temp_dir().join("gorgon-chat-dev").join("app.ron")),
        ..Default::default()
    };
    eframe::run_native("pg-chat-log-viewer", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, None)))))
}
