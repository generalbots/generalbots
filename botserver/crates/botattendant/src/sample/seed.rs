//! Insert statements for the deterministic Attendant sample fixture (#4727).

use chrono::{Duration, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{
    Array, BigInt, Bool, Bytea, Date, Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid,
};
use diesel::{sql_query, OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use super::data::{
    session_spec, AGENTS, ATTACHMENT, CANNED_RESPONSES, MESSAGES, SESSIONS, SUPPORT_QUEUE, TAGS,
    TRANSFER, WRAP_UP_CODES, WRAP_UP_RECORD,
};
use super::{sample_row_id, SeedOutcome};

const MODULE: &str = "attendant";

fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    sample_row_id(branch, MODULE, key)
}

fn ensure_support_queue(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<Uuid, diesel::result::Error> {
    let existing: Option<Uuid> = crate::schema::attendant_queues::table
        .filter(crate::schema::attendant_queues::branch_id.eq(Some(branch)))
        .filter(crate::schema::attendant_queues::name.eq(SUPPORT_QUEUE.name))
        .filter(crate::schema::attendant_queues::is_active.eq(true))
        .order(crate::schema::attendant_queues::created_at.asc())
        .select(crate::schema::attendant_queues::id)
        .first(conn)
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = fixture_id(branch, SUPPORT_QUEUE.key);
    let now = Utc::now();
    let inserted = sql_query(
        "INSERT INTO attendant_queues (id, org_id, bot_id, name, description, priority, \
         max_wait_minutes, auto_assign, working_hours, is_active, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb, $10, $11, $11, $12) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(SUPPORT_QUEUE.name)
    .bind::<Text, _>(SUPPORT_QUEUE.description)
    .bind::<Integer, _>(SUPPORT_QUEUE.priority)
    .bind::<Integer, _>(SUPPORT_QUEUE.max_wait_minutes)
    .bind::<Bool, _>(true)
    .bind::<Text, _>("{}")
    .bind::<Bool, _>(true)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;
    outcome.queues_inserted += inserted;
    Ok(id)
}

fn insert_agents_and_queue_agents(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    queue_id: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in AGENTS {
        let agent_id = fixture_id(branch, spec.key);
        let inserted = sql_query(
            "INSERT INTO attendant_agent_status (id, org_id, bot_id, agent_id, status, \
             status_message, current_sessions, max_sessions, last_activity_at, break_started_at, \
             break_reason, available_since, created_at, updated_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 0, 5, $7, NULL, NULL, $7, $7, $7, $8) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, &format!("{}:status", spec.key)))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<SqlUuid, _>(agent_id)
        .bind::<Text, _>(spec.status)
        .bind::<Text, _>(spec.status_message)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.agents_inserted += inserted;

        let queue_agent_inserted = sql_query(
            "INSERT INTO attendant_queue_agents (id, queue_id, agent_id, max_concurrent, \
             priority, is_active, created_at) VALUES ($1, $2, $3, 3, 0, true, $4) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, &format!("{}:queue-agent", spec.key)))
        .bind::<SqlUuid, _>(queue_id)
        .bind::<SqlUuid, _>(agent_id)
        .bind::<Timestamptz, _>(now)
        .execute(conn)?;
        outcome.queue_agents_inserted += queue_agent_inserted;
    }
    Ok(())
}

fn insert_tags_canned_and_codes(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    queue_id: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in TAGS {
        let inserted = sql_query(
            "INSERT INTO attendant_tags (id, org_id, bot_id, name, color, description, \
             is_active, created_at, branch_id) VALUES ($1, $2, $3, $4, NULL, $5, true, $6, $7) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, spec.key))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(spec.name)
        .bind::<Text, _>(spec.description)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.tags_inserted += inserted;
    }
    for spec in CANNED_RESPONSES {
        let inserted = sql_query(
            "INSERT INTO attendant_canned_responses (id, org_id, bot_id, title, content, \
             shortcut, category, queue_id, is_active, usage_count, created_by, created_at, \
             updated_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'General', $7, true, 0, NULL, $8, $8, $9) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, spec.key))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(spec.title)
        .bind::<Text, _>(spec.content)
        .bind::<Text, _>(spec.shortcut)
        .bind::<SqlUuid, _>(queue_id)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.canned_inserted += inserted;
    }
    for spec in WRAP_UP_CODES {
        let inserted = sql_query(
            "INSERT INTO attendant_wrap_up_codes (id, org_id, bot_id, code, name, description, \
             requires_notes, is_active, created_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8, $9) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, spec.key))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(spec.code)
        .bind::<Text, _>(spec.name)
        .bind::<Text, _>(spec.description)
        .bind::<Bool, _>(spec.requires_notes)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.wrap_up_codes_inserted += inserted;
    }
    Ok(())
}

fn insert_sessions(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    queue_id: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in SESSIONS {
        let started_at = now - Duration::minutes(spec.started_minutes_ago);
        let assigned_at = spec
            .assigned_minutes_ago
            .map(|minutes| now - Duration::minutes(minutes));
        let ended_at = spec
            .ended_minutes_ago
            .map(|minutes| now - Duration::minutes(minutes));
        let wait_seconds = assigned_at
            .map(|assigned| (assigned - started_at).num_seconds().clamp(0, i32::MAX as i64) as i32);
        let handle_seconds = match (assigned_at, ended_at) {
            (Some(assigned), Some(ended)) => {
                Some((ended - assigned).num_seconds().clamp(0, i32::MAX as i64) as i32)
            }
            _ => None,
        };
        let first_response_at = assigned_at.map(|assigned| assigned + Duration::seconds(60));
        let agent_id = spec.agent_key.map(|key| fixture_id(branch, key));
        let tags: Vec<Option<String>> = spec
            .tags
            .iter()
            .map(|tag| Some((*tag).to_string()))
            .collect();
        let metadata = format!(
            "{{\"fixture\":\"attendant-sample\",\"session_key\":\"{}\"}}",
            spec.key
        );
        let inserted = sql_query(
            "INSERT INTO attendant_sessions (id, org_id, bot_id, session_number, channel, \
             customer_id, customer_name, customer_email, customer_phone, status, priority, \
             agent_id, queue_id, subject, initial_message, started_at, assigned_at, \
             first_response_at, ended_at, wait_time_seconds, handle_time_seconds, \
             satisfaction_rating, satisfaction_comment, tags, metadata, notes, transfer_count, \
             created_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, NULL, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
             $16, $17, $18, $19, $20, NULL, NULL, $21, $22::jsonb, $23, $24, $25, $26) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, spec.key))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(spec.session_number)
        .bind::<Text, _>(spec.channel)
        .bind::<Text, _>(spec.customer_name)
        .bind::<Text, _>(spec.customer_email)
        .bind::<Text, _>(spec.customer_phone)
        .bind::<Text, _>(spec.status)
        .bind::<Integer, _>(spec.priority)
        .bind::<Nullable<SqlUuid>, _>(agent_id)
        .bind::<SqlUuid, _>(queue_id)
        .bind::<Text, _>(spec.subject)
        .bind::<Text, _>(spec.initial_message)
        .bind::<Timestamptz, _>(started_at)
        .bind::<Nullable<Timestamptz>, _>(assigned_at)
        .bind::<Nullable<Timestamptz>, _>(first_response_at)
        .bind::<Nullable<Timestamptz>, _>(ended_at)
        .bind::<Nullable<Integer>, _>(wait_seconds)
        .bind::<Nullable<Integer>, _>(handle_seconds)
        .bind::<Array<Nullable<Text>>, _>(tags)
        .bind::<Text, _>(metadata)
        .bind::<Nullable<Text>, _>(spec.notes)
        .bind::<Integer, _>(spec.transfer_count)
        .bind::<Timestamptz, _>(started_at)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.sessions_inserted += inserted;
    }
    Ok(())
}

fn insert_attachment_and_messages(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    let attachment_session = match session_spec(ATTACHMENT.session_key) {
        Some(spec) => spec,
        None => return Ok(()),
    };
    let attachment_session_id = fixture_id(branch, attachment_session.key);
    let attachment_id = fixture_id(branch, ATTACHMENT.key);
    let attachment_time = now - Duration::minutes(ATTACHMENT.minutes_ago);
    let attachment_inserted = sql_query(
        "INSERT INTO attendant_attachments (id, session_id, name, content_type, size_bytes, \
         data, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(attachment_id)
    .bind::<SqlUuid, _>(attachment_session_id)
    .bind::<Text, _>(ATTACHMENT.name)
    .bind::<Text, _>(ATTACHMENT.content_type)
    .bind::<BigInt, _>(ATTACHMENT.data.len() as i64)
    .bind::<Bytea, _>(ATTACHMENT.data.to_vec())
    .bind::<Timestamptz, _>(attachment_time)
    .execute(conn)?;
    outcome.attachments_inserted += attachment_inserted;

    let attachment_meta = serde_json::json!([{
        "id": attachment_id,
        "name": ATTACHMENT.name,
        "content_type": ATTACHMENT.content_type,
        "size_bytes": ATTACHMENT.data.len() as i64,
        "url": format!("/api/attendant/attachments/{attachment_id}/download"),
    }])
    .to_string();

    for spec in MESSAGES {
        let Some(session) = session_spec(spec.session_key) else {
            continue;
        };
        let session_id = fixture_id(branch, session.key);
        let attachments = if spec.with_attachment {
            attachment_meta.as_str()
        } else {
            "[]"
        };
        let created_at = now - Duration::minutes(spec.minutes_ago);
        let inserted = sql_query(
            "INSERT INTO attendant_session_messages (id, session_id, sender_type, sender_id, \
             sender_name, content, content_type, attachments, is_internal, created_at) \
             VALUES ($1, $2, $3, NULL, $4, $5, 'text', $6::jsonb, $7, $8) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, spec.key))
        .bind::<SqlUuid, _>(session_id)
        .bind::<Text, _>(spec.sender_type)
        .bind::<Nullable<Text>, _>(spec.sender_name)
        .bind::<Text, _>(spec.content)
        .bind::<Text, _>(attachments)
        .bind::<Bool, _>(spec.is_internal)
        .bind::<Timestamptz, _>(created_at)
        .execute(conn)?;
        outcome.messages_inserted += inserted;
    }
    Ok(())
}

fn insert_transfer_and_wrap_up(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    if let Some(session) = session_spec(TRANSFER.session_key) {
        let inserted = sql_query(
            "INSERT INTO attendant_transfers (id, session_id, from_agent_id, to_agent_id, \
             to_queue_id, reason, notes, audit_only, created_at) \
             VALUES ($1, $2, $3, $4, NULL, $5, $6, false, $7) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, TRANSFER.key))
        .bind::<SqlUuid, _>(fixture_id(branch, session.key))
        .bind::<SqlUuid, _>(fixture_id(branch, TRANSFER.from_agent_key))
        .bind::<SqlUuid, _>(fixture_id(branch, TRANSFER.to_agent_key))
        .bind::<Text, _>(TRANSFER.reason)
        .bind::<Text, _>(TRANSFER.notes)
        .bind::<Timestamptz, _>(now - Duration::minutes(TRANSFER.minutes_ago))
        .execute(conn)?;
        outcome.transfers_inserted += inserted;
    }
    if let Some(session) = session_spec(WRAP_UP_RECORD.session_key) {
        let inserted = sql_query(
            "INSERT INTO attendant_session_wrap_up (id, session_id, wrap_up_code_id, notes, \
             follow_up_required, follow_up_date, created_by, created_at) \
             VALUES ($1, $2, $3, $4, false, $5, NULL, $6) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(fixture_id(branch, WRAP_UP_RECORD.key))
        .bind::<SqlUuid, _>(fixture_id(branch, session.key))
        .bind::<Nullable<SqlUuid>, _>(Some(fixture_id(branch, WRAP_UP_RECORD.wrap_up_key)))
        .bind::<Text, _>(WRAP_UP_RECORD.notes)
        .bind::<Nullable<Date>, _>(None::<NaiveDate>)
        .bind::<Timestamptz, _>(now - Duration::minutes(WRAP_UP_RECORD.minutes_ago))
        .execute(conn)?;
        outcome.wrap_ups_inserted += inserted;
    }
    Ok(())
}

pub(super) fn seed_all(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
) -> Result<SeedOutcome, diesel::result::Error> {
    let mut outcome = SeedOutcome {
        branch_id: branch.to_string(),
        ..SeedOutcome::default()
    };
    let queue_id = ensure_support_queue(conn, branch, bot_id, org_id, &mut outcome)?;
    insert_agents_and_queue_agents(conn, branch, queue_id, bot_id, org_id, &mut outcome)?;
    insert_tags_canned_and_codes(conn, branch, queue_id, bot_id, org_id, &mut outcome)?;
    insert_sessions(conn, branch, queue_id, bot_id, org_id, &mut outcome)?;
    insert_attachment_and_messages(conn, branch, &mut outcome)?;
    insert_transfer_and_wrap_up(conn, branch, &mut outcome)?;
    Ok(outcome)
}
