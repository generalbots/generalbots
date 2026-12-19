use super::{bind, VerbEndpoint};

/// #4287 — REST bindings for the plain-language Project planning verbs.
/// Every path is registered in `endpoint_inventory::all_routes()`.
pub(super) static PROJECT_PLANNING_ENDPOINTS: &[VerbEndpoint] = &[
    bind(
        "project.planning.draft",
        "POST",
        "/api/project-planning/turn",
        &[
            ("project_id", "active_project_id"),
            ("request", "brief"),
        ],
        &[],
    ),
    bind(
        "project.planning.question",
        "POST",
        "/api/project-planning/drafts/:draft_id/question",
        &[],
        &[],
    ),
];
