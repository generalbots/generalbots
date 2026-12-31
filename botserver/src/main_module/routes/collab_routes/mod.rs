// Cross-app collaboration API — threaded comments with @-mentions and emoji
// reactions, plus presence (viewing/typing) on any resource. Resources are
// addressed generically (resource_type + resource_id) so drive files, sheets,
// docs, tasks and calendar events all share one layer.
//
// All endpoints are authenticated (JWT via the platform auth middleware,
// which inserts `AuthenticatedUser` before handlers run).

use crate::security::auth_api::types::AuthenticatedUser;
use axum::{
    Extension, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::{delete, get, post},
};
use botcore::shared::state::AppState;
use diesel::PgConnection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

// #1370 — this module used to be a 2204-line file. It is split by
// responsibility: helpers (identity/role/activity plumbing), dto (request and
// response payloads), comments, engagement (reactions, resolve, presence,
// activity), versions and permissions. Items that handlers share are
// re-exported here; the route table stays in this root.
// Authorization predicates, split out of `helpers` so that module stays under
// the 450-line ceiling; every call site keeps resolving through the glob
// re-export below.
mod access;
mod comments;
mod dto;
mod engagement;
mod helpers;
mod link_inventory;
// #3716 — the conditional snapshot commit is split out of `versions.rs` so
// both modules stay inside the size limit.
mod snapshot;
// #3370 — the server-backed in-app notification feed (bell) and the share
// dispatch that writes into it.
mod notifications;
// Share links (#3059) moved out of `permissions` so that module stays under the
// 450-line ceiling; the handlers keep resolving through the glob re-export.
mod links;
// The platform sender is shared by mention email and the weekly digest
// (#1813); compile it whenever either delivery path is enabled.
#[cfg(any(feature = "mail", feature = "digest"))]
pub(crate) mod notification_email;
mod permissions;
// #3370/#3371 — canonical share recipients and notification dispatch. Kept out
// of `permissions` so both modules stay well under the 450-line ceiling.
mod share_notify;
// The email half of the same dispatch; only builds with a notification
// transport compile it.
#[cfg(any(feature = "mail", feature = "digest"))]
mod share_email;
// #2452 — ownership transfer: local-user target resolution plus pure,
// unit-tested validation/authorization rules (no Zitadel round trip).
mod transfer;
// #2448 criterion 4 — the live, session-scoped, single-use agent-batch undo
// endpoint consuming the typed `core::bot::consent_gate::undo` model. The
// model is only compiled with the `consent` feature, so gate this route too.
#[cfg(feature = "consent")]
mod undo;
// #2448 — authenticated test/UAT recorder for agent batches. Not a production
// writer: it exists only so the chat-native undo verb can be exercised until
// the real batch executor records before-states itself.
#[cfg(feature = "consent")]
mod undo_seed;
mod versions;

pub(crate) use access::*;
pub use comments::*;
pub use dto::*;
pub use engagement::*;
pub(crate) use helpers::*;
pub use link_inventory::*;
pub use links::*;
pub use notifications::*;
pub use permissions::*;
pub use snapshot::*;
pub(crate) use share_notify::*;
#[cfg(any(feature = "mail", feature = "digest"))]
pub(crate) use share_email::*;
pub use transfer::*;
#[cfg(feature = "consent")]
pub use undo::*;
#[cfg(feature = "consent")]
pub use undo_seed::*;
pub use versions::*;

pub fn configure_collab_routes() -> Router<Arc<AppState>> {
    let router = Router::new()
        .route(
            "/api/activity",
            get(list_activity).post(record_activity_event),
        )
        .route(
            "/api/collab/comments",
            get(list_comments).post(create_comment),
        )
        .route("/api/collab/comments/:id", delete(delete_comment))
        .route("/api/collab/comments/:id/resolve", post(resolve_comment))
        .route("/api/collab/comments/:id/reactions", post(toggle_reaction))
        .route("/api/collab/comments/read", post(mark_comments_read))
        .route("/api/collab/comments/unread", get(unread_count))
        .route("/api/collab/mentions/me", get(my_mentions))
        .route(
            "/api/collab/permissions",
            get(list_permissions)
                .post(grant_permission)
                .delete(revoke_permission),
        )
        .route("/api/collab/permissions/transfer", post(transfer_ownership))
        .route("/api/collab/permissions/me", get(my_role))
        // #3370 — in-app notification feed. Static path only; the push
        // subscription routes from `api::push` keep their own namespace.
        .route("/api/notifications", get(list_notifications))
        .route("/api/notifications/read", post(mark_notifications_read))
        .route("/api/notifications/unread", post(mark_notifications_unread))
        .route("/api/notifications/acted", post(mark_notifications_acted))
        .route("/api/notifications/clear", post(clear_notifications))
        .route("/api/collab/links", get(list_links).post(create_link))
        // #2452 — registration order matters: axum matches paths in insertion
        // order, so the static inventory path must precede `/:token` or "all"
        // would be parsed as a link token.
        .route("/api/collab/links/all", get(list_all_links))
        .route("/api/collab/links/:token", delete(revoke_link))
        .route(
            "/api/collab/presence",
            get(list_presence).post(update_presence),
        )
        .route(
            "/api/collab/versions",
            get(list_versions).post(snapshot_version),
        )
        .route("/api/collab/versions/:id", get(get_version))
        .route("/api/collab/versions/:id/restore", post(restore_version))
        .route("/api/collab/versions/:id/name", post(name_version));
    // #2448 criterion 4 — one command undoes the caller's last agent batch.
    #[cfg(feature = "consent")]
    let router = router.route("/api/collab/undo", post(undo_batch));
    // #2448 — authenticated test/UAT seed recorder (distinct exact path).
    #[cfg(feature = "consent")]
    let router = router.route("/api/collab/undo/seed", post(seed_undo_batch));
    router.merge(super::collab_ops::configure_collab_ops_routes())
}
