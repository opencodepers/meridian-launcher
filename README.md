# opp Launcher

A native Windows desktop launcher for the three opencode apps: **Stream**, **Grove** and **OpenEmber**. It downloads the latest release of each app from GitHub, installs or updates it, opens it, and removes it again. The interface follows the **Meridian** design system: flat surfaces, 1px hairlines, sharp square markers, mechanical detent buttons, Inter and JetBrains Mono, dark by default with a light theme in the top bar. A **Settings** screen holds updates, tray, startup, appearance and storage.

Screenshots are in `docs/shots/` and `docs/screenshots/`. The sections below list them.

## What it does

- **Live catalog** from `https://api.github.com/repos/opencodepers/<repo>/releases/latest` for `Stream`, `grove` and `openember`. It checks at start, on **Refresh**, and every 30 minutes. The last answer is cached on disk, so the window still works offline and shows when it was last checked.
- **Asset selection by name pattern**, never by a guessed URL:
  - Stream: `Stream-<ver>-windows-x64.zip`, checked against `SHA256SUMS.txt` when present.
  - Grove: `grove.exe` (single file), checked against `grove.exe.sha256` when present.
  - OpenEmber: `openember-v<ver>-windows-x86_64.zip`, checked against its `.sha256` asset.
- **Grid view** (default) with one card per app: accent bar, drafting-grid plate, name, one-line description, installed/latest/status panel and the main action. **Table view** shows App, Installed, Latest, Status and Action with hairline column gutters. The **Grid / Table** switch is in the top bar.
- **States**: not installed -> **Install**; up to date -> **Open** and a quiet **Remove**; update available -> **Update**, **Open**, **Remove**; downloading -> percent, progress bar and **Cancel**; error -> a one-line message in red. A failed write reports an error instead of a fake success.
- **Checksum failure** deletes the partial download and reports `Checksum failed. Download deleted.`
- **Running-app guard**: a new version is never swapped in while the app's exe is running; the launcher says `Close Stream first` (or Grove / OpenEmber).
- **Update all** in the top bar updates every app that has an update, one after another, never two downloads at once. An app whose exe is running is skipped with the same `Close Stream first` message and the run carries on with the others. Each affected card shows its own percent, the top bar button becomes **Cancel all**, and the run stops after the current download when cancelled. At the end the status bar reports how many apps were updated and how many were skipped. The button is disabled when no app has an update.
- **Launcher self-update**: the launcher checks `https://api.github.com/repos/opencodepers/meridian-launcher/releases/latest` quietly at start (at most once a day) and again on **About**. When a newer release exists, **About** shows it with an **Update launcher** button. It downloads the release zip, checks the SHA-256 against the `SHA256SUMS` asset when present (a failure deletes the download and shows `Checksum failed. Download deleted.`), writes the new exe to a waiting file beside the current exe, and swaps it in on the next start after the old process exits. The running exe is never replaced. A folder that cannot be written is reported in one line.
- **Tray icon (Windows)**: while the launcher runs, its own icon (the Meridian mark on a dark tile, not stock art) sits in the notification area. Left click shows or hides the window. Right click opens a small menu with **Show**, **Check for updates**, **Settings** and **Quit**. **Settings** shows the window and opens the Settings screen. Closing the window hides it to the tray and the launcher keeps running; the first hide says once that it is still running in the tray. **Quit** removes the tray icon and really exits. When no tray is available, the window closes as usual and the launcher writes one line to `launcher.log`.
- **Settings** opens from **Settings** in the tray menu, the gear button in the top bar, or **Ctrl+,**; Escape closes it. All settings save at once to `settings.json` and survive restarts.
  - **Updates**: check for updates on start (on by default), a check interval (**30 min**, **1 hour**, **6 hours**, **1 day**, default 30 min), **Check now**, and the current launcher version with the last check time and result. The launcher self-update path is the same as before.
  - **Tray**: hide to tray on close (on by default), start minimised to the tray, and **Show the tray icon**. With the tray icon off, the close button exits normally and **Quit** in the window still exits.
  - **Startup**: start opp Launcher when Windows starts. It writes one value (`opp Launcher`) under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the quoted exe path (plus `--minimized` when start minimised is on), saves that exact command and shows it, and deletes the value when turned off. On Linux and macOS the row is disabled and says why.
  - **Appearance**: theme **Dark**, **Light** or **System** (follows the OS), and density **Comfortable** or **Compact**.
  - **Storage**: shows the settings file and downloads folder paths, with **Open folder** and **Clear downloads**. Clear downloads asks once before deleting; it deletes only the contents of the downloads folder.
  - **About** stays reachable from the top bar and from the Settings screen.
- **Remove** asks for confirmation once, shows the folder, and deletes only that app's folder.
- **About** in the top bar opens a custom dialog with the launcher name, version, data folder and design system, plus any launcher update.
- **Bottom status bar** in small mono type: app count, installed count, updates available, last check time and launcher version.

## Install layout

Windows uses `%LOCALAPPDATA%\opencode`. If that folder cannot be created or written, it falls back to `opencode` beside the launcher executable.

```text
%LOCALAPPDATA%\opencode\
  Apps\
    Stream\          Stream.exe and the rest of the extracted archive
    Grove\           grove.exe
    OpenEmber\       openember.exe and the rest of the extracted archive
  launcher.json      install paths, versions and install times
  settings.json      saved Settings (updates, tray, startup, appearance)
  cache\
    catalog.json     last GitHub answer and last check time
    launcher-release.json  last opp Launcher release answer (daily check)
    downloads\       temporary .part downloads (removed when the job ends)
  launcher.log       one line when the tray icon is unavailable (and other startup notes)
```

A staged launcher update is written to `opencode-launcher.new.exe` beside the current exe and swapped in on the next start. The current exe is never replaced while it runs.

`launcher.json` is small and human-readable:

```json
{
  "schema": 1,
  "apps": {
    "Stream": {
      "version": "0.2.0",
      "path": "C:\\Users\\you\\AppData\\Local\\opencode\\Apps\\Stream",
      "exe": "Stream.exe",
      "installed_at": "2026-12-15T21:20:00Z"
    }
  }
}
```

Updates are staged in `Apps\.staging-*`, then the old app folder is moved to `Apps\.backup-*` and replaced. Only `Apps\<App>` is ever removed. Set `OPENCODE_LAUNCHER_DATA_DIR` to use a different data folder (handy for development).

## Design system

Meridian is applied in `src/theme.rs`, `src/motion.rs` and `src/ui/`:

- Solid steps only (`bg`, `surface`, `surface-2`, `surface-3`); no gradients and no fuzzy glows.
- 1px hairlines (`line`, `line-strong`) on cards, table rows, column gutters, dividers and scrollbar tracks.
- Square colour markers: 10x10 for app identity, 7x7 for status. No round dots or pill badges.
- Mechanical detent buttons: a solid 2px bottom lip under every button, a 1px lift on hover with the 90ms snap curve, and a 2px press down on click.
- No native widgets: the scrollbar is a custom 9px rail, tooltips are drawn by the launcher, and dialogs and icons are custom painted.
- Inter for text. JetBrains Mono Medium 11.5px with .1em tracking for labels, figures and small uppercase captions.
- Radii 4 / 8 / 12 px. Focus ring: 2px solid text colour with a 3px offset.
- App accents: Stream `#4F7CFF`, Grove `#1E9E6A`, OpenEmber `#FA500F`.
- Motion: 90ms micro, 190ms default, 320ms larger; ease `cubic-bezier(.16,1,.3,1)` and snap `cubic-bezier(.34,1.56,.64,1)`.

## Windows build

Install Rust 1.95 or newer with the MSVC toolchain. Then clone the repository and run it:

```powershell
git clone https://github.com/opencodepers/meridian-launcher.git
cd meridian-launcher
cargo run --release
```

The release binary is `target\release\opencode-launcher.exe` and the window title is `opp Launcher`. The window opens at 1100x720 and resizes down to 860x600. The app builds with `eframe`/`egui` 0.38 on `wgpu`; there is no web view. The tray icon is built for Windows only. Other systems use normal window behaviour and log a line saying that no tray is available.

## Tests and screenshots

```sh
cargo test                 # unit tests, no network access
cargo fmt --all
cargo clippy --all-targets
cargo run --example screenshots   # needs a Vulkan-capable GPU or software driver
```

The tests use recorded GitHub release JSON in `tests/fixtures/`: picking the right asset for all three apps (including future version names and non-Windows lookalikes), checksum parsing, version comparison with and without a leading `v`, install/update state logic, cache round-trip, manifest round-trip, safe folder removal, zip staging, theme tokens, and the motion curves. `tests/update_all.rs` drives Update all with a fake catalog and a fake downloader (two updates, a running-app skip, a cancel midway). `tests/self_update.rs` covers the launcher self-update with no usable release, a newer release, a bad checksum and a folder that cannot be written. Launcher self-update has only been tested on Linux so far: the tests use a fake download and the Linux waiting-file swap, and the read-only-folder test is `#[cfg(unix)]`. The Windows start-up swap (`opencode-launcher.new.exe` moved in place by a hidden `cmd` helper after the old process exits) has not been run on Windows yet; it still needs a manual test on a Windows machine.

`src/tray.rs` unit tests cover the tray menu actions (Show, Check for updates, Settings, Quit), the left-click show/hide toggle, close-to-tray with a tray, close-when-hide-to-tray-is-off, the one-time still-running notice, normal close when no tray is available, and the one-line log fallback. `src/app.rs` tests drive the tray signals and window show/hide state through the app with no real tray backend.

Settings tests cover the config round-trip through one `settings.json` (all fields, saved and read back), the defaults when the file is missing, broken or partial, and the fallback for an unknown interval. `src/startup.rs` tests cover the exact Windows startup command and `reg.exe` arguments, removal of the entry, and the disabled reason on macOS and Linux, using a fake registry runner so they run on any OS. `src/app.rs` tests cover saving settings, the theme choice (including System), tray toggles and Quit from the window with the tray icon off, saving and rewriting the startup command when start minimised changes, the Clear downloads confirmation (ask, cancel, confirm, empty folder), and the last check time and result. `src/icon.rs` tests cover the launcher's own icon pixels.

Update all and launcher self-update shots are in `docs/shots/` at 1440x900 and 1280x800:

| View | Dark | Light |
| ---- | ---- | ----- |
| Update all running (Cancel all visible) | [1440x900](docs/shots/update-all-running-dark-1440x900.png), [1280x800](docs/shots/update-all-running-dark-1280x800.png) | [1440x900](docs/shots/update-all-running-light-1440x900.png), [1280x800](docs/shots/update-all-running-light-1280x800.png) |
| Status after Update all | [1440x900](docs/shots/update-all-done-dark-1440x900.png), [1280x800](docs/shots/update-all-done-dark-1280x800.png) | — |
| About with a launcher update | [1440x900](docs/shots/about-update-dark-1440x900.png), [1280x800](docs/shots/about-update-dark-1280x800.png) | — |

Tray shots are in `docs/shots/tray/` at 1440x900 and 1280x800, with a `scene.json` that describes each scene:

| View | Dark | Light |
| ---- | ---- | ----- |
| Launcher window | [1440x900](docs/shots/tray/window-dark-1440x900.png), [1280x800](docs/shots/tray/window-dark-1280x800.png) | — |
| Tray menu preview and tray behaviour | [1440x900](docs/shots/tray/tray-menu-dark-1440x900.png), [1280x800](docs/shots/tray/tray-menu-dark-1280x800.png) | [1440x900](docs/shots/tray/tray-menu-light-1440x900.png), [1280x800](docs/shots/tray/tray-menu-light-1280x800.png) |

The Windows notification-area icon is a native icon and cannot be captured in the headless Linux renderer, so the tray shots show the launcher window with the tray menu preview and the behaviour text instead. The icon in the preview is drawn from the same pixels as the real tray icon.

Settings screen shots are in `docs/shots/settings/` at 1440x900 and 1280x800, with a `scene.json` that describes each scene:

| View | Dark | Light |
| ---- | ---- | ----- |
| Settings | [1440x900](docs/shots/settings/settings-dark-1440x900.png), [1280x800](docs/shots/settings/settings-dark-1280x800.png) | [1440x900](docs/shots/settings/settings-light-1440x900.png), [1280x800](docs/shots/settings/settings-light-1280x800.png) |

Grid and table shots are written to `docs/screenshots/` by the headless `egui_kittest` example:

| View  | Dark | Light |
| ----- | ---- | ----- |
| Grid 1440x900 | grid-dark-1440x900.png | grid-light-1440x900.png |
| Grid 1920x1080 | grid-dark-1920x1080.png | grid-light-1920x1080.png |
| Table 1440x900 | table-dark-1440x900.png | table-light-1440x900.png |
| Table 1920x1080 | table-dark-1920x1080.png | table-light-1920x1080.png |

Extra shots in the same folder cover the default 1100x720 window, the 860x600 minimum in grid (before and after scrolling with the custom scrollbar) and table view, downloading and error states, the remove confirmation, the About dialog, a custom tooltip and the offline notice.

## Fonts

Inter (Regular, Medium, SemiBold) and JetBrains Mono (Regular, Medium) are bundled in `assets/fonts/` under the SIL Open Font License; the licence files are next to them.
