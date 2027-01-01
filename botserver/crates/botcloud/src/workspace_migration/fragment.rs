//! HTMX fragments for the Cloud workspace migration screen (#4237).
//!
//! The fragments call the same org/workspace-scoped API action path as the
//! JSON routes, so approvals, rehearsal, copy, verification, cutover, pause,
//! resume and rollback controls cannot bypass authorization or the state
//! machine. All user-facing labels carry `data-i18n` keys.

use super::api;
use super::api::MigrationActionBody;
use super::engine::WorkspaceMigrationJob;
use super::model::*;
use crate::bot_create::render::escape_html;
use crate::SaasService;
use axum::extract::{Form, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use uuid::Uuid;

fn html(status: StatusCode, body: String) -> Response {
    let mut response = (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response();
    *response.status_mut() = status;
    response
}

fn form_bool(form: &HashMap<String, String>, key: &str) -> bool {
    matches!(
        form.get(key).map(|value| value.trim().to_ascii_lowercase()),
        Some(value) if matches!(value.as_str(), "1" | "true" | "on" | "yes")
    )
}

fn parse_enum<T: DeserializeOwned>(raw: Option<&String>) -> Option<T> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    serde_json::from_value::<T>(Value::String(text.to_string())).ok()
}

fn phase_label(phase: MigrationPhase) -> (&'static str, &'static str) {
    match phase {
        MigrationPhase::Draft => ("cloud-migrations-phase-draft", "Draft review"),
        MigrationPhase::Approved => ("cloud-migrations-phase-approved", "Approved"),
        MigrationPhase::Rehearsing => ("cloud-migrations-phase-rehearsing", "Rehearsing restore"),
        MigrationPhase::RehearsalFailed => (
            "cloud-migrations-phase-rehearsal-failed",
            "Rehearsal failed — source still live",
        ),
        MigrationPhase::Rehearsed => ("cloud-migrations-phase-rehearsed", "Restore rehearsed"),
        MigrationPhase::ReadyForCutover => (
            "cloud-migrations-phase-ready",
            "Ready for cutover",
        ),
        MigrationPhase::CutoverLive => ("cloud-migrations-phase-live", "Cutover live"),
        MigrationPhase::Accepted => ("cloud-migrations-phase-accepted", "Accepted"),
        MigrationPhase::RolledBack => ("cloud-migrations-phase-rolled-back", "Rolled back"),
        MigrationPhase::Decommissioned => (
            "cloud-migrations-phase-decommissioned",
            "Source decommissioned",
        ),
    }
}

fn action_form(
    org_id: Uuid,
    workspace_id: Uuid,
    job_id: Uuid,
    action: &str,
    label_key: &str,
    label: &str,
    extra: &str,
) -> String {
    format!(
        "<form class=\"migration-action\" hx-post=\"/cloud/partials/migrations/action\" \
         hx-target=\"#migration-status\" hx-swap=\"innerHTML\">\
         <input type=\"hidden\" name=\"org_id\" value=\"{org_id}\">\
         <input type=\"hidden\" name=\"workspace_id\" value=\"{workspace_id}\">\
         <input type=\"hidden\" name=\"job_id\" value=\"{job_id}\">\
         <input type=\"hidden\" name=\"action\" value=\"{action}\">{extra}\
         <button type=\"submit\" data-i18n=\"{label_key}\">{label}</button></form>"
    )
}

pub(super) fn render_status(job: &WorkspaceMigrationJob, notice: Option<(bool, String)>) -> String {
    let progress = job.progress();
    let (phase_key, phase_fallback) = phase_label(job.phase);
    let org_id = job.source.org_id;
    let workspace_id = job.source.workspace_id;
    let job_id = job.id;
    let notice_html = match notice {
        Some((ok, message)) => format!(
            "<p class=\"migration-result\" role=\"status\" aria-live=\"polite\" data-ok=\"{ok}\">{}</p>",
            escape_html(&message)
        ),
        None => "<p class=\"migration-result\" role=\"status\" aria-live=\"polite\"></p>".to_string(),
    };
    let counts = job
        .manifest
        .items
        .len();
    let approvals: String = if job.approvals.is_empty() {
        "<li data-i18n=\"cloud-migrations-no-approvals\">No approvals recorded yet.</li>".to_string()
    } else {
        job.approvals
            .iter()
            .map(|approval| {
                format!(
                    "<li>{} — {} ({})</li>",
                    escape_html(approval.kind.as_str()),
                    escape_html(match approval.decision {
                        ApprovalDecision::Approved => "approved",
                        ApprovalDecision::Rejected => "rejected",
                    }),
                    escape_html(&approval.target_revision.chars().take(12).collect::<String>())
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };
    let checks: String = job
        .review
        .preflight
        .checks
        .iter()
        .map(|check| {
            format!(
                "<li data-check-state=\"{}\" data-check-id=\"{}\">{}: {}</li>",
                if check.state == CheckState::Ready { "ready" } else { "blocked" },
                escape_html(&check.id),
                escape_html(&check.id),
                escape_html(&check.evidence)
            )
        })
        .collect::<Vec<_>>()
        .join("");

    let mut controls = Vec::new();
    controls.push(format!(
        "<button type=\"button\" hx-get=\"/cloud/partials/migrations/status/{org_id}/{workspace_id}/{job_id}\" \
         hx-target=\"#migration-status\" hx-swap=\"innerHTML\" data-i18n=\"cloud-migrations-refresh\">Refresh status</button>"
    ));
    if job.paused {
        controls.push(action_form(org_id, workspace_id, job_id, "resume", "cloud-migrations-resume", "Resume", ""));
    } else {
        controls.push(action_form(org_id, workspace_id, job_id, "pause", "cloud-migrations-pause", "Pause", ""));
    }
    if matches!(job.phase, MigrationPhase::Draft | MigrationPhase::Approved) {
        controls.push(action_form(org_id, workspace_id, job_id, "approve", "cloud-migrations-approve", "Approve plan",
            "<label><span data-i18n=\"cloud-migrations-approval-kind\">Approval</span>\
             <select name=\"approval_kind\"><option value=\"customer_owner\">customer_owner</option>\
             <option value=\"seller_transfer\">seller_transfer</option><option value=\"cutover\">cutover</option>\
             <option value=\"rollback\">rollback</option><option value=\"decommission\">decommission</option></select></label>\
             <input name=\"note\" type=\"text\" aria-label=\"Approval note\" data-i18n-aria-label=\"cloud-migrations-note\" placeholder=\"Approval note\" data-i18n-placeholder=\"cloud-migrations-note\">"));
    }
    if matches!(job.phase, MigrationPhase::Approved | MigrationPhase::Draft) {
        controls.push(action_form(org_id, workspace_id, job_id, "backup", "cloud-migrations-backup", "Create server backup", ""));
        controls.push(action_form(org_id, workspace_id, job_id, "revise_manifest", "cloud-migrations-refresh-inventory", "Refresh inventory", ""));
    }
    if matches!(
        job.phase,
        MigrationPhase::Approved
            | MigrationPhase::Rehearsing
            | MigrationPhase::RehearsalFailed
            | MigrationPhase::Rehearsed
    ) {
        controls.push(action_form(org_id, workspace_id, job_id, "rehearse", "cloud-migrations-rehearse", "Rehearse restore", ""));
    }
    if matches!(job.phase, MigrationPhase::Rehearsed | MigrationPhase::ReadyForCutover) {
        controls.push(action_form(org_id, workspace_id, job_id, "copy_snapshot", "cloud-migrations-copy-snapshot", "Copy snapshot", ""));
        controls.push(action_form(org_id, workspace_id, job_id, "copy_delta", "cloud-migrations-copy-delta", "Copy delta", ""));
        let verify_extra = [
            ("access_checks_passed", "access checks"),
            ("permissions_verified", "permissions"),
            ("routes_checked", "routes"),
            ("dns_ready", "DNS"),
            ("links_rewritten", "links rewritten"),
            ("integrations_rebound", "integrations rebound"),
            ("worker_ownership_moved", "worker ownership moved"),
            ("synthetic_bot_ok", "synthetic bot checked"),
            ("duplicate_jobs_disabled", "duplicate jobs disabled"),
        ]
        .iter()
        .map(|(name, label)| {
            format!(
                "<label><input type=\"checkbox\" name=\"{name}\" value=\"true\"><span>{label}</span></label>"
            )
        })
        .collect::<Vec<_>>()
        .join("");
        controls.push(action_form(org_id, workspace_id, job_id, "verify", "cloud-migrations-verify", "Verify destination", &verify_extra));
    }
    if job.phase == MigrationPhase::ReadyForCutover {
        controls.push(action_form(org_id, workspace_id, job_id, "freeze", "cloud-migrations-freeze", "Freeze source", ""));
        controls.push(action_form(org_id, workspace_id, job_id, "cutover", "cloud-migrations-cutover", "Switch cutover",
            "<label><input type=\"checkbox\" name=\"confirm_cutover\" value=\"true\" required><span data-i18n=\"cloud-migrations-confirm-cutover\">I confirm the approved cutover window is open</span></label>"));
    }
    if job.phase == MigrationPhase::CutoverLive {
        controls.push(action_form(org_id, workspace_id, job_id, "accept", "cloud-migrations-accept", "Accept cutover",
            "<label><input type=\"checkbox\" name=\"access_verified\" value=\"true\"><span data-i18n=\"cloud-migrations-access-verified\">Customer owner verified destination access</span></label>"));
        controls.push(action_form(org_id, workspace_id, job_id, "rollback_before_writes", "cloud-migrations-rollback-before", "Rollback routing",
            "<label><input type=\"checkbox\" name=\"routing_probe_ok\" value=\"true\"><span data-i18n=\"cloud-migrations-routing-probe\">Routing rollback probe passed</span></label>"));
    }
    if matches!(job.phase, MigrationPhase::CutoverLive | MigrationPhase::Accepted) {
        let disposition = "<label><span data-i18n=\"cloud-migrations-disposition\">Conflict disposition</span>\
            <select name=\"disposition\"><option value=\"keep_destination\">keep_destination</option>\
            <option value=\"restore_source\">restore_source</option><option value=\"archive_destination\">archive_destination</option></select></label>";
        controls.push(action_form(org_id, workspace_id, job_id, "rollback_after_writes", "cloud-migrations-rollback-after", "Rollback with data comparison", disposition));
        controls.push(action_form(org_id, workspace_id, job_id, "record_write", "cloud-migrations-record-write", "Record destination write", ""));
    }
    if job.phase == MigrationPhase::Accepted {
        controls.push(action_form(org_id, workspace_id, job_id, "decommission", "cloud-migrations-decommission", "Decommission source",
            "<label><input type=\"checkbox\" name=\"authorized\" value=\"true\"><span data-i18n=\"cloud-migrations-authorized\">I authorize source removal after retention</span></label>"));
    }

    let controls = controls.join("");
    format!(
        "<section class=\"cloud-migrations-status\" data-migration-status data-phase=\"{phase}\" data-paused=\"{paused}\" \
         data-active-writer=\"{writer}\" aria-labelledby=\"migration-status-title\">\
         <header class=\"cloud-migrations-status-head\">\
         <h3 id=\"migration-status-title\" data-i18n=\"cloud-migrations-status-title\">Migration status</h3>\
         <span class=\"migration-phase\" data-i18n=\"{phase_key}\">{phase_fallback}</span></header>\
         {notice_html}\
         <dl class=\"migration-summary\">\
         <div><dt data-i18n=\"cloud-migrations-plan-revision\">Plan revision</dt><dd>{revision}</dd></div>\
         <div><dt data-i18n=\"cloud-migrations-manifest\">Manifest digest</dt><dd class=\"migration-digest\">{manifest}</dd></div>\
         <div><dt data-i18n=\"cloud-migrations-items\">Inventory items</dt><dd>{counts}</dd></div>\
         <div><dt data-i18n=\"cloud-migrations-active-writer\">Active writer</dt><dd>{writer}</dd></div>\
         <div><dt data-i18n=\"cloud-migrations-stage\">Stage</dt><dd>{stage}</dd></div>\
         <div><dt data-i18n=\"cloud-migrations-paused\">Paused</dt><dd>{paused}</dd></div>\
         </dl>\
         <h4 data-i18n=\"cloud-migrations-preflight\">Preflight checks</h4>\
         <ul class=\"migration-checks\">{checks}</ul>\
         <h4 data-i18n=\"cloud-migrations-approvals\">Approvals</h4>\
         <ul class=\"migration-approvals\">{approvals}</ul>\
         <div class=\"migration-controls\" role=\"group\" aria-label=\"Migration controls\" \
              data-i18n-aria-label=\"cloud-migrations-controls\">{controls}</div>\
         </section>",
        phase = escape_html(job.phase_name()),
        paused = job.paused,
        writer = escape_html(writer_name(job.active_writer)),
        revision = escape_html(&job.review.plan_revision),
        manifest = escape_html(&job.manifest.sha256),
        stage = escape_html(&progress.stage),
    )
}

fn writer_name(writer: ActiveWriter) -> &'static str {
    match writer {
        ActiveWriter::Source => "source",
        ActiveWriter::SourceFrozen => "source_frozen",
        ActiveWriter::Destination => "destination",
    }
}

/// `GET /cloud/partials/migrations/status/:org_id/:workspace_id/:job_id`
pub(crate) async fn migration_status_fragment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id, job_id)): Path<(Uuid, Uuid, Uuid)>,
) -> Response {
    match api::load_migration_for_request(&service, &headers, org_id, workspace_id, job_id) {
        Ok(job) => html(StatusCode::OK, render_status(&job, None)),
        Err((status, Json(value))) => html(
            status,
            format!(
                "<p role=\"alert\" class=\"migration-error\">{}</p>",
                escape_html(value.get("detail").and_then(Value::as_str).unwrap_or("Migration unavailable"))
            ),
        ),
    }
}

/// `GET /cloud/partials/migrations/list/:org_id/:workspace_id`
pub(crate) async fn migration_list_fragment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id)): Path<(Uuid, Uuid)>,
) -> Response {
    match api::list_migration_jobs_for_request(&service, &headers, org_id, workspace_id) {
        Ok(jobs) => {
            if jobs.is_empty() {
                return html(
                    StatusCode::OK,
                    "<p class=\"migration-empty\" role=\"status\" aria-live=\"polite\" data-i18n=\"cloud-migrations-none\">No migration plans in this workspace yet.</p>".to_string(),
                );
            }
            let items = jobs
                .into_iter()
                .map(|job| {
                    let id = job.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                    let phase = job.get("phase").and_then(Value::as_str).unwrap_or("draft").to_string();
                    format!(
                        "<li><button type=\"button\" class=\"migration-job-link\" \
                         hx-get=\"/cloud/partials/migrations/status/{org_id}/{workspace_id}/{id}\" \
                         hx-target=\"#migration-status\" hx-swap=\"innerHTML\">{id} — {phase}</button></li>",
                        id = escape_html(&id),
                        phase = escape_html(&phase),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            html(
                StatusCode::OK,
                format!("<ul class=\"migration-job-list\">{items}</ul>"),
            )
        }
        Err((status, Json(value))) => html(
            status,
            format!(
                "<p role=\"alert\" class=\"migration-error\">{}</p>",
                escape_html(value.get("detail").and_then(Value::as_str).unwrap_or("Migration list unavailable"))
            ),
        ),
    }
}

/// `POST /cloud/partials/migrations/action` — HTMX form adapter for the same
/// migration action path used by the JSON API.
pub(crate) async fn migration_action_fragment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let Some(org_id) = form.get("org_id").and_then(|value| Uuid::parse_str(value.trim()).ok()) else {
        return html(StatusCode::BAD_REQUEST, "<p role=\"alert\">Organization is required.</p>".to_string());
    };
    let Some(workspace_id) = form.get("workspace_id").and_then(|value| Uuid::parse_str(value.trim()).ok()) else {
        return html(StatusCode::BAD_REQUEST, "<p role=\"alert\">Workspace is required.</p>".to_string());
    };
    let Some(job_id) = form.get("job_id").and_then(|value| Uuid::parse_str(value.trim()).ok()) else {
        return html(StatusCode::BAD_REQUEST, "<p role=\"alert\">Migration job is required.</p>".to_string());
    };
    let action = form.get("action").cloned().unwrap_or_default();
    let mut checks = None;
    if action == "verify" {
        checks = Some(CutoverChecks {
            critical_counts: BTreeMap::new(),
            content_hashes: BTreeMap::new(),
            access_checks_passed: form_bool(&form, "access_checks_passed"),
            permissions_verified: form_bool(&form, "permissions_verified"),
            routes_checked: form_bool(&form, "routes_checked"),
            dns_ready: form_bool(&form, "dns_ready"),
            links_rewritten: form_bool(&form, "links_rewritten"),
            integrations_rebound: form_bool(&form, "integrations_rebound"),
            worker_ownership_moved: form_bool(&form, "worker_ownership_moved"),
            synthetic_bot_ok: form_bool(&form, "synthetic_bot_ok"),
            duplicate_jobs_disabled: form_bool(&form, "duplicate_jobs_disabled"),
        });
    }
    let mut comparison = None;
    if action == "rollback_after_writes" {
        if let Ok(job) = api::load_migration_for_request(&service, &headers, org_id, workspace_id, job_id) {
            let mut dispositions = BTreeMap::new();
            if let Some(disposition) = parse_enum::<ConflictDisposition>(form.get("disposition")) {
                if let Ok(mut computed) = super::transfer::comparison_from_ledgers(
                    service.pool(),
                    &job,
                    &BTreeMap::new(),
                    chrono::Utc::now(),
                ) {
                    for conflict in &mut computed.conflicts {
                        conflict.disposition = Some(disposition);
                        dispositions.insert(conflict.key.clone(), disposition);
                    }
                    comparison = Some(computed);
                }
            }
        }
    }
    let body = MigrationActionBody {
        action: action.clone(),
        approver_role: None,
        approval_kind: parse_enum::<ApprovalKind>(form.get("approval_kind")),
        target_revision: form
            .get("target_revision")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        decision: parse_enum::<ApprovalDecision>(form.get("decision")),
        note: form.get("note").cloned(),
        now: None,
        window: None,
        backup: None,
        restored_manifest_sha: None,
        destination_hashes: None,
        checks,
        routing_probe_ok: form_bool(&form, "routing_probe_ok").then_some(true),
        write: None,
        comparison,
        access_verified: form_bool(&form, "access_verified").then_some(true),
        authorized: form_bool(&form, "authorized").then_some(true),
        manifest: None,
    };
    let outcome = api::apply_migration_action(&service, &headers, org_id, workspace_id, job_id, body);
    let notice = match &outcome {
        Ok(value) => {
            let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(true);
            let message = if ok {
                format!("{action} completed")
            } else {
                value
                    .get("refusal")
                    .and_then(|refusal| refusal.get("code"))
                    .and_then(Value::as_str)
                    .unwrap_or("refused")
                    .to_string()
            };
            (ok, message)
        }
        Err((_, Json(value))) => (
            false,
            value
                .get("detail")
                .or_else(|| value.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("action refused")
                .to_string(),
        ),
    };
    match api::load_migration_for_request(&service, &headers, org_id, workspace_id, job_id) {
        Ok(job) => html(StatusCode::OK, render_status(&job, Some(notice))),
        Err(_) => html(
            StatusCode::OK,
            format!(
                "<p role=\"status\" aria-live=\"polite\" class=\"migration-result\" data-ok=\"{}\">{}</p>",
                notice.0,
                escape_html(&notice.1)
            ),
        ),
    }
}

impl WorkspaceMigrationJob {
    fn phase_name(&self) -> &'static str {
        match self.phase {
            MigrationPhase::Draft => "draft",
            MigrationPhase::Approved => "approved",
            MigrationPhase::Rehearsing => "rehearsing",
            MigrationPhase::RehearsalFailed => "rehearsal_failed",
            MigrationPhase::Rehearsed => "rehearsed",
            MigrationPhase::ReadyForCutover => "ready_for_cutover",
            MigrationPhase::CutoverLive => "cutover_live",
            MigrationPhase::Accepted => "accepted",
            MigrationPhase::RolledBack => "rolled_back",
            MigrationPhase::Decommissioned => "decommissioned",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_migration::tests_support::make_job;

    #[test]
    fn status_fragment_exposes_accessible_controls_and_localized_labels() {
        let job = make_job(Uuid::from_u128(13));
        let html = render_status(&job, None);
        assert!(html.contains("aria-live=\"polite\""));
        assert!(html.contains("data-i18n=\"cloud-migrations-status-title\""));
        assert!(html.contains("hx-post=\"/cloud/partials/migrations/action\""));
        assert!(html.contains("data-i18n=\"cloud-migrations-approve\""));
        assert!(html.contains("data-i18n=\"cloud-migrations-backup\""));
        assert!(html.contains("data-i18n=\"cloud-migrations-rehearse\""));
        assert!(html.contains("data-i18n=\"cloud-migrations-copy-snapshot\""));
    }

    #[test]
    fn form_booleans_are_strict() {
        let mut form = HashMap::new();
        form.insert("ok".to_string(), "true".to_string());
        form.insert("no".to_string(), "0".to_string());
        assert!(form_bool(&form, "ok"));
        assert!(!form_bool(&form, "no"));
        assert!(!form_bool(&form, "missing"));
    }
}
