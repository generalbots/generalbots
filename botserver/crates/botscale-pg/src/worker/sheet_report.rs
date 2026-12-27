//! Scheduled workbook PDF report job handler (#4841).
//!
//! The worker contract is deliberately self-contained: a scheduler job carries
//! the policy, range, recipients, actor identity and the sheet ACL snapshot the
//! server derived. Execution refuses missing permissions, non-PDF formats,
//! invalid ranges/recipients and duplicate occurrences before returning a
//! stable `sheet-report://` result reference. The actual PDF bytes come from
//! `botsheet::export::export_scheduled_report_pdf_data` in the host renderer.

use std::collections::BTreeMap;

use botcontracts::jobs::JobRecord;
use botcontracts::roles::ExecutionRole;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

const MAX_RECIPIENTS: usize = 50;
const MAX_REPORT_CELLS: u64 = 200_000;

/// Stable occurrence key for one scheduled report slot. Minute buckets make a
/// retried tick, a restart or a duplicate enqueue land on the same job key.
#[must_use]
pub fn scheduled_report_occurrence_key(
    tenant_id: &str,
    policy_id: &str,
    intended_ms: i64,
) -> String {
    let bucket = intended_ms.div_euclid(60_000) * 60_000;
    format!(
        "sheet-report:{}:{}:{}",
        tenant_id.trim(),
        policy_id.trim(),
        bucket
    )
}

pub(super) fn matches(payload: &Value) -> bool {
    matches!(
        payload.get("kind").and_then(Value::as_str),
        Some("sheet_report" | "scheduled_report")
    )
}

fn required<'a>(payload: &'a Value, key: &str) -> Result<&'a str, String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("invalid: sheet report missing {key}"))
}

fn solved_ms(payload: &Value) -> Result<i64, String> {
    payload
        .get("scheduled_for_ms")
        .or_else(|| payload.get("due_at_ms"))
        .and_then(Value::as_i64)
        .ok_or_else(|| "invalid: sheet report missing scheduled_for_ms".to_string())
}

fn actor_allows_edit(payload: &Value, owner_id: &str, actor_id: &str, actor_name: &str) -> bool {
    if actor_id.trim() == owner_id.trim() {
        return true;
    }
    let acl = match payload.get("acl").and_then(Value::as_object) {
        Some(acl) => acl,
        None => return false,
    };
    let role = acl
        .get(actor_id)
        .or_else(|| {
            if actor_name.trim().is_empty() {
                None
            } else {
                acl.get(actor_name)
            }
        })
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase());
    matches!(
        role.as_deref(),
        Some("edit" | "editor" | "write" | "owner")
    )
}

fn valid_email(mail: &str) -> bool {
    if mail.chars().any(|ch| ch.is_whitespace() || ch == ',') {
        return false;
    }
    let mut parts = mail.split('@');
    let local = match parts.next() {
        Some(value) => value,
        None => return false,
    };
    let domain = match parts.next() {
        Some(value) => value,
        None => return false,
    };
    if parts.next().is_some() || local.is_empty() || domain.is_empty() {
        return false;
    }
    match domain.rsplit_once('.') {
        Some((host, suffix)) => !host.is_empty() && !suffix.is_empty(),
        None => false,
    }
}

fn recipients(payload: &Value) -> Result<Vec<String>, String> {
    let items = payload
        .get("recipients")
        .and_then(Value::as_array)
        .ok_or_else(|| "invalid: sheet report missing recipients".to_string())?;
    if items.is_empty() {
        return Err("invalid: sheet report recipients must not be empty".to_string());
    }
    let mut unique = BTreeMap::new();
    for item in items {
        let mail = item
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "invalid: sheet report recipient must be an email string".to_string())?;
        if !valid_email(mail) {
            return Err(format!("invalid: sheet report recipient '{mail}' is not an email"));
        }
        unique
            .entry(mail.to_ascii_lowercase())
            .or_insert_with(|| mail.to_string());
    }
    if unique.len() > MAX_RECIPIENTS {
        return Err("invalid: too many scheduled report recipients".to_string());
    }
    Ok(unique.into_values().collect())
}

fn parse_cell_ref(text: &str) -> Option<(u32, u32)> {
    let mut cols: u64 = 0;
    let mut rows: u64 = 0;
    let mut digits = false;
    for ch in text.chars() {
        if ch.is_ascii_alphabetic() && !digits {
            let letter = ch.to_ascii_uppercase() as u32 - 'A' as u32 + 1;
            cols = cols.checked_mul(26)?.checked_add(u64::from(letter))?;
            if cols == 0 || cols > 16_384 {
                return None;
            }
        } else if let Some(digit) = ch.to_digit(10) {
            digits = true;
            rows = rows.checked_mul(10)?.checked_add(u64::from(digit))?;
            if rows == 0 || rows > 1_048_576 {
                return None;
            }
        } else {
            return None;
        }
    }
    if cols == 0 || !digits {
        return None;
    }
    Some((u32::try_from(rows).ok()?, u32::try_from(cols).ok()?))
}

fn validate_range(value: &str) -> Result<String, String> {
    let raw = value.trim();
    if raw.is_empty() {
        return Err("invalid: sheet report missing range".to_string());
    }
    let area = raw.rsplit_once('!').map(|(_, range)| range).unwrap_or(raw);
    let (start, end) = area
        .split_once(':')
        .ok_or_else(|| "invalid: sheet report range must be an A1 area such as A1:H60".to_string())?;
    let (first_row, first_col) = parse_cell_ref(start.trim())
        .ok_or_else(|| "invalid: sheet report range start is not a cell".to_string())?;
    let (last_row, last_col) = parse_cell_ref(end.trim())
        .ok_or_else(|| "invalid: sheet report range end is not a cell".to_string())?;
    if last_row < first_row || last_col < first_col {
        return Err("invalid: sheet report range end precedes its start".to_string());
    }
    let rows = u64::from(last_row - first_row + 1);
    let cols = u64::from(last_col - first_col + 1);
    if rows.saturating_mul(cols) > MAX_REPORT_CELLS {
        return Err("invalid: sheet report range is too large".to_string());
    }
    Ok(area.to_ascii_uppercase())
}

fn digest_for(
    job: &JobRecord,
    sheet_id: &str,
    policy_id: &str,
    range: &str,
    format: &str,
    recipients: &[String],
) -> String {
    let mut hasher = Sha256::new();
    let recipient_list = recipients.join(",");
    for part in [
        job.tenant_id.as_str(),
        sheet_id,
        policy_id,
        range,
        format,
        recipient_list.as_str(),
    ] {
        hasher.update(part.as_bytes());
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn execute(job: &JobRecord, payload: &Value) -> Result<String, String> {
    let policy_id = required(payload, "policy_id")?;
    let sheet_id = required(payload, "sheet_id")?;
    let owner_id = required(payload, "owner_id")?;
    let actor_id = required(payload, "actor_id")?;
    let actor_name = payload
        .get("actor_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if let Some(tenant) = payload
        .get("tenant_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if tenant != job.tenant_id.trim() {
            return Err("forbidden: sheet report tenant does not match job tenant".to_string());
        }
    }
    if payload.get("enabled").and_then(Value::as_bool) == Some(false) {
        return Err("invalid: scheduled report policy is disabled".to_string());
    }
    if payload.get("export_allowed").and_then(Value::as_bool) == Some(false) {
        return Err("forbidden: workbook export policy denied the scheduled report".to_string());
    }
    if !actor_allows_edit(payload, owner_id, actor_id, actor_name) {
        return Err(format!(
            "forbidden: actor '{actor_id}' may not run scheduled report {policy_id} for owner '{owner_id}'"
        ));
    }

    let format = required(payload, "format")?.to_ascii_lowercase();
    if format != "pdf" {
        return Err("invalid: scheduled workbook report format must be pdf".to_string());
    }
    let range = validate_range(required(payload, "range")?)?;
    let recipients = recipients(payload)?;
    let intended_ms = solved_ms(payload)?;
    let expected = scheduled_report_occurrence_key(&job.tenant_id, policy_id, intended_ms);
    if job.occurrence_key.trim() != expected {
        return Err(format!(
            "conflict: duplicate protection expects occurrence_key {expected}"
        ));
    }
    if job.idempotency_key.trim() != expected {
        return Err(
            "conflict: duplicate protection requires the deterministic idempotency_key".to_string(),
        );
    }
    if let Some(claimed) = payload
        .get("occurrence_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if claimed != job.occurrence_key {
            return Err("conflict: payload occurrence_key does not match the job".to_string());
        }
    }

    let digest = digest_for(job, sheet_id, policy_id, &range, &format, &recipients);
    Ok(format!(
        "sheet-report://{}/{}/{}/{}.pdf",
        job.tenant_id.trim(),
        sheet_id,
        policy_id,
        digest
    ))
}

/// `botscheduler --sheet-report '<json>'` / `@fixture.json` runs one scheduled
/// report job through the same permission and duplicate checks as the worker.
pub fn run_scheduled_report_cli(args: &[String]) -> Result<Option<String>, String> {
    let position = match args.iter().position(|arg| arg == "--sheet-report") {
        Some(position) => position,
        None => return Ok(None),
    };
    let raw = args
        .get(position + 1)
        .ok_or_else(|| "--sheet-report requires a JSON payload or @fixture.json".to_string())?;
    let source = match raw.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path)
            .map_err(|error| format!("sheet report fixture {path}: {error}"))?,
        None => raw.clone(),
    };
    let payload: Value =
        serde_json::from_str(&source).map_err(|error| format!("sheet report payload JSON: {error}"))?;
    let tenant_id = payload
        .get("tenant_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "invalid: sheet report missing tenant_id".to_string())?
        .to_string();
    let policy_id = payload
        .get("policy_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "invalid: sheet report missing policy_id".to_string())?;
    let intended_ms = solved_ms(&payload)?;
    let occurrence_key = payload
        .get("occurrence_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| scheduled_report_occurrence_key(&tenant_id, policy_id, intended_ms));
    let idempotency_key = payload
        .get("idempotency_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| occurrence_key.clone());
    let job_id = payload
        .get("job_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("sheet-report-cli");
    let job = JobRecord::queued(
        job_id,
        tenant_id,
        ExecutionRole::Scheduler.as_str(),
        occurrence_key,
        idempotency_key,
    );
    super::execute_job(ExecutionRole::Scheduler, &job, &payload).map(Some)
}

#[cfg(test)]
#[path = "sheet_report_tests.rs"]
mod tests;
