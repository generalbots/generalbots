//! Watermark and export-audit rules for the workbook policy (#3198).
//!
//! Split from [`super::policy`] so that file stays readable: the decision
//! helpers live there, the bytes-level watermark stamping and the export audit
//! record live here.

use crate::auth::SheetError;
use botsheet_core::types::{enterprise_policy, update_enterprise_policy};
use chrono::Utc;

use super::policy::refusal;

/// True when the policy wants every export in the audit trail.
#[must_use]
pub fn audits_exports(sheet_id: &str) -> bool {
    enterprise_policy(sheet_id).audit.on_export
}

/// The watermark an export must carry, when the policy requires one.
#[must_use]
pub fn export_watermark(sheet_id: &str) -> Option<String> {
    let policy = enterprise_policy(sheet_id);
    if policy.watermark.required {
        Some(policy.watermark.text.clone())
    } else {
        None
    }
}

/// Records an export in the audit trail. Returns the refusal when the policy
/// makes the export impossible to audit (the trail is full).
pub fn record_export(sheet_id: &str, who: &str, format: &str) -> Result<(), SheetError> {
    let now = Utc::now();
    update_enterprise_policy(sheet_id, |policy| {
        policy.append_audit("export", who, &format!("format={format}"), now, now)
    })
    .map(|_entry| ())
    .map_err(refusal)
}

/// Stamps the watermark into a text export. Binary formats (xlsx/ods) keep
/// their bytes and carry the `x-gb-sheet-watermark` header instead, so the
/// downloaded file is never corrupted by the rule; the PDF renderer draws the
/// mark on every page and `csv`/`md`/`html` get it appended here.
#[must_use]
pub fn stamp_text_export(format: &str, body: Vec<u8>, watermark: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(&body).to_string();
    let stamped = match format.to_ascii_lowercase().as_str() {
        "csv" => format!(
            "{}\r\n\"{}\"\r\n",
            text.trim_end(),
            watermark.replace('"', "\"\"")
        ),
        "md" | "markdown" => format!("{}\n\n---\n\n**{}**\n", text.trim_end(), watermark),
        "html" => {
            let safe = escape_markup(watermark);
            match text.rsplit_once("</body>") {
                Some((head, tail)) => {
                    format!("{head}<footer class=\"gb-watermark\">{safe}</footer></body>{tail}")
                }
                None => format!("{text}<footer class=\"gb-watermark\">{safe}</footer>"),
            }
        }
        _ => return body,
    };
    stamped.into_bytes()
}

/// Minimal HTML escaping for the watermark footer: the text is owner-supplied
/// and the exported file may be opened by someone else.
fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
#[path = "policy_watermark_tests.rs"]
mod policy_watermark_tests;
