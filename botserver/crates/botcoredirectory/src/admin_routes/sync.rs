//! #3154 — the directory → RBAC sync.
//!
//! SCIM groups are stored as Zitadel organization metadata; the SCIM handlers
//! already mirror each write into `rbac_groups` / `rbac_user_groups`, but a
//! deployment also needs a repeatable reconciliation for rows that were
//! created before the mirror existed (or while the mapping was off). Running
//! it twice must not create a second group or a duplicate membership —
//! criterion 8.
//!
//! The sync is deliberately one-way (directory → GB RBAC) and idempotent: every
//! statement in [`crate::scim::group_rbac::apply_group`] is
//! `ON CONFLICT … DO NOTHING`. Unmapped groups are counted and skipped.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use diesel::RunQueryDsl;
use std::sync::Arc;

use super::{error_body, missing_directory, ApiError};

/// `POST /api/directory/sync`
pub async fn run_sync(State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, ApiError> {
    let groups = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        crate::scim::org_metadata::list_groups(&*auth_service).await
    };
    let groups = match groups {
        Ok(groups) => groups,
        Err(refusal) => {
            crate::audit::record(
                "sync_directory_groups",
                "admin",
                "directory",
                &format!("failed: {refusal}"),
            );
            return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
        }
    };

    let map = crate::rbac_mapping::GroupRoleMap::deployment_map(&state.conn);
    let mut conn = state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, error_body(&format!("database unavailable: {e}"))))?;

    let before = counts(&mut conn)?;
    let mut mapped = 0usize;
    let mut unmapped = 0usize;
    let mut members_linked = 0usize;
    let mut members_unresolved = 0usize;

    for (key, value) in &groups {
        let Some(name) = value.get("name").and_then(|n| n.as_str()) else {
            log::warn!("directory sync: {key} has no group name");
            continue;
        };
        let members: Vec<String> = value
            .get("members")
            .and_then(|m| m.as_array())
            .map(|members| {
                members
                    .iter()
                    .filter_map(|member| member.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !map.is_mapped(name) {
            unmapped += 1;
            continue;
        }
        match crate::scim::group_rbac::apply_group(&mut conn, &map, name, &members) {
            Ok(outcome) => {
                mapped += 1;
                members_linked += outcome.members_linked;
                members_unresolved += outcome.members_unresolved;
            }
            Err(error) => {
                crate::audit::record(
                    "sync_directory_groups",
                    "admin",
                    name,
                    &format!("failed: {error}"),
                );
                return Err((StatusCode::INTERNAL_SERVER_ERROR, error_body(&error)));
            }
        }
    }
    let after = counts(&mut conn)?;

    crate::audit::record(
        "sync_directory_groups",
        "admin",
        "directory",
        &format!(
            "ok: groups_seen={} mapped={mapped} unmapped={unmapped} \
             rbac_groups={}->{} memberships={}->{}",
            groups.len(),
            before.groups,
            after.groups,
            before.memberships,
            after.memberships
        ),
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "groups_seen": groups.len(),
        "mapped": mapped,
        "unmapped": unmapped,
        "members_linked": members_linked,
        "members_unresolved": members_unresolved,
        "rbac_groups": { "before": before.groups, "after": after.groups },
        "rbac_memberships": { "before": before.memberships, "after": after.memberships },
        "idempotent": before.groups == after.groups && before.memberships == after.memberships,
    })))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counts {
    groups: i64,
    memberships: i64,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

fn counts(conn: &mut diesel::PgConnection) -> Result<Counts, ApiError> {
    let groups = diesel::sql_query("SELECT COUNT(*)::bigint AS count FROM rbac_groups")
        .get_result::<CountRow>(conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                error_body(&format!("counting rbac_groups failed: {e}")),
            )
        })?
        .count;
    let memberships = diesel::sql_query("SELECT COUNT(*)::bigint AS count FROM rbac_user_groups")
        .get_result::<CountRow>(conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                error_body(&format!("counting rbac_user_groups failed: {e}")),
            )
        })?
        .count;
    Ok(Counts { groups, memberships })
}
