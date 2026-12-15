use crate::version::Version;

/// Install state for one app, based only on the installed version, the latest
/// known version, and whether the installed executable still exists on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallState {
    NotInstalled,
    /// Installed, but no release answer is known (offline with no cache).
    Installed {
        installed: Version,
    },
    UpToDate {
        installed: Version,
        latest: Version,
    },
    UpdateAvailable {
        installed: Version,
        latest: Version,
    },
}

impl InstallState {
    pub fn is_installed(&self) -> bool {
        !matches!(self, InstallState::NotInstalled)
    }

    pub fn is_update_available(&self) -> bool {
        matches!(self, InstallState::UpdateAvailable { .. })
    }

    pub fn installed_version(&self) -> Option<&Version> {
        match self {
            InstallState::NotInstalled => None,
            InstallState::Installed { installed }
            | InstallState::UpToDate { installed, .. }
            | InstallState::UpdateAvailable { installed, .. } => Some(installed),
        }
    }

    pub fn latest_version(&self) -> Option<&Version> {
        match self {
            InstallState::UpToDate { latest, .. }
            | InstallState::UpdateAvailable { latest, .. } => Some(latest),
            _ => None,
        }
    }

    /// Short label used by card status tags and the table.
    pub fn label(&self) -> &'static str {
        match self {
            InstallState::NotInstalled => "Not installed",
            InstallState::Installed { .. } => "Installed",
            InstallState::UpToDate { .. } => "Up to date",
            InstallState::UpdateAvailable { .. } => "Update available",
        }
    }
}

/// Decide what the launcher should offer for one app.
///
/// A manifest entry without its executable is treated as not installed, so a
/// half-deleted folder never shows a fake "Open" or "Up to date" state.
pub fn install_state(
    installed: Option<Version>,
    latest: Option<Version>,
    exe_present: bool,
) -> InstallState {
    if !exe_present {
        return InstallState::NotInstalled;
    }
    let Some(installed) = installed else {
        return InstallState::NotInstalled;
    };
    match latest {
        Some(latest) if installed < latest => InstallState::UpdateAvailable { installed, latest },
        Some(latest) => InstallState::UpToDate { installed, latest },
        None => InstallState::Installed { installed },
    }
}

/// Counts for the bottom status bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogSummary {
    pub apps: usize,
    pub installed: usize,
    pub updates: usize,
}

pub fn summarize(states: &[InstallState]) -> CatalogSummary {
    let mut summary = CatalogSummary {
        apps: states.len(),
        ..CatalogSummary::default()
    };
    for state in states {
        if state.is_installed() {
            summary.installed += 1;
        }
        if state.is_update_available() {
            summary.updates += 1;
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse_loose(text).unwrap()
    }

    #[test]
    fn not_installed_when_no_record_or_no_exe() {
        assert_eq!(
            install_state(None, Some(v("0.2.0")), false),
            InstallState::NotInstalled
        );
        assert_eq!(
            install_state(None, Some(v("v0.2.0")), true),
            InstallState::NotInstalled
        );
        // A manifest entry whose exe is gone must not look installed.
        assert_eq!(
            install_state(Some(v("v0.2.0")), Some(v("0.2.0")), false),
            InstallState::NotInstalled
        );
    }

    #[test]
    fn up_to_date_when_equal_or_newer() {
        assert_eq!(
            install_state(Some(v("0.2.0")), Some(v("v0.2.0")), true),
            InstallState::UpToDate {
                installed: v("0.2.0"),
                latest: v("0.2.0"),
            }
        );
        assert_eq!(
            install_state(Some(v("v0.3.0")), Some(v("0.2.0")), true),
            InstallState::UpToDate {
                installed: v("0.3.0"),
                latest: v("0.2.0"),
            }
        );
    }

    #[test]
    fn update_available_when_installed_is_older() {
        assert_eq!(
            install_state(Some(v("0.1.0")), Some(v("v0.2.0")), true),
            InstallState::UpdateAvailable {
                installed: v("0.1.0"),
                latest: v("0.2.0"),
            }
        );
        assert!(install_state(Some(v("0.20.0")), Some(v("v0.21.0")), true).is_update_available());
    }

    #[test]
    fn installed_without_release_data_is_not_called_up_to_date() {
        assert_eq!(
            install_state(Some(v("v0.2.0")), None, true),
            InstallState::Installed {
                installed: v("0.2.0"),
            }
        );
        let state = install_state(Some(v("v0.2.0")), None, true);
        assert!(!state.is_update_available());
        assert_eq!(state.label(), "Installed");
    }

    #[test]
    fn realistic_catalog_states() {
        // Stream installed and older, Grove not installed, OpenEmber current.
        let states = [
            install_state(Some(v("v0.1.0")), Some(v("v0.2.0")), true),
            install_state(None, Some(v("v0.2.0")), false),
            install_state(Some(v("v0.21.0")), Some(v("v0.21.0")), true),
        ];
        assert!(matches!(states[0], InstallState::UpdateAvailable { .. }));
        assert!(matches!(states[1], InstallState::NotInstalled));
        assert!(matches!(states[2], InstallState::UpToDate { .. }));
        assert_eq!(
            summarize(&states),
            CatalogSummary {
                apps: 3,
                installed: 2,
                updates: 1,
            }
        );
        assert_eq!(states[0].label(), "Update available");
        assert_eq!(states[2].label(), "Up to date");
    }
}
