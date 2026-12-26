//! Offscreen egui renders for the README and layout checks.
//!
//! Run with:
//!   cargo run --example screenshots
//!
//! Uses egui_kittest's headless wgpu renderer. No window or display is needed.

use std::path::{Path, PathBuf};

use eframe::egui;
use egui_kittest::Harness;
use opencode_launcher::catalog::AppId;
use opencode_launcher::theme::ThemeMode;
use opencode_launcher::ui::widgets::ViewMode;
use opencode_launcher::LauncherApp;

fn render(app: LauncherApp, size: (f32, f32), path: &Path) -> Result<(), String> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_eframe(|_cc| app);
    harness.run();
    let image = harness
        .render()
        .map_err(|err| format!("render failed: {err}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("could not create {}: {err}", parent.display()))?;
    }
    image
        .save(path)
        .map_err(|err| format!("could not save {}: {err}", path.display()))?;
    println!(
        "wrote {} ({}x{})",
        path.display(),
        image.width(),
        image.height()
    );
    Ok(())
}

/// Render after moving the pointer over the library and scrolling down with
/// the mouse wheel. Used to check that the minimum window size scrolls.
fn render_scrolled(
    app: LauncherApp,
    size: (f32, f32),
    scroll_y: f32,
    path: &Path,
) -> Result<(), String> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_eframe(|_cc| app);
    harness.run();
    harness.event(egui::Event::PointerMoved(egui::pos2(
        size.0 / 2.0,
        size.1 / 2.0,
    )));
    harness.run();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, scroll_y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..4 {
        harness.run();
    }
    let image = harness
        .render()
        .map_err(|err| format!("render failed: {err}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("could not create {}: {err}", parent.display()))?;
    }
    image
        .save(path)
        .map_err(|err| format!("could not save {}: {err}", path.display()))?;
    println!(
        "wrote {} ({}x{})",
        path.display(),
        image.width(),
        image.height()
    );
    Ok(())
}

/// Render with the pointer resting on a control long enough for the custom
/// tooltip to appear. Used to check the tooltip panel and its placement.
fn render_hover(
    app: LauncherApp,
    size: (f32, f32),
    pointer: (f32, f32),
    path: &Path,
) -> Result<(), String> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_eframe(|_cc| app);
    harness.run();
    harness.event(egui::Event::PointerMoved(egui::pos2(pointer.0, pointer.1)));
    harness.run();
    let image = harness
        .render()
        .map_err(|err| format!("render failed: {err}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("could not create {}: {err}", parent.display()))?;
    }
    image
        .save(path)
        .map_err(|err| format!("could not save {}: {err}", path.display()))?;
    println!(
        "wrote {} ({}x{})",
        path.display(),
        image.width(),
        image.height()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from("docs/screenshots");

    let sizes = [
        ("1440x900", (1440.0_f32, 900.0_f32)),
        ("1920x1080", (1920.0_f32, 1080.0_f32)),
    ];
    let themes = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];
    let views = [("grid", ViewMode::Grid), ("table", ViewMode::Table)];

    // Required set: grid + table, dark + light, at 1440x900 and 1920x1080.
    for (theme_name, theme_mode) in themes {
        for (view_name, view_mode) in views {
            for (size_name, size) in sizes {
                let app = LauncherApp::demo(theme_mode, view_mode);
                let path = out.join(format!("{view_name}-{theme_name}-{size_name}.png"));
                render(app, size, &path)?;
            }
        }
    }

    // Extra layout checks: default window size, narrow minimum size, active
    // download + error states, and the remove confirmation.
    render(
        LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid),
        (1100.0, 720.0),
        &out.join("grid-dark-1100x720.png"),
    )?;
    render(
        LauncherApp::demo(ThemeMode::Dark, ViewMode::Table),
        (1100.0, 720.0),
        &out.join("table-dark-1100x720.png"),
    )?;
    render(
        LauncherApp::demo(ThemeMode::Light, ViewMode::Grid),
        (860.0, 600.0),
        &out.join("grid-light-860x600.png"),
    )?;
    render_scrolled(
        LauncherApp::demo(ThemeMode::Light, ViewMode::Grid),
        (860.0, 600.0),
        -360.0,
        &out.join("grid-light-860x600-scrolled.png"),
    )?;
    render(
        LauncherApp::demo(ThemeMode::Light, ViewMode::Table),
        (860.0, 600.0),
        &out.join("table-light-860x600.png"),
    )?;

    let mut active = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
    active.demo_set_downloading(AppId::Stream, 0.42);
    active.demo_set_error(AppId::Grove, "Checksum failed. Download deleted.");
    render(
        active,
        (1440.0, 900.0),
        &out.join("states-grid-dark-1440x900.png"),
    )?;

    let mut active_table = LauncherApp::demo(ThemeMode::Dark, ViewMode::Table);
    active_table.demo_set_downloading(AppId::Stream, 0.42);
    active_table.demo_set_error(AppId::Grove, "Checksum failed. Download deleted.");
    render(
        active_table,
        (1440.0, 900.0),
        &out.join("states-table-dark-1440x900.png"),
    )?;

    let mut modal = LauncherApp::demo(ThemeMode::Light, ViewMode::Grid);
    modal.demo_set_pending_remove(Some(AppId::Stream));
    render(
        modal,
        (1440.0, 900.0),
        &out.join("remove-modal-light-1440x900.png"),
    )?;

    let mut about = LauncherApp::demo(ThemeMode::Light, ViewMode::Grid);
    about.demo_set_about_open(true);
    render(
        about,
        (1440.0, 900.0),
        &out.join("about-light-1440x900.png"),
    )?;

    render_hover(
        LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid),
        (1440.0, 900.0),
        (1249.0, 28.0),
        &out.join("tooltip-dark-1440x900.png"),
    )?;

    let mut offline = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
    offline.demo_set_refresh_notice(Some(
        "Could not reach GitHub. Check your internet connection. Showing saved releases where available.",
    ));
    render(
        offline,
        (1440.0, 900.0),
        &out.join("offline-notice-dark-1440x900.png"),
    )?;

    // Update all and launcher self-update shots in docs/shots/.
    let shots = PathBuf::from("docs/shots");
    let shot_sizes = [
        ("1440x900", (1440.0_f32, 900.0_f32)),
        ("1280x800", (1280.0_f32, 800.0_f32)),
    ];
    for (size_name, size) in shot_sizes {
        let mut running = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
        running.demo_set_update_all_running(AppId::Stream, 0.42, &[AppId::OpenEmber]);
        render(
            running,
            size,
            &shots.join(format!("update-all-running-dark-{size_name}.png")),
        )?;

        let mut done = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
        done.demo_set_update_all_finished();
        render(
            done,
            size,
            &shots.join(format!("update-all-done-dark-{size_name}.png")),
        )?;

        let mut about_update = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
        about_update.demo_set_launcher_update("v0.2.0");
        about_update.demo_set_about_open(true);
        render(
            about_update,
            size,
            &shots.join(format!("about-update-dark-{size_name}.png")),
        )?;

        let mut running_light = LauncherApp::demo(ThemeMode::Light, ViewMode::Grid);
        running_light.demo_set_update_all_running(AppId::Stream, 0.42, &[AppId::OpenEmber]);
        render(
            running_light,
            size,
            &shots.join(format!("update-all-running-light-{size_name}.png")),
        )?;
    }

    // Tray behaviour shots in docs/shots/tray/ with a scene.json. The Windows
    // notification-area icon is native and cannot be captured in the headless
    // renderer, so the tray shots show the launcher with the tray menu preview
    // and the tray behaviour text. The icon in the preview is rendered from the
    // same pixels that the Windows tray uses.
    let tray_dir = PathBuf::from("docs/shots/tray");
    let tray_themes = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];
    let mut tray_scenes = Vec::new();
    for (size_name, size) in shot_sizes {
        let window_app = LauncherApp::demo(ThemeMode::Dark, ViewMode::Grid);
        let file = format!("window-dark-{size_name}.png");
        render(window_app, size, &tray_dir.join(&file))?;
        tray_scenes.push(serde_json::json!({
            "file": file,
            "width": size.0 as u32,
            "height": size.1 as u32,
            "theme": "dark",
            "view": "grid",
            "scene": "window",
            "description": format!(
                "opp Launcher main window at {size_name} in the dark theme, without the tray menu preview."
            ),
        }));
    }
    for (theme_name, theme_mode) in tray_themes {
        for (size_name, size) in shot_sizes {
            let mut tray_app = LauncherApp::demo(theme_mode, ViewMode::Grid);
            tray_app.demo_set_tray_menu(true);
            let file = format!("tray-menu-{theme_name}-{size_name}.png");
            render(tray_app, size, &tray_dir.join(&file))?;
            tray_scenes.push(serde_json::json!({
                "file": file,
                "width": size.0 as u32,
                "height": size.1 as u32,
                "theme": theme_name,
                "view": "grid",
                "scene": "tray_menu_preview",
                "description": format!(
                    "opp Launcher at {size_name} in the {theme_name} theme with the tray menu preview open: Show, Check for updates, Settings and Quit, plus the tray behaviour text (left click toggles the window, close hides to the tray with a one-time notice that it is still running, Settings opens the Settings screen, Quit exits, no-tray fallback logs a line)."
                ),
            }));
        }
    }
    let scene_json = serde_json::json!({
        "schema": 1,
        "generated_by": "cargo run --release --example screenshots",
        "tray_icon_captured": false,
        "tray_icon_note": "The Windows notification-area icon is a native Win32 icon and cannot be captured in the headless Linux screenshot renderer. These shots show the launcher window and the launcher window with the tray menu preview and the tray behaviour text instead. The icon in the preview is rendered from the same pixels (src/icon.rs) that the Windows tray icon uses.",
        "menu_items": ["Show", "Check for updates", "Settings", "Quit"],
        "behaviour": {
            "left_click": "show or hide the window",
            "right_click": "open the tray menu",
            "close": "hide to the tray while the tray icon is available; the first hide says once that the launcher is still running in the tray",
            "settings": "show the window and open the Settings screen",
            "quit": "exit the launcher and remove the tray icon",
            "no_tray": "normal window close; one line in launcher.log"
        },
        "scenes": tray_scenes,
    });
    std::fs::create_dir_all(&tray_dir)?;
    let scene_path = tray_dir.join("scene.json");
    std::fs::write(&scene_path, format!("{scene_json:#}\n"))?;
    println!("wrote {}", scene_path.display());

    // Settings screen shots in docs/shots/settings/: the real Settings screen
    // at both sizes in both themes, with a scene.json.
    let settings_dir = PathBuf::from("docs/shots/settings");
    let mut settings_scenes = Vec::new();
    for (theme_name, theme_mode) in tray_themes {
        for (size_name, size) in shot_sizes {
            let mut settings_app = LauncherApp::demo(theme_mode, ViewMode::Grid);
            settings_app.demo_set_settings_open(true);
            let file = format!("settings-{theme_name}-{size_name}.png");
            render(settings_app, size, &settings_dir.join(&file))?;
            settings_scenes.push(serde_json::json!({
                "file": file,
                "width": size.0 as u32,
                "height": size.1 as u32,
                "theme": theme_name,
                "view": "settings",
                "scene": "settings",
                "description": format!(
                    "opp Launcher Settings screen at {size_name} in the {theme_name} theme: Updates (auto-check on start, check interval, Check now, current version with last check time and result), Tray (hide to tray on close, start minimised, Show the tray icon, Quit), Startup (Windows startup entry with the saved command), Appearance (Dark / Light / System and Comfortable / Compact), Storage (settings file, downloads folder, Open folder, Clear downloads) and About."
                ),
            }));
        }
    }
    let settings_scene_json = serde_json::json!({
        "schema": 1,
        "generated_by": "cargo run --release --example screenshots",
        "scenes": settings_scenes,
    });
    std::fs::create_dir_all(&settings_dir)?;
    let settings_scene_path = settings_dir.join("scene.json");
    std::fs::write(&settings_scene_path, format!("{settings_scene_json:#}\n"))?;
    println!("wrote {}", settings_scene_path.display());

    Ok(())
}
