# Changelog

All notable changes to opp Launcher are recorded here.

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
