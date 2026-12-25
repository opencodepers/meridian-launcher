//! Update all behaviour with a fake catalog and a fake downloader.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use opencode_launcher::catalog::{AppId, ALL_APPS};
use opencode_launcher::install::InstallError;
use opencode_launcher::update_all::{UpdateAllReport, UpdateAllRun};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FakeState {
    UpToDate,
    UpdateAvailable,
}

/// Fake catalog: what each app card would show.
struct FakeCatalog {
    states: BTreeMap<AppId, FakeState>,
}

impl FakeCatalog {
    fn new() -> Self {
        let mut states = BTreeMap::new();
        for app in ALL_APPS {
            states.insert(app, FakeState::UpToDate);
        }
        Self { states }
    }

    fn with_update(mut self, app: AppId) -> Self {
        self.states.insert(app, FakeState::UpdateAvailable);
        self
    }

    /// Apps that have an update, the same filter Update all uses.
    fn updates(&self) -> Vec<AppId> {
        ALL_APPS
            .iter()
            .copied()
            .filter(|app| self.states.get(app) == Some(&FakeState::UpdateAvailable))
            .collect()
    }
}

#[derive(Debug)]
struct DriveResult {
    /// Apps the run started, in order.
    started: Vec<AppId>,
    /// Apps whose fake download finished as Ok.
    downloaded: Vec<AppId>,
    /// Highest percent the fake downloader reported per app.
    percent: BTreeMap<AppId, u32>,
    /// Fake downloader invocations; must equal `started`.
    calls: usize,
    report: UpdateAllReport,
}

/// Drive the real Update all state machine with a fake downloader.
///
/// `running` holds apps whose exe is running. Apps that are already running
/// at planning time are skipped by the plan; the others are detected when the
/// fake job starts, like the real `install_release` check. When
/// `cancel_midway` is set, Cancel all is pressed while that app's download is
/// at 40%.
fn drive(catalog: &FakeCatalog, running: &[AppId], cancel_midway: Option<AppId>) -> DriveResult {
    let (mut run, _skipped_at_plan) =
        UpdateAllRun::plan(catalog.updates(), |app| running.contains(&app));

    let mut started = Vec::new();
    let mut downloaded = Vec::new();
    let mut percent = BTreeMap::new();
    let mut calls = 0usize;
    let mut active_downloads = 0usize;
    let report;

    loop {
        let Some(app) = run.take_next() else {
            assert_eq!(active_downloads, 0, "no download may be active");
            match run.poll_finished() {
                Some(finished) => {
                    report = finished;
                    break;
                }
                None => panic!("run is waiting for a download that never started"),
            }
        };

        started.push(app);
        active_downloads += 1;
        assert_eq!(active_downloads, 1, "never two downloads at once");
        assert_eq!(run.current(), Some(app));

        let cancel = AtomicBool::new(false);
        let mut reached = 0u32;
        let mut outcome = Ok(());
        // Fake downloader: five progress steps from 20% to 100%.
        for step in 1..=5u32 {
            if cancel.load(Ordering::Relaxed) {
                outcome = Err(InstallError::Cancelled);
                break;
            }
            let next_percent = step * 20;
            reached = next_percent;
            percent.insert(app, next_percent);
            calls += 1;
            if cancel_midway == Some(app) && next_percent >= 40 {
                // Simulates the user pressing Cancel all during the download.
                let current = run.cancel();
                assert_eq!(current, Some(app));
                cancel.store(true, Ordering::Relaxed);
                outcome = Err(InstallError::Cancelled);
                break;
            }
            if next_percent == 100 && running.contains(&app) {
                // Simulates the running-exe guard inside the real job.
                outcome = Err(InstallError::Running(app));
                break;
            }
        }
        active_downloads -= 1;
        if outcome.is_ok() {
            downloaded.push(app);
        }
        assert_eq!(percent.get(&app), Some(&reached));

        if let Some(finished) = run.on_finished(app, outcome) {
            report = finished;
            break;
        }
    }

    DriveResult {
        started,
        downloaded,
        percent,
        calls,
        report,
    }
}

#[test]
fn update_all_runs_two_updates_one_after_another() {
    let catalog = FakeCatalog::new()
        .with_update(AppId::Stream)
        .with_update(AppId::OpenEmber);
    assert_eq!(catalog.updates().len(), 2);

    let result = drive(&catalog, &[], None);
    assert_eq!(result.started, vec![AppId::Stream, AppId::OpenEmber]);
    assert_eq!(result.downloaded, vec![AppId::Stream, AppId::OpenEmber]);
    assert_eq!(result.calls, 10, "one fake download per started app");
    assert_eq!(result.percent.get(&AppId::Stream), Some(&100));
    assert_eq!(result.percent.get(&AppId::OpenEmber), Some(&100));
    assert_eq!(
        result.report,
        UpdateAllReport {
            updated: 2,
            skipped: 0,
            failed: 0,
            cancelled: false,
        }
    );

    // No app has an update: Update all is a no-op.
    let empty = FakeCatalog::new();
    let idle = drive(&empty, &[], None);
    assert!(idle.started.is_empty());
    assert_eq!(idle.report.updated, 0);
    assert_eq!(idle.report.skipped, 0);
}

#[test]
fn update_all_skips_a_running_app_and_carries_on() {
    let catalog = FakeCatalog::new()
        .with_update(AppId::Stream)
        .with_update(AppId::Grove)
        .with_update(AppId::OpenEmber);

    // Grove is running when Update all starts: skipped before its turn.
    let planned = drive(&catalog, &[AppId::Grove], None);
    assert_eq!(planned.started, vec![AppId::Stream, AppId::OpenEmber]);
    assert_eq!(planned.downloaded, vec![AppId::Stream, AppId::OpenEmber]);
    assert_eq!(
        planned.report,
        UpdateAllReport {
            updated: 2,
            skipped: 1,
            failed: 0,
            cancelled: false,
        }
    );

    // Grove starts running after planning: the job reports Running, the run
    // skips it and still updates OpenEmber.
    let (mut run, skipped_at_plan) = UpdateAllRun::plan(catalog.updates(), |_| false);
    assert!(skipped_at_plan.is_empty());
    let first = run.take_next().unwrap();
    assert_eq!(first, AppId::Stream);
    assert_eq!(run.on_finished(first, Ok(())), None);
    let second = run.take_next().unwrap();
    assert_eq!(second, AppId::Grove);
    assert_eq!(
        run.on_finished(second, Err(InstallError::Running(AppId::Grove))),
        None
    );
    let third = run.take_next().unwrap();
    assert_eq!(third, AppId::OpenEmber);
    let report = run.on_finished(third, Ok(())).unwrap();
    assert_eq!(
        report,
        UpdateAllReport {
            updated: 2,
            skipped: 1,
            failed: 0,
            cancelled: false,
        }
    );
    assert_eq!(report.status_line(), "2 updated · 1 skipped");
}

#[test]
fn cancel_midway_stops_after_the_current_download() {
    let catalog = FakeCatalog::new()
        .with_update(AppId::Stream)
        .with_update(AppId::Grove)
        .with_update(AppId::OpenEmber);

    // Cancel all during Grove's download: Grove stops at 40% and OpenEmber,
    // the last app in the queue, never starts.
    let result = drive(&catalog, &[], Some(AppId::Grove));
    assert_eq!(result.started, vec![AppId::Stream, AppId::Grove]);
    assert_eq!(result.downloaded, vec![AppId::Stream]);
    assert_eq!(result.percent.get(&AppId::Grove), Some(&40));
    assert_eq!(
        result.report,
        UpdateAllReport {
            updated: 1,
            skipped: 0,
            failed: 0,
            cancelled: true,
        }
    );
    assert_eq!(result.report.status_line(), "1 updated · cancelled");

    // Cancel all during the first download leaves nothing running.
    let first_cancel = drive(&catalog, &[], Some(AppId::Stream));
    assert_eq!(first_cancel.started, vec![AppId::Stream]);
    assert_eq!(first_cancel.percent.get(&AppId::Stream), Some(&40));
    assert_eq!(first_cancel.report.updated, 0);
    assert!(first_cancel.report.cancelled);
}

#[test]
fn cancel_before_anything_starts_finishes_the_run() {
    let catalog = FakeCatalog::new().with_update(AppId::Stream);
    let (mut run, _) = UpdateAllRun::plan(catalog.updates(), |_| false);
    assert_eq!(run.take_next(), Some(AppId::Stream));
    // Cancel while the first download is in flight: no next app starts and
    // the run ends when the job reports Cancelled.
    assert_eq!(run.cancel(), Some(AppId::Stream));
    assert!(run.cancelled());
    assert!(run.take_next().is_none());
    let report = run
        .on_finished(AppId::Stream, Err(InstallError::Cancelled))
        .unwrap();
    assert!(!run.is_active());
    assert!(report.cancelled);
    assert_eq!(report.updated, 0);
}
