//! #4732 — static-list audience preview.
//!
//! Campaign Studio lets the sender pick any saved list. Dynamic lists preview
//! from their stored segment, while static lists previously answered 400, which
//! blocked audience selection for every populated static list. This read-only
//! preview counts the membership rows using the same consent/suppression rules
//! as the send path and returns the first ten eligible samples.

use diesel::prelude::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use uuid::Uuid;

use super::model::DriftReport;
use super::store::{
    suppressed_marketing_contact, suppressed_xrm_emails, SegmentPreview, SegmentPreviewMatch,
};
use crate::lists::MarketingList;
use crate::schema::{marketing_contacts, marketing_list_contacts};

type MemberRow = (Uuid, String, Option<String>, Option<bool>, Option<Value>);

pub fn static_list_preview(
    conn: &mut PgConnection,
    list: &MarketingList,
) -> Result<Value, diesel::result::Error> {
    let rows: Vec<MemberRow> = marketing_contacts::table
        .inner_join(
            marketing_list_contacts::table
                .on(marketing_list_contacts::contact_id.eq(marketing_contacts::id)),
        )
        .filter(marketing_list_contacts::list_id.eq(list.id))
        .filter(marketing_contacts::branch_id.eq(list.branch_id))
        .order(marketing_contacts::email.asc())
        .select((
            marketing_contacts::id,
            marketing_contacts::email,
            marketing_contacts::name,
            marketing_contacts::subscribed,
            marketing_contacts::metadata,
        ))
        .load(conn)?;

    let suppressed_xrm = suppressed_xrm_emails(conn, list.branch_id)?;
    let mut matched = 0i64;
    let mut suppressed = 0i64;
    let mut first_matches = Vec::new();
    for (id, email, name, subscribed, metadata) in rows {
        let blocked = suppressed_marketing_contact(subscribed, metadata.as_ref())
            || suppressed_xrm.contains(&email.trim().to_lowercase());
        if blocked {
            suppressed += 1;
            continue;
        }
        matched += 1;
        if first_matches.len() < 10 {
            let label = name
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| email.clone());
            first_matches.push(SegmentPreviewMatch {
                id,
                name: label,
                email: Some(email),
                status: "active".to_string(),
            });
        }
    }

    let member_count = matched + suppressed;
    let drift = DriftReport {
        query_hash_changed: false,
        member_count_changed: list
            .member_count
            .filter(|stored| i64::from(*stored) >= 0)
            .is_some_and(|stored| i64::from(stored) != member_count),
    };
    let preview = SegmentPreview {
        matched_count: matched,
        suppressed_count: suppressed,
        first_matches,
        frequency: None,
    };
    Ok(json!({
        "list_id": list.id,
        "segment": null,
        "preview": preview,
        "drift": drift,
        "member_count": member_count,
    }))
}
