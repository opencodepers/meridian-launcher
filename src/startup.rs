//! Start opp Launcher when Windows starts.
//!
//! On Windows this writes one value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Turning the setting
//! off deletes that value. Linux and macOS have no Windows startup entry, so
//! the Settings row is shown disabled with the reason from
//! [`unsupported_reason`].
//!
//! The rules (the exact command and the registry arguments) are plain
//! functions with a pluggable runner, so every platform's behaviour can be
//! tested anywhere.

use std::path::Path;

/// Registry value name under the Run key.
pub const STARTUP_VALUE_NAME: &str = "opp Launcher";

/// Per-user Run key. No admin rights are needed.
pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Argument added to the startup command when the app should open hidden in
/// the tray.
pub const MINIMIZED_FLAG: &str = "--minimized";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

pub fn current_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Linux
    }
}

/// Why this system cannot write a startup entry. None on Windows.
pub fn unsupported_reason(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Windows => None,
        Platform::MacOs => Some("Windows only. macOS has no Windows startup entry to change."),
        Platform::Linux => Some("Windows only. Linux has no Windows startup entry to change."),
    }
}

/// The exact command written to the startup entry, including quotes around
/// the exe path so spaces in the folder name work.
pub fn startup_command(exe: &Path, minimized: bool) -> String {
    let quoted = format!("\"{}\"", exe.display());
    if minimized {
        format!("{quoted} {MINIMIZED_FLAG}")
    } else {
        quoted
    }
}

/// What to do to the startup entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupPlan {
    Enable { command: String },
    Disable,
    Unsupported { reason: &'static str },
}

/// The result after the plan was applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupOutcome {
    Enabled { command: String },
    Disabled,
    Unsupported { reason: &'static str },
}

/// Decide what to write on `platform` without touching the OS.
pub fn plan(platform: Platform, enabled: bool, exe: &Path, minimized: bool) -> StartupPlan {
    if let Some(reason) = unsupported_reason(platform) {
        return StartupPlan::Unsupported { reason };
    }
    if enabled {
        StartupPlan::Enable {
            command: startup_command(exe, minimized),
        }
    } else {
        StartupPlan::Disable
    }
}

/// Arguments for `reg.exe add` that write the startup command.
pub fn reg_add_args(command: &str) -> Vec<String> {
    [
        "add",
        RUN_KEY,
        "/v",
        STARTUP_VALUE_NAME,
        "/t",
        "REG_SZ",
        "/d",
        command,
        "/f",
    ]
    .iter()
    .map(|part| (*part).to_string())
    .collect()
}

/// Arguments for `reg.exe delete` that remove the startup entry.
pub fn reg_delete_args() -> Vec<String> {
    ["delete", RUN_KEY, "/v", STARTUP_VALUE_NAME, "/f"]
        .iter()
        .map(|part| (*part).to_string())
        .collect()
}

/// Apply the startup plan with a pluggable runner for the registry command.
/// Tests use this with a fake runner to check the exact command and
/// arguments on every platform.
pub fn apply_with<F>(
    platform: Platform,
    enabled: bool,
    exe: &Path,
    minimized: bool,
    mut run: F,
) -> Result<StartupOutcome, String>
where
    F: FnMut(&[String]) -> Result<(), String>,
{
    match plan(platform, enabled, exe, minimized) {
        StartupPlan::Unsupported { reason } => Ok(StartupOutcome::Unsupported { reason }),
        StartupPlan::Enable { command } => {
            run(&reg_add_args(&command))?;
            Ok(StartupOutcome::Enabled { command })
        }
        StartupPlan::Disable => {
            run(&reg_delete_args())?;
            Ok(StartupOutcome::Disabled)
        }
    }
}

/// Apply the startup plan on this system. On Windows this runs `reg.exe`
/// without a console window. On other systems it reports the unsupported
/// reason and changes nothing.
pub fn apply(
    platform: Platform,
    enabled: bool,
    exe: &Path,
    minimized: bool,
) -> Result<StartupOutcome, String> {
    if unsupported_reason(platform).is_some() {
        return apply_with(platform, enabled, exe, minimized, |_| {
            Err("startup entries are not supported on this system".to_string())
        });
    }
    apply_with(platform, enabled, exe, minimized, run_reg)
}

#[cfg(windows)]
fn run_reg(args: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("The Windows startup entry could not be changed: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = crate::util::one_line(stderr.trim());
    // Removing an entry that is already gone is success.
    if args.first().map(String::as_str) == Some("delete")
        && (detail.contains("unable to find")
            || detail.contains("cannot find")
            || detail.contains("not exist")
            || detail.contains("could not be found"))
    {
        return Ok(());
    }
    if detail == "Something went wrong." {
        Err("The Windows startup entry could not be changed.".to_string())
    } else {
        Err(format!(
            "The Windows startup entry could not be changed: {detail}"
        ))
    }
}

#[cfg(not(windows))]
fn run_reg(_args: &[String]) -> Result<(), String> {
    Err("Windows startup entries are not available on this system.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const EXE: &str = r"C:\Users\Skyray\AppData\Local\Programs\opp Launcher\opencode-launcher.exe";

    #[test]
    fn windows_enable_writes_the_exact_command() {
        let exe = Path::new(EXE);
        let plain =
            r#""C:\Users\Skyray\AppData\Local\Programs\opp Launcher\opencode-launcher.exe""#;
        assert_eq!(startup_command(exe, false), plain);
        assert_eq!(startup_command(exe, true), format!("{plain} --minimized"));
        assert_eq!(
            plan(Platform::Windows, true, exe, false),
            StartupPlan::Enable {
                command: plain.to_string()
            }
        );
        assert_eq!(
            plan(Platform::Windows, true, exe, true),
            StartupPlan::Enable {
                command: format!("{plain} --minimized")
            }
        );
    }

    #[test]
    fn windows_disable_removes_the_entry() {
        let plan = plan(Platform::Windows, false, Path::new(EXE), true);
        assert_eq!(plan, StartupPlan::Disable);

        let calls = RefCell::new(Vec::new());
        let outcome = apply_with(Platform::Windows, false, Path::new(EXE), true, |args| {
            calls.borrow_mut().push(args.to_vec());
            Ok(())
        })
        .unwrap();
        assert_eq!(outcome, StartupOutcome::Disabled);
        assert_eq!(calls.borrow().as_slice(), [reg_delete_args()]);
        let args = calls.borrow()[0].clone();
        assert_eq!(args[0], "delete");
        assert_eq!(args[1], RUN_KEY);
        assert_eq!(args[2], "/v");
        assert_eq!(args[3], STARTUP_VALUE_NAME);
    }

    #[test]
    fn registry_add_saves_the_exact_command_in_the_run_value() {
        let calls = RefCell::new(Vec::new());
        let outcome = apply_with(Platform::Windows, true, Path::new(EXE), true, |args| {
            calls.borrow_mut().push(args.to_vec());
            Ok(())
        })
        .unwrap();
        let command = format!("\"{EXE}\" --minimized");
        assert_eq!(
            outcome,
            StartupOutcome::Enabled {
                command: command.clone()
            }
        );
        let expected = reg_add_args(&command);
        assert_eq!(calls.borrow().as_slice(), [expected]);
        let args = calls.borrow()[0].clone();
        assert_eq!(
            args,
            vec![
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "opp Launcher",
                "/t",
                "REG_SZ",
                "/d",
                command.as_str(),
                "/f",
            ]
        );
        // The saved command is byte-for-byte the value written to /d.
        let d_index = args.iter().position(|arg| arg == "/d").unwrap();
        assert_eq!(args[d_index + 1], command);
    }

    #[test]
    fn macos_and_linux_show_the_row_disabled_with_a_reason() {
        for platform in [Platform::MacOs, Platform::Linux] {
            let reason = unsupported_reason(platform).expect("reason is present");
            assert!(reason.contains("Windows only"));
            assert_eq!(
                plan(platform, true, Path::new(EXE), false),
                StartupPlan::Unsupported { reason }
            );
            assert_eq!(
                plan(platform, false, Path::new(EXE), false),
                StartupPlan::Unsupported { reason }
            );

            // Nothing is written on these platforms, even when asked to enable.
            let mut called = false;
            let outcome = apply_with(platform, true, Path::new(EXE), false, |_| {
                called = true;
                Ok(())
            })
            .unwrap();
            assert!(!called);
            assert_eq!(outcome, StartupOutcome::Unsupported { reason });
        }
        assert!(unsupported_reason(Platform::Windows).is_none());
    }

    #[test]
    fn errors_from_the_registry_runner_are_reported() {
        let err = apply_with(Platform::Windows, true, Path::new(EXE), false, |_| {
            Err("access denied".to_string())
        })
        .unwrap_err();
        assert_eq!(err, "access denied");
        let err = apply_with(Platform::Windows, false, Path::new(EXE), false, |_| {
            Err("access denied".to_string())
        })
        .unwrap_err();
        assert_eq!(err, "access denied");
    }
}
