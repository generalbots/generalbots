//! Relation resolver: `subject` in, permission-checked typed rows out.
//!
//! Two sources feed the panel:
//!
//! 1. **Natural relations** that already exist in the schema — a contact's
//!    deals/leads/tickets, a ticket's requester, a task's project and
//!    assignee, an objective's key results, an event's contacts, and the
//!    objective a contact owns (`xrm_contacts.owner_id` → `okr_objectives`).
//! 2. **Explicit links** in `entity_links`, for pairs the schema does not
//!    relate (a task and a drive document, two arbitrary records).
//!
//! Every table is addressed with a bind parameter and a constant SQL string;
//! no identifier or value from the request is ever interpolated.

use super::grammar::{EntityRef, LinkKind};
use super::model::{can_read_goal, can_read_org, Caller, LinkRow, RelatedPanel};
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use diesel::{PgConnection, QueryableByName, RunQueryDsl};

pub use super::resolve_sql::{
    relation_queries, subject_sql, EXPLICIT_GOAL_LINKS_SQL, EXPLICIT_LINKS_SQL,
};

/// A record may relate to many others; the panel keeps the most recent ones.
const LIMIT: i32 = 12;

#[derive(QueryableByName)]
struct SubjectRow {
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    org_id: Option<uuid::Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    owner_id: Option<uuid::Uuid>,
    #[diesel(sql_type = Text)]
    visibility: String,
}

#[derive(QueryableByName)]
struct PairRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    title: String,
}

#[derive(QueryableByName)]
struct ExplicitRow {
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    title: String,
}

/// Loads the subject and checks it is readable. `None` = "answer with an
/// empty panel", never an error that distinguishes missing from forbidden.
fn load_subject(
    conn: &mut PgConnection,
    caller: &Caller,
    reference: &EntityRef,
) -> Option<SubjectRow> {
    let sql = subject_sql(reference.kind())?;
    let Ok(id) = reference.id().parse::<uuid::Uuid>() else {
        return None;
    };
    let row = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(id)
        .get_result::<SubjectRow>(conn)
        .ok()?;
    if let Some(org) = row.org_id {
        if !can_read_org(caller, org) {
            return None;
        }
    }
    if matches!(reference.kind(), LinkKind::Goal | LinkKind::KeyResult)
        && !can_read_goal(
            caller,
            row.owner_id.unwrap_or_else(uuid::Uuid::nil),
            &row.visibility,
        )
    {
        return None;
    }
    // A message is private to its account owner (admin oversight included).
    if reference.kind() == LinkKind::Message && !caller.is_admin && row.owner_id != caller.user_id {
        return None;
    }
    Some(row)
}

/// The generic explicit-link routes must honor private Goals in either direction.
pub(super) fn goal_endpoints_visible(
    conn: &mut PgConnection,
    caller: &Caller,
    source: &EntityRef,
    target: &EntityRef,
) -> bool {
    [source, target].into_iter().all(|endpoint| {
        !matches!(endpoint.kind(), LinkKind::Goal | LinkKind::KeyResult)
            || load_subject(conn, caller, endpoint).is_some()
    })
}

fn load_pairs(
    conn: &mut PgConnection,
    sql: &'static str,
    subject: uuid::Uuid,
    org: Option<uuid::Uuid>,
) -> Vec<PairRow> {
    match org {
        Some(org) => diesel::sql_query(sql)
            .bind::<SqlUuid, _>(subject)
            .bind::<SqlUuid, _>(org)
            .load::<PairRow>(conn),
        // Kinds without an org column (tasks) relate through a one-bind query.
        None => diesel::sql_query(sql)
            .bind::<SqlUuid, _>(subject)
            .load::<PairRow>(conn),
    }
    .unwrap_or_else(|error| {
        log::warn!("links: relation query failed: {error}");
        Vec::new()
    })
}

fn add_pairs(panel: &mut RelatedPanel, kind: LinkKind, relation: &'static str, rows: Vec<PairRow>) {
    for row in rows {
        panel.push(LinkRow::new(kind, row.id.to_string(), row.title, relation));
    }
}

/// Both directions of the explicit link store, always tenant-scoped.

/// Explicit links, both directions. A missing `entity_links` table (server
/// started before the migration ran) degrades to natural relations only.
fn load_explicit(
    conn: &mut PgConnection,
    caller: &Caller,
    reference: &EntityRef,
) -> Vec<(LinkKind, String, String)> {
    // Admins without an organization binding keep the nil tenant scope, like
    // every other tenant-scoped reader in the server.
    let org = caller.org_id.unwrap_or_else(uuid::Uuid::nil);
    let rows = diesel::sql_query(EXPLICIT_LINKS_SQL)
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(reference.kind().as_str())
        .bind::<Text, _>(reference.id())
        .load::<ExplicitRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: explicit link query skipped: {error}");
            Vec::new()
        });
    rows.into_iter()
        .filter_map(|row| {
            let kind = LinkKind::from_name(&row.kind)?;
            // Stored titles can predate a privacy change. Re-read the target
            // under the same policy as a direct goal or key result request.
            let title = if matches!(kind, LinkKind::Goal | LinkKind::KeyResult) {
                let target = EntityRef::new(kind, row.id.clone()).ok()?;
                load_subject(conn, caller, &target)?.title
            } else {
                row.title
            };
            Some((kind, row.id, title))
        })
        .take(LIMIT as usize)
        .collect()
}

/// Goal links written by the Goals picker (`POST /api/goals/links`) carry the
/// goals bot's org, which may differ from the caller's current organization on
/// a single-tenant deployment (the Goals API resolves its tenant from the
/// default bot, not from the caller). Read those rows by subject and keep only
/// the goals the caller may read, so the picker and this panel show the same
/// record instead of two different tenants' views of it.
fn load_explicit_goals(
    conn: &mut PgConnection,
    caller: &Caller,
    reference: &EntityRef,
) -> Vec<(LinkKind, String, String)> {
    if reference.kind() == LinkKind::Goal {
        return Vec::new();
    }
    #[derive(QueryableByName)]
    struct GoalLinkRow {
        #[diesel(sql_type = Text)]
        goal_id: String,
        #[diesel(sql_type = Text)]
        goal_title: String,
        #[diesel(sql_type = SqlUuid)]
        owner_id: uuid::Uuid,
        #[diesel(sql_type = Text)]
        visibility: String,
    }
    let rows = diesel::sql_query(EXPLICIT_GOAL_LINKS_SQL)
        .bind::<Text, _>(reference.kind().as_str())
        .bind::<Text, _>(reference.id())
        .load::<GoalLinkRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: explicit goal link query skipped: {error}");
            Vec::new()
        });
    rows.into_iter()
        .filter(|row| can_read_goal(caller, row.owner_id, &row.visibility))
        .map(|row| (LinkKind::Goal, row.goal_id, row.goal_title))
        .collect()
}

/// Resolves one subject into a permission-filtered panel. Never errors: an
/// unknown id, a foreign record and a broken query all answer "nothing here".
pub fn resolve(conn: &mut PgConnection, caller: &Caller, reference: &EntityRef) -> RelatedPanel {
    let Some(subject) = load_subject(conn, caller, reference) else {
        // Documents/sheets have no table of their own: their panel is whatever
        // explicit links name, so probe them before declaring the subject
        // unknown.
        let mut panel = RelatedPanel::unavailable(reference);
        if matches!(reference.kind(), LinkKind::Goal | LinkKind::KeyResult) {
            return panel;
        }
        for (kind, id, title) in load_explicit(conn, caller, reference) {
            panel.push(LinkRow::new(kind, id, title, "explicit"));
        }
        for (kind, id, title) in load_explicit_goals(conn, caller, reference) {
            panel.push(LinkRow::new(kind, id, title, "explicit"));
        }
        if panel.rows.is_empty() {
            return panel;
        }
        panel.found = true;
        return panel.finish();
    };
    let mut panel = RelatedPanel::new(reference, subject.title);
    let Ok(subject_id) = reference.id().parse::<uuid::Uuid>() else {
        return RelatedPanel::unavailable(reference);
    };
    for (kind, relation, sql) in relation_queries(reference.kind()) {
        add_pairs(
            &mut panel,
            *kind,
            relation,
            load_pairs(conn, sql, subject_id, subject.org_id),
        );
    }
    // Contact → objective via the contact owner (#3219).
    if reference.kind() == LinkKind::Contact {
        if let (Some(owner), Some(org)) = (subject.owner_id, subject.org_id) {
            let reader = caller.user_id.unwrap_or_else(uuid::Uuid::nil);
            let rows = diesel::sql_query(
                "SELECT id, title FROM okr_objectives \
                 WHERE owner_id = $1 AND org_id = $2 \
                   AND (lower(visibility) IN ('team', 'organization', 'public') OR owner_id = $3) \
                 ORDER BY updated_at DESC LIMIT 12",
            )
            .bind::<SqlUuid, _>(owner)
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(reader)
            .load::<PairRow>(conn)
            .unwrap_or_else(|error| {
                log::warn!("links: contact→goal query failed: {error}");
                Vec::new()
            });
            add_pairs(&mut panel, LinkKind::Goal, "owner", rows);
        }
    }
    if reference.kind() == LinkKind::Goal {
        let reader = caller.user_id.unwrap_or_else(uuid::Uuid::nil);
        // The inverse of contact → goal (same owner): the contact the user
        // came from is listed here too.
        let owners_contacts = diesel::sql_query(
            "SELECT c.id, COALESCE(NULLIF(TRIM(COALESCE(c.first_name, '') || ' ' || COALESCE(c.last_name, '')), ''), c.email, 'contact') AS title \
             FROM xrm_contacts c \
             WHERE c.owner_id = (SELECT owner_id FROM okr_objectives WHERE id = $1) \
               AND c.org_id = $2 ORDER BY c.updated_at DESC LIMIT 12",
        )
        .bind::<SqlUuid, _>(subject_id)
        .bind::<SqlUuid, _>(subject.org_id.unwrap_or_else(uuid::Uuid::nil))
        .load::<PairRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: goal owner contact query failed: {error}");
            Vec::new()
        });
        add_pairs(&mut panel, LinkKind::Contact, "owner", owners_contacts);
        let parent = diesel::sql_query(
            "SELECT id, title FROM okr_objectives WHERE id = \
             (SELECT parent_id FROM okr_objectives WHERE id = $1) \
             AND (lower(visibility) IN ('team', 'organization', 'public') OR owner_id = $2) LIMIT 1",
        )
        .bind::<SqlUuid, _>(subject_id)
        .bind::<SqlUuid, _>(reader)
        .load::<PairRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: goal parent query failed: {error}");
            Vec::new()
        });
        add_pairs(&mut panel, LinkKind::Goal, "parent", parent);
        let children = diesel::sql_query(
            "SELECT id, title FROM okr_objectives WHERE parent_id = $1 \
             AND (lower(visibility) IN ('team', 'organization', 'public') OR owner_id = $2) ORDER BY title LIMIT 12",
        )
        .bind::<SqlUuid, _>(subject_id)
        .bind::<SqlUuid, _>(reader)
        .load::<PairRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: goal children query failed: {error}");
            Vec::new()
        });
        add_pairs(&mut panel, LinkKind::Goal, "child", children);
        let krs = diesel::sql_query(
            "SELECT id, title FROM okr_key_results WHERE objective_id = $1 \
             ORDER BY title LIMIT 12",
        )
        .bind::<SqlUuid, _>(subject_id)
        .load::<PairRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: goal KR query failed: {error}");
            Vec::new()
        });
        add_pairs(&mut panel, LinkKind::KeyResult, "key_result", krs);
    }
    if reference.kind() == LinkKind::Task {
        let project = diesel::sql_query(
            "SELECT p.id, p.name AS title FROM projects p \
             WHERE p.id = (SELECT project_id FROM tasks WHERE id = $1) LIMIT 1",
        )
        .bind::<SqlUuid, _>(subject_id)
        .load::<PairRow>(conn)
        .unwrap_or_else(|error| {
            log::warn!("links: task project query failed: {error}");
            Vec::new()
        });
        add_pairs(&mut panel, LinkKind::Project, "project", project);
    }
    for (kind, id, title) in load_explicit(conn, caller, reference) {
        panel.push(LinkRow::new(kind, id, title, "explicit"));
    }
    for (kind, id, title) in load_explicit_goals(conn, caller, reference) {
        panel.push(LinkRow::new(kind, id, title, "explicit"));
    }
    panel.finish()
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod resolve_tests;
