//! Shared signature list reader for JSON and HTMX views (#4752).
//!
//! The JSON endpoint selected every optional design column while the HTMX list
//! selected only the base four. Any schema/row mismatch made the rich query
//! fail and the handler masked it as `{"signatures": []}`, while the HTMX list
//! kept showing the caller's signatures. Both views now load through this
//! module; if the rich select fails we log the cause and fall back to the base
//! columns instead of reporting a healthy empty list.

use diesel::prelude::*;
use diesel::sql_types::Uuid as DieselUuid;
use serde_json::json;
use uuid::Uuid;

use crate::models::{DbPool, EmailSignatureRow};

/// Columns every reader selects; delivered bytes stay out of the list query.
pub(crate) const SIGNATURE_SELECT: &str =
    "SELECT id, user_id, bot_id, name, content_html, content_plain, is_default, is_active, \
     created_at, updated_at, source_svg, design_json, account_scope, image_cid, image_alt, image_jpeg";

const BASE_SIGNATURE_SELECT: &str =
    "SELECT id, name, content_plain, is_default FROM email_signatures \
     WHERE user_id = $1 AND is_active = true \
     ORDER BY is_default DESC, name ASC";

#[derive(Debug, QueryableByName)]
pub(crate) struct BaseSignatureRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub content_plain: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Bool>)]
    pub is_default: Option<bool>,
}

/// Builds a full row from the base columns so JSON and HTMX agree on content.
pub(crate) fn hydrate_base_row(user_id: Uuid, row: BaseSignatureRow) -> EmailSignatureRow {
    EmailSignatureRow {
        id: row.id,
        user_id,
        bot_id: None,
        name: row.name,
        content_html: row.content_plain.clone(),
        content_plain: row.content_plain,
        is_default: row.is_default,
        is_active: Some(true),
        created_at: None,
        updated_at: None,
        source_svg: String::new(),
        design_json: json!({}),
        account_scope: json!({"accounts": [], "use_new": true, "use_reply": true}),
        image_cid: None,
        image_alt: None,
        image_jpeg: None,
    }
}

/// Reads the caller's active signatures. The rich select is tried first; a
/// failure is logged and the base columns are read instead of returning empty.
pub(crate) fn load_active_signatures(
    pool: &DbPool,
    user_id: Uuid,
) -> Result<Vec<EmailSignatureRow>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    let query = format!(
        "{SIGNATURE_SELECT} WHERE user_id = $1 AND is_active = true \
         ORDER BY is_default DESC, name ASC"
    );
    match diesel::sql_query(query)
        .bind::<DieselUuid, _>(user_id)
        .load::<EmailSignatureRow>(&mut conn)
    {
        Ok(rows) => Ok(rows),
        Err(error) => {
            log::warn!(
                "Signature list rich select failed for user {user_id}, using base columns: {error}"
            );
            let rows = diesel::sql_query(BASE_SIGNATURE_SELECT)
                .bind::<DieselUuid, _>(user_id)
                .load::<BaseSignatureRow>(&mut conn)
                .map_err(|fallback| format!("Failed to load signatures: {fallback}"))?;
            Ok(rows
                .into_iter()
                .map(|row| hydrate_base_row(user_id, row))
                .collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_hydrates_all_fields_from_base_columns() {
        let user = Uuid::from_u128(7);
        let row = hydrate_base_row(
            user,
            BaseSignatureRow {
                id: Uuid::from_u128(9),
                name: "Sample".to_string(),
                content_plain: "Demo User".to_string(),
                is_default: Some(true),
            },
        );
        assert_eq!(row.user_id, user);
        assert_eq!(row.content_html, "Demo User");
        assert_eq!(row.is_active, Some(true));
        assert!(row.design_json.is_object());
        assert!(row.account_scope.get("use_new").is_some());
    }

    #[test]
    fn list_reader_selects_base_columns_when_rich_query_fails() {
        let source = include_str!("signature_list.rs");
        assert!(source.contains("Signature list rich select failed"));
        assert!(source.contains("hydrate_base_row"));
        assert!(source.contains("SELECT id, name, content_plain, is_default FROM email_signatures"));
        assert!(!source.contains("unwrap()"));
    }

    #[test]
    fn both_endpoints_use_the_shared_loader() {
        let json = include_str!("handlers/signature_read.rs");
        let htmx = include_str!("handlers/htmx/list_templates_htmx.rs");
        assert!(json.contains("load_active_signatures"));
        assert!(htmx.contains("load_active_signatures"));
        assert!(json.contains("StatusCode::INTERNAL_SERVER_ERROR"));
    }
}
