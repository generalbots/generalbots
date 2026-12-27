//! Offline contract checks for the deterministic Handoff sample fixture (#4745).

use std::collections::BTreeSet;

use botsecurity_crypto::encryption::{decrypt_field, derive_scope_key, encrypt_field};
use uuid::Uuid;

use super::data::{
    agent_spec, session_spec, AGENTS, CHANNELS, EVENTS, QUEUE, SESSIONS, TRANSCRIPTS,
};
use super::{sample_row_id, SAMPLE_BOT_ID};

fn fixture_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for agent in AGENTS {
        keys.push(agent.key.to_string());
    }
    for channel in CHANNELS {
        keys.push(channel.key.to_string());
    }
    for event in EVENTS {
        keys.push(event.key.to_string());
    }
    for queue in QUEUE {
        keys.push(queue.key.to_string());
    }
    for session in SESSIONS {
        keys.push(session.key.to_string());
        for index in 0..session.messages.len() {
            keys.push(format!("{}:message:{index}", session.key));
        }
    }
    for transcript in TRANSCRIPTS {
        keys.push(transcript.key.to_string());
        keys.push(format!("rating:{}", transcript.key));
    }
    keys
}

#[test]
fn fixture_ids_are_deterministic_unique_and_branch_scoped() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0009);
    let mut ids = BTreeSet::new();
    for key in fixture_keys() {
        let first = sample_row_id(branch, "handoff", &key);
        let second = sample_row_id(branch, "handoff", &key);
        assert_eq!(first, second, "fixture id must be deterministic for {key}");
        assert!(!first.is_nil(), "fixture id never uses the nil UUID");
        assert!(ids.insert(first), "fixture ids must be unique across keys: {key}");
        assert_ne!(
            first,
            sample_row_id(other_branch, "handoff", &key),
            "fixture ids must be scoped to the branch"
        );
        assert_ne!(
            first,
            sample_row_id(branch, "other-module", &key),
            "fixture ids must be scoped to the module"
        );
    }
}

#[test]
fn fixture_covers_queue_agents_sessions_transcripts_channels_and_csat() {
    let mut waiting = 0;
    let mut active = 0;
    for row in QUEUE {
        assert!(session_spec(row.session_key).is_some(), "queue {} needs a live session", row.key);
        if let Some(agent_key) = row.agent_key {
            assert!(agent_spec(agent_key).is_some(), "queue {} references an agent", row.key);
        }
        match row.status {
            "queued" | "requested" | "pending" | "open" => waiting += 1,
            "assigned" | "accepted" => active += 1,
            _ => {}
        }
    }
    assert!(waiting >= 2, "seed must include waiting handoffs");
    assert!(active >= 1, "seed must include an active accepted handoff");
    assert!(AGENTS.iter().any(|agent| agent.status == "available"), "transfer needs an available target");
    assert!(AGENTS.iter().any(|agent| agent.status == "offline"), "offline state stays explicit");

    for session in SESSIONS {
        assert!(!session.messages.is_empty(), "session {} must include messages", session.key);
        assert!(session.messages.iter().any(|message| message.role == 1));
        assert!(session.messages.iter().any(|message| message.role == 2));
    }

    assert_eq!(TRANSCRIPTS.len(), 2, "fixture includes resolved transcripts");
    for row in TRANSCRIPTS {
        assert!(1..=5).contains(&row.rating), "CSAT rating stays 1-5");
        assert!(row.first_response_seconds > 0);
        assert!(row.duration_seconds > 0);
        assert!(session_spec(row.session_key).is_some(), "transcript {} has a snapshot source", row.key);
        assert!(!row.notes.is_empty());
    }
    assert!(!CHANNELS.is_empty(), "channels tab has configured sample channels");
    assert!(
        EVENTS.iter().any(|event| event.kind == "transferred" && event.from_agent_key.is_some()),
        "seed includes a persisted transfer event with the previous owner"
    );
    assert!(EVENTS.iter().any(|event| event.kind == "completed"), "seed includes resolve history");
}

#[test]
fn fixture_messages_round_trip_with_the_message_scope_key() {
    let master = vec![7_u8; 32];
    let key = derive_scope_key(&master, "message", &SAMPLE_BOT_ID);
    let other = derive_scope_key(&master, "message", &Uuid::from_u128(1));
    let plaintext = SESSIONS[0].messages[0].content;
    let sealed = encrypt_field(plaintext, &key);
    assert!(sealed.is_ok(), "fixture message encryption succeeds");
    let sealed = match sealed {
        Ok(value) => value,
        Err(error) => panic!("encrypt fixture message: {error}"),
    };
    let opened = decrypt_field(&sealed, &key);
    assert_eq!(opened.ok().as_deref(), Some(plaintext));
    assert!(decrypt_field(&sealed, &other).is_err(), "messages stay scoped per bot");
}

#[test]
fn fixture_values_are_synthetic_and_free_of_secrets() {
    let mut values = Vec::new();
    for agent in AGENTS {
        assert!(agent.email.ends_with("@sample.com"), "synthetic sample email");
        assert!(agent.name.starts_with("Sample") || agent.name.ends_with("Sample"));
        values.push(agent.email);
        values.push(agent.skills);
    }
    for session in SESSIONS {
        values.push(session.title);
        for message in session.messages {
            values.push(message.content);
        }
    }
    for queue in QUEUE {
        assert!(queue.user_name.starts_with("Sample Customer"));
        values.push(queue.topic);
        values.push(queue.last_message);
    }
    for transcript in TRANSCRIPTS {
        values.push(transcript.notes);
        values.push(transcript.rating_comment);
    }
    let joined = values.join(" ").to_ascii_lowercase();
    for forbidden in ["password", "secret", "api_key", "bearer ", "sk-"] {
        assert!(!joined.contains(forbidden), "fixture must not contain {forbidden}");
    }
}
