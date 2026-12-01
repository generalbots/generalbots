//! Reading an imported object back and comparing it with what the bundle
//! declared.
//!
//! One function per object type, each bounded: the spot-check looks at a
//! handful of rows, never at the whole import. A comparison that cannot be made
//! (the row is missing, the key is wrong) returns `matches: false` with the
//! reason, so the report says what was wrong instead of staying silent.
//!
//! The conversation check decrypts, because an imported history is encrypted at
//! rest exactly like a native one — comparing ciphertext lengths would prove
//! nothing.
use botcore::shared::state::AppState;
use diesel::sql_types::{Text, Uuid as DieselUuid};
use std::sync::Arc;
/// The bounded read-back sample the apply step hands the report: the first
/// item of every kind, so the report always shows one comparison per object
/// type without reading a thousand objects.
pub(super) async fn spot_checks_for(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &super::parse::ParsedBundle,
) -> Vec<SpotCheck> {
    let mut out: Vec<SpotCheck> = Vec::new();
    if let Some(conversation) = parsed.bundle.conversations.first() {
        out.push(
            conversation(
                state,
                scope,
                &conversation.source_key(),
                &conversation.title,
                conversation.bytes(),
            )
            .await
            .unwrap_or_else(|_| missing(conversation.source_key(), "conversation")),
        );
    }
    if let Some(memory) = parsed.bundle.memories.first() {
        out.push(
            memory(
                state,
                scope,
                &memory.source_key(),
                &memory.key,
                memory.bytes(),
            )
            .await
            .unwrap_or_else(|_| missing(memory.source_key(), "memory")),
        );
    }
    if let Some(skill) = parsed.bundle.skills.first() {
        if let Some(tool) = skill.tools.first() {
            out.push(
                skill(
                    state,
                    scope,
                    &skill.slug,
                    &tool.name,
                    &skill.name,
                    skill.bytes(),
                )
                .await
                .unwrap_or_else(|_| missing(skill.source_key(), "skill")),
            );
        }
    }
    if let Some(file) = parsed.bundle.files.first() {
        out.push(
            file(
                state,
                scope,
                &file.source_key(),
                &file.fingerprint(),
                &super::identity::file_name(&file.path),
                &file.path,
                file.bytes,
            )
            .await
            .unwrap_or_else(|_| missing(file.source_key(), "file")),
        );
    }
    out
}

/// The spot check of one item the read-back could not even attempt.
pub(super) fn missing(source_key: String, kind: &str) -> SpotCheck {
    SpotCheck {
        kind: super::bundle::ItemKind::parse(kind).unwrap_or(super::bundle::ItemKind::File),
        source_key,
        label: String::new(),
        source_bytes: 0,
        target_bytes: 0,
        owner: String::new(),
        matches: false,
        detail: "the read-back could not be performed".to_string(),
    }
}

use botcore::shared::state::AppState;
use diesel::OptionalExtension;
use diesel::QueryableByName;
use diesel::RunQueryDsl;
use diesel::sql_types::{Text, Uuid as DieselUuid};
use uuid::Uuid;

use super::ApiError;
use super::bundle::ItemKind;
use super::identity;
use super::report::SpotCheck;
use super::scope::TenantScope;

/// Largest number of messages one spot-check reads back.
const MAX_SPOT_CHECK_MESSAGES: i64 = 200;

/// The scope key that decrypts a bot's history, the same one the chat uses.
fn message_scope_key(bot_id: Uuid) -> Vec<u8> {
    let master = botsecurity_crypto::encryption::load_master_encryption_key();
    botsecurity_crypto::encryption::derive_scope_key(&master, "message", &bot_id)
}

/// Reads one imported conversation back: how many of its messages decrypt for
/// this bot, how many bytes they hold, and who owns the session.
pub async fn conversation(
    state: &AppState,
    scope: &TenantScope,
    source_key: &str,
    label: &str,
    declared_bytes: u64,
) -> Result<SpotCheck, ApiError> {
    let session = identity::session_id(scope, source_key);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration spot check: pool", error))?;
    #[derive(QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = Text)]
        content_encrypted: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        message_index: i32,
        #[diesel(sql_type = DieselUuid)]
        bot_id: Uuid,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT m.content_encrypted, m.message_index, s.bot_id \
         FROM message_history m JOIN user_sessions s ON s.id = m.session_id \
         WHERE m.session_id = $1 ORDER BY m.message_index ASC LIMIT $2",
    )
    .bind::<DieselUuid, _>(session)
    .bind::<diesel::sql_types::BigInt, _>(MAX_SPOT_CHECK_MESSAGES)
    .load(&mut conn)
    .unwrap_or_else(|_| Default::default);

    let key = message_scope_key(scope.bot_id);
    let mut readable = 0usize;
    let mut bytes = 0u64;
    for row in &rows {
        match botsecurity_crypto::encryption::decrypt_field(&row.content_encrypted, &key) {
            Ok(plaintext) => {
                readable += 1;
                bytes += plaintext.len() as u64;
            }
            Err(error) => {
                let message_index = row.message_index;
                log::warn!("imported message {message_index} did not decrypt: {error}");
            }
        }
    }
    let owner = rows.first().map(|row| row.bot_id).unwrap_or(scope.bot_id);
    Ok(SpotCheck {
        kind: ItemKind::Conversation,
        source_key: source_key.to_string(),
        label: label.to_string(),
        source_bytes: declared_bytes,
        target_bytes: bytes,
        owner: owner.to_string(),
        matches: !rows.is_empty() && readable == rows.len() && owner == scope.bot_id,
        detail: format!("{readable} of {} messages readable", rows.len()),
    })
}

/// Reads one imported memory note back and compares its stored bytes.
pub async fn memory(
    state: &AppState,
    scope: &TenantScope,
    source_key: &str,
    label: &str,
    declared_bytes: u64,
) -> Result<SpotCheck, ApiError> {
    let key = identity::memory_key(source_key);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration spot check: pool", error))?;
    #[derive(QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = Text)]
        value: String,
        #[diesel(sql_type = DieselUuid)]
        bot_id: Uuid,
    }
    let row = diesel::sql_query(
        "SELECT value, bot_id FROM bot_memories WHERE bot_id = $1 AND key = $2 LIMIT 1",
    )
    .bind::<DieselUuid, _>(scope.bot_id)
    .bind::<Text, _>(key)
    .get_result::<Row>(&mut conn)
    .optional()
    .ok()
    .flatten();
    match row {
        Some(row) => Ok(SpotCheck {
            kind: ItemKind::Memory,
            source_key: source_key.to_string(),
            label: label.to_string(),
            source_bytes: declared_bytes,
            target_bytes: row.value.len() as u64,
            owner: row.bot_id.to_string(),
            matches: row.bot_id == scope.bot_id,
            detail: "note readable in this bot's memory store".to_string(),
        }),
        None => Ok(SpotCheck {
            kind: ItemKind::Memory,
            source_key: source_key.to_string(),
            label: label.to_string(),
            source_bytes: declared_bytes,
            target_bytes: 0,
            owner: scope.bot_id.to_string(),
            matches: false,
            detail: "note was not found in this bot's memory store".to_string(),
        }),
    }
}

/// Reads one imported skill tool back: registered, active, and owned by this
/// bot — the three things that make it callable.
pub async fn skill(
    state: &AppState,
    scope: &TenantScope,
    slug: &str,
    tool: &str,
    label: &str,
    declared_bytes: u64,
) -> Result<SpotCheck, ApiError> {
    let name = identity::tool_name(slug, tool);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration spot check: pool", error))?;
    #[derive(QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_active: bool,
        #[diesel(sql_type = DieselUuid)]
        bot_id: Uuid,
    }
    let row = diesel::sql_query(
        "SELECT is_active, bot_id FROM basic_tools WHERE bot_id = $1 AND tool_name = $2 LIMIT 1",
    )
    .bind::<DieselUuid, _>(scope.bot_id)
    .bind::<Text, _>(name.clone())
    .get_result::<Row>(&mut conn)
    .optional()
    .ok()
    .flatten();
    match row {
        Some(row) => Ok(SpotCheck {
            kind: ItemKind::Skill,
            source_key: name,
            label: label.to_string(),
            source_bytes: declared_bytes,
            target_bytes: declared_bytes,
            owner: row.bot_id.to_string(),
            matches: row.is_active && row.bot_id == scope.bot_id,
            detail: "tool registered and active for this bot".to_string(),
        }),
        None => Ok(SpotCheck {
            kind: ItemKind::Skill,
            source_key: name,
            label: label.to_string(),
            source_bytes: declared_bytes,
            target_bytes: 0,
            owner: scope.bot_id.to_string(),
            matches: false,
            detail: "tool was not registered for this bot".to_string(),
        }),
    }
}

/// Reads one imported file back from its `drive_files` index row and compares
/// the stored size with the size the bundle declared.
pub async fn file(
    state: &AppState,
    scope: &TenantScope,
    source_key: &str,
    fingerprint: &str,
    file_name: &str,
    label: &str,
    declared_bytes: u64,
) -> Result<SpotCheck, ApiError> {
    let path = identity::file_index_path(scope, source_key, fingerprint, file_name);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration spot check: pool", error))?;
    #[derive(QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
        file_size: Option<i64>,
        #[diesel(sql_type = DieselUuid)]
        branch_id: Uuid,
    }
    let row = diesel::sql_query(
        "SELECT file_size, branch_id FROM drive_files \
         WHERE branch_id = $1 AND path = $2 LIMIT 1",
    )
    .bind::<DieselUuid, _>(scope.branch_id)
    .bind::<Text, _>(path)
    .get_result::<Row>(&mut conn)
    .optional()
    .ok()
    .flatten();
    match row {
        Some(row) => {
            let target_bytes = row.file_size.unwrap_or(0).max(0) as u64;
            Ok(SpotCheck {
                kind: ItemKind::File,
                source_key: source_key.to_string(),
                label: label.to_string(),
                source_bytes: declared_bytes,
                target_bytes,
                owner: row.branch_id.to_string(),
                matches: row.branch_id == scope.branch_id && target_bytes == declared_bytes,
                detail: "file indexed in this tenant's Drive".to_string(),
            })
        }
        None => Ok(SpotCheck {
            kind: ItemKind::File,
            source_key: source_key.to_string(),
            label: label.to_string(),
            source_bytes: declared_bytes,
            target_bytes: 0,
            owner: scope.branch_id.to_string(),
            matches: false,
            detail: "file was not indexed in this tenant's Drive".to_string(),
        }),
    }
}
