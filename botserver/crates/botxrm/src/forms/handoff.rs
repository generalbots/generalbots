//! Human handoff: create a fill run, a `human_review` task and a Browser deep
//! link. A visible Browser tab is created by the UI through the existing
//! `POST /api/browser/session {headless:false,url}` API; its id is stored here
//! and in the task. Nothing is ever submitted automatically.

use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::schema::xrm_form_fill_runs;

use super::tasks::{self, TaskInput, XrmTask};

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = xrm_form_fill_runs)]
pub struct XrmFormFillRun {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub task_id: Option<Uuid>,
    pub programme_form_id: Option<Uuid>,
    pub browser_session_id: Option<String>,
    pub url: String,
    pub status: String,
    #[serde(skip_serializing)]
    pub handoff_reason: Option<String>,
    pub field_map: serde_json::Value,
    pub missing_facts: serde_json::Value,
    pub evidence: serde_json::Value,
    #[serde(skip_serializing)]
    pub screenshot: Option<Vec<u8>>,
    pub screenshot_url: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct HandoffInput {
    pub programme_form_id: Option<Uuid>,
    pub browser_session_id: Option<String>,
    pub url: String,
    pub vendor: String,
    pub fingerprint: String,
    pub field_map: serde_json::Value,
    pub missing_facts: Vec<String>,
    pub reason: Option<String>,
    pub evidence: Option<serde_json::Value>,
    pub requires_human: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffResult {
    pub run_id: Uuid,
    pub task_id: Uuid,
    pub status: String,
    pub browser_url: String,
    pub task: XrmTask,
    pub run: XrmFormFillRun,
}

fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn host_of(url: &str) -> String {
    let without_scheme = url.split("://").nth(1).unwrap_or(url);
    without_scheme.split('/').next().unwrap_or(url).to_string()
}

fn title_for(url: &str) -> String {
    let host = host_of(url);
    let title = format!("Apply: {host}");
    if title.chars().count() > 120 {
        title.chars().take(120).collect()
    } else {
        title
    }
}

fn task_key(fingerprint: &str, run_id: Uuid) -> String {
    if fingerprint.trim().is_empty() {
        format!("form:{run_id}")
    } else {
        format!("form:{}", fingerprint.trim())
    }
}

/// Deep link to the Browser app. The UI opens a visible tab and focuses it.
pub fn browser_link(session_id: Option<&str>, url: &str) -> String {
    match session_id.filter(|value| !value.trim().is_empty()) {
        Some(session_id) => format!(
            "/suite/browser/browser.html?session_id={}&url={}",
            encode_component(session_id),
            encode_component(url)
        ),
        None => format!("/suite/browser/browser.html?url={}", encode_component(url)),
    }
}

pub fn status_for(missing_facts: &[String], requires_human: bool) -> &'static str {
    if !missing_facts.is_empty() || requires_human {
        "blocked"
    } else {
        "handoff"
    }
}

/// Create the run + human task + Browser link.
pub fn prepare(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: HandoffInput,
) -> QueryResult<HandoffResult> {
    let run_id = Uuid::new_v4();
    let now = chrono::Utc::now();
    let reason = input
        .reason
        .clone()
        .or_else(|| {
            if input.missing_facts.is_empty() {
                None
            } else {
                Some(format!("missing facts: {}", input.missing_facts.join(", ")))
            }
        })
        .unwrap_or_else(|| "human confirmation required".to_string());
    let status = status_for(&input.missing_facts, input.requires_human).to_string();
    let key = task_key(&input.fingerprint, run_id);

    let payload = serde_json::json!({
        "url": input.url.clone(),
        "vendor": input.vendor.clone(),
        "fingerprint": input.fingerprint.clone(),
        "run_id": run_id,
        "field_map": input.field_map.clone(),
        "missing_facts": input.missing_facts.clone(),
        "browser_session_id": input.browser_session_id.clone(),
    });
    let mut evidence = serde_json::json!({
        "url": input.url.clone(),
        "vendor": input.vendor.clone(),
        "fingerprint": input.fingerprint.clone(),
        "handoff_reason": reason.clone(),
        "missing_facts": input.missing_facts.clone(),
    });
    if let (Value::Object(base), Some(Value::Object(extra))) =
        (&mut evidence, input.evidence.as_ref())
    {
        for (key, value) in extra {
            base.insert(key.clone(), value.clone());
        }
    }

    let mut task_input = TaskInput::new(key, "human_review", title_for(&input.url));
    task_input.lane = Some("programme".to_string());
    task_input.priority = 10;
    task_input.status = if status == "blocked" {
        "blocked".to_string()
    } else {
        "open".to_string()
    };
    task_input.blocker = if input.missing_facts.is_empty() {
        None
    } else {
        Some(input.missing_facts.join("; "))
    };
    task_input.reason = Some(reason.clone());
    task_input.payload = payload;
    task_input.evidence = evidence.clone();
    task_input.form_id = input.programme_form_id;
    task_input.browser_session_id = input.browser_session_id.clone();
    let task = tasks::create(conn, org_id, branch_id, task_input)?;

    let run = XrmFormFillRun {
        id: run_id,
        org_id,
        branch_id,
        task_id: Some(task.id),
        programme_form_id: input.programme_form_id,
        browser_session_id: input.browser_session_id.clone(),
        url: input.url.clone(),
        status,
        handoff_reason: Some(reason),
        field_map: input.field_map.clone(),
        missing_facts: serde_json::json!(input.missing_facts.clone()),
        evidence: evidence.clone(),
        screenshot: None,
        screenshot_url: evidence
            .get("screenshot_url")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        created_at: now,
    };
    diesel::insert_into(xrm_form_fill_runs::table)
        .values(&run)
        .execute(conn)?;

    Ok(HandoffResult {
        run_id,
        task_id: task.id,
        status: run.status.clone(),
        browser_url: browser_link(input.browser_session_id.as_deref(), &input.url),
        task,
        run,
    })
}
