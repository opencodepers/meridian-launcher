# Changelog

All notable changes to opp Launcher are recorded here.

## [0.2.2] - 2026-12-26

### Added

- **Settings screen**, opened by **Settings** in the tray menu, the new gear button in the top bar, or **Ctrl+,**. Escape closes it. **About** stays and is reachable from Settings.
- **Updates**: check for updates on start (on by default), a saved check interval (30 min, 1 hour, 6 hours or 1 day), **Check now**, and the current launcher version with the last check time and result. The existing launcher self-update path is unchanged.
- **Tray**: hide to tray on close (on by default), start minimised to the tray, and a **Show the tray icon** toggle. Turning the tray icon off leaves **Quit** in the window and makes the close button exit normally.
- **Startup**: start opp Launcher when Windows starts through the `HKCU\...\Run` entry. The exact command is saved and shown; turning the setting off removes the entry. Linux and macOS show the row disabled with the reason.
- **Appearance**: theme **Dark**, **Light** or **System**, and density **Comfortable** or **Compact**. Both are saved.
- **Storage**: shows the settings file and downloads folder paths, with **Open folder** and **Clear downloads**. Clear downloads asks once before it deletes anything, and only touches the downloads folder.
- Settings save to one file, `settings.json`, and survive restarts. A missing or broken file gives the defaults.

## [0.2.1] - 2026-12-26

### Added

- **Tray icon** on Windows, drawn from the launcher's own icon: left click shows or hides the window, right click opens **Show**, **Check for updates**, **Settings** and **Quit**, closing the window hides it to the tray with a one-time notice that the launcher is still running, and **Quit** removes the tray icon and exits.

### Fixed

- "Vendor bundled assets" workflow no longer fails on tag pushes: it checks out `main` with full history, refuses to commit from a detached HEAD, and exits cleanly when there is nothing to commit.

## [0.2.0] - 2026-12-25

### Added

- **Update all** in the top bar: updates every app with an update one after another, skips apps that are running, shows per-card percent, becomes **Cancel all** while running, and reports updated and skipped counts in the status bar.
- **Launcher self-update**: quiet daily check at start and on About, **Update launcher** button, SHA-256 check against `SHA256SUMS`, waiting file beside the exe and swap on the next start.

## [0.1.0] - 2026-12-15

### Added

- Native Windows launcher for Stream, Grove and OpenEmber.
- Live GitHub Releases checks, disk cache and 30-minute refresh.
- Install, update, open and remove flows with checksum verification.
- Running-app guard, safe app-folder removal and beside-exe fallback.
- Meridian interface with grid and table views, dark and light themes, custom scrollbars and tooltips.
- About dialog, status bar and Windows x64 release packaging.
