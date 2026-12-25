use std::collections::VecDeque;

use crate::catalog::AppId;
use crate::install::InstallError;

/// Counts for one Update all run. These feed the bottom status bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateAllReport {
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub cancelled: bool,
}

impl UpdateAllReport {
    /// Plain one-line summary, used by tests and tooltips.
    pub fn status_line(&self) -> String {
        let mut parts = vec![format!("{} updated", self.updated)];
        if self.skipped > 0 {
            parts.push(format!("{} skipped", self.skipped));
        }
        if self.failed > 0 {
            parts.push(format!("{} failed", self.failed));
        }
        if self.cancelled {
            parts.push("cancelled".to_string());
        }
        parts.join(" · ")
    }
}

/// Sequential state machine behind **Update all**.
///
/// At most one app is downloading at any time: `next` hands out an app only
/// when no other app is current, and the caller reports the end of that
/// download through `on_finished` before asking for the next one. Apps whose
/// exe is already running are skipped during planning (or when a job reports
/// `Running`) and the run carries on with the rest.
#[derive(Clone, Debug, Default)]
pub struct UpdateAllRun {
    queue: VecDeque<AppId>,
    current: Option<AppId>,
    report: UpdateAllReport,
    finished: bool,
}

impl UpdateAllRun {
    /// Plan a run over `apps` in order. Apps for which `is_running` is true
    /// are counted as skipped at once and returned to the caller; the rest
    /// wait in the queue.
    pub fn plan<I, F>(apps: I, mut is_running: F) -> (Self, Vec<AppId>)
    where
        I: IntoIterator<Item = AppId>,
        F: FnMut(AppId) -> bool,
    {
        let mut run = Self::default();
        let mut skipped = Vec::new();
        for app in apps {
            if is_running(app) {
                run.report.skipped += 1;
                skipped.push(app);
            } else if !run.queue.contains(&app) {
                run.queue.push_back(app);
            }
        }
        (run, skipped)
    }

    /// True until the run ends or is cancelled with no download in flight.
    pub fn is_active(&self) -> bool {
        !self.finished
    }

    /// The app whose download is running now, if any.
    pub fn current(&self) -> Option<AppId> {
        self.current
    }

    pub fn cancelled(&self) -> bool {
        self.report.cancelled
    }

    pub fn report(&self) -> UpdateAllReport {
        self.report
    }

    /// Apps still waiting for their turn, in order.
    pub fn queued(&self) -> Vec<AppId> {
        self.queue.iter().copied().collect()
    }

    /// Take the next app to download. Returns `None` when the run is
    /// cancelled, finished or waiting for the current download to end.
    pub fn take_next(&mut self) -> Option<AppId> {
        if self.finished || self.report.cancelled || self.current.is_some() {
            return None;
        }
        let app = self.queue.pop_front()?;
        self.current = Some(app);
        Some(app)
    }

    /// Record the end of the current download. Returns `Some(report)` when
    /// the run is over. Updates for other apps are ignored.
    pub fn on_finished(
        &mut self,
        app: AppId,
        result: Result<(), InstallError>,
    ) -> Option<UpdateAllReport> {
        if self.current != Some(app) {
            return None;
        }
        self.current = None;
        match result {
            Ok(()) => self.report.updated += 1,
            Err(InstallError::Cancelled) => self.report.cancelled = true,
            Err(InstallError::Running(_)) => self.report.skipped += 1,
            Err(_) => self.report.failed += 1,
        }
        self.poll_finished()
    }

    /// Cancel the run. Returns the app whose download must be stopped now.
    /// No further app starts after the current download ends.
    pub fn cancel(&mut self) -> Option<AppId> {
        self.report.cancelled = true;
        self.queue.clear();
        if self.current.is_none() {
            self.finished = true;
        }
        self.current
    }

    /// Finish the run when nothing is left to do. Call after `next` returns
    /// `None` or after `cancel` when no download was in flight.
    pub fn poll_finished(&mut self) -> Option<UpdateAllReport> {
        if self.current.is_none() && (self.queue.is_empty() || self.report.cancelled) {
            self.finished = true;
            return Some(self.report);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_skips_running_apps_and_counts_them() {
        let (run, skipped) =
            UpdateAllRun::plan([AppId::Stream, AppId::Grove, AppId::OpenEmber], |app| {
                app == AppId::Grove
            });
        assert_eq!(skipped, vec![AppId::Grove]);
        assert_eq!(run.report().skipped, 1);
        assert_eq!(run.queued(), vec![AppId::Stream, AppId::OpenEmber]);
    }

    #[test]
    fn never_two_current_apps() {
        let (mut run, _) = UpdateAllRun::plan([AppId::Stream, AppId::Grove], |_| false);
        assert_eq!(run.take_next(), Some(AppId::Stream));
        assert_eq!(run.take_next(), None);
        assert_eq!(run.current(), Some(AppId::Stream));
    }

    #[test]
    fn report_line_reads_naturally() {
        let report = UpdateAllReport {
            updated: 2,
            skipped: 1,
            failed: 0,
            cancelled: false,
        };
        assert_eq!(report.status_line(), "2 updated · 1 skipped");
    }
}
