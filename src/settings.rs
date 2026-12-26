//! Saved settings: one human-readable `settings.json` in the data folder.
//!
//! Loading never fails. A missing file gives the defaults; a broken file gives
//! the defaults plus a short note so the Settings screen can say what happened.

use std::fs;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::util;

/// File name inside the data folder (`%LOCALAPPDATA%\opencode\settings.json`).
pub const SETTINGS_FILE_NAME: &str = "settings.json";

pub const SCHEMA_VERSION: u32 = 1;

/// Default automatic check interval: 30 minutes.
pub const DEFAULT_INTERVAL_MINUTES: u32 = 30;

/// The intervals the Settings screen offers, in minutes.
pub const INTERVAL_OPTIONS_MINUTES: [u32; 4] = [30, 60, 360, 1440];

pub fn interval_label(minutes: u32) -> String {
    match minutes {
        30 => "30 min".to_string(),
        60 => "1 hour".to_string(),
        360 => "6 hours".to_string(),
        1440 => "1 day".to_string(),
        other => format!("{other} min"),
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Last launcher update check: when it ran and what it found.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LastCheck {
    pub at: DateTime<Utc>,
    /// One line for the Settings screen, such as `Up to date (v0.2.2)`.
    pub result: String,
    /// False when the check failed (network error and the like).
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check GitHub for a newer opp Launcher release when the app starts.
    pub auto_check: bool,
    /// Minutes between automatic checks while the launcher runs.
    pub interval_minutes: u32,
    pub last_check: Option<LastCheck>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            interval_minutes: DEFAULT_INTERVAL_MINUTES,
            last_check: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TraySettings {
    /// The window close button hides to the tray instead of exiting.
    pub hide_on_close: bool,
    /// Open with the window hidden in the tray.
    pub start_minimized: bool,
    /// Keep the tray icon in the notification area while the launcher runs.
    pub show_icon: bool,
}

impl Default for TraySettings {
    fn default() -> Self {
        Self {
            hide_on_close: true,
            start_minimized: false,
            show_icon: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StartupSettings {
    /// True when the Windows startup entry is in place.
    pub enabled: bool,
    /// The exact command written to the startup entry, saved so the user can
    /// see it. None when the entry is off or this system cannot write one.
    pub command: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme: ThemeChoice,
    pub density: Density,
}

/// The one config file written by the launcher.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub updates: UpdateSettings,
    pub tray: TraySettings,
    pub startup: StartupSettings,
    pub appearance: AppearanceSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            updates: UpdateSettings::default(),
            tray: TraySettings::default(),
            startup: StartupSettings::default(),
            appearance: AppearanceSettings {
                theme: ThemeChoice::Dark,
                density: Density::Comfortable,
            },
        }
    }
}

impl Settings {
    /// Load from `path`. Missing or broken files give the defaults.
    pub fn load(path: &Path) -> Self {
        Self::load_checked(path).0
    }

    /// Load from `path` and say what went wrong when the file could not be
    /// used. The returned settings are always usable.
    pub fn load_checked(path: &Path) -> (Self, Option<String>) {
        match fs::read_to_string(path) {
            Ok(text) => {
                // The file must be a JSON object; `[]`, empty text and trailing
                // garbage count as broken.
                let parsed = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .filter(serde_json::Value::is_object)
                    .and_then(|value| serde_json::from_value::<Settings>(value).ok());
                match parsed {
                    Some(settings) => (settings.sanitized(), None),
                    None => (
                        Self::default(),
                        Some(
                            "settings.json could not be read. Using default settings.".to_string(),
                        ),
                    ),
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(err) => (
                Self::default(),
                Some(format!(
                    "settings.json could not be read: {}. Using default settings.",
                    util::one_line(&err.to_string())
                )),
            ),
        }
    }

    /// Save all settings to the one config file, atomically.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        util::write_json_atomic(path, self)
    }

    /// Keep loaded values usable: an unknown interval goes back to the
    /// default, and a startup command only exists while the entry is on.
    pub fn sanitized(mut self) -> Self {
        if self.schema_version == 0 {
            self.schema_version = SCHEMA_VERSION;
        }
        if !INTERVAL_OPTIONS_MINUTES.contains(&self.updates.interval_minutes) {
            self.updates.interval_minutes = DEFAULT_INTERVAL_MINUTES;
        }
        let has_command = self
            .startup
            .command
            .as_deref()
            .map(str::trim)
            .is_some_and(|command| !command.is_empty());
        if !self.startup.enabled || !has_command {
            // An enabled entry without a saved command cannot be honoured;
            // turn it off until the user sets it again.
            self.startup.enabled = false;
            self.startup.command = None;
        }
        self
    }

    /// Check interval as a duration for timers.
    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.updates.interval_minutes as u64 * 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            schema_version: SCHEMA_VERSION,
            updates: UpdateSettings {
                auto_check: false,
                interval_minutes: 360,
                last_check: Some(LastCheck {
                    at: DateTime::parse_from_rfc3339("2026-12-26T10:00:00Z")
                        .unwrap()
                        .with_timezone(&Utc),
                    result: "Update available: v0.3.0".to_string(),
                    ok: true,
                }),
            },
            tray: TraySettings {
                hide_on_close: false,
                start_minimized: true,
                show_icon: false,
            },
            startup: StartupSettings {
                enabled: true,
                command: Some(
                    r#""C:\Users\Skyray\AppData\Local\Programs\opp Launcher\opencode-launcher.exe" --minimized"#
                        .to_string(),
                ),
            },
            appearance: AppearanceSettings {
                theme: ThemeChoice::System,
                density: Density::Compact,
            },
        }
    }

    #[test]
    fn defaults_match_the_agreed_behaviour() {
        let d = Settings::default();
        assert_eq!(d.schema_version, 1);
        assert!(d.updates.auto_check, "auto-check on start is on by default");
        assert_eq!(d.updates.interval_minutes, 30);
        assert!(d.updates.last_check.is_none());
        assert!(
            d.tray.hide_on_close,
            "hide to tray on close is on by default"
        );
        assert!(!d.tray.start_minimized);
        assert!(d.tray.show_icon);
        assert!(!d.startup.enabled);
        assert!(d.startup.command.is_none());
        assert_eq!(d.appearance.theme, ThemeChoice::Dark);
        assert_eq!(d.appearance.density, Density::Comfortable);
        assert_eq!(d.interval(), Duration::from_secs(30 * 60));
        for minutes in INTERVAL_OPTIONS_MINUTES {
            assert!(!interval_label(minutes).is_empty());
        }
    }

    #[test]
    fn settings_round_trip_through_one_config_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        let original = sample();
        original.save(&path).unwrap();

        // One file, human-readable JSON.
        let files: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(files, vec![SETTINGS_FILE_NAME.to_string()]);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"auto_check\": false"));
        assert!(text.contains("\"theme\": \"system\""));
        assert!(text.contains("\"density\": \"compact\""));

        let (loaded, problem) = Settings::load_checked(&path);
        assert!(problem.is_none());
        assert_eq!(loaded, original);
        assert_eq!(Settings::load(&path), original);
    }

    #[test]
    fn missing_file_gives_defaults_without_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("not-created").join(SETTINGS_FILE_NAME);
        let (loaded, problem) = Settings::load_checked(&path);
        assert_eq!(loaded, Settings::default());
        assert!(problem.is_none());
    }

    #[test]
    fn broken_file_gives_defaults_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        for broken in [
            "{ broken",
            "",
            "[]",
            r#"{"appearance":{"theme":"purple"}}"#,
            r#"{"updates":{"auto_check":"yes"}}"#,
        ] {
            fs::write(&path, broken).unwrap();
            let (loaded, problem) = Settings::load_checked(&path);
            assert_eq!(loaded, Settings::default(), "input: {broken}");
            assert!(problem.is_some(), "input: {broken} should be noted");
            assert!(problem.unwrap().contains("settings.json"));
        }
    }

    #[test]
    fn partial_file_keeps_defaults_for_missing_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        fs::write(&path, r#"{"updates":{"auto_check":false}}"#).unwrap();
        let loaded = Settings::load(&path);
        assert!(!loaded.updates.auto_check);
        assert_eq!(loaded.updates.interval_minutes, 30);
        assert!(loaded.tray.hide_on_close);
        assert!(loaded.tray.show_icon);
        assert!(!loaded.tray.start_minimized);
        assert_eq!(loaded.appearance.theme, ThemeChoice::Dark);
        assert_eq!(loaded.appearance.density, Density::Comfortable);
    }

    #[test]
    fn unknown_interval_falls_back_and_startup_command_is_kept_only_when_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        fs::write(
            &path,
            r#"{
                "updates": {"interval_minutes": 7},
                "startup": {"enabled": true, "command": "  "}
            }"#,
        )
        .unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.updates.interval_minutes, 30);
        assert!(!loaded.startup.enabled);
        assert!(loaded.startup.command.is_none());

        // A saved command dies with the entry when it is turned off.
        let mut off = sample();
        off.startup.enabled = false;
        let off = off.sanitized();
        assert!(!off.startup.enabled);
        assert!(off.startup.command.is_none());

        // The valid sample survives sanitizing unchanged.
        assert_eq!(sample().sanitized(), sample());
    }
}
