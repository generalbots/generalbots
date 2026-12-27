//! Persistence bridge for list segments authored by the shipped segment
//! builder (recursive wire model) and legacy flat segments (#2537/#4099).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::PgConnection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::lists::MarketingList;
use crate::schema::{marketing_list_contacts, marketing_lists};

use super::frequency_preview::preview_segment_with_frequency;
use super::frequency::FrequencyPolicy;
use super::model::{DriftReport, Segment, SegmentError, SegmentMeta};
use super::store::{
    current_member_count, load_candidates, materialize_segment, resolve_marketing_contact,
    segment_from_list, SegmentPreview, SegmentPreviewMatch, SegmentStoreError,
};
use super::ui_preview::{group_matches, preview_wire_segment};
use super::ui_wire::{validate_wire, WireSegment};
use super::validate::{compile_legacy_query, parse_segment, segment_fingerprint};

use super::evaluate::is_suppressed;

/// A persisted segment is either the original flat model or the recursive
/// model produced by `botui/ui/suite/lists/modules/01..06`.
#[derive(Debug, Clone)]
pub enum StoredSegment {
    Legacy(Segment),
    Wire(WireSegment),
}

/// Accepts both wire shapes from API callers. Legacy validation stays first so
/// existing flat callers keep their exact typed errors.
fn legacy_needs_wire_semantics(segment: &Segment) -> bool {
    segment.groups.iter().any(|group| {
        group.field == "last_activity"
            && matches!(group.op.as_str(), "before" | "after")
            && group.value.as_str().is_some_and(|raw| {
                chrono::DateTime::parse_from_rfc3339(raw.trim()).is_err()
            })
    })
}

pub fn parse_stored_value(value: &Value) -> Result<StoredSegment, SegmentError> {
    if let Ok(segment) = serde_json::from_value::<Segment>(value.clone()) {
        match parse_segment(&segment) {
            Ok(_) if !legacy_needs_wire_semantics(&segment) => {
                return Ok(StoredSegment::Legacy(segment));
            }
            Ok(_) => {
                if let Ok(wire) = serde_json::from_value::<WireSegment>(value.clone()) {
                    validate_wire(&wire)?;
                    return Ok(StoredSegment::Wire(wire));
                }
                return Ok(StoredSegment::Legacy(segment));
            }
            Err(legacy_error) => {
                if let Ok(wire) = serde_json::from_value::<WireSegment>(value.clone()) {
                    validate_wire(&wire)?;
                    return Ok(StoredSegment::Wire(wire));
                }
                return Err(legacy_error);
            }
        }
    }
    if let Ok(wire) = serde_json::from_value::<WireSegment>(value.clone()) {
        validate_wire(&wire)?;
        return Ok(StoredSegment::Wire(wire));
    }
    Err(SegmentError::InvalidValue {
        field: "segment".to_string(),
        expected: "match and groups",
    })
}

/// Validates a caller segment and returns the canonical JSON to persist.
pub fn normalize_stored_value(value: &Value) -> Result<Value, SegmentError> {
    let stored = parse_stored_value(value)?;
    stored.to_json().map_err(|_| SegmentError::InvalidValue {
        field: "segment".to_string(),
        expected: "serializable segment",
    })
}

pub fn legacy_value(query_text: &str) -> Result<Value, SegmentError> {
    let segment = compile_legacy_query(query_text);
    parse_segment(&segment)?;
    serde_json::to_value(&segment).map_err(|_| SegmentError::InvalidValue {
        field: "segment".to_string(),
        expected: "serializable segment",
    })
}

impl StoredSegment {
    pub fn to_json(&self) -> Result<Value, serde_json::Error> {
        match self {
            Self::Legacy(segment) => serde_json::to_value(segment),
            Self::Wire(wire) => serde_json::to_value(wire),
        }
    }

    pub fn fingerprint(&self) -> String {
        match self {
            Self::Legacy(segment) => segment_fingerprint(segment),
            Self::Wire(wire) => wire_fingerprint(wire),
        }
    }

    pub fn is_wire(&self) -> bool {
        matches!(self, Self::Wire(_))
    }
}

fn wire_fingerprint(wire: &WireSegment) -> String {
    let canonical = match serde_json::to_value(wire) {
        Ok(value) => value,
        Err(_) => Value::Null,
    };
    let digest = Sha256::digest(canonical.to_string().into_bytes());
    hex::encode(digest)
}

/// Resolves stored list criteria into either model. Criteria carrying
/// `match`/`groups` is parsed; anything else uses the legacy compiler.
pub fn stored_from_list(list: &MarketingList) -> Result<StoredSegment, SegmentStoreError> {
    if let Some(value) = list.criteria.as_ref().filter(|value| !value.is_null()) {
        if value.get("match").is_some() || value.get("groups").is_some() {
            return Ok(parse_stored_value(value)?);
        }
    }
    Ok(StoredSegment::Legacy(segment_from_list(list)?))
}

fn stored_meta(criteria: Option<&Value>) -> Option<SegmentMeta> {
    criteria
        .and_then(|value| value.get("meta"))
        .and_then(|meta| serde_json::from_value::<SegmentMeta>(meta.clone()).ok())
}

pub fn detect_stored_drift(
    list: &MarketingList,
    stored: &StoredSegment,
    actual_member_count: i64,
) -> DriftReport {
    match stored {
        StoredSegment::Legacy(segment) => {
            super::validate::detect_drift(segment, segment.meta.as_ref(), actual_member_count)
        }
        StoredSegment::Wire(_) => {
            let meta = stored_meta(list.criteria.as_ref());
            let hash = stored.fingerprint();
            let query_hash_changed = meta
                .as_ref()
                .and_then(|value| value.query_hash.as_deref())
                .map_or(true, |stored_hash| stored_hash != hash);
            let member_count_changed = meta
                .as_ref()
                .and_then(|value| value.member_count)
                .is_some_and(|stored_count| stored_count != actual_member_count);
            DriftReport {
                query_hash_changed,
                member_count_changed,
            }
        }
    }
}

/// Side-effect-free preview for either persisted segment shape.
pub fn preview_stored(
    conn: &mut PgConnection,
    branch_id: Uuid,
    stored: &StoredSegment,
    frequency: Option<&FrequencyPolicy>,
    scheduled_at: Option<DateTime<Utc>>,
) -> Result<SegmentPreview, SegmentStoreError> {
    match stored {
        StoredSegment::Legacy(segment) => {
            preview_segment_with_frequency(conn, branch_id, segment, frequency, scheduled_at)
        }
        StoredSegment::Wire(wire) => {
            let preview = preview_wire_segment(conn, branch_id, wire)?;
            let first_matches = preview
                .matches
                .into_iter()
                .map(|row| SegmentPreviewMatch {
                    id: row.id,
                    name: row.name,
                    email: row.email,
                    status: row.status,
                })
                .collect();
            Ok(SegmentPreview {
                matched_count: preview.matched,
                suppressed_count: preview.suppressed,
                first_matches,
                frequency: None,
            })
        }
    }
}

/// Idempotent materialization for either persisted segment shape.
pub fn materialize_stored(
    conn: &mut PgConnection,
    branch_id: Uuid,
    list: &MarketingList,
    stored: &StoredSegment,
) -> Result<super::store::MaterializeResult, SegmentStoreError> {
    match stored {
        StoredSegment::Legacy(segment) => materialize_segment(conn, branch_id, list, segment),
        StoredSegment::Wire(wire) => materialize_wire(conn, branch_id, list, wire),
    }
}

fn materialize_wire(
    conn: &mut PgConnection,
    branch_id: Uuid,
    list: &MarketingList,
    wire: &WireSegment,
) -> Result<super::store::MaterializeResult, SegmentStoreError> {
    let validated = validate_wire(wire)?;
    let candidates = load_candidates(conn, branch_id)?;
    let mut eligible_candidates = Vec::with_capacity(candidates.len());
    let mut matched_count = 0i64;
    let mut suppressed_count = 0i64;
    for candidate in &candidates {
        if !group_matches(candidate, &validated) {
            continue;
        }
        if is_suppressed(candidate) {
            suppressed_count += 1;
        } else {
            matched_count += 1;
            eligible_candidates.push(candidate.clone());
        }
    }

    let mut eligible_ids: Vec<Uuid> = Vec::with_capacity(eligible_candidates.len());
    for candidate in &eligible_candidates {
        if let Some(contact_id) = resolve_marketing_contact(conn, branch_id, candidate)? {
            if !eligible_ids.contains(&contact_id) {
                eligible_ids.push(contact_id);
            }
        }
    }
    let member_count = eligible_ids.len() as i64;
    let now = Utc::now();
    let last_refreshed_at = now.to_rfc3339();
    let query_hash = wire_fingerprint(wire);
    let mut criteria = serde_json::to_value(wire)?;
    if let Some(object) = criteria.as_object_mut() {
        let meta = SegmentMeta {
            last_refreshed_at: Some(last_refreshed_at.clone()),
            member_count: Some(member_count),
            query_hash: Some(query_hash.clone()),
        };
        object.insert("meta".to_string(), json!(meta));
    }

    conn.transaction::<(), diesel::result::Error, _>(|conn| {
        diesel::delete(
            marketing_list_contacts::table
                .filter(marketing_list_contacts::list_id.eq(list.id)),
        )
        .execute(conn)?;
        for contact_id in &eligible_ids {
            diesel::insert_into(marketing_list_contacts::table)
                .values((
                    marketing_list_contacts::list_id.eq(list.id),
                    marketing_list_contacts::contact_id.eq(*contact_id),
                    marketing_list_contacts::added_at.eq(now),
                ))
                .on_conflict_do_nothing()
                .execute(conn)?;
        }
        diesel::update(
            marketing_lists::table
                .filter(marketing_lists::id.eq(list.id))
                .filter(marketing_lists::branch_id.eq(branch_id)),
        )
        .set((
            marketing_lists::member_count.eq(Some(member_count as i32)),
            marketing_lists::contact_count.eq(Some(member_count as i32)),
            marketing_lists::criteria.eq(Some(criteria)),
            marketing_lists::updated_at.eq(Some(now)),
        ))
        .execute(conn)?;
        Ok(())
    })?;

    Ok(super::store::MaterializeResult {
        matched_count,
        suppressed_count,
        member_count,
        query_hash,
        last_refreshed_at,
    })
}

/// Number of materialized members for a list. Re-exported so handlers can
/// compute drift without depending on the private store module path.
pub fn member_count(conn: &mut PgConnection, list_id: Uuid) -> Result<i64, diesel::result::Error> {
    current_member_count(conn, list_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_nested_wire_segment_with_string_values() {
        let value = json!({
            "match": "all",
            "groups": [
                { "match": "any", "groups": [
                    { "field": "deal_value", "op": "gte", "value": "1000" },
                    { "field": "last_activity", "op": "within_days", "value": "30" }
                ]},
                { "field": "lifecycle_status", "op": "eq", "value": "customer" }
            ]
        });
        let stored = parse_stored_value(&value).expect("wire segment is accepted");
        assert!(stored.is_wire());
        let normalized = normalize_stored_value(&value).expect("normalizes");
        assert!(normalized.get("groups").is_some());
        assert!(!stored.fingerprint().is_empty());
    }

    #[test]
    fn still_accepts_valid_legacy_flat_segment() {
        let value = json!({
            "match": "all",
            "groups": [{ "field": "status", "op": "eq", "value": "active" }]
        });
        let stored = parse_stored_value(&value).expect("legacy segment is accepted");
        assert!(!stored.is_wire());
    }

    #[test]
    fn rejects_unknown_fields_in_both_shapes() {
        let value = json!({
            "match": "all",
            "groups": [{ "field": "nope", "op": "eq", "value": "x" }]
        });
        assert_eq!(
            parse_stored_value(&value).err(),
            Some(SegmentError::UnknownField {
                field: "nope".to_string()
            })
        );
    }

    #[test]
    fn date_only_value_is_valid_for_before_and_after() {
        let value = json!({
            "match": "all",
            "groups": [{ "field": "last_activity", "op": "before", "value": "2026-01-01" }]
        });
        assert!(parse_stored_value(&value).is_ok());
        let bad = json!({
            "match": "all",
            "groups": [{ "field": "last_activity", "op": "before", "value": "not-a-date" }]
        });
        assert!(parse_stored_value(&bad).is_err());
    }

    #[test]
    fn drift_flags_wire_metadata_changes() {
        let wire = WireSegment {
            match_mode: "all".to_string(),
            groups: vec![super::super::ui_wire::WireNode::Condition(
                super::super::ui_wire::WireCondition {
                    field: "lifecycle_status".to_string(),
                    op: "eq".to_string(),
                    value: json!("customer"),
                },
            )],
        };
        let stored = StoredSegment::Wire(wire);
        let mut list = MarketingList {
            id: Uuid::new_v4(),
            org_id: None,
            bot_id: None,
            name: "Example".to_string(),
            list_type: "dynamic".to_string(),
            query_text: None,
            contact_count: None,
            created_at: None,
            updated_at: None,
            branch_id: Uuid::new_v4(),
            description: None,
            member_count: None,
            is_dynamic: Some(true),
            criteria: Some(json!({
                "match": "all",
                "groups": [],
                "meta": { "query_hash": stored.fingerprint(), "member_count": 2 }
            })),
        };
        let clean = detect_stored_drift(&list, &stored, 2);
        assert!(!clean.query_hash_changed);
        assert!(!clean.member_count_changed);
        let changed = detect_stored_drift(&list, &stored, 3);
        assert!(changed.member_count_changed);
        list.criteria = Some(json!({ "match": "all", "groups": [] }));
        assert!(detect_stored_drift(&list, &stored, 2).query_hash_changed);
    }
}
