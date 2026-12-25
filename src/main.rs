#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use opencode_launcher::{self_update, LauncherApp};

fn main() -> eframe::Result<()> {
    // Swap in a waiting launcher update from the previous run. On Windows the
    // swap needs a helper after this process exits, so exit at once then.
    if let Ok(exe) = std::env::current_exe() {
        if self_update::apply_waiting_on_start(&exe) {
            return Ok(());
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("opp Launcher")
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
