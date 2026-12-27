//! Deterministic, idempotent, branch-scoped ticket fixture.
//!
//! The fixture lives with the tickets app so a fresh tenant branch can get a
//! complete MVP data set (categories, SLA policies, canned responses, tags,
//! KB articles, tickets and comments) without touching shared migrations.
//! Every row carries the caller's `org_id`/`bot_id`/`branch_id` and uses an id
//! derived from that branch, so running the seeder twice is a no-op and two
//! tenants never collide.

use super::*;
use diesel::RunQueryDsl;

const FIXTURE_NAMESPACE: u128 = 0x6b1d_9f42_7c3a_5e10_8a21_d4f6_0c93_2b57;

/// Stable UUID derived from the branch and a fixture key (FNV-1a 128).
pub(crate) fn stable_id(branch_id: Uuid, key: &str) -> Uuid {
    let mut hash = FIXTURE_NAMESPACE ^ branch_id.as_u128();
    for byte in key.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        hash ^= hash >> 61;
    }
    let mut bytes = hash.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub(crate) fn branch_code(branch_id: Uuid) -> String {
    branch_id.simple().to_string().chars().take(8).collect()
}

pub(crate) fn fixture_ticket_number(branch_id: Uuid, index: u32) -> String {
    format!("MVP-{}-{index:03}", branch_code(branch_id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureSummary {
    pub inserted: usize,
}

#[derive(Clone, Copy)]
struct FixtureTicket {
    key: &'static str,
    number_index: u32,
    subject: &'static str,
    description: &'static str,
    status: &'static str,
    priority: &'static str,
    category: &'static str,
    requester_name: &'static str,
    requester_email: &'static str,
    tags: &'static str,
    age_hours: i32,
    due_hours: i32,
}

const FIXTURE_TICKETS: [FixtureTicket; 3] = [
    FixtureTicket {
        key: "ticket-1",
        number_index: 1,
        subject: "Sample: cannot sign in to the portal",
        description: "Customer reports the sign-in page rejects a valid password.",
        status: "open",
        priority: "urgent",
        category: "Technical",
        requester_name: "Sample Customer",
        requester_email: "customer@example.com",
        tags: "vip,billing",
        age_hours: 2,
        due_hours: 4,
    },
    FixtureTicket {
        key: "ticket-2",
        number_index: 2,
        subject: "Sample: invoice shows the wrong plan",
        description: "Customer asks for an invoice correction after upgrading.",
        status: "pending",
        priority: "high",
        category: "Billing",
        requester_name: "Sample Customer",
        requester_email: "customer@example.com",
        tags: "billing",
        age_hours: 6,
        due_hours: 24,
    },
    FixtureTicket {
        key: "ticket-3",
        number_index: 3,
        subject: "Sample: request a dark mode option",
        description: "Feature request recorded during onboarding.",
        status: "in_progress",
        priority: "medium",
        category: "Feature Request",
        requester_name: "Sample Customer",
        requester_email: "customer@example.com",
        tags: "bug",
        age_hours: 12,
        due_hours: 72,
    },
];

macro_rules! exec_sql {
    ($conn:expr, $query:expr) => {
        ($query).execute($conn).map_err(|e| e.to_string())?
    };
}

pub fn seed_ticket_fixture(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
) -> Result<FixtureSummary, String> {
    let mut inserted = 0usize;

    for (name, description) in [
        ("Technical", "Technical category"),
        ("Billing", "Billing category"),
        ("General", "General category"),
        ("Feature Request", "Feature Request category"),
    ] {
        let id = stable_id(branch_id, &format!("category:{name}"));
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_categories \
                 (id, org_id, bot_id, name, description, sort_order, is_active, created_at, branch_id) \
                 VALUES ($1, $2, $3, $4, $5, 1, TRUE, NOW(), $6) ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(name)
            .bind::<diesel::sql_types::Text, _>(description)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
        );
    }

    for (priority, response_hours, resolution_hours) in [
        ("urgent", 1i32, 4i32),
        ("high", 4, 24),
        ("medium", 8, 72),
        ("low", 24, 120),
    ] {
        let id = stable_id(branch_id, &format!("sla:{priority}"));
        let policy_name = format!("MVP {priority} SLA");
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_sla_policies \
                 (id, org_id, bot_id, name, priority, first_response_hours, resolution_hours, \
                  business_hours_only, is_active, created_at, updated_at, branch_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, FALSE, TRUE, NOW(), NOW(), $8) \
                 ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(&policy_name)
            .bind::<diesel::sql_types::Text, _>(priority)
            .bind::<diesel::sql_types::Integer, _>(response_hours)
            .bind::<diesel::sql_types::Integer, _>(resolution_hours)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
        );
    }

    for (key, title, content, shortcut) in [
        (
            "canned:password",
            "Password reset steps",
            "Ask the requester to open the sign-in page, choose Forgot password and follow the emailed link. Reply once the reset succeeds.",
            "reset",
        ),
        (
            "canned:billing",
            "Invoice correction",
            "We reviewed the invoice. The corrected document will be issued within one business day.",
            "invoice",
        ),
        (
            "canned:handoff",
            "Handoff summary",
            "This case is being handed to the next support tier. The summary includes the steps already tried.",
            "handoff",
        ),
    ] {
        let id = stable_id(branch_id, key);
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_canned_responses \
                 (id, org_id, bot_id, title, content, category, shortcut, is_active, created_at, updated_at, branch_id) \
                 VALUES ($1, $2, $3, $4, $5, NULL, $6, TRUE, NOW(), NOW(), $7) ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(title)
            .bind::<diesel::sql_types::Text, _>(content)
            .bind::<diesel::sql_types::Text, _>(shortcut)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
        );
    }

    for name in ["vip", "billing", "bug"] {
        let id = stable_id(branch_id, &format!("tag:{name}"));
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_tags \
                 (id, org_id, bot_id, name, created_at, branch_id) \
                 VALUES ($1, $2, $3, $4, NOW(), $5) ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(name)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
        );
    }

    for (key, title, body, category) in [
        (
            "kb:reset-password",
            "How to reset a password",
            "Open the sign-in page, choose Forgot password and follow the emailed link.",
            "Account",
        ),
        (
            "kb:invoice-faq",
            "Understanding invoice corrections",
            "Invoice corrections are issued when the billed plan differs from the subscribed plan.",
            "Billing",
        ),
    ] {
        let id = stable_id(branch_id, key);
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_kb_articles \
                 (id, org_id, branch_id, title, body, category, tags, is_published, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, ARRAY['mvp'], TRUE, NOW(), NOW()) ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Text, _>(title)
            .bind::<diesel::sql_types::Text, _>(body)
            .bind::<diesel::sql_types::Text, _>(category)
        );
    }

    let kb_first = stable_id(branch_id, "kb:reset-password");
    for (index, ticket) in FIXTURE_TICKETS.iter().enumerate() {
        let id = stable_id(branch_id, ticket.key);
        let number = fixture_ticket_number(branch_id, ticket.number_index);
        let custom_fields = if index == 0 {
            serde_json::json!({
                "kb_links": [{ "id": kb_first.to_string(), "title": "How to reset a password" }]
            })
            .to_string()
        } else {
            "{}".to_string()
        };
        let due_hours = ticket.due_hours.to_string();
        let age_hours = ticket.age_hours.to_string();
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO support_tickets \
                 (id, org_id, bot_id, ticket_number, subject, description, status, priority, category, \
                  source, requester_email, requester_name, assignee_id, due_date, tags, custom_fields, \
                  created_at, updated_at, branch_id, record_type) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'web', $10, $11, NULL, \
                         NOW() + ($12 || ' hours')::interval, \
                         string_to_array($13, ','), $14::jsonb, \
                         NOW() - ($15 || ' hours')::interval, NOW() - ($15 || ' hours')::interval, \
                         $16, 'ticket') ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(&number)
            .bind::<diesel::sql_types::Text, _>(ticket.subject)
            .bind::<diesel::sql_types::Text, _>(ticket.description)
            .bind::<diesel::sql_types::Text, _>(ticket.status)
            .bind::<diesel::sql_types::Text, _>(ticket.priority)
            .bind::<diesel::sql_types::Text, _>(ticket.category)
            .bind::<diesel::sql_types::Text, _>(ticket.requester_email)
            .bind::<diesel::sql_types::Text, _>(ticket.requester_name)
            .bind::<diesel::sql_types::Text, _>(&due_hours)
            .bind::<diesel::sql_types::Text, _>(ticket.tags)
            .bind::<diesel::sql_types::Text, _>(&custom_fields)
            .bind::<diesel::sql_types::Text, _>(&age_hours)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
        );
    }

    let first_ticket = stable_id(branch_id, "ticket-1");
    for (key, content, internal, age_minutes) in [
        (
            "comment:reply",
            "Thanks for reaching out. We are checking the sign-in issue now.",
            false,
            60,
        ),
        (
            "comment:note",
            "Internal note: reproduced on staging with the same account.",
            true,
            30,
        ),
    ] {
        let id = stable_id(branch_id, key);
        let age_minutes = age_minutes.to_string();
        inserted += exec_sql!(
            conn,
            diesel::sql_query(
                "INSERT INTO ticket_comments \
                 (id, ticket_id, author_name, content, is_internal, attachments, created_at) \
                 VALUES ($1, $2, 'Sample Agent', $3, $4, '[]'::jsonb, NOW() - ($5 || ' minutes')::interval) \
                 ON CONFLICT DO NOTHING"
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(first_ticket)
            .bind::<diesel::sql_types::Text, _>(content)
            .bind::<diesel::sql_types::Bool, _>(internal)
            .bind::<diesel::sql_types::Text, _>(&age_minutes)
        );
    }

    Ok(FixtureSummary { inserted })
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;
