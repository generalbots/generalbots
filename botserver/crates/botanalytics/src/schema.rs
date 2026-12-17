// Canonical definition lives in `botschema` (#1497).
pub use botschema::bots;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::organizations;
// Canonical definition lives in `botschema` (#1497).
pub use botschema::users;
// Canonical definition lives in `botschema` (#1497).
pub use botschema::okr_objectives;

pub use botschema::okr_key_results;

pub use botschema::okr_checkins;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::okr_templates;

// Canonical definition lives in `botschema` (#1497). Both tables were declared
// with no consumer until #3221 wired the audit trail and comments.
pub use botschema::okr_activity_log;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::okr_comments;

// Canonical definition lives in `botschema` (#1497). #3217 wired these two
// orphan-capable tables: rules that decide when a goal is dying and the alerts
// the crossings produce.
pub use botschema::okr_alert_rules;
pub use botschema::okr_alerts;

// Canonical definition lives in `botschema` (#1497). #3248 stores the manual
// grade override and the grade pinned at period end here; the score itself is
// derived from the key results on every read.
pub use botschema::okr_objective_grades;

// Canonical definition lives in `botschema` (#1497). #3251 — organization units
// and membership: the company → department → team tree and who leads/belongs to
// each unit.
pub use botschema::business_plans;

pub use botschema::okr_org_unit_members;
pub use botschema::okr_org_units;

// Canonical definition lives in `botschema` (#1497). #4270 — key result to
// engineering milestone links and append-only sign-off events.
pub use botschema::goal_milestone_events;
pub use botschema::goal_milestone_links;

// Canonical definition lives in `botschema` (#1497). #4280 — append-only
// approved commitment revisions for key results.
pub use botschema::okr_commitment_revisions;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::dashboards::dashboards;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::dashboards::dashboard_widgets;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::dashboards::dashboard_data_sources;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::dashboards::dashboard_filters;

// `organizations`, `users`, `dashboard_widgets` and `dashboard_filters` are
// The `allow_tables_to_appear_in_same_query!` list is unnecessary with Diesel 2.3
// once the pairs cross crates (#1497).
