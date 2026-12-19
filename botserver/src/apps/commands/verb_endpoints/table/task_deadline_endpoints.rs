use super::{VerbEndpoint, bind};

/// #4302 — REST bindings for the human-task deadline, follow-up and transfer
/// verbs declared in `app_commands_extra/table/task_deadline_ops.rs`.
///
/// Every path is a registered route in `endpoint_inventory::all_routes()`;
/// `task_id` is renamed onto the route's `:id` segment, and the policy verbs
/// pin their `action` so preview never writes and approve/pause/resume name the
/// exact lifecycle transition. The preview binding carries an ignored marker
/// field so a preview with no optional filters still sends a JSON object body
/// to the `Json<RedistributionPreviewRequest>` handler.
pub(super) static TASK_DEADLINE_ENDPOINTS: &[VerbEndpoint] = &[
    bind("tasks.list", "GET", "/api/tasks", &[], &[]),
    bind(
        "tasks.deadlines.overdue",
        "GET",
        "/api/tasks/deadlines/overdue",
        &[],
        &[],
    ),
    bind(
        "tasks.deadlines.due_soon",
        "GET",
        "/api/tasks/deadlines/due-soon",
        &[],
        &[],
    ),
    bind(
        "tasks.deadlines.overview",
        "GET",
        "/api/tasks/deadlines/overview",
        &[],
        &[],
    ),
    bind(
        "tasks.deadline.inspect",
        "GET",
        "/api/tasks/:id/deadline",
        &[("task_id", "id")],
        &[],
    ),
    bind(
        "tasks.deadline.preview",
        "POST",
        "/api/tasks/:id/deadline/policy",
        &[("task_id", "id")],
        &[("action", "preview")],
    ),
    bind(
        "tasks.deadline.approve",
        "POST",
        "/api/tasks/:id/deadline/policy",
        &[("task_id", "id")],
        &[("action", "approve")],
    ),
    bind(
        "tasks.deadline.pause",
        "POST",
        "/api/tasks/:id/deadline/policy",
        &[("task_id", "id")],
        &[("action", "pause")],
    ),
    bind(
        "tasks.deadline.resume",
        "POST",
        "/api/tasks/:id/deadline/policy",
        &[("task_id", "id")],
        &[("action", "resume")],
    ),
    bind(
        "tasks.deadline.respond",
        "POST",
        "/api/tasks/:id/deadline/respond",
        &[("task_id", "id")],
        &[],
    ),
    bind(
        "tasks.deadline.eta.review",
        "POST",
        "/api/tasks/:id/deadline/eta/approve",
        &[("task_id", "id")],
        &[],
    ),
    bind(
        "tasks.redistribution.preview",
        "POST",
        "/api/tasks/:id/redistribution-preview",
        &[("task_id", "id")],
        &[("preview", "true")],
    ),
    bind(
        "tasks.redistribution.execute",
        "POST",
        "/api/tasks/:id/redistribution-execute",
        &[("task_id", "id")],
        &[],
    ),
];
