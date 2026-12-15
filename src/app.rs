use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use eframe::egui::{self, Color32};
use serde_json::Value;

use crate::catalog::{self, AppId, CatalogCache, Release, ALL_APPS};
use crate::install::{
    self, AppPaths, InstallError, InstallRecord, JobProgress, JobStage, Manifest,
};
use crate::net;
use crate::state::{self, CatalogSummary, InstallState};
use crate::theme::{Theme, ThemeMode, AMBER, DANGER, SUCCESS};
use crate::ui::widgets::ViewMode;
use crate::util;
use crate::version::Version;

/// Automatic release check interval while the window stays open.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Default)]
pub(crate) struct ReleaseSlot {
    pub(crate) release: Option<Release>,
    pub(crate) parse_error: Option<String>,
    pub(crate) fetch_error: Option<String>,
}

impl ReleaseSlot {
    fn from_raw(app: AppId, raw: Value) -> Self {
        match catalog::parse_release(app, &raw) {
            Ok(release) => Self {
                release: Some(release),
                parse_error: None,
                fetch_error: None,
            },
            Err(err) => Self {
                release: None,
                parse_error: Some(err),
                fetch_error: None,
            },
        }
    }

    fn from_error(err: String) -> Self {
        Self {
            release: None,
            parse_error: None,
            fetch_error: Some(err),
        }
    }

    /// Why this slot cannot offer an install, if it cannot.
    pub(crate) fn problem(&self) -> Option<String> {
        if let Some(release) = &self.release {
            if release.download.is_none() {
                return Some(
                    release
                        .selection_error
                        .clone()
                        .unwrap_or_else(|| "No Windows x64 download in this release.".to_string()),
                );
            }
            return None;
        }
        if let Some(err) = &self.parse_error {
            return Some(err.clone());
        }
        if let Some(err) = &self.fetch_error {
            return Some(err.clone());
        }
        Some("No release data yet. Choose Refresh.".to_string())
    }
}

#[derive(Clone, Debug)]
struct Job {
    id: u64,
    progress: JobProgress,
    cancelling: bool,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, Debug)]
pub struct JobView {
    pub progress: JobProgress,
    pub cancelling: bool,
}

enum WorkerEvent {
    RefreshDone {
        results: Vec<(AppId, Result<Value, String>)>,
        finished_at: DateTime<Utc>,
    },
    Progress {
        app: AppId,
        job_id: u64,
        progress: JobProgress,
    },
    Finished {
        app: AppId,
        job_id: u64,
        result: Result<InstallRecord, InstallError>,
    },
}

/// Everything the UI can ask the app to do. The UI only collects these and
/// the app applies them after drawing, so no state changes mid-layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiAction {
    Refresh,
    SetView(ViewMode),
    ToggleTheme,
    /// Install when not installed, update when older, open when current.
    InstallOrUpdate(AppId),
    Open(AppId),
    CancelJob(AppId),
    AskRemove(AppId),
    CloseModal,
    ConfirmRemove,
    OpenAbout,
    CloseAbout,
}

/// Read-only snapshot of one app for drawing a card or table row.
#[derive(Clone, Debug)]
pub struct AppView {
    pub app: AppId,
    pub state: InstallState,
    pub installed: Option<Version>,
    /// Latest tag from the release answer, even if it has no Windows asset.
    pub latest: Option<Version>,
    /// True only when the release has a usable Windows x64 download.
    pub has_release: bool,
    pub job: Option<JobView>,
    pub error: Option<String>,
    /// Set when no installable release answer is available.
    pub release_problem: Option<String>,
    pub record: Option<InstallRecord>,
}

#[derive(Clone, Debug)]
pub struct StatusDisplay {
    pub tag: String,
    pub square: Color32,
    pub tag_color: Color32,
    pub line: String,
    pub line_color: Color32,
    pub progress: Option<f32>,
}

impl AppView {
    pub fn status(&self, theme: &Theme) -> StatusDisplay {
        if let Some(job) = &self.job {
            let line = if job.cancelling {
                "Cancelling…".to_string()
            } else {
                job.progress.status_line()
            };
            let tag = match job.progress.stage {
                JobStage::Downloading => "Downloading",
                JobStage::Verifying => "Verifying",
                JobStage::Installing => "Installing",
            };
            return StatusDisplay {
                tag: tag.to_string(),
                square: theme.accent(self.app),
                tag_color: theme.text,
                line,
                line_color: theme.text,
                progress: Some(job.progress.fraction()),
            };
        }
        if let Some(error) = &self.error {
            return StatusDisplay {
                tag: "Error".to_string(),
                square: DANGER,
                tag_color: DANGER,
                line: error.clone(),
                line_color: DANGER,
                progress: None,
            };
        }
        if let Some(problem) = &self.release_problem {
            return StatusDisplay {
                tag: "Error".to_string(),
                square: DANGER,
                tag_color: DANGER,
                line: problem.clone(),
                line_color: DANGER,
                progress: None,
            };
        }
        match &self.state {
            InstallState::NotInstalled => StatusDisplay {
                tag: "Not installed".to_string(),
                square: theme.faint,
                tag_color: theme.muted,
                line: "Ready to install".to_string(),
                line_color: theme.muted,
                progress: None,
            },
            InstallState::Installed { .. } => StatusDisplay {
                tag: "Installed".to_string(),
                square: theme.accent(self.app),
                tag_color: theme.text,
                line: "Latest version unknown".to_string(),
                line_color: theme.muted,
                progress: None,
            },
            InstallState::UpToDate { .. } => StatusDisplay {
                tag: "Up to date".to_string(),
                square: SUCCESS,
                tag_color: theme.text,
                line: "Latest version installed".to_string(),
                line_color: theme.muted,
                progress: None,
            },
            InstallState::UpdateAvailable { installed, latest } => StatusDisplay {
                tag: "Update available".to_string(),
                square: AMBER,
                tag_color: theme.text,
                line: format!("{installed} → {latest}"),
                line_color: theme.text,
                progress: None,
            },
        }
    }
}

pub struct LauncherApp {
    pub(crate) ctx: egui::Context,
    pub(crate) paths: Option<AppPaths>,
    pub(crate) manifest: Manifest,
    cache: CatalogCache,
    pub(crate) slots: BTreeMap<AppId, ReleaseSlot>,
    pub(crate) last_checked: Option<DateTime<Utc>>,
    pub(crate) refresh_in_flight: bool,
    pub(crate) refresh_notice: Option<String>,
    pub(crate) startup_notice: Option<String>,
    pub(crate) fatal_error: Option<String>,
    jobs: BTreeMap<AppId, Job>,
    card_errors: BTreeMap<AppId, String>,
    pub(crate) pending_remove: Option<AppId>,
    pub(crate) about_open: bool,
    pub(crate) view: ViewMode,
    pub(crate) theme_mode: ThemeMode,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
    job_counter: u64,
    next_auto_refresh: Instant,
    network_enabled: bool,
    demo_now: Option<DateTime<Utc>>,
    demo: bool,
}

impl LauncherApp {
    /// Create the real app: load saved installs and cached releases, then
    /// start a live GitHub check.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            ctx,
            paths: None,
            manifest: Manifest::default(),
            cache: CatalogCache::default(),
            slots: BTreeMap::new(),
            last_checked: None,
            refresh_in_flight: false,
            refresh_notice: None,
            startup_notice: None,
            fatal_error: None,
            jobs: BTreeMap::new(),
            card_errors: BTreeMap::new(),
            pending_remove: None,
            about_open: false,
            view: ViewMode::Grid,
            theme_mode: ThemeMode::Dark,
            tx,
            rx,
            job_counter: 0,
            next_auto_refresh: Instant::now() + CHECK_INTERVAL,
            network_enabled: true,
            demo_now: None,
            demo: false,
        };

        match AppPaths::discover() {
            Ok(paths) => {
                app.paths = Some(paths.clone());
                app.cache = CatalogCache::load(&paths.cache_path);
                app.last_checked = app.cache.last_checked;
                for app_id in ALL_APPS {
                    if let Some(cached) = app.cache.get(app_id) {
                        app.slots
                            .insert(app_id, ReleaseSlot::from_raw(app_id, cached.raw.clone()));
                    }
                }
                match Manifest::load(&paths.manifest_path) {
                    Ok(manifest) => app.manifest = manifest,
                    Err(err) => {
                        app.startup_notice = Some(format!(
                            "{} Starting with no installed apps.",
                            util::one_line(&err)
                        ));
                    }
                }
                app.refresh_now();
            }
            Err(err) => {
                app.fatal_error = Some(err);
            }
        }

        app
    }

    /// Deterministic fixture-backed state for offscreen screenshots and
    /// layout checks. Never starts a worker or touches the network.
    pub fn demo(theme_mode: ThemeMode, view: ViewMode) -> Self {
        let (tx, rx) = mpsc::channel();
        let paths = AppPaths::at(PathBuf::from(r"C:\Users\Skyray\AppData\Local\opencode"));

        let mut manifest = Manifest::default();
        manifest.set(
            AppId::Stream,
            InstallRecord {
                version: "0.1.0".to_string(),
                path: paths.app_dir(AppId::Stream),
                exe: "Stream.exe".to_string(),
                installed_at: "2026-12-10T18:22:00Z".to_string(),
            },
        );
        manifest.set(
            AppId::OpenEmber,
            InstallRecord {
                version: "0.21.0".to_string(),
                path: paths.app_dir(AppId::OpenEmber),
                exe: "openember.exe".to_string(),
                installed_at: "2026-12-12T09:15:00Z".to_string(),
            },
        );

        let fixtures = [
            (
                AppId::Stream,
                include_str!("../tests/fixtures/stream_latest_release.json"),
            ),
            (
                AppId::Grove,
                include_str!("../tests/fixtures/grove_latest_release.json"),
            ),
            (
                AppId::OpenEmber,
                include_str!("../tests/fixtures/openember_latest_release.json"),
            ),
        ];
        let mut slots = BTreeMap::new();
        let mut cache = CatalogCache::default();
        let demo_now = parse_time("2026-12-15T21:24:00Z");
        let checked_at = parse_time("2026-12-15T21:20:00Z");
        for (app, text) in fixtures {
            let raw: Value = serde_json::from_str(text).expect("release fixture is valid JSON");
            cache.set(app, raw.clone(), checked_at);
            slots.insert(app, ReleaseSlot::from_raw(app, raw));
        }
        cache.last_checked = Some(checked_at);

        Self {
            ctx: egui::Context::default(),
            paths: Some(paths),
            manifest,
            cache,
            slots,
            last_checked: Some(checked_at),
            refresh_in_flight: false,
            refresh_notice: None,
            startup_notice: None,
            fatal_error: None,
            jobs: BTreeMap::new(),
            card_errors: BTreeMap::new(),
            pending_remove: None,
            about_open: false,
            view,
            theme_mode,
            tx,
            rx,
            job_counter: 0,
            next_auto_refresh: Instant::now() + CHECK_INTERVAL,
            network_enabled: false,
            demo_now: Some(demo_now),
            demo: true,
        }
    }

    /// Screenshot helper: show a download in progress for one app.
    pub fn demo_set_downloading(&mut self, app: AppId, fraction: f32) {
        let total = 10_000_000u64;
        let downloaded = (fraction.clamp(0.0, 1.0) as f64 * total as f64).round() as u64;
        let id = self.job_counter.wrapping_add(1);
        self.job_counter = id;
        self.jobs.insert(
            app,
            Job {
                id,
                progress: JobProgress {
                    stage: JobStage::Downloading,
                    downloaded,
                    total,
                },
                cancelling: false,
                cancel: Arc::new(AtomicBool::new(false)),
            },
        );
    }

    /// Screenshot helper: show a one-line error on one card or row.
    pub fn demo_set_error(&mut self, app: AppId, message: &str) {
        self.card_errors.insert(app, message.to_string());
    }

    /// Screenshot helper: show or hide the remove confirmation.
    pub fn demo_set_pending_remove(&mut self, app: Option<AppId>) {
        self.pending_remove = app;
        if app.is_some() {
            self.about_open = false;
        }
    }

    /// Screenshot helper: show or hide the About dialog.
    pub fn demo_set_about_open(&mut self, open: bool) {
        self.about_open = open;
        if open {
            self.pending_remove = None;
        }
    }

    /// Screenshot helper: hide the first-run refresh notice.
    pub fn demo_set_refresh_notice(&mut self, notice: Option<&str>) {
        self.refresh_notice = notice.map(str::to_string);
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.demo_now.unwrap_or_else(Utc::now)
    }

    pub(crate) fn theme(&self) -> Theme {
        Theme::from_mode(self.theme_mode)
    }

    pub(crate) fn summary(&self) -> CatalogSummary {
        let states: Vec<InstallState> = ALL_APPS
            .iter()
            .map(|app| self.app_view(*app).state)
            .collect();
        state::summarize(&states)
    }

    /// True when the installed manifest record is the source of truth for
    /// presence (it always is in demo mode, where no files exist on disk).
    fn record_is_present(&self, record: &InstallRecord) -> bool {
        self.demo || record.is_present()
    }

    pub fn app_view(&self, app: AppId) -> AppView {
        let raw_record = self.manifest.get(app);
        let present_record = raw_record.filter(|record| self.record_is_present(record));
        let installed = present_record.and_then(InstallRecord::version);

        let slot = self.slots.get(&app);
        let release = slot.and_then(|slot| slot.release.as_ref());
        let has_release = release
            .map(|release| release.download.is_some())
            .unwrap_or(false);
        let latest = release.map(|release| release.version.clone());
        let latest_for_state = if has_release { latest.clone() } else { None };

        let state = state::install_state(
            installed.clone(),
            latest_for_state,
            present_record.is_some(),
        );
        let release_problem = slot.and_then(ReleaseSlot::problem);
        let job = self.jobs.get(&app).map(|job| JobView {
            progress: job.progress.clone(),
            cancelling: job.cancelling,
        });

        AppView {
            app,
            state,
            installed,
            latest,
            has_release,
            job,
            error: self.card_errors.get(&app).cloned(),
            release_problem,
            record: present_record.cloned(),
        }
    }

    fn poll_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WorkerEvent::RefreshDone {
                    results,
                    finished_at,
                } => self.handle_refresh_done(results, finished_at),
                WorkerEvent::Progress {
                    app,
                    job_id,
                    progress,
                } => {
                    if let Some(job) = self.jobs.get_mut(&app) {
                        if job.id == job_id {
                            job.progress = progress;
                        }
                    }
                }
                WorkerEvent::Finished {
                    app,
                    job_id,
                    result,
                } => {
                    let current = self.jobs.get(&app).map(|job| job.id) == Some(job_id);
                    if !current {
                        continue;
                    }
                    self.jobs.remove(&app);
                    match result {
                        Ok(record) => {
                            self.card_errors.remove(&app);
                            self.manifest.set(app, record);
                            if let Some(paths) = self.paths.clone() {
                                if !self.demo {
                                    if let Err(err) = self.manifest.save(&paths.manifest_path) {
                                        self.card_errors.insert(
                                            app,
                                            util::one_line(&format!(
                                                "Installed, but launcher.json could not be saved: {err}"
                                            )),
                                        );
                                    }
                                }
                            }
                        }
                        Err(InstallError::Cancelled) => {
                            // Cancel is not an error. The card returns to its
                            // previous Install / Update state.
                        }
                        Err(err) => {
                            self.card_errors.insert(app, err.user_message());
                        }
                    }
                }
            }
        }
    }

    fn handle_refresh_done(
        &mut self,
        results: Vec<(AppId, Result<Value, String>)>,
        finished_at: DateTime<Utc>,
    ) {
        self.refresh_in_flight = false;
        let mut failures: Vec<String> = Vec::new();
        let mut seen = 0usize;

        for (app, result) in results {
            seen += 1;
            match result {
                Ok(raw) => {
                    self.cache.set(app, raw.clone(), finished_at);
                    self.slots.insert(app, ReleaseSlot::from_raw(app, raw));
                }
                Err(err) => {
                    failures.push(err.clone());
                    match self.slots.get_mut(&app) {
                        Some(slot) => slot.fetch_error = Some(err),
                        None => {
                            self.slots.insert(app, ReleaseSlot::from_error(err));
                        }
                    }
                }
            }
        }

        // A missing result (a panicked worker) counts as a failed check.
        if seen < ALL_APPS.len() {
            failures.push("A release check did not finish.".to_string());
        }

        if failures.is_empty() {
            self.last_checked = Some(finished_at);
            self.cache.last_checked = Some(finished_at);
            self.refresh_notice = None;
        } else {
            let first = failures.first().cloned().unwrap_or_default();
            self.refresh_notice = Some(format!(
                "{} Showing saved releases where available.",
                util::one_line(&first)
            ));
        }

        if let Some(paths) = self.paths.clone() {
            if !self.demo {
                if let Err(err) = self.cache.save(&paths.cache_path) {
                    let msg = format!("Cache could not be saved: {}", util::one_line(&err));
                    self.refresh_notice = Some(match self.refresh_notice.take() {
                        Some(previous) => format!("{previous} {msg}"),
                        None => msg,
                    });
                }
            }
        }
    }

    fn refresh_now(&mut self) {
        if self.refresh_in_flight || self.demo || !self.network_enabled || self.paths.is_none() {
            return;
        }
        self.refresh_in_flight = true;
        self.refresh_notice = None;
        self.next_auto_refresh = Instant::now() + CHECK_INTERVAL;

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            // Query the three repos at the same time so one slow connection
            // cannot hold up the other cards.
            let results = std::thread::scope(|scope| {
                let handles: Vec<_> = ALL_APPS
                    .iter()
                    .map(|&app| (app, scope.spawn(move || net::fetch_latest_release(app))))
                    .collect();
                handles
                    .into_iter()
                    .map(|(app, handle)| {
                        let result = handle.join().unwrap_or_else(|_| {
                            Err("A release check stopped unexpectedly.".to_string())
                        });
                        (app, result)
                    })
                    .collect::<Vec<_>>()
            });
            let _ = tx.send(WorkerEvent::RefreshDone {
                results,
                finished_at: Utc::now(),
            });
            ctx.request_repaint();
        });
    }

    fn installed_exe_running(&self, app: AppId) -> bool {
        if let Some(record) = self.manifest.get(app) {
            if let Some(exe_name) = record.exe_name() {
                return install::is_process_running(&exe_name);
            }
        }
        install::is_process_running(app.exe_hint())
    }

    fn start_install(&mut self, app: AppId) {
        self.card_errors.remove(&app);
        if self.jobs.contains_key(&app) {
            return;
        }

        let release = self
            .slots
            .get(&app)
            .and_then(|slot| slot.release.clone())
            .filter(|release| release.download.is_some());
        let Some(release) = release else {
            let problem = self
                .slots
                .get(&app)
                .and_then(ReleaseSlot::problem)
                .unwrap_or_else(|| "No Windows x64 download in this release.".to_string());
            self.card_errors.insert(app, problem);
            return;
        };

        let paths = match &self.paths {
            Some(paths) => paths.clone(),
            None => {
                self.card_errors.insert(
                    app,
                    "No data folder is available. Check your permissions.".to_string(),
                );
                return;
            }
        };

        // Never replace an app while its exe is running.
        if self.installed_exe_running(app) || install::is_process_running(app.exe_hint()) {
            self.card_errors
                .insert(app, format!("Close {} first", app.name()));
            return;
        }

        let job_id = self.job_counter.wrapping_add(1);
        self.job_counter = job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let initial = JobProgress {
            stage: JobStage::Downloading,
            downloaded: 0,
            total: release
                .download
                .as_ref()
                .map(|asset| asset.size)
                .unwrap_or(0),
        };
        self.jobs.insert(
            app,
            Job {
                id: job_id,
                progress: initial,
                cancelling: false,
                cancel: cancel.clone(),
            },
        );

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let progress_ctx = ctx.clone();
            let result = install::install_release(
                app,
                &release,
                &paths.apps_dir,
                &paths.downloads_dir,
                &cancel,
                move |progress| {
                    let _ = progress_tx.send(WorkerEvent::Progress {
                        app,
                        job_id,
                        progress,
                    });
                    progress_ctx.request_repaint();
                },
            );
            let _ = tx.send(WorkerEvent::Finished {
                app,
                job_id,
                result,
            });
            ctx.request_repaint();
        });
    }

    fn open_app(&mut self, app: AppId) {
        self.card_errors.remove(&app);
        let Some(record) = self.manifest.get(app).cloned() else {
            self.card_errors.insert(
                app,
                format!("{} is not installed. Choose Install.", app.name()),
            );
            return;
        };
        if self.demo {
            return;
        }
        if !record.is_present() {
            self.card_errors.insert(
                app,
                format!(
                    "{} is missing its installed program. Install it again.",
                    app.name()
                ),
            );
            return;
        }
        if let Err(err) = install::launch_record(app, &record) {
            self.card_errors.insert(app, util::one_line(&err));
        }
    }

    fn ask_remove(&mut self, app: AppId) {
        if self.jobs.contains_key(&app) {
            return;
        }
        self.card_errors.remove(&app);
        if self.installed_exe_running(app) {
            self.card_errors
                .insert(app, format!("Close {} first", app.name()));
            return;
        }
        self.about_open = false;
        self.pending_remove = Some(app);
    }

    fn confirm_remove(&mut self) {
        let Some(app) = self.pending_remove.take() else {
            return;
        };
        if self.installed_exe_running(app) && !self.demo {
            self.card_errors
                .insert(app, format!("Close {} first", app.name()));
            return;
        }
        if self.demo {
            self.manifest.remove(app);
            return;
        }
        let Some(paths) = self.paths.clone() else {
            self.card_errors.insert(
                app,
                "No data folder is available. Check your permissions.".to_string(),
            );
            return;
        };

        match install::remove_app_folder(&paths.apps_dir, app) {
            Ok(_) => {
                self.manifest.remove(app);
                self.card_errors.remove(&app);
                if let Err(err) = self.manifest.save(&paths.manifest_path) {
                    self.card_errors.insert(
                        app,
                        util::one_line(&format!(
                            "Removed {}, but launcher.json could not be saved: {err}",
                            app.name()
                        )),
                    );
                }
            }
            Err(err) => {
                self.card_errors.insert(app, util::one_line(&err));
            }
        }
    }

    fn apply_action(&mut self, action: UiAction) {
        match action {
            UiAction::Refresh => self.refresh_now(),
            UiAction::SetView(view) => self.view = view,
            UiAction::ToggleTheme => self.theme_mode = self.theme_mode.toggled(),
            UiAction::InstallOrUpdate(app) => {
                let view = self.app_view(app);
                match view.state {
                    InstallState::NotInstalled | InstallState::UpdateAvailable { .. } => {
                        self.start_install(app);
                    }
                    InstallState::UpToDate { .. } | InstallState::Installed { .. } => {
                        self.open_app(app);
                    }
                }
            }
            UiAction::Open(app) => self.open_app(app),
            UiAction::CancelJob(app) => {
                if let Some(job) = self.jobs.get_mut(&app) {
                    job.cancelling = true;
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
            UiAction::AskRemove(app) => self.ask_remove(app),
            UiAction::CloseModal => self.pending_remove = None,
            UiAction::ConfirmRemove => self.confirm_remove(),
            UiAction::OpenAbout => {
                self.pending_remove = None;
                self.about_open = true;
            }
            UiAction::CloseAbout => self.about_open = false,
        }
    }

    /// Draw one complete frame: top bar, scrollable library, status bar and
    /// the remove confirmation when it is open. Shared by the native window
    /// and the offscreen screenshot renderer.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.ctx = ui.ctx().clone();
        crate::theme::ensure_fonts(&self.ctx);
        let theme = self.theme();

        self.poll_events();

        let due = self.network_enabled
            && !self.demo
            && self.paths.is_some()
            && !self.refresh_in_flight
            && self.fatal_error.is_none()
            && Instant::now() >= self.next_auto_refresh;
        if due {
            self.refresh_now();
        }

        let mut actions = Vec::new();
        crate::ui::draw_launcher(ui, self, &theme, &mut actions);
        for action in actions {
            self.apply_action(action);
        }

        if self.refresh_in_flight || !self.jobs.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        } else if self.network_enabled && !self.demo && self.paths.is_some() {
            let wait = self
                .next_auto_refresh
                .saturating_duration_since(Instant::now());
            ui.ctx().request_repaint_after(wait);
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

fn parse_time(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .expect("fixed timestamp is valid")
        .with_timezone(&Utc)
}
