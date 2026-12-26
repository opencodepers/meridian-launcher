# Changelog

All notable changes to opp Launcher are recorded here.

## [Unreleased]

### Added

- **Tray icon** on Windows, drawn from the launcher's own icon: left click shows or hides the window, right click opens a menu with **Show**, **Check for updates**, **Settings** and **Quit**, closing the window hides it to the tray, the first hide says once that the launcher is still running in the tray, **Settings** shows the window and opens About, and **Quit** removes the tray icon and exits for real. When no tray is available the window closes normally and the launcher writes one line to `launcher.log`.

### Fixed

- "Vendor bundled assets" workflow: it always checks out `main`, refuses to commit or push from a detached HEAD, runs with a concurrency group, and exits cleanly when there is nothing to commit. Tag pushes no longer fail.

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
