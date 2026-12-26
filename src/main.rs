#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use eframe::egui;
use opencode_launcher::{icon, self_update, LauncherApp};

fn main() -> eframe::Result<()> {
    // Swap in a waiting launcher update from the previous run. On Windows the
    // swap needs a helper after this process exits, so exit at once then.
    if let Ok(exe) = std::env::current_exe() {
        if self_update::apply_waiting_on_start(&exe) {
            return Ok(());
        }
    }

    // The launcher's own icon (the Meridian mark on a dark tile), shared with
    // the tray icon. No stock art.
    let window_icon = Arc::new(icon::egui_icon(icon::WINDOW_ICON_SIZE));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("opp Launcher")
            .with_icon(window_icon)
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([860.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "opp Launcher",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)))),
    )
}
