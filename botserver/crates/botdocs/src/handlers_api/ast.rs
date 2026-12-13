//! #2451 (bounded slice) — compact structured read for the Docs app.
//!
//! `GET /api/docs/:id/ast` returns a page-addressable, token-budgeted view of a
//! document as flat nodes with *stable* ids. A stable id is derived from the
//! node's document order, kind, page and text — never from a random UUID or
//! from caller identity — so the same node keeps the same id across reads and
//! can be addressed later by a patch/preview endpoint (separate scope).
//!
//! Tenant isolation is inherited from [`crate::storage::load_document_from_drive`]:
//! it reads `{BUCKET}/users/{verified-owner}/docs/{id}.html`, so the bucket
//! (the branch/tenant boundary) and the verified `DocUser` namespace both
//! constrain the read. Nothing here accepts a caller-supplied bucket/owner and
//! no owner id, author name or other PII is copied into the response.
//!
//! #2452 — the read is also gated by the object ACL. The persisted grants in
//! `resource_permissions` (the same store the collab REST/WS layers use) are
//! projected into [`Acl`] and checked with [`decide`] before any node is built.
//! The old `doc.owner_id == user.id()` predicate is subsumed by that decision:
//! the namespace owner is the ACL owner and therefore still passes.

use crate::access_control::{decide, Action, Acl, Principal, Reason, Role};
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage::load_document_from_drive;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use diesel::prelude::*;
use diesel::sql_types::Text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[path = "ast_nodes.rs"]
mod ast_nodes;
use ast_nodes::*;

/// Schema version of the AST wire format. Bump when the node shape changes.
pub const AST_SCHEMA_VERSION: u32 = 2;
/// Default read budget, chosen to match the epic's "under 8k tokens" target.
pub const DEFAULT_AST_TOKEN_BUDGET: usize = 8_000;
/// Hard ceiling so an abusive `?tokens=` cannot request an unbounded response.
pub const MAX_AST_TOKEN_BUDGET: usize = 32_000;

/// Structured description of an equation node. `omml` carries the raw Office
/// math markup so a client can round-trip it even when the AST flavour is not
/// known; it never contains author/owner data, only the document's own markup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstMath {
    /// `inline` (`m:oMath`) or `display` (`m:oMathPara`).
    pub kind: String,
    /// Editor source when the block carried one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
    /// Raw OMML, capped at [`crate::math_omml::MAX_AST_OMML_CHARS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omml: Option<String>,
}

/// One addressable block in the document. Deliberately contains no author or
/// owner fields: ids are content-derived and the payload is structural only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstNode {
    /// Stable, deterministic id (`n-<hex>`), safe to use as a patch anchor.
    pub id: String,
    /// Block kind: `heading1`..`heading6`, `paragraph`, `equation`, etc.
    pub kind: String,
    /// 1-based page/section address (a new `h1` starts a new page).
    pub page: u32,
    /// 0-based document order, used as the stable cursor for paging.
    pub index: usize,
    /// Plain text of the block (inline markup stripped, entities decoded).
    pub text: String,
    /// Estimated token cost of `text` (~4 characters per token).
    pub tokens: usize,
    /// Equation payload; present only on `kind == "equation"` nodes (#3195).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub math: Option<AstMath>,
}

/// The compact AST response. It never includes `Document` fields such as
/// `owner_id`, `storage_path`, comments or track-change authors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstDocument {
    pub schema_version: u32,
    pub doc_id: String,
    pub version: u64,
    pub total_nodes: usize,
    pub total_pages: u32,
    pub returned_nodes: usize,
    pub budget_tokens: usize,
    pub used_tokens: usize,
    pub truncated: bool,
    /// Index to pass back as `?from=` to read the next window, when truncated.
    pub next_index: Option<usize>,
    pub nodes: Vec<AstNode>,
}

/// Query parameters for the AST read. All are optional.
#[derive(Debug, Default, Deserialize)]
pub struct AstQuery {
    /// Token budget; clamped to `[1, MAX_AST_TOKEN_BUDGET]`.
    pub tokens: Option<usize>,
    /// Return only nodes on this 1-based page/section.
    pub page: Option<u32>,
    /// Start at this node index (cursor from a previous `next_index`).
    pub from: Option<usize>,
}

/// Resource type of a Docs object in the shared permission store.
const DOCS_RESOURCE: &str = "docs";

/// One persisted grant. `resource_permissions` is the ACL store shared by the
/// collab REST and WebSocket layers (#2452).
#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct PermissionRow {
    #[diesel(sql_type = Text)]
    grantee_type: String,
    #[diesel(sql_type = Text)]
    grantee_id: String,
    #[diesel(sql_type = Text)]
    role: String,
}

/// Persisted role spelling → policy role. Unknown/legacy values fail closed.
fn policy_role(role: &str) -> Option<Role> {
    match role.trim().to_ascii_lowercase().as_str() {
        "viewer" => Some(Role::Viewer),
        "commenter" => Some(Role::Commenter),
        "editor" => Some(Role::Editor),
        "owner" => Some(Role::Owner),
        _ => None,
    }
}

/// Project the object's persisted grants into the pure ACL the policy core
/// consumes. No grant is invented: when the store is unavailable or empty the
/// ACL keeps the namespace owner only, which is the pre-#2452 boundary.
fn acl_from_permissions(state: &DocState, doc_id: &str, owner: &str, org: &str) -> Acl {
    let mut acl = Acl::new(org, owner);
    let Ok(mut conn) = state.pool.get() else {
        log::warn!("docs ast: permission store unavailable for {doc_id}");
        return acl;
    };
    let rows = diesel::sql_query(
        "SELECT grantee_type, grantee_id, role FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(DOCS_RESOURCE)
    .bind::<Text, _>(doc_id)
    .load::<PermissionRow>(&mut conn);
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("docs ast: permission lookup failed for {doc_id}: {e}");
            return acl;
        }
    };
    for row in rows {
        let Some(role) = policy_role(&row.role) else {
            continue;
        };
        match row.grantee_type.trim().to_ascii_lowercase().as_str() {
            "user" => acl.grant_user(row.grantee_id, role),
            // Group ids are recorded as written; `DocUser` carries no group
            // memberships, so a group grant cannot be matched here yet.
            "group" => acl.grant_group(row.grantee_id, role),
            _ => {}
        }
    }
    acl
}

/// Stable, non-sensitive code for a policy denial. The document id, owner,
/// tenant and raw error text are never put in the response.
fn reason_code(reason: &Reason) -> &'static str {
    match reason {
        Reason::Owner | Reason::UserGrant(_) | Reason::GroupGrant(_, _) | Reason::LinkGrant(_) => {
            "allowed"
        }
        Reason::NoIdentity => "no-identity",
        Reason::CrossTenant => "cross-tenant",
        Reason::NoGrant => "no-grant",
        Reason::NoLink | Reason::LinkTokenMismatch | Reason::LinkExpired => "link-invalid",
        Reason::OrgOnly => "org-only",
        Reason::PasswordRequired => "password-required",
        Reason::GuestsDisabled
        | Reason::GuestOnlyLink
        | Reason::GuestEmailMismatch
        | Reason::DomainNotAllowed => "guest-restricted",
        Reason::GuestActionNotAllowed(_) | Reason::InsufficientRole { .. } => {
            "insufficient-role"
        }
        Reason::DownloadDisabled | Reason::PrintDisabled | Reason::CopyDisabled => {
            "capability-disabled"
        }
    }
}

/// Typed refusal carrying a machine-readable cause, never the object body.
fn acl_denied(reason: &Reason) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "Document not found or access denied",
            "code": "docs_acl_denied",
            "reason": reason_code(reason),
        })),
    )
}

/// `GET /api/docs/:id/ast` — compact, tenant-scoped structured read.
pub async fn handle_docs_ast(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Query(query): Query<AstQuery>,
) -> Result<Json<AstDocument>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();
    let doc = match load_document_from_drive(&state, &user_id, &doc_id).await {
        Ok(Some(doc)) => doc,
        Ok(None) => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Document not found" })),
            ))
        }
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &e, "botdocs::ast", None)
                })),
            ))
        }
    };

    // #2452 — the read is gated by the object ACL, not by a bare ownership
    // comparison. The namespace owner is the ACL owner when no persisted grant
    // exists, so owners keep exactly the access they had before this check.
    let mut acl = acl_from_permissions(&state, &doc_id, &doc.owner_id, &state.bucket_name);
    // Collab stores grants under the verified user's email; Docs identifies the
    // same principal by id. Copy a matching grant under the id the policy sees.
    // #3371 — case-insensitive: a legacy mixed-case grant still authorizes.
    if let Some(role) = acl
        .user_grants
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(user.display_name()))
        .map(|(_, role)| *role)
    {
        acl.user_grants.entry(user_id.clone()).or_insert(role);
    }
    let principal = Principal::member(user_id.clone(), state.bucket_name.clone(), Vec::new());
    let decision = decide(&principal, Action::View, &acl, chrono::Utc::now());
    if !decision.is_allowed() {
        return Err(acl_denied(decision.reason()));
    }

    let all_nodes = html_to_ast_nodes(&doc.content);
    let total_nodes = all_nodes.len();
    let total_pages = all_nodes.iter().map(|n| n.page).max().unwrap_or(1);
    let budget = effective_budget(query.tokens);
    let from = query.from.unwrap_or(0);
    let page_nodes = select_page(all_nodes, query.page);
    let result = truncate_to_budget(page_nodes, budget, from);

    Ok(Json(AstDocument {
        schema_version: AST_SCHEMA_VERSION,
        doc_id: doc.id,
        version: doc.version,
        total_nodes,
        total_pages,
        returned_nodes: result.nodes.len(),
        budget_tokens: budget,
        used_tokens: result.used_tokens,
        truncated: result.truncated,
        next_index: result.next_index,
        nodes: result.nodes,
    }))
}

#[cfg(test)]
#[path = "ast_tests.rs"]
mod tests;
