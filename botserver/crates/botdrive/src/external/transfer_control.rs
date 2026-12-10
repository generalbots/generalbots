//! One-way bridge job controls (#3145): schedules, pause/resume/cancel,
//! bounded retries, dead-letter replay and the runner that executes a stored
//! job.
//!
//! The job row is the only source of truth. A runner never keeps a queue in
//! memory: it re-reads the row before each item, exits when the row says
//! `paused` or `cancelled`, and the idempotency ledger makes the replay of a
//! paused import skip what was already written. The same property is what
//! makes a retry safe.
//!
//! Schedules are deliberately small: a five-field cron expression, an
//! `every:<minutes>` interval, or `once:<RFC3339>`. A scheduled row is a
//! template; each firing clones a fresh run so the template's counters stay
//! stable and every attempt gets its own report and audit trail.

use super::{
    db, gdrive_export, gdrive_import, onedrive_export, onedrive_import, routes_onedrive,
    routes_transfers, transfer_store,
};
use botcore::shared::state::AppState;
use chrono::{DateTime, Datelike, Duration, Timelike, Utc};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use uuid::Uuid;

/// How long one scheduler tick waits between scans.
const TICK_SECONDS: u64 = 15;
/// Jobs started per tick.
const DUE_LIMIT: i64 = 20;

/// A parsed schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    /// Fire once at this instant.
    Once(DateTime<Utc>),
    /// Fire every N minutes, at least five.
    Interval(u32),
    /// Five-field cron expression.
    Cron(CronSpec),
}

/// A five-field cron expression (`minute hour day month weekday`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronSpec {
    minutes: Vec<u32>,
    hours: Vec<u32>,
    days: Vec<u32>,
    months: Vec<u32>,
    weekdays: Vec<u32>,
}

impl Schedule {
    /// Parse the stored schedule syntax.
    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        if value.is_empty() {
            return Err("schedule is empty".to_string());
        }
        if let Some(rest) = value.strip_prefix("once:") {
            let at = DateTime::parse_from_rfc3339(rest.trim())
                .map_err(|_| "once: needs an RFC3339 timestamp".to_string())?
                .with_timezone(&Utc);
            return Ok(Self::Once(at));
        }
        if let Some(rest) = value.strip_prefix("every:") {
            let minutes = rest
                .trim()
                .parse::<u32>()
                .map_err(|_| "every: needs a number of minutes".to_string())?;
            if !(5..=1440).contains(&minutes) {
                return Err("every: must be between 5 and 1440 minutes".to_string());
            }
            return Ok(Self::Interval(minutes));
        }
        let cron = value.strip_prefix("cron:").unwrap_or(value).trim();
        Ok(Self::Cron(CronSpec::parse(cron)?))
    }

    /// The first firing strictly after `from`.
    pub fn next_after(&self, from: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Once(at) => (*at > from).then_some(*at),
            Self::Interval(minutes) => Some(from + Duration::minutes(i64::from(*minutes))),
            Self::Cron(cron) => cron.next_after(from),
        }
    }

    /// True when the schedule has no future firing after this one.
    pub fn is_one_shot(&self) -> bool {
        matches!(self, Self::Once(_))
    }
}

impl CronSpec {
    /// Parse `minute hour day month weekday`.
    pub fn parse(expression: &str) -> Result<Self, String> {
        let fields: Vec<&str> = expression.split_whitespace().collect();
        if fields.len() != 5 {
            return Err("cron needs five fields: minute hour day month weekday".to_string());
        }
        Ok(Self {
            minutes: parse_field(fields[0], 0, 59)?,
            hours: parse_field(fields[1], 0, 23)?,
            days: parse_field(fields[2], 1, 31)?,
            months: parse_field(fields[3], 1, 12)?,
            weekdays: parse_field(fields[4], 0, 7)?
                .into_iter()
                .map(|day| day % 7)
                .collect(),
        })
    }

    fn matches(&self, at: DateTime<Utc>) -> bool {
        self.minutes.contains(&at.minute())
            && self.hours.contains(&at.hour())
            && self.days.contains(&at.day())
            && self.months.contains(&at.month())
            && self.weekdays.contains(&at.weekday().num_days_from_sunday())
    }

    /// Walk minute by minute for at most a year. Schedules are coarse and a
    /// single job scan runs at most once per 15 seconds, so this stays cheap.
    pub fn next_after(&self, from: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let mut cursor = from.with_second(0)?.with_nanosecond(0)? + Duration::minutes(1);
        for _ in 0..(366 * 24 * 60) {
            if self.matches(cursor) {
                return Some(cursor);
            }
            cursor += Duration::minutes(1);
        }
        None
    }
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>, String> {
    let mut values = Vec::new();
    for part in field.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("cron has an empty field".to_string());
        }
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step = step
                    .parse::<u32>()
                    .map_err(|_| format!("cron step is not a number: {part}"))?;
                if step == 0 {
                    return Err("cron step must be positive".to_string());
                }
                (range, step)
            }
            None => (part, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            (
                start
                    .parse::<u32>()
                    .map_err(|_| format!("cron value is not a number: {range}"))?,
                end.parse::<u32>()
                    .map_err(|_| format!("cron value is not a number: {range}"))?,
            )
        } else {
            let value = range
                .parse::<u32>()
                .map_err(|_| format!("cron value is not a number: {range}"))?;
            (value, value)
        };
        if start > end || start < min || end > max {
            return Err(format!("cron value out of range: {part}"));
        }
        let mut value = start;
        while value <= end {
            if !values.contains(&value) {
                values.push(value);
            }
            value += step;
        }
    }
    values.sort_unstable();
    Ok(values)
}

/// Validate a schedule string and return its next firing.
pub fn next_run(value: &str, from: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, String> {
    Schedule::parse(value)?
        .next_after(from)
        .map_or(Ok(None), |at| Ok(Some(at)))
}

/// Jobs whose runner is alive in this process. Used only to decide whether a
/// resume should nudge the running row or replay it from stored parameters.
fn active() -> &'static Mutex<HashSet<Uuid>> {
    static ACTIVE: OnceLock<Mutex<HashSet<Uuid>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashSet::new()))
}

/// True while a runner for this job is executing in this process.
pub fn is_active(job_id: Uuid) -> bool {
    active()
        .lock()
        .map(|set| set.contains(&job_id))
        .unwrap_or(false)
}

fn mark_active(job_id: Uuid) {
    if let Ok(mut set) = active().lock() {
        set.insert(job_id);
    }
}

fn mark_inactive(job_id: Uuid) {
    if let Ok(mut set) = active().lock() {
        set.remove(&job_id);
    }
}

/// Run one prepared job, tracking it for the resume decision.
pub fn spawn<F>(job_id: Uuid, future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    mark_active(job_id);
    tokio::spawn(async move {
        future.await;
        mark_inactive(job_id);
    });
}

/// Cooperative control gate. A paused or cancelled row stops the runner at the
/// next item boundary; progress already written stays, and the import ledger
/// makes the replay idempotent.
pub async fn proceed(state: &AppState, branch_id: Uuid, job_id: Uuid) -> bool {
    let status = match db::conn(&state.conn) {
        Ok(mut conn) => transfer_store::get_job(&mut conn, branch_id, job_id)
            .ok()
            .flatten()
            .map(|job| job.status),
        Err(_) => None,
    };
    !matches!(status.as_deref(), Some("paused") | Some("cancelled"))
}

/// Replay a job row from its stored request body.
///
/// The body was validated before the row was created, so the runner can build
/// the typed request directly. Scheduling is limited to the file providers
/// whose request body is fully replayable without another provider lookup;
/// SharePoint returns a typed error instead of pretending.
pub fn spawn_stored_job(
    state: Arc<AppState>,
    job: &transfer_store::TransferJob,
) -> Result<(), String> {
    let job_id = job.id;
    let branch_id = job.branch_id;
    let params = job.params.clone();
    match (job.provider.as_str(), job.direction.as_str()) {
        ("gdrive", "import") => {
            let body: routes_transfers::ImportBody = serde_json::from_value(params)
                .map_err(|e| format!("stored gdrive import is not replayable: {e}"))?;
            let request = gdrive_import::ImportRequest {
                branch_id,
                remote_id: body.remote_id,
                destination_bucket: body.destination_bucket,
                destination_prefix: body.destination_prefix.unwrap_or_default(),
                format: body.format,
                dry_run: body.dry_run,
                job_id,
            };
            spawn(
                job_id,
                async move { gdrive_import::run(state, request).await },
            );
            Ok(())
        }
        ("gdrive", "export") => {
            let body: routes_transfers::ExportBody = serde_json::from_value(params)
                .map_err(|e| format!("stored gdrive export is not replayable: {e}"))?;
            let policy = match body.conflict.as_deref() {
                None => super::gdrive::transfer::ConflictPolicy::Skip,
                Some(value) => super::gdrive::transfer::ConflictPolicy::parse(value)
                    .ok_or_else(|| "stored conflict policy is not supported".to_string())?,
            };
            let request = gdrive_export::ExportRequest {
                branch_id,
                bucket: body.bucket,
                key: body.key,
                folder_id: body.folder_id.filter(|folder| !folder.trim().is_empty()),
                name: body.name,
                mime_type: body.mime_type,
                replace_remote_id: body.replace_remote_id,
                expected_version: body.expected_version,
                policy,
                job_id,
            };
            spawn(
                job_id,
                async move { gdrive_export::run(state, request).await },
            );
            Ok(())
        }
        ("onedrive", "import") => {
            let body: routes_onedrive::ImportBody = serde_json::from_value(params)
                .map_err(|e| format!("stored onedrive import is not replayable: {e}"))?;
            let request = onedrive_import::ImportRequest {
                branch_id,
                remote_id: body.remote_id,
                destination_bucket: body.destination_bucket,
                destination_prefix: body.destination_prefix.unwrap_or_default(),
                job_id,
            };
            spawn(
                job_id,
                async move { onedrive_import::run(state, request).await },
            );
            Ok(())
        }
        ("onedrive", "export") => {
            let body: routes_onedrive::ExportBody = serde_json::from_value(params)
                .map_err(|e| format!("stored onedrive export is not replayable: {e}"))?;
            let policy = match body.conflict.as_deref() {
                None => super::gdrive::transfer::ConflictPolicy::Skip,
                Some(value) => super::gdrive::transfer::ConflictPolicy::parse(value)
                    .ok_or_else(|| "stored conflict policy is not supported".to_string())?,
            };
            let request = onedrive_export::ExportRequest {
                branch_id,
                bucket: body.bucket,
                key: body.key,
                folder_id: body.folder_id.filter(|folder| !folder.trim().is_empty()),
                name: body.name,
                mime_type: body.mime_type,
                replace_remote_id: body.replace_remote_id,
                expected_version: body.expected_version,
                policy,
                job_id,
            };
            spawn(
                job_id,
                async move { onedrive_export::run(state, request).await },
            );
            Ok(())
        }
        (provider, _) => Err(format!(
            "scheduling and replay are not available for {provider} jobs"
        )),
    }
}

/// Mark a stored job as a new attempt and start its runner.
pub fn replay(state: Arc<AppState>, job: &transfer_store::TransferJob) -> Result<(), String> {
    if is_active(job.id) {
        return Ok(());
    }
    {
        let mut conn = db::conn(&state.conn)?;
        transfer_store::begin_attempt(&mut conn, job.id)?;
    }
    spawn_stored_job(state, job)
}

/// Background schedule/retry loop. Started once at boot next to the file
/// mirror scheduler.
pub fn spawn_scheduler(state: Arc<AppState>) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        loop {
            run_tick(&state).await;
            tokio::time::sleep(std::time::Duration::from_secs(TICK_SECONDS)).await;
        }
    });
}

/// One scheduler pass: fire due templates and retry due failures.
pub async fn run_tick(state: &Arc<AppState>) {
    let due = match db::conn(&state.conn)
        .and_then(|mut conn| transfer_store::list_due(&mut conn, Utc::now(), DUE_LIMIT))
    {
        Ok(jobs) => jobs,
        Err(error) => {
            log::warn!("transfer scheduler: could not list due jobs: {error}");
            return;
        }
    };
    for job in due {
        if job.status == "scheduled" {
            fire_template(state, &job).await;
        } else if !job.dead_letter {
            if let Err(error) = replay(state.clone(), &job) {
                log::warn!("transfer scheduler: retry {} failed: {error}", job.id);
                if let Ok(mut conn) = db::conn(&state.conn) {
                    let _ = transfer_store::set_next_run(&mut conn, job.id, None);
                }
            }
        }
    }
}

async fn fire_template(state: &Arc<AppState>, job: &transfer_store::TransferJob) {
    let schedule = match job.schedule.as_deref().map(Schedule::parse) {
        Some(Ok(schedule)) => schedule,
        Some(Err(error)) => {
            log::warn!(
                "transfer scheduler: job {} has an invalid schedule: {error}",
                job.id
            );
            return;
        }
        None => return,
    };
    let now = Utc::now();
    let next = schedule.next_after(now);
    let (run_id, params) = match db::conn(&state.conn) {
        Ok(mut conn) => match transfer_store::clone_scheduled_run(&mut conn, job) {
            Ok(run_id) => {
                let params = job.params.clone();
                let _ = transfer_store::set_next_run(&mut conn, job.id, next);
                if next.is_none() {
                    let _ = transfer_store::set_control(
                        &mut conn,
                        job.branch_id,
                        job.id,
                        &["scheduled"],
                        "completed",
                        None,
                    );
                }
                (run_id, params)
            }
            Err(error) => {
                log::warn!("transfer scheduler: clone {} failed: {error}", job.id);
                return;
            }
        },
        Err(error) => {
            log::warn!("transfer scheduler: database unavailable: {error}");
            return;
        }
    };
    let mut run = job.clone();
    run.id = run_id;
    run.params = params;
    run.status = "running".to_string();
    run.attempts = 1;
    if let Err(error) = spawn_stored_job(state.clone(), &run) {
        log::warn!("transfer scheduler: run {run_id} could not start: {error}");
        if let Ok(mut conn) = db::conn(&state.conn) {
            let _ = transfer_store::finish_job(
                &mut conn,
                run_id,
                "failed",
                Some(("invalid_request", "the scheduled job is not replayable")),
                None,
                &Value::Array(Vec::new()),
            );
        }
    }
}

#[cfg(test)]
#[path = "transfer_control_tests.rs"]
mod transfer_control_tests;
