//! System tray: a plain state machine shared by all platforms, plus a Windows
//! backend built on `tray-icon`. When the tray cannot start, the launcher
//! keeps normal window behaviour and writes one line to `launcher.log`.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use chrono::Utc;

use crate::util;

/// Menu item ids, shared by the Windows backend and the tests.
pub const MENU_SHOW: &str = "tray-show";
pub const MENU_CHECK_FOR_UPDATES: &str = "tray-check";
pub const MENU_SETTINGS: &str = "tray-settings";
pub const MENU_QUIT: &str = "tray-quit";

/// Tooltip shown when the pointer rests on the tray icon.
pub const TRAY_TOOLTIP: &str = "opp Launcher";

/// Said once, the first time the window hides to the tray.
pub const TRAY_STILL_RUNNING_NOTICE: &str =
    "opp Launcher is still running in the tray. Use the tray icon to show it again or to quit.";

/// Items of the tray menu, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    CheckForUpdates,
    Settings,
    Quit,
}

impl TrayAction {
    pub const ALL: [TrayAction; 4] = [
        TrayAction::Show,
        TrayAction::CheckForUpdates,
        TrayAction::Settings,
        TrayAction::Quit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TrayAction::Show => "Show",
            TrayAction::CheckForUpdates => "Check for updates",
            TrayAction::Settings => "Settings",
            TrayAction::Quit => "Quit",
        }
    }

    pub fn menu_id(self) -> &'static str {
        match self {
            TrayAction::Show => MENU_SHOW,
            TrayAction::CheckForUpdates => MENU_CHECK_FOR_UPDATES,
            TrayAction::Settings => MENU_SETTINGS,
            TrayAction::Quit => MENU_QUIT,
        }
    }

    pub fn from_menu_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.menu_id() == id)
    }
}

/// What the Windows backend sends to the UI loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraySignal {
    /// Left click on the tray icon: toggle the window.
    LeftClick,
    /// A tray menu item was chosen.
    Menu(TrayAction),
}

/// The result of a close request (window close button, Alt+F4, or Close).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseRequest {
    /// Hide the window and keep the launcher running in the tray.
    /// `first_time` is true only for the first hide, so the app can say
    /// once that it is still running in the tray.
    HideToTray { first_time: bool },
    /// Close the window and exit like a normal desktop app.
    CloseNormally,
}

/// What the app must do for a tray event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEffect {
    ShowWindow,
    HideWindow,
    /// Refresh the app catalog and check for a launcher update.
    Refresh,
    /// Open the Settings screen.
    OpenSettings,
    Quit,
}

/// Platform-independent tray state: availability, window visibility and a
/// pending quit. The real window and tray calls live in `app.rs` and the
/// backend; this type holds the rules so they can be unit tested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayState {
    available: bool,
    hidden: bool,
    quit_requested: bool,
    hide_notice_shown: bool,
    /// Setting: closing the window hides to the tray. On by default.
    hide_on_close: bool,
}

impl TrayState {
    pub fn new(available: bool) -> Self {
        Self {
            available,
            hidden: false,
            quit_requested: false,
            hide_notice_shown: false,
            hide_on_close: true,
        }
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    pub fn set_available(&mut self, available: bool) {
        self.available = available;
    }

    pub fn hide_on_close(&self) -> bool {
        self.hide_on_close
    }

    pub fn set_hide_on_close(&mut self, hide_on_close: bool) {
        self.hide_on_close = hide_on_close;
    }

    /// True while the window is hidden in the tray.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Start minimised to the tray: mark the window as hidden so the first
    /// tray click shows it and a close request keeps it hidden.
    pub fn hide_on_start(&mut self) {
        if self.available {
            self.hidden = true;
        }
    }

    /// Quit from inside the window: the next close request must pass through
    /// to eframe instead of hiding to the tray again.
    pub fn request_quit(&mut self) {
        self.quit_requested = true;
    }

    /// True once Quit was chosen in the tray menu or in the window.
    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    /// The user closed the window. With a working tray and Hide to tray on
    /// close switched on, the window hides and the launcher keeps running;
    /// without one, with the setting off, or after Quit, the window closes
    /// normally. Another close request while hidden keeps it hidden, and only
    /// the first hide asks for the still-running notice.
    pub fn on_close_requested(&mut self) -> CloseRequest {
        if self.available && self.hide_on_close && !self.quit_requested {
            self.hidden = true;
            let first_time = !self.hide_notice_shown;
            self.hide_notice_shown = true;
            CloseRequest::HideToTray { first_time }
        } else {
            CloseRequest::CloseNormally
        }
    }

    /// Left click on the tray icon: show the window when hidden, hide it
    /// when it is already up.
    pub fn on_left_click(&mut self) -> TrayEffect {
        if self.hidden {
            self.hidden = false;
            TrayEffect::ShowWindow
        } else {
            self.hidden = true;
            TrayEffect::HideWindow
        }
    }

    /// Apply a tray menu action. `Check for updates` also shows the window
    /// so the refresh is visible; `Settings` shows the window and opens the
    /// About panel; `Quit` exits for real.
    pub fn on_menu(&mut self, action: TrayAction) -> Vec<TrayEffect> {
        match action {
            TrayAction::Show => {
                self.hidden = false;
                vec![TrayEffect::ShowWindow]
            }
            TrayAction::CheckForUpdates => {
                self.hidden = false;
                vec![TrayEffect::ShowWindow, TrayEffect::Refresh]
            }
            TrayAction::Settings => {
                self.hidden = false;
                vec![TrayEffect::ShowWindow, TrayEffect::OpenSettings]
            }
            TrayAction::Quit => {
                self.quit_requested = true;
                vec![TrayEffect::Quit]
            }
        }
    }
}

/// One log line for the no-tray fallback.
pub fn unavailable_log_line(reason: &str) -> String {
    format!(
        "opp Launcher: tray icon unavailable ({}); using normal window behaviour.",
        util::one_line(reason)
    )
}

/// Print the fallback line and append it to `launcher.log` when a path is
/// known. Logging never stops the launcher.
pub fn log_unavailable(log_path: Option<&Path>, reason: &str) {
    let line = unavailable_log_line(reason);
    eprintln!("{line}");
    if let Some(path) = log_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{} {line}", Utc::now().format("%Y-%m-%dT%H:%M:%SZ"));
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::sync::mpsc::Sender;
    use std::sync::Arc;

    use eframe::egui;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::*;
    use crate::icon;

    /// Keeps the tray icon alive. Dropping it removes the icon from the
    /// notification area.
    pub struct TrayBackend {
        _icon: TrayIcon,
    }

    impl TrayBackend {
        /// Create the tray icon with its menu and route clicks and menu
        /// choices into `tx`. The event loop (eframe/winit) must be running
        /// on this thread, so the app calls this from its first frame.
        pub fn start(tx: Sender<TraySignal>, ctx: egui::Context) -> Result<Self, String> {
            let menu = Menu::new();
            let show = MenuItem::with_id(MENU_SHOW, TrayAction::Show.label(), true, None);
            let check = MenuItem::with_id(
                MENU_CHECK_FOR_UPDATES,
                TrayAction::CheckForUpdates.label(),
                true,
                None,
            );
            let settings =
                MenuItem::with_id(MENU_SETTINGS, TrayAction::Settings.label(), true, None);
            let quit = MenuItem::with_id(MENU_QUIT, TrayAction::Quit.label(), true, None);
            menu.append_items(&[
                &show,
                &PredefinedMenuItem::separator(),
                &check,
                &settings,
                &PredefinedMenuItem::separator(),
                &quit,
            ])
            .map_err(|err| format!("menu could not be created: {err}"))?;

            let (rgba, width, height) = icon::icon_rgba(icon::TRAY_ICON_SIZE);
            let tray_icon = Icon::from_rgba(rgba, width, height)
                .map_err(|err| format!("icon could not be created: {err}"))?;

            let tray = TrayIconBuilder::new()
                .with_id("opp-launcher")
                .with_tooltip(TRAY_TOOLTIP)
                .with_icon(tray_icon)
                .with_menu(Box::new(menu))
                // Left click toggles the window; right click opens the menu.
                .with_menu_on_left_click(false)
                .with_menu_on_right_click(true)
                .build()
                .map_err(|err| format!("tray icon could not be created: {err}"))?;

            TrayIconEvent::set_event_handler(Some({
                let tx = tx.clone();
                let ctx = ctx.clone();
                move |event: TrayIconEvent| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let _ = tx.send(TraySignal::LeftClick);
                        ctx.request_repaint();
                    }
                }
            }));
            MenuEvent::set_event_handler(Some(Arc::new({
                let ctx = ctx.clone();
                move |event: MenuEvent| {
                    if let Some(action) = TrayAction::from_menu_id(event.id().0.as_str()) {
                        let _ = tx.send(TraySignal::Menu(action));
                        ctx.request_repaint();
                    }
                }
            })));

            Ok(Self { _icon: tray })
        }
    }

    impl Drop for TrayBackend {
        fn drop(&mut self) {
            // Stop routing events, then let the TrayIcon field drop and
            // remove the icon from the notification area.
            TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
            MenuEvent::set_event_handler(None);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod fallback {
    use std::sync::mpsc::Sender;

    use eframe::egui;

    use super::TraySignal;

    /// No tray backend in this build. The app falls back to normal window
    /// behaviour and logs one line.
    pub struct TrayBackend;

    impl TrayBackend {
        pub fn start(_tx: Sender<TraySignal>, _ctx: egui::Context) -> Result<Self, String> {
            Err("this build does not include the Windows tray backend".to_string())
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use fallback::TrayBackend;
#[cfg(target_os = "windows")]
pub use windows::TrayBackend;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_menu_has_show_check_settings_and_quit() {
        let labels: Vec<&str> = TrayAction::ALL
            .iter()
            .map(|action| action.label())
            .collect();
        assert_eq!(labels, ["Show", "Check for updates", "Settings", "Quit"]);
        for action in TrayAction::ALL {
            assert_eq!(TrayAction::from_menu_id(action.menu_id()), Some(action));
        }
        assert_eq!(TrayAction::from_menu_id("something-else"), None);
    }

    #[test]
    fn left_click_hides_and_shows_the_window() {
        let mut tray = TrayState::new(true);
        assert!(!tray.is_hidden());

        assert_eq!(tray.on_left_click(), TrayEffect::HideWindow);
        assert!(tray.is_hidden());

        assert_eq!(tray.on_left_click(), TrayEffect::ShowWindow);
        assert!(!tray.is_hidden());
    }

    #[test]
    fn close_hides_to_tray_while_it_is_available() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );
        assert!(tray.is_hidden());
        assert!(!tray.quit_requested());

        // A second close request while hidden keeps the window in the tray
        // and does not ask for the still-running notice again.
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: false }
        );
        assert!(tray.is_hidden());

        // Show brings the window back without restarting the launcher.
        assert_eq!(tray.on_menu(TrayAction::Show), vec![TrayEffect::ShowWindow]);
        assert!(!tray.is_hidden());
    }

    #[test]
    fn settings_shows_the_window_and_opens_the_settings_panel() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );
        assert!(tray.is_hidden());

        assert_eq!(
            tray.on_menu(TrayAction::Settings),
            vec![TrayEffect::ShowWindow, TrayEffect::OpenSettings]
        );
        assert!(!tray.is_hidden());
    }

    #[test]
    fn the_still_running_notice_is_asked_for_once() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );
        assert_eq!(tray.on_menu(TrayAction::Show), vec![TrayEffect::ShowWindow]);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: false }
        );
        assert!(TRAY_STILL_RUNNING_NOTICE.contains("still running in the tray"));
    }

    #[test]
    fn close_exits_normally_without_a_tray() {
        let mut tray = TrayState::new(false);
        assert_eq!(tray.on_close_requested(), CloseRequest::CloseNormally);
        assert!(!tray.is_hidden());
    }

    #[test]
    fn close_exits_normally_when_hide_to_tray_is_off() {
        let mut tray = TrayState::new(true);
        assert!(tray.hide_on_close(), "hide to tray on close defaults to on");
        tray.set_hide_on_close(false);
        assert_eq!(tray.on_close_requested(), CloseRequest::CloseNormally);
        assert!(!tray.is_hidden());
        tray.set_hide_on_close(true);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );
    }

    #[test]
    fn start_minimized_hides_only_while_a_tray_is_available() {
        let mut tray = TrayState::new(true);
        tray.hide_on_start();
        assert!(tray.is_hidden());
        assert_eq!(tray.on_left_click(), TrayEffect::ShowWindow);
        assert!(!tray.is_hidden());

        let mut no_tray = TrayState::new(false);
        no_tray.hide_on_start();
        assert!(!no_tray.is_hidden(), "never start hidden without a tray");
    }

    #[test]
    fn quit_from_the_window_passes_the_close_through() {
        let mut tray = TrayState::new(true);
        tray.request_quit();
        assert_eq!(tray.on_close_requested(), CloseRequest::CloseNormally);
    }

    #[test]
    fn check_for_updates_shows_the_window_and_refreshes() {
        let mut tray = TrayState::new(true);
        // Hide the window first, as if the user had closed it to the tray.
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );
        assert!(tray.is_hidden());

        assert_eq!(
            tray.on_menu(TrayAction::CheckForUpdates),
            vec![TrayEffect::ShowWindow, TrayEffect::Refresh]
        );
        assert!(!tray.is_hidden());
    }

    #[test]
    fn quit_really_exits_even_when_hidden() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.on_close_requested(),
            CloseRequest::HideToTray { first_time: true }
        );

        // Quit from the tray menu asks for a real exit, not another hide.
        assert_eq!(tray.on_menu(TrayAction::Quit), vec![TrayEffect::Quit]);
        assert!(tray.quit_requested());

        // The Close that follows the quit is allowed through to eframe.
        assert_eq!(tray.on_close_requested(), CloseRequest::CloseNormally);
        assert!(tray.is_hidden());
    }

    #[test]
    fn quit_from_a_visible_window_exits_normally() {
        let mut tray = TrayState::new(true);
        assert_eq!(tray.on_menu(TrayAction::Quit), vec![TrayEffect::Quit]);
        assert_eq!(tray.on_close_requested(), CloseRequest::CloseNormally);
    }

    #[test]
    fn unavailable_log_line_is_one_line_and_names_the_fallback() {
        let line = unavailable_log_line("no tray backend\non this system");
        assert!(!line.contains('\n'));
        assert!(line.contains("tray icon unavailable"));
        assert!(line.contains("no tray backend on this system"));
        assert!(line.contains("normal window behaviour"));
    }

    #[test]
    fn unavailable_log_line_is_appended_to_the_log_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("cache").join("launcher.log");
        log_unavailable(Some(&log), "test reason");
        log_unavailable(Some(&log), "second reason");
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(&unavailable_log_line("test reason")));
        assert!(lines[1].ends_with(&unavailable_log_line("second reason")));
    }
}
