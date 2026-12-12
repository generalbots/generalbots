//! Learned form tricks: the cache that makes a confirmed mapping reusable.
//!
//! A success raises confidence (capped at 1.0); a failure lowers it (floored
//! at 0.0). Rows are scoped by org + branch + vendor + fingerprint + selector.
//! No value, credential or secret is ever stored here.

use std::str::FromStr;

use bigdecimal::{BigDecimal, ToPrimitive};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::schema::xrm_form_tricks;

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = xrm_form_tricks)]
pub struct TrickRow {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub vendor: String,
    pub url_pattern: String,
    pub page_fingerprint: String,
    pub field_selector: String,
    pub field_label: Option<String>,
    pub canonical_key: Option<String>,
    pub action: String,
    pub value_template: Option<String>,
    pub confidence: BigDecimal,
    pub successes: i32,
    pub failures: i32,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub source: String,
    pub notes: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

fn bd(value: f64) -> BigDecimal {
    BigDecimal::from_str(&format!("{value:.4}")).unwrap_or_else(|_| BigDecimal::from(0))
}

fn confidence_of(row: &TrickRow) -> f64 {
    row.confidence.to_f64().unwrap_or(0.5)
}

/// True when a stored URL pattern applies to the current URL. Empty and `*`
/// match everything; a single `*` is a prefix/suffix glob; otherwise substring.
pub fn url_matches(pattern: &str, url: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() || pattern == "*" {
        return true;
    }
    match pattern.split_once('*') {
        Some((prefix, suffix)) => url.starts_with(prefix) && url.ends_with(suffix),
        None => url.contains(pattern),
    }
}

/// A blank fingerprint is a wildcard; a present one must match exactly.
pub fn fingerprint_matches(pattern: &str, fingerprint: &str) -> bool {
    let pattern = pattern.trim();
    pattern.is_empty() || pattern == "*" || pattern == fingerprint.trim()
}

/// Look up applicable tricks for a page, scoped to the branch and vendor.
pub fn lookup(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    vendor: &str,
    url: &str,
    fingerprint: &str,
) -> QueryResult<Vec<TrickRow>> {
    let rows = xrm_form_tricks::table
        .filter(xrm_form_tricks::org_id.eq(org_id))
        .filter(xrm_form_tricks::branch_id.eq(branch_id))
        .filter(xrm_form_tricks::vendor.eq(vendor))
        .order(xrm_form_tricks::confidence.desc())
        .load::<TrickRow>(conn)?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            url_matches(&row.url_pattern, url)
                && fingerprint_matches(&row.page_fingerprint, fingerprint)
        })
        .collect())
}

pub struct TrickInput<'a> {
    pub vendor: &'a str,
    pub url: &'a str,
    pub page_fingerprint: &'a str,
    pub field_selector: &'a str,
    pub field_label: Option<&'a str>,
    pub canonical_key: Option<&'a str>,
    pub action: &'a str,
    pub source: &'a str,
}

/// New confidence after a confirmed success or a failed submit.
pub fn next_confidence(current: f64, success: bool) -> f64 {
    if success {
        (current + 0.1).min(1.0)
    } else {
        (current - 0.2).max(0.0)
    }
}

fn existing(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: &TrickInput<'_>,
) -> QueryResult<Option<TrickRow>> {
    xrm_form_tricks::table
        .filter(xrm_form_tricks::org_id.eq(org_id))
        .filter(xrm_form_tricks::branch_id.eq(branch_id))
        .filter(xrm_form_tricks::vendor.eq(input.vendor))
        .filter(xrm_form_tricks::page_fingerprint.eq(input.page_fingerprint))
        .filter(xrm_form_tricks::field_selector.eq(input.field_selector))
        .first::<TrickRow>(conn)
        .optional()
}

fn update_confidence(
    conn: &mut PgConnection,
    row: &TrickRow,
    success: bool,
    source: &str,
) -> QueryResult<()> {
    let now = chrono::Utc::now();
    let confidence = next_confidence(confidence_of(row), success);
    let successes = row.successes + if success { 1 } else { 0 };
    let failures = row.failures + if success { 0 } else { 1 };
    let next_source = if source == "human" {
        "human".to_string()
    } else {
        row.source.clone()
    };
    diesel::update(xrm_form_tricks::table.filter(xrm_form_tricks::id.eq(row.id)))
        .set((
            xrm_form_tricks::confidence.eq(bd(confidence)),
            xrm_form_tricks::successes.eq(successes),
            xrm_form_tricks::failures.eq(failures),
            xrm_form_tricks::last_used_at.eq(Some(now)),
            xrm_form_tricks::source.eq(next_source),
            xrm_form_tricks::updated_at.eq(now),
        ))
        .execute(conn)?;
    Ok(())
}

/// Record a confirmed mapping. Inserts a trick when none exists yet.
pub fn record_success(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: &TrickInput<'_>,
) -> QueryResult<()> {
    if let Some(row) = existing(conn, org_id, branch_id, input)? {
        return update_confidence(conn, &row, true, input.source);
    }
    let now = chrono::Utc::now();
    let row = TrickRow {
        id: Uuid::new_v4(),
        org_id,
        branch_id,
        vendor: input.vendor.to_string(),
        url_pattern: input.url.to_string(),
        page_fingerprint: input.page_fingerprint.to_string(),
        field_selector: input.field_selector.to_string(),
        field_label: input.field_label.map(str::to_string),
        canonical_key: input.canonical_key.map(str::to_string),
        action: input.action.to_string(),
        value_template: None,
        confidence: bd(0.6),
        successes: 1,
        failures: 0,
        last_used_at: Some(now),
        source: if input.source == "human" {
            "human".to_string()
        } else {
            "llm".to_string()
        },
        notes: None,
        metadata: serde_json::json!({}),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_form_tricks::table)
        .values(&row)
        .on_conflict_do_nothing()
        .execute(conn)?;
    Ok(())
}

/// Record a failed manual submit; lowers confidence of an existing trick.
pub fn record_failure(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: &TrickInput<'_>,
) -> QueryResult<()> {
    if let Some(row) = existing(conn, org_id, branch_id, input)? {
        update_confidence(conn, &row, false, input.source)?;
    }
    Ok(())
}
