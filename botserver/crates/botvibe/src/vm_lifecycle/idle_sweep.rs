//! Pure idle-reaper orchestration (#4470).
//!
//! The runtime adapts database/provider operations through `ReapBackend`, so
//! the same eligibility, reload, activity-claim, observation and stop rules can
//! be exercised offline with a fake clock and recording stop callback.

use std::time::Duration;

use super::lifecycle_model::{idle_reap_action, IdleReapAction, ProviderState};

pub(crate) trait ReapRow: Clone {
    type Project: PartialEq;
    type Id: PartialEq;
    type Version: Clone + PartialEq;

    fn id(&self) -> &Self::Id;
    fn project(&self) -> &Self::Project;
    fn container(&self) -> &str;
    fn status(&self) -> &str;
    fn env(&self) -> &str;
    fn version(&self) -> Self::Version;
    fn label(&self) -> String;
}

pub(crate) trait ReapBackend<R: ReapRow> {
    fn begin_row(&mut self, row: &R) -> bool;
    fn end_row(&mut self, row: &R);
    fn reload(&mut self, row: &R) -> Result<R, String>;
    fn claim_idle_stop(&mut self, row: &R, idle: Duration) -> bool;
    fn release_idle_stop(&mut self, row: &R);
    fn observe(&mut self, row: &R) -> Result<ProviderState, String>;
    fn stop(&mut self, row: R) -> Result<(), String>;
    fn reconcile(
        &mut self,
        row: R,
        observed: Result<ProviderState, String>,
    ) -> Result<(), String>;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ReapReport {
    pub(crate) reaped: Vec<String>,
    pub(crate) warnings: Vec<String>,
    pub(crate) errors: Vec<String>,
}

enum RowOutcome {
    None,
    Stopped(String),
    Warning(String),
    Error(String),
}

/// One sweep over the listed rows. Only confirmed running, eligible
/// nonproduction rows whose reloaded row is unchanged and whose activity lock
/// can be claimed are considered for a provider stop.
pub(crate) fn run_idle_sweep<R, B>(
    backend: &mut B,
    rows: Vec<R>,
    idle: Duration,
) -> ReapReport
where
    R: ReapRow,
    B: ReapBackend<R>,
{
    let mut report = ReapReport::default();
    for listed in rows {
        if listed.status() != "running" || listed.env() == "production" {
            continue;
        }
        if !backend.begin_row(&listed) {
            continue;
        }
        let outcome = process_row(backend, &listed, idle);
        backend.end_row(&listed);
        match outcome {
            RowOutcome::None => {}
            RowOutcome::Stopped(name) => report.reaped.push(name),
            RowOutcome::Warning(message) => report.warnings.push(message),
            RowOutcome::Error(message) => report.errors.push(message),
        }
    }
    report
}

fn process_row<R, B>(backend: &mut B, listed: &R, idle: Duration) -> RowOutcome
where
    R: ReapRow,
    B: ReapBackend<R>,
{
    let current = match backend.reload(listed) {
        Ok(current) => current,
        Err(error) => {
            return RowOutcome::Warning(format!("could not reload VM {}: {error}", listed.label()));
        }
    };
    // A late restart or status change updates the row; recheck immediately
    // before reserving an idle stop.
    if current.status() != "running"
        || current.id() != listed.id()
        || current.project() != listed.project()
        || current.env() == "production"
        || current.version() != listed.version()
    {
        return RowOutcome::None;
    }
    if !backend.claim_idle_stop(&current, idle) {
        return RowOutcome::None;
    }
    let observed = backend.observe(&current);
    let action = idle_reap_action(current.status(), current.env(), true, &observed);
    let outcome = match action {
        IdleReapAction::Stop => match backend.stop(current.clone()) {
            Ok(()) => RowOutcome::Stopped(format!("{} (idle, stopped)", current.container())),
            Err(error) => {
                RowOutcome::Error(format!("idle-stop {} failed: {error}", current.container()))
            }
        },
        IdleReapAction::Reconcile => match backend.reconcile(current.clone(), observed) {
            Ok(()) => RowOutcome::None,
            Err(error) => {
                RowOutcome::Warning(format!("could not reconcile VM {}: {error}", current.label()))
            }
        },
        IdleReapAction::Skip => RowOutcome::None,
    };
    backend.release_idle_stop(&current);
    outcome
}
