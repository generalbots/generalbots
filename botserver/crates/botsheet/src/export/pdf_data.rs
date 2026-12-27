//! PDF façade re-exported by the data exporters, plus the scheduled-report
//! range entry point (#4841).
//!
//! Scheduled workbook reports are rendered from one worksheet range, not from
//! the whole workbook, and only after the workbook owner/editor permission and
//! export policy allow it. Occurrence and idempotency helpers keep repeated
//! scheduler ticks from creating duplicate report runs for the same minute.

use std::collections::BTreeMap;

use botsheet_core::types::Spreadsheet;
use sha2::{Digest as _, Sha256};

use crate::pdf::{
    render_report, Paper, ReportError, ReportOptions, ReportRange, ScaleMode,
};

const MAX_SCHEDULED_REPORT_CELLS: u64 = 200_000;
const MAX_SCHEDULED_RECIPIENTS: usize = 50;

pub fn export_to_pdf_data(sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    crate::pdf::export_pdf(sheet)
}

pub fn export_to_pdf_data_with(
    sheet: &Spreadsheet,
    landscape: bool,
    scale: f32,
    watermark: Option<&str>,
) -> Result<Vec<u8>, String> {
    export_to_pdf_data_with_pages(sheet, landscape, scale, watermark).map(|(bytes, _pages)| bytes)
}

/// Same rendering as [`export_to_pdf_data_with`], plus the page count the
/// print preview needs. The preview and the download share this path.
pub fn export_to_pdf_data_with_pages(
    sheet: &Spreadsheet,
    landscape: bool,
    scale: f32,
    watermark: Option<&str>,
) -> Result<(Vec<u8>, usize), String> {
    crate::pdf::export_pdf_with_pages(
        sheet,
        crate::pdf::PdfOptions::new(landscape, scale, watermark.map(str::to_string)),
    )
}

/// A scheduled workbook PDF report request, mirroring the browser policy
/// fields but scoped to one workbook and one deterministic occurrence.
#[derive(Debug, Clone, PartialEq)]
pub struct ScheduledReportRequest {
    pub policy_id: String,
    pub sheet_id: String,
    pub range: String,
    pub format: String,
    pub recipients: Vec<String>,
    pub occurrence_key: String,
    pub worksheet: Option<usize>,
    pub title: Option<String>,
    pub landscape: bool,
    pub watermark: Option<String>,
}

/// Typed refusal for a scheduled report run. Codes stay stable so routes and
/// workers can branch without reading a rendered message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledReportRefusal {
    Unauthenticated,
    Forbidden,
    InvalidPolicy,
    InvalidSheet,
    InvalidRange,
    InvalidWorksheet,
    InvalidFormat,
    InvalidRecipients,
    InvalidOccurrence,
    PolicyDenied(String),
    Render(String),
}

impl ScheduledReportRefusal {
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            Self::Unauthenticated => "sheet_unauthenticated",
            Self::Forbidden => "sheet_forbidden",
            Self::InvalidPolicy => "invalid_policy",
            Self::InvalidSheet => "sheet_not_found",
            Self::InvalidRange => "invalid_range",
            Self::InvalidWorksheet => "invalid_worksheet",
            Self::InvalidFormat => "invalid_format",
            Self::InvalidRecipients => "invalid_recipients",
            Self::InvalidOccurrence => "invalid_occurrence",
            Self::PolicyDenied(code) => code.as_str(),
            Self::Render(_) => "report_render_failed",
        }
    }

    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Unauthenticated => "Authentication required".to_string(),
            Self::Forbidden => "Only the workbook owner or an editor can run its reports".to_string(),
            Self::InvalidPolicy => "A scheduled report needs a policy id".to_string(),
            Self::InvalidSheet => "The report request does not name this workbook".to_string(),
            Self::InvalidRange => "The report range is not a valid A1 area such as A1:H60".to_string(),
            Self::InvalidWorksheet => "The workbook has no worksheet with that index".to_string(),
            Self::InvalidFormat => "Scheduled workbook reports run as PDF only".to_string(),
            Self::InvalidRecipients => "Enter at least one valid email address".to_string(),
            Self::InvalidOccurrence => "A scheduled report needs a deterministic occurrence key".to_string(),
            Self::PolicyDenied(code) => format!("The workbook export policy refused this report ({code})"),
            Self::Render(error) => error.clone(),
        }
    }
}

/// Stable occurrence key for one scheduled report slot. Minute buckets make a
/// retried tick, a restart or a duplicate enqueue land on the same job key.
#[must_use]
pub fn scheduled_report_occurrence_key(tenant_id: &str, policy_id: &str, intended_ms: i64) -> String {
    let bucket = intended_ms.div_euclid(60_000) * 60_000;
    format!(
        "sheet-report:{}:{}:{}",
        tenant_id.trim(),
        policy_id.trim(),
        bucket
    )
}

/// Deterministic fingerprint for the rendered report payload. Duplicate
/// recipients collapse to one canonical list so the same request cannot fan
/// out twice because of formatting differences.
pub fn scheduled_report_fingerprint(
    tenant_id: &str,
    request: &ScheduledReportRequest,
) -> Result<String, ScheduledReportRefusal> {
    let recipients = normalize_recipients(&request.recipients)?;
    let range = ReportRange::parse(request.range.trim()).map_err(|_| ScheduledReportRefusal::InvalidRange)?;
    let format = request.format.trim().to_ascii_lowercase();
    if format != "pdf" {
        return Err(ScheduledReportRefusal::InvalidFormat);
    }
    if request.occurrence_key.trim().is_empty() {
        return Err(ScheduledReportRefusal::InvalidOccurrence);
    }
    let mut hasher = Sha256::new();
    let range_a1 = range.to_a1();
    let worksheet_index = request.worksheet.unwrap_or(0).to_string();
    let recipient_list = recipients.join(",");
    let parts = [
        tenant_id.trim(),
        request.policy_id.trim(),
        request.sheet_id.trim(),
        range_a1.as_str(),
        format.as_str(),
        recipient_list.as_str(),
        request.occurrence_key.trim(),
        worksheet_index.as_str(),
    ];
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update(b"\n");
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(digest)
}

/// True when the actor is a verified owner/editor for the workbook. Viewers,
/// commenters and strangers are refused before any render starts.
pub fn scheduled_report_actor_allowed(
    owner_id: &str,
    acl: &std::collections::HashMap<String, String>,
    actor_id: &str,
    actor_name: &str,
) -> bool {
    let owner = owner_id.trim();
    let actor = actor_id.trim();
    if owner.is_empty() || actor.is_empty() {
        return false;
    }
    crate::auth::acl_allows_edit(owner, acl, actor, actor_name.trim())
}

/// Deduplicates and validates recipients in a deterministic order.
pub fn normalize_recipients(
    recipients: &[String],
) -> Result<Vec<String>, ScheduledReportRefusal> {
    let mut unique = BTreeMap::new();
    for raw in recipients {
        let mail = raw.trim();
        if mail.is_empty() || !valid_email(mail) {
            return Err(ScheduledReportRefusal::InvalidRecipients);
        }
        unique
            .entry(mail.to_ascii_lowercase())
            .or_insert_with(|| mail.to_string());
    }
    if unique.is_empty() || unique.len() > MAX_SCHEDULED_RECIPIENTS {
        return Err(ScheduledReportRefusal::InvalidRecipients);
    }
    Ok(unique.into_values().collect())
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

/// Renders one scheduled workbook PDF report range after permission, policy,
/// range, format and recipient validation. The returned bytes are the same
/// PDF 1.4 report engine used by the print workspace.
pub fn export_scheduled_report_pdf_data(
    sheet: &Spreadsheet,
    request: &ScheduledReportRequest,
    actor_id: &str,
    actor_name: &str,
) -> Result<Vec<u8>, ScheduledReportRefusal> {
    if actor_id.trim().is_empty() {
        return Err(ScheduledReportRefusal::Unauthenticated);
    }
    if !scheduled_report_actor_allowed(
        &sheet.owner_id,
        &sheet.acl,
        actor_id,
        actor_name,
    ) {
        return Err(ScheduledReportRefusal::Forbidden);
    }
    if request.policy_id.trim().is_empty() {
        return Err(ScheduledReportRefusal::InvalidPolicy);
    }
    if request.sheet_id.trim().is_empty() || request.sheet_id.trim() != sheet.id.trim() {
        return Err(ScheduledReportRefusal::InvalidSheet);
    }
    if request.occurrence_key.trim().is_empty() {
        return Err(ScheduledReportRefusal::InvalidOccurrence);
    }
    if !request.format.trim().eq_ignore_ascii_case("pdf") {
        return Err(ScheduledReportRefusal::InvalidFormat);
    }
    normalize_recipients(&request.recipients)?;

    let range = ReportRange::parse(request.range.trim()).map_err(|error| match error {
        ReportError::InvalidRange => ScheduledReportRefusal::InvalidRange,
        ReportError::InvalidWorksheet => ScheduledReportRefusal::InvalidWorksheet,
    })?;
    if range.cell_count() > MAX_SCHEDULED_REPORT_CELLS {
        return Err(ScheduledReportRefusal::InvalidRange);
    }
    let index = request.worksheet.unwrap_or(0);
    let worksheet = sheet
        .worksheets
        .get(index)
        .ok_or(ScheduledReportRefusal::InvalidWorksheet)?;

    if let Some(error) = crate::handlers::policy::deny_export(&sheet.id, "pdf") {
        let code = (error.1)
             .0
            .get("code")
            .and_then(|value| value.as_str())
            .unwrap_or("policy_export_denied")
            .to_string();
        return Err(ScheduledReportRefusal::PolicyDenied(code));
    }
    let watermark = request
        .watermark
        .clone()
        .or_else(|| crate::handlers::policy::export_watermark(&sheet.id));
    let options = ReportOptions {
        landscape: request.landscape,
        paper: Paper::A4,
        scale: ScaleMode::Fit(1),
        repeat_rows: None,
        gridlines: false,
        page_numbers: true,
        title: request.title.clone(),
        watermark,
    };
    let bytes = render_report(worksheet, range, &options)
        .map_err(ScheduledReportRefusal::Render)?;
    if crate::handlers::policy::audits_exports(&sheet.id) {
        let who = if actor_name.trim().is_empty() {
            actor_id.trim()
        } else {
            actor_name.trim()
        };
        crate::handlers::policy::record_export(&sheet.id, who, "pdf").map_err(|error| {
            let code = (error.1)
                 .0
                .get("code")
                .and_then(|value| value.as_str())
                .unwrap_or("policy_export_denied")
                .to_string();
            ScheduledReportRefusal::PolicyDenied(code)
        })?;
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "pdf_data_tests.rs"]
mod tests;
