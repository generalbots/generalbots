use super::super::*;

/// #4287 — plain-language Project planning is one typed draft operation plus
/// a read-only question verb. Bulk work stays in the draft; never emit a click
/// per task.
pub(super) static PROJECT_PLANNING_OPS: &[AppCommand] = &[
    cmd(
        "project",
        "project.planning.draft",
        "Plan project schedule",
        "Route a plain-language project brief to a typed editable Project schedule draft (operation: create_or_update_draft, allocate_roster, level_resources, simulate_earlier or refine_scope). Extracts scope, horizon, headcount ceiling, start/finish date, calendar, budget and optional roster; returns the draft id to open in Project. Follow-ups bind the exact draft_id and project_id. Nothing is published or notified during intake; read-only questions use project.planning.question.",
        &[
            ("brief", "plain-language project request or follow-up"),
            ("draft_id", "optional existing planning draft id"),
            ("project_id", "optional active Project id to compare/update"),
            ("operation", "typed operation: create_or_update_draft, allocate_roster, level_resources, simulate_earlier or refine_scope"),
            ("start_date", "optional YYYY-MM-DD start date"),
            ("target_finish", "optional YYYY-MM-DD target finish date"),
            ("horizon_months", "optional requested horizon in months"),
            ("headcount_ceiling", "optional headcount ceiling"),
            ("budget", "optional budget amount"),
            ("currency", "optional currency code"),
            ("automation_enabled", "false when automation is disabled so the brief is preserved"),
            ("roster", "optional roster snapshot JSON"),
        ],
        Some("app://project?draft_id={draft_id?}"),
        false,
    ),
    cmd(
        "project",
        "project.planning.question",
        "Ask about project schedule",
        "Read-only question about an existing Project planning draft (overload, delay, critical path, missing info, revised deadline). Never changes the draft revision, tasks or Project rows; requires draft_id.",
        &[
            ("draft_id", "existing planning draft id"),
            ("project_id", "optional active Project id"),
            ("question", "read-only question, e.g. who is overloaded?"),
        ],
        Some("app://project?draft_id={draft_id}"),
        false,
    ),
];
