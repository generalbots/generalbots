//! Product API to delete one marketing contact together with its archived
//! campaign EML, respecting legal holds and list counters (#4659).

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use diesel::{OptionalExtension, PgConnection};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::list_members::{caller_branch, internal_error, refresh_counts};
use crate::schema::{marketing_contacts, marketing_list_contacts};
use crate::state::AppState;

enum DeleteError {
    Api((StatusCode, String)),
    Db(diesel::result::Error),
    Archive(String),
}

impl From<diesel::result::Error> for DeleteError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Db(error)
    }
}

impl From<String> for DeleteError {
    fn from(message: String) -> Self {
        Self::Archive(message)
    }
}

fn archive_error(error: &str, context: &str) -> (StatusCode, String) {
    let sanitized =
        botsecurity_core::error_sanitizer::log_and_sanitize_str(error, context, None);
    (StatusCode::INTERNAL_SERVER_ERROR, sanitized.error)
}

/// `DELETE /api/xrm/lists/contacts/:contact_id` — delete one contact row,
/// its list memberships and its non-held archived campaign emails.
pub async fn delete_contact(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal_error(&error, "contact_delete_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    let contact: Option<(Uuid, String)> = marketing_contacts::table
        .filter(marketing_contacts::id.eq(contact_id))
        .filter(marketing_contacts::branch_id.eq(branch_id))
        .select((marketing_contacts::id, marketing_contacts::email))
        .first(&mut conn)
        .optional()
        .map_err(|error| internal_error(&error, "contact_delete_lookup"))?;
    let Some((contact_id, email)) = contact else {
        return Err((StatusCode::NOT_FOUND, "Contact not found".to_string()));
    };
    let held = crate::campaign_eml::contact_archive_legal_hold(
        &mut conn,
        contact_id,
        Some(&email),
    )
    .map_err(|error| archive_error(&error, "contact_delete_legal_hold"))?;
    if held {
        return Err((
            StatusCode::CONFLICT,
            "contact is under legal hold; archived emails cannot be deleted".to_string(),
        ));
    }
    let list_ids: Vec<Uuid> = marketing_list_contacts::table
        .filter(marketing_list_contacts::contact_id.eq(contact_id))
        .select(marketing_list_contacts::list_id)
        .load(&mut conn)
        .map_err(|error| internal_error(&error, "contact_delete_lists"))?;
    let purged = conn
        .transaction::<usize, DeleteError, _>(|conn| {
            let purged =
                crate::campaign_eml::purge_contact_archive(conn, contact_id, Some(&email))?;
            diesel::delete(
                marketing_list_contacts::table
                    .filter(marketing_list_contacts::contact_id.eq(contact_id)),
            )
            .execute(conn)?;
            let removed = diesel::delete(
                marketing_contacts::table
                    .filter(marketing_contacts::id.eq(contact_id))
                    .filter(marketing_contacts::branch_id.eq(branch_id)),
            )
            .execute(conn)?;
            if removed == 0 {
                return Err(DeleteError::Api((
                    StatusCode::NOT_FOUND,
                    "Contact not found".to_string(),
                )));
            }
            refresh_affected_lists(conn, &list_ids, branch_id)?;
            Ok(purged)
        })
        .map_err(|error| match error {
            DeleteError::Api(api) => api,
            DeleteError::Db(db) => internal_error(&db, "contact_delete_tx"),
            DeleteError::Archive(message) => archive_error(&message, "contact_delete_archive"),
        })?;
    Ok(Json(json!({
        "status": "deleted",
        "contact_id": contact_id,
        "archived_emails_purged": purged,
    })))
}

fn refresh_affected_lists(
    conn: &mut PgConnection,
    list_ids: &[Uuid],
    branch_id: Uuid,
) -> Result<(), diesel::result::Error> {
    for list_id in list_ids {
        refresh_counts(conn, *list_id, branch_id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn contact_delete_wires_archive_purge_legal_hold_and_product_rows() {
        let source = include_str!("contact_delete.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(prod.contains("contact_archive_legal_hold"));
        assert!(prod.contains("purge_contact_archive"));
        assert!(prod.contains("StatusCode::CONFLICT"));
        assert!(prod.contains("marketing_contacts::table"));
        assert!(prod.contains("marketing_list_contacts::table"));
    }
}
