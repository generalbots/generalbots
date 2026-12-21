//! List membership editing (#3479).
//!
//! The Lists app edits who belongs to an audience. These routes keep the three
//! concepts apart:
//!
//! * **membership** — a `marketing_list_contacts` row (add/remove only);
//! * **contact** — a `marketing_contacts` row, shared by every list and never
//!   deleted from here;
//! * **list** — `marketing_lists`, scoped to the caller's verified branch.
//!
//! Adding an unknown e-mail creates a contact (that is how an audience grows),
//! but removing somebody only deletes the membership row: the underlying
//! contact, its history and its other list memberships are untouched. Both
//! membership writes are idempotent, so undo/redo from the client can repeat a
//! request safely.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::{OptionalExtension, PgConnection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{marketing_contacts, marketing_list_contacts, marketing_lists};
use crate::state::AppState;

type ApiError = (StatusCode, String);

#[derive(Debug, Clone, Serialize, Queryable)]
pub struct ListMember {
    pub id: Uuid,
    pub name: Option<String>,
    pub email: String,
    pub subscribed: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AddMemberRequest {
    pub contact_id: Option<Uuid>,
    pub email: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ContactSearchQuery {
    pub q: Option<String>,
}

fn internal_error(error: &dyn std::fmt::Display, context: &str) -> ApiError {
    let sanitized =
        botsecurity_core::error_sanitizer::log_and_sanitize_str(&error.to_string(), context, None);
    (StatusCode::INTERNAL_SERVER_ERROR, sanitized.error)
}

fn caller_branch(state: &AppState, headers: &HeaderMap, conn: &mut PgConnection) -> Uuid {
    let (_, default_branch_id, _) = state.get_scope();
    crate::scope::branch_from_jwt(headers, conn).unwrap_or(default_branch_id)
}

/// A list is addressable only inside the caller's branch (#2887).
fn list_in_branch(conn: &mut PgConnection, list_id: Uuid, branch_id: Uuid) -> Result<bool, ApiError> {
    let found = marketing_lists::table
        .filter(marketing_lists::id.eq(list_id))
        .filter(marketing_lists::branch_id.eq(branch_id))
        .select(marketing_lists::id)
        .first::<Uuid>(conn)
        .optional()
        .map_err(|e| internal_error(&e, "list_members_scope"))?;
    Ok(found.is_some())
}

fn not_found() -> ApiError {
    (StatusCode::NOT_FOUND, "List not found".to_string())
}

/// A direct add may create a contact, so reject an address that could never
/// receive mail before writing the row. The CSV path runs the same rule in the
/// browser (#3479), but direct adds must not bypass it.
pub(crate) fn deliverable_email(value: &str) -> Option<String> {
    let email = value.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || email.contains([',', ';', '<', '>'])
        || email.contains(char::is_whitespace)
        || email.contains(char::is_control)
    {
        return None;
    }
    Some(email)
}

/// Recomputes the stored counters after a membership change so the list card
/// and the import summary agree with the real row count.
fn refresh_counts(conn: &mut PgConnection, list_id: Uuid, branch_id: Uuid) -> Result<i64, ApiError> {
    let count: i64 = marketing_list_contacts::table
        .filter(marketing_list_contacts::list_id.eq(list_id))
        .count()
        .get_result(conn)
        .map_err(|e| internal_error(&e, "list_members_count"))?;
    let stored = i32::try_from(count).unwrap_or(i32::MAX);
    diesel::update(
        marketing_lists::table
            .filter(marketing_lists::id.eq(list_id))
            .filter(marketing_lists::branch_id.eq(branch_id)),
    )
    .set((
        marketing_lists::member_count.eq(Some(stored)),
        marketing_lists::contact_count.eq(Some(stored)),
        marketing_lists::updated_at.eq(Utc::now()),
    ))
    .execute(conn)
    .map_err(|e| internal_error(&e, "list_members_count_write"))?;
    Ok(count)
}

pub async fn list_members(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "list_members_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    if !list_in_branch(&mut conn, id, branch_id)? {
        return Err(not_found());
    }

    let contact_ids: Vec<Uuid> = marketing_list_contacts::table
        .filter(marketing_list_contacts::list_id.eq(id))
        .select(marketing_list_contacts::contact_id)
        .load(&mut conn)
        .map_err(|e| internal_error(&e, "list_members_ids"))?;

    let members: Vec<ListMember> = if contact_ids.is_empty() {
        Vec::new()
    } else {
        marketing_contacts::table
            .filter(marketing_contacts::id.eq_any(&contact_ids))
            .filter(marketing_contacts::branch_id.eq(branch_id))
            .select((
                marketing_contacts::id,
                marketing_contacts::name,
                marketing_contacts::email,
                marketing_contacts::subscribed,
            ))
            .order(marketing_contacts::email.asc())
            .load(&mut conn)
            .map_err(|e| internal_error(&e, "list_members_rows"))?
    };

    Ok(Json(json!({ "members": members, "unique_count": members.len() })))
}

/// Resolves (or creates) the contact a membership row points at.
fn resolve_contact(
    conn: &mut PgConnection,
    branch_id: Uuid,
    req: &AddMemberRequest,
) -> Result<Uuid, ApiError> {
    if let Some(contact_id) = req.contact_id {
        let found = marketing_contacts::table
            .filter(marketing_contacts::id.eq(contact_id))
            .filter(marketing_contacts::branch_id.eq(branch_id))
            .select(marketing_contacts::id)
            .first::<Uuid>(conn)
            .optional()
            .map_err(|e| internal_error(&e, "add_member_contact"))?;
        return found.ok_or((StatusCode::NOT_FOUND, "Contact not found".to_string()));
    }

    let email = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or((StatusCode::BAD_REQUEST, "An e-mail or contact id is required".to_string()))?;
    let email = deliverable_email(email)
        .ok_or((StatusCode::BAD_REQUEST, "Enter a valid e-mail address".to_string()))?;

    let existing = marketing_contacts::table
        .filter(marketing_contacts::branch_id.eq(branch_id))
        .filter(
            marketing_contacts::email
                .eq(email.as_str())
                .or(marketing_contacts::email.ilike(email.as_str())),
        )
        .select(marketing_contacts::id)
        .first::<Uuid>(conn)
        .optional()
        .map_err(|e| internal_error(&e, "add_member_lookup"))?;
    if let Some(id) = existing {
        return Ok(id);
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    diesel::insert_into(marketing_contacts::table)
        .values((
            marketing_contacts::id.eq(id),
            marketing_contacts::branch_id.eq(branch_id),
            marketing_contacts::email.eq(email.as_str()),
            marketing_contacts::name.eq(req.name.as_deref()),
            marketing_contacts::subscribed.eq(Some(true)),
            marketing_contacts::created_at.eq(now),
            marketing_contacts::updated_at.eq(now),
        ))
        .on_conflict_do_nothing()
        .execute(conn)
        .map_err(|e| internal_error(&e, "add_member_contact_insert"))?;
    Ok(id)
}

pub async fn add_member(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AddMemberRequest>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "add_member_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    if !list_in_branch(&mut conn, id, branch_id)? {
        return Err(not_found());
    }

    let contact_id = resolve_contact(&mut conn, branch_id, &req)?;
    let inserted = diesel::insert_into(marketing_list_contacts::table)
        .values((
            marketing_list_contacts::list_id.eq(id),
            marketing_list_contacts::contact_id.eq(contact_id),
            marketing_list_contacts::added_at.eq(Some(Utc::now())),
        ))
        .on_conflict_do_nothing()
        .execute(&mut conn)
        .map_err(|e| internal_error(&e, "add_member_insert"))?;
    let unique_count = refresh_counts(&mut conn, id, branch_id)?;

    Ok(Json(json!({
        "contact_id": contact_id,
        "added": inserted > 0,
        "duplicate": inserted == 0,
        "unique_count": unique_count,
    })))
}

pub async fn remove_member(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((id, contact_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "remove_member_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    if !list_in_branch(&mut conn, id, branch_id)? {
        return Err(not_found());
    }

    // Membership only: the contact row and its other lists stay untouched.
    let removed = diesel::delete(
        marketing_list_contacts::table
            .filter(marketing_list_contacts::list_id.eq(id))
            .filter(marketing_list_contacts::contact_id.eq(contact_id)),
    )
    .execute(&mut conn)
    .map_err(|e| internal_error(&e, "remove_member_delete"))?;
    let unique_count = refresh_counts(&mut conn, id, branch_id)?;

    Ok(Json(json!({
        "removed": removed > 0,
        "contact_id": contact_id,
        "unique_count": unique_count,
    })))
}

/// Contact picker source: the audience contact pool, never the whole org tree.
pub async fn search_contacts(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ContactSearchQuery>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "contact_search_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    let needle = query.q.unwrap_or_default().trim().to_lowercase();
    if needle.len() < 2 {
        return Ok(Json(json!({ "contacts": [] })));
    }
    let pattern = format!("%{}%", needle.replace('%', "").replace('_', ""));

    let contacts: Vec<ListMember> = marketing_contacts::table
        .filter(marketing_contacts::branch_id.eq(branch_id))
        .filter(
            marketing_contacts::email
                .ilike(pattern.clone())
                .or(marketing_contacts::name.ilike(pattern)),
        )
        .select((
            marketing_contacts::id,
            marketing_contacts::name,
            marketing_contacts::email,
            marketing_contacts::subscribed,
        ))
        .order(marketing_contacts::email.asc())
        .limit(20)
        .load(&mut conn)
        .map_err(|e| internal_error(&e, "contact_search_query"))?;

    Ok(Json(json!({ "contacts": contacts })))
}

#[cfg(test)]
mod tests {
    use super::deliverable_email;

    #[test]
    fn direct_add_normalizes_a_deliverable_address() {
        assert_eq!(
            deliverable_email("  Person@Example.ORG "),
            Some("person@example.org".to_string())
        );
    }

    #[test]
    fn direct_add_rejects_addresses_that_cannot_receive_mail() {
        assert_eq!(deliverable_email(""), None);
        assert_eq!(deliverable_email("missing-at.example.org"), None);
        assert_eq!(deliverable_email("@example.org"), None);
        assert_eq!(deliverable_email("person@"), None);
        assert_eq!(deliverable_email("a@b@example.org"), None);
        assert_eq!(deliverable_email("person @example.org"), None);
        assert_eq!(deliverable_email("person@example.org,other@example.org"), None);
        assert_eq!(deliverable_email("person\r\n@example.org"), None);
        assert_eq!(deliverable_email("person<example.org>"), None);
    }
}
