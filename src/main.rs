#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use opencode_launcher::LauncherApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("opencode Launcher")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([860.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "opencode Launcher",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)))),
    )
}
