//! Planning and XRM row builders for the #4541 historical importer. Every
//! builder is pure so idempotency, metadata and timeline shape are testable
//! without a database.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};
use std::collections::HashSet;
use uuid::Uuid;

use super::{
    clean_text, deterministic_uuid, is_confidential, normalize_kind, normalize_path,
    path_parts, path_is_safe, path_key, truncate_chars, valid_year,
    HistoricalImportReport, HistoricalImportRequest, Plan, ScopeContext, IMPORT_SOURCE,
    MAX_FILES,
};
use crate::content_meta::XrmLink;
use crate::models::{XrmAccount, XrmActivity, XrmDeal};

pub(super) struct AttachmentInsert {
    pub(super) id: Uuid,
    pub(super) opportunity_id: Uuid,
    pub(super) branch_id: Uuid,
    pub(super) name: String,
    pub(super) bucket: String,
    pub(super) object_key: String,
    pub(super) mime: String,
    pub(super) size: i64,
    pub(super) uploaded_by: String,
}

pub(super) fn build_plans(
    branch_id: Uuid,
    request: &HistoricalImportRequest,
) -> (HistoricalImportReport, Vec<Plan>) {
    let mut report = HistoricalImportReport {
        mode: request.mode,
        ..Default::default()
    };
    report.scanned = request.files.len();
    let mut seen = HashSet::new();
    // A later duplicate can carry a stricter classification. Inspect all
    // copies before deciding whether a path can enter the shared timeline.
    let restricted: HashSet<_> = request.files.iter().take(MAX_FILES)
        .filter(|file| is_confidential(file))
        .map(|file| normalize_path(&file.path))
        .collect();
    let mut plans = Vec::new();
    for document in request.files.iter().take(MAX_FILES) {
        let path = normalize_path(&document.path);
        if path.is_empty() || !path_is_safe(&path) {
            report.unmatched.push(document.path.clone());
            continue;
        }
        if !seen.insert(path.clone()) {
            report.duplicates.push(path);
            continue;
        }
        let Some((path_account, path_year, path_kind)) = path_parts(&path) else {
            report.unmatched.push(path);
            continue;
        };
        let account_raw =
            clean_text(document.client.as_deref()).unwrap_or(path_account);
        let account = truncate_chars(&account_raw, 255);
        if account.is_empty() {
            report.unmatched.push(path);
            continue;
        }
        let kind = document
            .kind
            .as_deref()
            .and_then(normalize_kind)
            .unwrap_or(path_kind);
        let year = document
            .year
            .filter(|value| valid_year(*value))
            .or(path_year);
        let confidential = restricted.contains(&path);
        if confidential {
            report.sensitive.push(path.clone());
            // Drive retains the original ACL. There is no equivalent
            // document-level ACL on shared XRM activities.
            continue;
        }
        plans.push(Plan {
            document: document.clone(),
            key: path_key(branch_id, &path),
            path,
            account,
            year,
            kind,
            confidential,
        });
        report.planned += 1;
    }
    if request.files.len() > MAX_FILES {
        report
            .errors
            .push(format!("file inventory exceeds {MAX_FILES} items"));
    }
    if matches!(request.mode, super::ImportMode::DryRun) {
        report.proposals = plans.iter().map(|item| super::ProposedRecord {
            path: item.path.clone(),
            account: item.account.clone(),
            deal: deal_title(item),
            needs_review: needs_review(item),
        }).collect();
    }
    (report, plans)
}

fn needs_review(plan: &Plan) -> bool {
    plan.document.date.is_none() || finite_amount(plan.document.amount).is_none()
}

fn deal_title(plan: &Plan) -> String {
    let year = plan.year.map(|value| value.to_string()).unwrap_or_default();
    truncate_chars(format!("{} — {} {}", plan.account, plan.kind, year).trim_end(), 100)
}

pub(super) fn historical_timestamp(date: Option<NaiveDate>) -> Option<DateTime<Utc>> {
    date.and_then(|value| value.and_hms_opt(0, 0, 0))
        .map(|naive| naive.and_utc())
}

pub(super) fn deal_state(status: Option<&str>) -> (&'static str, Option<bool>) {
    let normalized = status
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match normalized.as_str() {
        "won" | "signed" | "accepted" | "approved" | "closed_won" | "closed-won" => {
            ("won", Some(true))
        }
        "lost" | "declined" | "rejected" | "closed_lost" | "closed-lost" => {
            ("lost", Some(false))
        }
        _ => ("proposal", None),
    }
}

pub(super) fn finite_amount(amount: Option<f64>) -> Option<f64> {
    amount.filter(|value| value.is_finite())
}

pub(super) fn clean_currency(currency: Option<&str>) -> Option<String> {
    clean_text(currency).map(|value| truncate_chars(&value.to_ascii_uppercase(), 10))
}

pub(super) fn build_metadata(plan: &Plan, bucket: &str) -> Value {
    json!({
        "historical_import": true,
        "historical_import_key": plan.key,
        "original_path": plan.document.path,
        "archive_bucket": bucket,
        "archive_path": plan.path,
        "client": plan.account,
        "year": plan.year,
        "document_kind": plan.kind,
        "mime": plan.document.mime.as_deref(),
        "size": plan.document.size,
        "author": plan.document.author.as_deref(),
        "date": plan.document.date,
        "version": plan.document.version.as_deref(),
        "confidentiality": plan.document.confidentiality.as_deref(),
        "confidential": plan.confidential,
        "needs_review": needs_review(plan),
        "summary": plan.document.summary.as_deref(),
        "amount": finite_amount(plan.document.amount),
        "currency": clean_currency(plan.document.currency.as_deref()),
        "services": plan.document.services.as_deref(),
        "segment": plan.document.segment.as_deref(),
        "status": plan.document.status.as_deref(),
        "lost_reason": plan.document.lost_reason.as_deref(),
    })
}

pub(super) fn timeline_subject(plan: &Plan) -> String {
    let year = plan
        .year
        .map(|value| value.to_string())
        .unwrap_or_else(|| "unknown year".to_string());
    truncate_chars(
        &format!("Imported {} — {} ({})", plan.kind, plan.account, year),
        500,
    )
}

pub(super) fn timeline_description(plan: &Plan, bucket: &str) -> String {
    let mut lines = Vec::new();
    if let Some(summary) = clean_text(plan.document.summary.as_deref()) {
        lines.push(summary);
    }
    lines.push(format!("Archive: {bucket}/{}", plan.path));
    if let Some(version) = clean_text(plan.document.version.as_deref()) {
        lines.push(format!("Version: {version}"));
    }
    if let Some(author) = clean_text(plan.document.author.as_deref()) {
        lines.push(format!("Author: {author}"));
    }
    lines.join("\n")
}

fn account_id(branch_id: Uuid, name: &str) -> Uuid {
    deterministic_uuid(&format!(
        "historical-account:{branch_id}:{}",
        name.to_ascii_lowercase()
    ))
}

pub(super) fn build_account(
    ctx: ScopeContext,
    name: &str,
    now: DateTime<Utc>,
) -> XrmAccount {
    XrmAccount {
        id: account_id(ctx.branch_id, name),
        org_id: ctx.branch_id,
        bot_id: ctx.bot_id,
        name: name.to_string(),
        website: None,
        industry: None,
        employees_count: None,
        annual_revenue: None,
        phone: None,
        email: None,
        address_line1: None,
        address_line2: None,
        city: None,
        state: None,
        postal_code: None,
        country: None,
        description: Some(
            "Imported from historical proposal/contract inventory".to_string(),
        ),
        tags: Some(vec![]),
        custom_fields: Some(json!({"historical_import": true})),
        owner_id: None,
        created_at: now,
        updated_at: now,
        branch_id: ctx.branch_id,
        category_slug: None,
    }
}

pub(super) fn build_deal(
    ctx: ScopeContext,
    plan: &Plan,
    account_id: Uuid,
    bucket: &str,
    now: DateTime<Utc>,
) -> XrmDeal {
    let deal_id = deterministic_uuid(&format!(
        "historical-deal:{}:{}",
        ctx.branch_id, plan.key
    ));
    let (stage, won) = deal_state(plan.document.status.as_deref());
    let closed_at = if won.is_some() {
        historical_timestamp(plan.document.date)
    } else {
        None
    };
    let title = deal_title(plan);
    let lost_reason = clean_text(plan.document.lost_reason.as_deref())
        .map(|value| truncate_chars(&value, 255));
    XrmDeal {
        id: deal_id,
        org_id: ctx.branch_id,
        bot_id: ctx.bot_id,
        contact_id: None,
        account_id: Some(account_id),
        am_id: None,
        owner_id: None,
        lead_id: None,
        title: Some(title),
        name: None,
        description: plan.document.summary.clone(),
        value: finite_amount(plan.document.amount),
        currency: clean_currency(plan.document.currency.as_deref()),
        stage_id: None,
        stage: Some(stage.to_string()),
        probability: Some(if won == Some(true) { 100 } else { 0 }),
        won,
        source: Some(IMPORT_SOURCE.to_string()),
        segment_id: None,
        expected_close_date: None,
        actual_close_date: plan.document.date,
        period: plan.year,
        deal_date: plan.document.date,
        closed_at,
        created_at: Some(now),
        updated_at: Some(now),
        notes: None,
        tags: Some(vec![
            Some("historical".to_string()),
            Some(plan.kind.clone()),
        ]),
        custom_fields: Some(build_metadata(plan, bucket)),
        department_id: None,
        lost_reason,
        branch_id: ctx.branch_id,
        category_slug: None,
    }
}

pub(super) fn build_attachment(
    branch_id: Uuid,
    deal_id: Uuid,
    plan: &Plan,
    bucket: &str,
) -> AttachmentInsert {
    let attachment_id = deterministic_uuid(&format!(
        "historical-attachment:{branch_id}:{}",
        plan.key
    ));
    let name = plan
        .path
        .rsplit('/')
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or("document")
        .to_string();
    let mime = clean_text(plan.document.mime.as_deref())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let uploaded_by = clean_text(plan.document.author.as_deref()).unwrap_or_default();
    AttachmentInsert {
        id: attachment_id,
        opportunity_id: deal_id,
        branch_id,
        name,
        bucket: bucket.to_string(),
        object_key: plan.path.clone(),
        mime,
        size: plan.document.size.unwrap_or(0).max(0),
        uploaded_by,
    }
}

pub(super) fn build_link(
    ctx: ScopeContext,
    plan: &Plan,
    deal_id: Uuid,
    attachment_id: Uuid,
    now: DateTime<Utc>,
) -> XrmLink {
    XrmLink {
        id: deterministic_uuid(&format!(
            "historical-link:{}:{}",
            ctx.branch_id, plan.key
        )),
        org_id: ctx.branch_id,
        branch_id: ctx.branch_id,
        from_type: "deal".to_string(),
        from_id: deal_id,
        to_type: "attachment".to_string(),
        to_id: attachment_id,
        relation: "historical_source".to_string(),
        created_at: now,
    }
}

pub(super) fn build_activity(
    ctx: ScopeContext,
    plan: &Plan,
    account_id: Uuid,
    deal_id: Uuid,
    bucket: &str,
    now: DateTime<Utc>,
) -> XrmActivity {
    XrmActivity {
        id: deterministic_uuid(&format!(
            "historical-activity:{}:{}",
            ctx.branch_id, plan.key
        )),
        org_id: ctx.tenant_org_id,
        bot_id: ctx.bot_id,
        contact_id: None,
        lead_id: None,
        // The legacy FK points to xrm_opportunities, not xrm_deals.
        // The explicit deal → activity link carries that relationship.
        opportunity_id: None,
        account_id: Some(account_id),
        activity_type: IMPORT_SOURCE.to_string(),
        subject: Some(timeline_subject(plan)),
        description: Some(format!("{}\nXRM: {deal_id}", timeline_description(plan, bucket))),
        due_date: historical_timestamp(plan.document.date),
        completed_at: Some(now),
        outcome: Some("imported".to_string()),
        owner_id: None,
        created_at: now,
        branch_id: ctx.branch_id,
    }
}
