//! Read-only, caller-specific route admission for declared suite commands.
//! Handler and resource permissions still apply when the command is used.

use std::sync::{Arc, OnceLock};

use axum::{Extension, Json, extract::Query, http::{StatusCode, header}, response::{IntoResponse, Response}};
use serde::Deserialize;
use serde_json::json;

use crate::{
    core::bot::commands_derived::{DerivedCommand, derived_commands},
    security::{auth_api::types::AuthenticatedUser, rbac_middleware::RbacManager},
};

use super::commands;

#[derive(Deserialize)]
pub(super) struct CommandQuery {
    name: String,
}

fn decision(status: StatusCode, disposition: &str) -> Response {
    (
        status,
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(json!({ "disposition": disposition })),
    ).into_response()
}

pub(super) async fn command_access(
    Query(query): Query<CommandQuery>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(manager): Extension<Arc<RbacManager>>,
) -> Response {
    if query.name.is_empty() || query.name.len() > 160 {
        return decision(StatusCode::BAD_REQUEST, "unknown");
    }
    static DERIVED: OnceLock<Vec<DerivedCommand>> = OnceLock::new();
    let curated = commands::all_commands().iter().find(|command| command.name == query.name);
    let binding = if let Some(command) = curated {
        if command.admin_only && !(user.is_admin() || user.is_super_admin()) {
            return decision(StatusCode::OK, "denied");
        }
        commands::verb_endpoint(command.name).map(|endpoint| (endpoint.method, endpoint.path))
    } else {
        let Some(command) = DERIVED.get_or_init(derived_commands)
            .iter().find(|command| command.name == query.name) else {
            return decision(StatusCode::NOT_FOUND, "unknown");
        };
        if commands::admin_only_verb_binding(command.method, &command.path)
            && !(user.is_admin() || user.is_super_admin())
        {
            return decision(StatusCode::OK, "denied");
        }
        Some((command.method, command.path.as_str()))
    };
    let Some((method, path)) = binding else {
        return decision(StatusCode::OK, "context_required");
    };
    // A route template cannot prove the caller's access to a particular
    // document, record or tenant. Evaluate those at the normal command target.
    if path.split('/').any(|segment| segment.starts_with([':', '*', '{'])) {
        return decision(StatusCode::OK, "context_required");
    }
    let allowed = manager.check_route_access(path, method, &user).await.is_allowed();
    decision(StatusCode::OK, if allowed { "route_allowed" } else { "denied" })
}
