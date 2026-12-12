//! Canonical profile facts used by the form mapper and the autopilot runner.
//!
//! One branch has one canonical profile. Facts are keyed by the same canonical
//! keys the form mapper emits (`legal_name`, `tax_id`, `email`, ...), so no
//! vendor-specific column is needed. Sensitive values are not returned by the
//! public list endpoint; the mapper only needs presence, not the value.

use std::collections::HashMap;

use chrono::Utc;
use diesel::prelude::*;
use serde_json::Value;
use uuid::Uuid;

use crate::schema::xrm_profile_fields;

pub const SOURCE_API: &str = "api";

/// Convert a JSON value to the text stored in `xrm_profile_fields`.
pub fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// Branch-scoped canonical facts. Empty and null values are omitted.
pub fn load(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> QueryResult<HashMap<String, Value>> {
    let rows: Vec<(String, Option<String>)> = xrm_profile_fields::table
        .filter(xrm_profile_fields::org_id.eq(org_id))
        .filter(xrm_profile_fields::branch_id.eq(branch_id))
        .select((xrm_profile_fields::canonical_key, xrm_profile_fields::value))
        .load(conn)?;
    Ok(rows
        .into_iter()
        .filter_map(|(key, value)| {
            let text = value?.trim().to_string();
            if text.is_empty() {
                None
            } else {
                Some((key, Value::String(text)))
            }
        })
        .collect())
}

/// Upsert canonical facts. Existing labels and sensitivity flags are kept.
pub fn upsert(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    values: &HashMap<String, Value>,
) -> QueryResult<usize> {
    let now = Utc::now();
    let mut written = 0usize;
    for (key, value) in values {
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let Some(text) = value_text(value) else {
            continue;
        };
        let scoped = xrm_profile_fields::table
            .filter(xrm_profile_fields::org_id.eq(org_id))
            .filter(xrm_profile_fields::branch_id.eq(branch_id))
            .filter(xrm_profile_fields::canonical_key.eq(key));
        let updated = diesel::update(scoped)
            .set((
                xrm_profile_fields::value.eq(Some(text.clone())),
                xrm_profile_fields::source.eq(Some(SOURCE_API)),
                xrm_profile_fields::updated_at.eq(now),
            ))
            .execute(conn)?;
        if updated == 0 {
            diesel::insert_into(xrm_profile_fields::table)
                .values((
                    xrm_profile_fields::id.eq(Uuid::new_v4()),
                    xrm_profile_fields::org_id.eq(org_id),
                    xrm_profile_fields::branch_id.eq(branch_id),
                    xrm_profile_fields::canonical_key.eq(key),
                    xrm_profile_fields::label.eq(Option::<String>::None),
                    xrm_profile_fields::value.eq(Some(text)),
                    xrm_profile_fields::sensitive.eq(false),
                    xrm_profile_fields::source.eq(Some(SOURCE_API)),
                    xrm_profile_fields::metadata.eq(serde_json::json!({})),
                    xrm_profile_fields::created_at.eq(now),
                    xrm_profile_fields::updated_at.eq(now),
                ))
                .execute(conn)?;
        }
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_text_skips_empty_values() {
        assert_eq!(value_text(&Value::String("  ".into())), None);
        assert_eq!(value_text(&Value::Null), None);
        assert_eq!(
            value_text(&Value::String("General Bots".into())),
            Some("General Bots".to_string())
        );
        assert_eq!(value_text(&serde_json::json!(42)), Some("42".to_string()));
    }
}
