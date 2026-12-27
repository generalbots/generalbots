//! Deterministic, sample-branch-scoped Preview fixture (#4767).
//!
//! Seeds one sample chat conversation whose assistant message links to three
//! generated artifacts (`sample-report.pdf`, `sample-image.png`,
//! `sample-notes.txt`). The bytes are served by
//! `botagent::preview_fixture` without starting a VM; the text artifact has a
//! deterministic version 1 → 2 transition for the watch flow.
//!
//! Reruns are idempotent: ids are UUIDv5 values derived from the branch and
//! every insert is conflict-guarded, so existing rows and the watch state are
//! preserved.

use super::*;
use diesel::sql_types::Jsonb;
use serde_json::json;

/// Fixed namespace for the Preview MVP fixture (not a secret).
pub const PREVIEW_FIXTURE_NAMESPACE: Uuid =
    Uuid::from_u128(0x4767_0000_0000_4000_8000_0000_0000_0002);

pub const PREVIEW_FIXTURE_FILES: &[&str] =
    &["sample-report.pdf", "sample-image.png", "sample-notes.txt"];

/// Deterministic conversation id for one branch.
pub fn preview_conversation_id(branch_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &PREVIEW_FIXTURE_NAMESPACE,
        format!("preview:{branch_id}:conversation").as_bytes(),
    )
}

/// Deterministic message id within the fixture conversation.
pub fn preview_message_id(conversation_id: Uuid, index: i32) -> Uuid {
    Uuid::new_v5(
        &PREVIEW_FIXTURE_NAMESPACE,
        format!("preview:{conversation_id}:message:{index}").as_bytes(),
    )
}

/// User prompt plus the three chat attachment links, and the assistant reply.
pub fn preview_message_texts(conversation_id: Uuid) -> (String, String) {
    let user = format!(
        "Show the sample preview artifacts.\n\n\
         [Sample report](vmfile:{conversation_id}/output/sample-report.pdf)\n\
         [Sample image](vmfile:{conversation_id}/output/sample-image.png)\n\
         [Sample notes](vmfile:{conversation_id}/output/sample-notes.txt)"
    );
    let assistant = "Generated sample artifacts are ready. Open Preview to render them, \
                     watch for updates, share, save to Drive, download or open."
        .to_string();
    (user, assistant)
}

fn encrypt_message(content: &str, bot_id: Uuid) -> Result<String, String> {
    let master_key = botsecurity_crypto::encryption::load_master_encryption_key();
    let scope_key = botsecurity_crypto::encryption::derive_scope_key(&master_key, "message", &bot_id);
    botsecurity_crypto::encryption::encrypt_field(content, &scope_key)
        .map_err(|error| format!("preview fixture message encrypt: {error}"))
}

/// Seeds the Preview MVP conversation under the sample tenant/branch.
pub fn seed_preview(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    if s.branch_id.is_nil() || s.bot_id.is_nil() || s.user_id.is_nil() {
        return Err("preview fixture requires a concrete sample branch scope".to_string());
    }
    let conversation_id = preview_conversation_id(s.branch_id);
    let data = json!({
        "preview_fixture": "sample",
        "preview_fixture_version": 1,
        "files": PREVIEW_FIXTURE_FILES,
    });

    sql_query(
        "INSERT INTO user_sessions \
         (id, user_id, bot_id, title, answer_mode, context_data, current_tool, message_count, \
          total_tokens, created_at, updated_at, last_activity, tenant_id, active_email_account_id, \
          branch_id, session_id, data, expires_at, locked, lock_pin_hash) \
         VALUES ($1, $2, $3, 'Sample preview artifacts', 0, '{}'::jsonb, NULL, 2, 0, \
                 NOW(), NOW(), NOW(), (SELECT tenant_id FROM branches WHERE id = $5), \
                 NULL, $5, $6, $4::jsonb, NULL, false, NULL) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(conversation_id)
    .bind::<Text, _>(&s.user_str)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Jsonb, _>(data)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>("")
    .execute(conn)
    .map_err(|error| format!("preview fixture session: {error}"))?;

    let (user_text, assistant_text) = preview_message_texts(conversation_id);
    let rows: [(i32, i32, &str); 2] = [
        (1, 0, user_text.as_str()),
        (2, 1, assistant_text.as_str()),
    ];
    for (role, index, content) in rows {
        let encrypted = encrypt_message(content, s.bot_id)?;
        let id = preview_message_id(conversation_id, index);
        let tokens = i32::try_from(content.chars().count().div_ceil(4)).unwrap_or(i32::MAX);
        sql_query(
            "INSERT INTO message_history \
             (id, session_id, user_id, role, content_encrypted, message_type, message_index, \
              token_count, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(conversation_id)
        .bind::<SqlUuid, _>(s.user_id)
        .bind::<Integer, _>(role)
        .bind::<Text, _>(encrypted)
        .bind::<Integer, _>(role)
        .bind::<Integer, _>(index)
        .bind::<Integer, _>(tokens)
        .execute(conn)
        .map_err(|error| format!("preview fixture message {index}: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_id_is_deterministic_and_branch_scoped() {
        let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
        let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
        assert_eq!(
            preview_conversation_id(branch),
            preview_conversation_id(branch)
        );
        assert_ne!(
            preview_conversation_id(branch),
            preview_conversation_id(other)
        );
    }

    #[test]
    fn messages_link_all_three_artifacts() {
        let conversation = preview_conversation_id(Uuid::from_u128(0x42));
        let (user, assistant) = preview_message_texts(conversation);
        for name in PREVIEW_FIXTURE_FILES {
            let link = format!("vmfile:{conversation}/output/{name}");
            assert!(user.contains(&link), "missing fixture link {link}");
        }
        assert!(assistant.contains("Preview"));
        assert_ne!(
            preview_message_id(conversation, 0),
            preview_message_id(conversation, 1)
        );
    }
}
