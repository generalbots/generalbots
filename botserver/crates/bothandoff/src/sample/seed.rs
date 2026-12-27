//! Insert statements for the deterministic Handoff sample fixture (#4745).

use chrono::{Duration, Utc};
use diesel::sql_types::{BigInt, Integer, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{sql_query, RunQueryDsl};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use super::data::{
    agent_spec, session_spec, AGENTS, CHANNELS, EVENTS, QUEUE, SESSIONS, TRANSCRIPTS,
};
use super::{sample_row_id, SeedOutcome};

use botsecurity_crypto::encryption::{derive_scope_key, encrypt_field, load_master_encryption_key};

const MODULE: &str = "handoff";

fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    sample_row_id(branch, MODULE, key)
}

fn parse_decimal(raw: &str) -> Decimal {
    match raw.parse::<Decimal>() {
        Ok(value) => value,
        Err(error) => {
            log::warn!("bothandoff fixture decimal '{raw}': {error}");
            Decimal::ZERO
        }
    }
}

fn query_error(context: &str, error: impl std::fmt::Display) -> diesel::result::Error {
    diesel::result::Error::QueryBuilderError(Box::new(std::io::Error::other(format!(
        "{context}: {error}"
    ))))
}

fn insert_agents(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    for spec in AGENTS {
        let id = fixture_id(branch, spec.key);
        let inserted = sql_query(
            "INSERT INTO handoff_agents (id, name, email, status, active_chats, handled_today, \
             avg_handling_seconds, csat, skills, branch_id, user_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NULL) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Text, _>(spec.name)
        .bind::<Text, _>(spec.email)
        .bind::<Text, _>(spec.status)
        .bind::<BigInt, _>(spec.active_chats)
        .bind::<BigInt, _>(spec.handled_today)
        .bind::<BigInt, _>(spec.avg_handling_seconds)
        .bind::<Numeric, _>(parse_decimal(spec.csat))
        .bind::<Text, _>(spec.skills)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.agents_inserted += inserted;
    }
    Ok(())
}

fn insert_sessions_messages(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    let master = load_master_encryption_key();
    let scope_key = derive_scope_key(&master, "message", &bot_id);
    let user_text = user_id.to_string();

    for spec in SESSIONS {
        let session_id = fixture_id(branch, spec.key);
        let created_at = now - Duration::minutes(spec.minutes_ago);
        let inserted = sql_query(
            "INSERT INTO user_sessions (id, user_id, bot_id, title, answer_mode, context_data, \
             current_tool, message_count, total_tokens, created_at, updated_at, last_activity, \
             tenant_id, active_email_account_id, branch_id, session_id, data, expires_at, locked, \
             lock_pin_hash) \
             VALUES ($1, $2, $3, $4, 0, '{}'::jsonb, NULL, $5, 0, $6, $6, $6, NULL, NULL, $7, '', \
             $8::jsonb, NULL, false, NULL) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(session_id)
        .bind::<Text, _>(&user_text)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(spec.title)
        .bind::<Integer, _>(spec.messages.len() as i32)
        .bind::<Timestamptz, _>(created_at)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(r#"{"fixture":"handoff-sample"}"#)
        .execute(conn)?;
        outcome.sessions_inserted += inserted;

        for (index, message) in spec.messages.iter().enumerate() {
            let key = format!("{}:message:{index}", spec.key);
            let message_id = fixture_id(branch, &key);
            let encrypted = encrypt_field(message.content, &scope_key)
                .map_err(|error| query_error("encrypt fixture message", error))?;
            let created_at = now - Duration::minutes(message.minutes_ago);
            let tokens = i32::try_from(message.content.chars().count().div_ceil(4))
                .unwrap_or(i32::MAX);
            let inserted = sql_query(
                "INSERT INTO message_history (id, session_id, user_id, role, content_encrypted, \
                 message_type, message_index, token_count, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $4, $6, $7, $8) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(message_id)
            .bind::<SqlUuid, _>(session_id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Integer, _>(message.role)
            .bind::<Text, _>(&encrypted)
            .bind::<Integer, _>(index as i32)
            .bind::<Integer, _>(tokens)
            .bind::<Timestamptz, _>(created_at)
            .execute(conn)?;
            outcome.messages_inserted += inserted;
        }
    }
    Ok(())
}

fn insert_queue(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in QUEUE {
        let id = fixture_id(branch, spec.key);
        let session_id = fixture_id(branch, spec.session_key);
        let waiting_since = now - Duration::minutes(spec.minutes_ago);
        let agent_id = spec.agent_key.map(|key| fixture_id(branch, key));
        let resolved_at = if spec.status == "completed" {
            Some(waiting_since)
        } else {
            None
        };
        let metadata = json!({
            "last_message": spec.last_message,
            "fixture": "handoff-sample",
        });
        let metadata_text = serde_json::to_string(&metadata)
            .map_err(|error| query_error("serialize fixture metadata", error))?;
        let inserted = sql_query(
            "INSERT INTO handoff_queue (id, bot_id, session_id, user_id, topic, reason, priority, \
             status, agent_id, metadata, created_at, updated_at, waiting_since, branch_id, \
             user_name, channel, first_response_seconds, resolved_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::jsonb, $11, $11, $11, $12, $13, $14, \
                     $15, $16) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<SqlUuid, _>(session_id)
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(spec.topic)
        .bind::<Text, _>(spec.reason)
        .bind::<Text, _>(spec.priority)
        .bind::<Text, _>(spec.status)
        .bind::<Nullable<SqlUuid>, _>(agent_id)
        .bind::<Text, _>(metadata_text.as_str())
        .bind::<Timestamptz, _>(waiting_since)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(spec.user_name)
        .bind::<Text, _>(spec.channel)
        .bind::<Nullable<BigInt>, _>(spec.first_response_seconds)
        .bind::<Nullable<Timestamptz>, _>(resolved_at)
        .execute(conn)?;
        outcome.queue_inserted += inserted;
    }
    Ok(())
}

fn snapshot_json(
    spec: &super::data::TranscriptSpec,
    now: chrono::DateTime<Utc>,
) -> Result<String, diesel::result::Error> {
    let Some(session) = session_spec(spec.session_key) else {
        return Ok("[]".to_string());
    };
    let messages: Vec<serde_json::Value> = session
        .messages
        .iter()
        .map(|message| {
            let created_at = now - Duration::minutes(message.minutes_ago);
            json!({
                "role": message.role,
                "author": if message.role <= 1 { "customer" } else { "agent" },
                "content": message.content,
                "created_at": created_at.to_rfc3339(),
            })
        })
        .collect();
    serde_json::to_string(&messages).map_err(|error| query_error("serialize transcript", error))
}

fn insert_transcripts_ratings(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in TRANSCRIPTS {
        let id = fixture_id(branch, spec.key);
        let session_id = fixture_id(branch, spec.session_key);
        let handoff_id = fixture_id(branch, spec.handoff_key);
        let created_at = now - Duration::minutes(spec.minutes_ago);
        let snapshot = snapshot_json(spec, now)?;
        let count = session_spec(spec.session_key).map(|session| session.messages.len() as i64).unwrap_or(0);
        let inserted = sql_query(
            "INSERT INTO handoff_transcripts (id, session_id, handoff_id, customer, agent, channel, \
             duration_seconds, first_response_seconds, messages, outcome, notes, messages_json, \
             created_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, $13, $14) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(session_id)
        .bind::<SqlUuid, _>(handoff_id)
        .bind::<Text, _>(spec.customer)
        .bind::<Text, _>(spec.agent)
        .bind::<Text, _>(spec.channel)
        .bind::<BigInt, _>(spec.duration_seconds)
        .bind::<Nullable<BigInt>, _>(Some(spec.first_response_seconds))
        .bind::<BigInt, _>(count)
        .bind::<Text, _>(spec.outcome)
        .bind::<Text, _>(spec.notes)
        .bind::<Text, _>(snapshot.as_str())
        .bind::<Timestamptz, _>(created_at)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.transcripts_inserted += inserted;

        let rating_key = format!("rating:{}", spec.key);
        let rating_id = fixture_id(branch, &rating_key);
        let submitted_at = now - Duration::minutes(spec.minutes_ago.saturating_sub(5));
        let inserted = sql_query(
            "INSERT INTO conversation_ratings (id, session_id, rating, comment, submitted_at, \
             branch_id) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(rating_id)
        .bind::<SqlUuid, _>(session_id)
        .bind::<Integer, _>(spec.rating)
        .bind::<Nullable<Text>, _>(Some(spec.rating_comment))
        .bind::<Timestamptz, _>(submitted_at)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.ratings_inserted += inserted;
    }
    Ok(())
}

fn insert_channels(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    for spec in CHANNELS {
        let id = fixture_id(branch, spec.key);
        let inserted = sql_query(
            "INSERT INTO handoff_channels (id, name, kind, status, active_agents, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Text, _>(spec.name)
        .bind::<Text, _>(spec.kind)
        .bind::<Text, _>(spec.status)
        .bind::<BigInt, _>(spec.active_agents)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
        outcome.channels_inserted += inserted;
    }
    Ok(())
}

fn event_payload(branch: Uuid, spec: &super::data::EventSpec) -> serde_json::Value {
    let agent_id = spec.agent_key.map(|key| fixture_id(branch, key));
    let agent = spec.agent_key.and_then(agent_spec);
    let from_agent_id = spec.from_agent_key.map(|key| fixture_id(branch, key));
    match spec.kind {
        "claimed" => json!({
            "agent_id": agent_id,
            "email": agent.map(|value| value.email),
        }),
        "transferred" => json!({
            "agent_id": agent_id,
            "agent_name": agent.map(|value| value.name),
            "from_agent_id": from_agent_id,
            "reason": spec.reason,
            "notes": spec.notes,
        }),
        "completed" => {
            let duration = TRANSCRIPTS
                .iter()
                .find(|row| row.handoff_key == spec.handoff_key)
                .map(|row| row.duration_seconds)
                .unwrap_or(0);
            json!({
                "outcome": spec.outcome.unwrap_or("resolved"),
                "duration_seconds": duration,
                "rating": spec.rating,
                "notes": spec.notes,
            })
        }
        _ => json!({}),
    }
}

fn insert_events(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    outcome: &mut SeedOutcome,
) -> Result<(), diesel::result::Error> {
    let now = Utc::now();
    for spec in EVENTS {
        let id = fixture_id(branch, spec.key);
        let handoff_id = fixture_id(branch, spec.handoff_key);
        let created_at = now - Duration::minutes(spec.minutes_ago);
        let payload = serde_json::to_string(&event_payload(branch, spec))
            .map_err(|error| query_error("serialize fixture event", error))?;
        let actor_id = spec.agent_key.map(|key| fixture_id(branch, key));
        let inserted = sql_query(
            "INSERT INTO handoff_events (id, handoff_id, kind, payload, actor_id, created_at) \
             VALUES ($1, $2, $3, $4::jsonb, $5, $6) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(handoff_id)
        .bind::<Text, _>(spec.kind)
        .bind::<Text, _>(payload.as_str())
        .bind::<Nullable<SqlUuid>, _>(actor_id)
        .bind::<Timestamptz, _>(created_at)
        .execute(conn)?;
        outcome.events_inserted += inserted;
    }
    Ok(())
}

pub(super) fn seed_all(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
) -> Result<SeedOutcome, diesel::result::Error> {
    let mut outcome = SeedOutcome {
        branch_id: branch.to_string(),
        ..SeedOutcome::default()
    };
    insert_agents(conn, branch, &mut outcome)?;
    insert_sessions_messages(conn, branch, bot_id, user_id, &mut outcome)?;
    insert_queue(conn, branch, bot_id, user_id, &mut outcome)?;
    insert_transcripts_ratings(conn, branch, &mut outcome)?;
    insert_channels(conn, branch, &mut outcome)?;
    insert_events(conn, branch, &mut outcome)?;
    Ok(outcome)
}
