//! The constant SQL behind the resolver. Every query binds its values; no
//! identifier or value from a request is ever interpolated.

use super::grammar::LinkKind;

/// SQL that loads the subject (title + tenant/owner/visibility), one constant
/// per kind. `None` means the kind has no server-side table (documents and
/// sheets live in Drive), so only explicit links can describe it.
pub fn subject_sql(kind: LinkKind) -> Option<&'static str> {
    let sql = match kind {
        LinkKind::Contact => {
            "SELECT COALESCE(NULLIF(TRIM(COALESCE(first_name, '') || ' ' || COALESCE(last_name, '')), ''), email, 'contact') AS title, \
             org_id, owner_id, 'organization' AS visibility \
             FROM xrm_contacts WHERE id = $1 LIMIT 1"
        }
        LinkKind::Deal => {
            "SELECT name AS title, org_id, owner_id, 'organization' AS visibility \
             FROM xrm_opportunities WHERE id = $1 LIMIT 1"
        }
        LinkKind::Lead => {
            "SELECT title, org_id, owner_id, 'organization' AS visibility \
             FROM xrm_leads WHERE id = $1 LIMIT 1"
        }
        LinkKind::Account => {
            "SELECT name AS title, org_id, owner_id, 'organization' AS visibility \
             FROM xrm_accounts WHERE id = $1 LIMIT 1"
        }
        LinkKind::Person => {
            "SELECT COALESCE(NULLIF(TRIM(COALESCE(first_name, '') || ' ' || COALESCE(last_name, '')), ''), email, 'person') AS title, \
             org_id, user_id AS owner_id, 'organization' AS visibility \
             FROM people WHERE id = $1 AND is_active LIMIT 1"
        }
        LinkKind::Goal => {
            "SELECT title, org_id, owner_id, visibility FROM okr_objectives WHERE id = $1 LIMIT 1"
        }
        LinkKind::KeyResult => {
            "SELECT kr.title, o.org_id, o.owner_id, o.visibility \
             FROM okr_key_results kr JOIN okr_objectives o ON o.id = kr.objective_id \
             WHERE kr.id = $1 LIMIT 1"
        }
        // `tasks` is branch-scoped and carries no org column; the app already
        // narrowed the list to the signed-in branch. Only the subject title is
        // read here.
        LinkKind::Task => {
            "SELECT title, NULL::uuid AS org_id, assignee_id AS owner_id, 'organization' AS visibility \
             FROM tasks WHERE id = $1 LIMIT 1"
        }
        LinkKind::Ticket => {
            "SELECT subject AS title, org_id, NULL::uuid AS owner_id, 'organization' AS visibility \
             FROM support_tickets WHERE id = $1 LIMIT 1"
        }
        // A message is private to the account that owns it.
        LinkKind::Message => {
            "SELECT m.subject AS title, NULL::uuid AS org_id, a.user_id AS owner_id, 'private' AS visibility \
             FROM email_messages m JOIN user_email_accounts a ON a.id = m.account_id \
             WHERE m.id = $1 LIMIT 1"
        }
        LinkKind::Event => {
            "SELECT title, org_id, owner_id, visibility FROM calendar_events WHERE id = $1 LIMIT 1"
        }
        LinkKind::Project => {
            "SELECT name AS title, NULL::uuid AS org_id, NULL::uuid AS owner_id, 'organization' AS visibility \
             FROM projects WHERE id = $1 LIMIT 1"
        }
        LinkKind::Document
        | LinkKind::Sheet
        | LinkKind::Product
        | LinkKind::Branch
        | LinkKind::Supplier => return None,
    };
    Some(sql)
}

/// Natural-relation queries for one subject kind: `(kind, relation, sql)`.
/// The SQL is constant and binds `$1` = subject id, `$2` = its org.
pub fn relation_queries(kind: LinkKind) -> &'static [(LinkKind, &'static str, &'static str)] {
    match kind {
        LinkKind::Contact => &[
            (
                LinkKind::Deal,
                "deal",
                "SELECT id, name AS title FROM xrm_opportunities \
                 WHERE contact_id = $1 AND org_id = $2 ORDER BY updated_at DESC LIMIT 12",
            ),
            (
                LinkKind::Lead,
                "lead",
                "SELECT id, title FROM xrm_leads \
                 WHERE contact_id = $1 AND org_id = $2 ORDER BY updated_at DESC LIMIT 12",
            ),
            (
                LinkKind::Ticket,
                "ticket",
                "SELECT id, COALESCE(subject, ticket_number) AS title FROM support_tickets \
                 WHERE requester_id = $1 AND org_id = $2 ORDER BY updated_at DESC LIMIT 12",
            ),
        ],
        LinkKind::Deal => &[
            (
                LinkKind::Contact,
                "contact",
                "SELECT c.id, COALESCE(NULLIF(TRIM(COALESCE(c.first_name, '') || ' ' || COALESCE(c.last_name, '')), ''), c.email, 'contact') AS title \
                 FROM xrm_contacts c \
                 WHERE c.id = (SELECT contact_id FROM xrm_opportunities WHERE id = $1 AND org_id = $2) LIMIT 1",
            ),
            (
                LinkKind::Account,
                "account",
                "SELECT a.id, a.name AS title FROM xrm_accounts a \
                 WHERE a.id = (SELECT account_id FROM xrm_opportunities WHERE id = $1 AND org_id = $2) LIMIT 1",
            ),
        ],
        LinkKind::Ticket => &[
            (
                LinkKind::Contact,
                "requester",
                "SELECT c.id, COALESCE(NULLIF(TRIM(COALESCE(c.first_name, '') || ' ' || COALESCE(c.last_name, '')), ''), c.email, 'contact') AS title \
                 FROM xrm_contacts c \
                 WHERE c.id = (SELECT requester_id FROM support_tickets WHERE id = $1 AND org_id = $2) LIMIT 1",
            ),
            (
                LinkKind::Person,
                "assignee",
                "SELECT p.id, COALESCE(NULLIF(TRIM(COALESCE(p.first_name, '') || ' ' || COALESCE(p.last_name, '')), ''), p.email, 'person') AS title \
                 FROM people p \
                 WHERE p.user_id = (SELECT assignee_id FROM support_tickets WHERE id = $1) LIMIT 1",
            ),
        ],
        LinkKind::Task => &[
            (
                LinkKind::Person,
                "assignee",
                "SELECT p.id, COALESCE(NULLIF(TRIM(COALESCE(p.first_name, '') || ' ' || COALESCE(p.last_name, '')), ''), p.email, 'person') AS title \
                 FROM people p WHERE p.user_id = (SELECT assignee_id FROM tasks WHERE id = $1) LIMIT 1",
            ),
            (
                LinkKind::Task,
                "parent",
                "SELECT id, title FROM tasks WHERE id = (SELECT parent_id FROM tasks WHERE id = $1) LIMIT 1",
            ),
        ],
        LinkKind::Event => &[(
            LinkKind::Contact,
            "attendee",
            "SELECT DISTINCT c.id, COALESCE(NULLIF(TRIM(COALESCE(c.first_name, '') || ' ' || COALESCE(c.last_name, '')), ''), c.email, 'contact') AS title \
             FROM xrm_contacts c JOIN calendar_event_attendees a ON LOWER(a.email) = LOWER(c.email) \
             WHERE a.event_id = $1 AND c.org_id = $2 LIMIT 12",
        )],
        LinkKind::Project => &[(
            LinkKind::Task,
            "project_task",
            "SELECT id, title FROM tasks WHERE project_id = $1 LIMIT 12",
        )],
        _ => &[],
    }
}

/// Goal links written by the Goals picker (`POST /api/goals/links`).
///
/// The picker writes `source = activity`, `target = goal`, but a link created
/// through the generic `POST /api/links` may name the goal on either side. The
/// resolver reads both directions so the picker, the generic write, and the
/// Related panel render the same chip for one pair.
///
/// There is deliberately no `org_id` filter: the Goals API resolves its tenant
/// from the default bot, which can differ from the caller's organization on a
/// single-tenant deployment. The source activity id is globally unique and
/// every row is still filtered through [`can_read_goal`] before it is exposed.
///
/// `$1` = subject kind, `$2` = subject id.
pub const EXPLICIT_GOAL_LINKS_SQL: &str =
    "SELECT l.target_id AS goal_id, o.title AS goal_title, o.owner_id, o.visibility \
       FROM entity_links l JOIN okr_objectives o ON o.id::text = l.target_id AND o.org_id = l.org_id \
      WHERE l.source_kind = $1 AND l.source_id = $2 AND l.target_kind = 'goal' \
     UNION ALL \
     SELECT l.source_id AS goal_id, o.title AS goal_title, o.owner_id, o.visibility \
       FROM entity_links l JOIN okr_objectives o ON o.id::text = l.source_id AND o.org_id = l.org_id \
      WHERE l.target_kind = $1 AND l.target_id = $2 AND l.source_kind = 'goal' \
     LIMIT 12";

/// Both directions of the explicit link store, always tenant-scoped.
pub const EXPLICIT_LINKS_SQL: &str =
    "SELECT target_kind AS kind, target_id AS id, target_title AS title FROM entity_links \
     WHERE org_id = $1 AND source_kind = $2 AND source_id = $3 \
     UNION ALL \
     SELECT source_kind AS kind, source_id AS id, source_title AS title FROM entity_links \
     WHERE org_id = $1 AND target_kind = $2 AND target_id = $3 LIMIT 40";
