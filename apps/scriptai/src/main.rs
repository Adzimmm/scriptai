//! ScriptAI's window. Everything it shows comes from the `sa-ui-*` crates; everything it changes goes through
//! `sa-session`.

// no console window beside the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod app;
mod doc;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod graphics;
mod menu;
mod system;

use eframe::egui;
use egui::vec2;
use std::path::PathBuf;

fn main() -> eframe::Result {
    // no window: the Agent's way to the script
    if std::env::args_os().nth(1).is_some_and(|a| a == "--mcp") {
        if let Err(e) = agent::mcp() {
            eprintln!("ScriptAI is not open: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // `scriptai file.scriptai`; Finder's own arguments (-psn_…) are not files
    for a in std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()) {
        system::OPEN.lock().unwrap().push(std::path::absolute(&a).unwrap_or(a));
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title("ScriptAI")
        .with_app_id("com.scriptai.app")
        .with_inner_size(vec2(1280.0, 820.0))
        .with_min_inner_size(vec2(760.0, 480.0))
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false);
    // an empty one: without it eframe puts its own logo over the app's in the Dock
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_icon(egui::IconData::default());
    #[cfg(not(target_os = "macos"))]
    let viewport = match eframe::icon_data::from_png_bytes(include_bytes!("../../../tools/brand/window.png")) {
        Ok(i) => viewport.with_icon(i),
        Err(_) => viewport,
    };
    let mut options = eframe::NativeOptions { viewport, centered: true, persist_window: false, ..Default::default() };
    // one frame waiting at most: letters appear sooner
    options.wgpu_options.surface.desired_maximum_frame_latency = Some(1);
    #[cfg(windows)]
    graphics::configure(&mut options);
    system::run("ScriptAI", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
