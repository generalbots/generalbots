//! The idempotent database writes of an import.
//!
//! Every write is either an upsert on a deterministic key or an insert guarded
//! by `ON CONFLICT … DO NOTHING`, so running the same import twice never
//! creates a second copy. Nothing here UPDATEs or DELETEs a row it did not
//! create: an import adds, it never rewrites what the tenant already had.
//!
//! Conversations reuse the chat's own encryption (`message_history.content_encrypted`
//! is encrypted at rest with a scope key), so an imported history is exactly as
//! private as a native one and is readable by the same code path.

use botcore::shared::state::AppState;
use chrono::{DateTime, Utc};
use diesel::sql_types::{Array, Jsonb, Text, Uuid as DieselUuid};
use diesel::QueryableByName;
use diesel::RunQueryDsl;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use super::bundle::{
    ConversationSource, FileSource, MemorySource, SkillSource, MAX_LABEL, MAX_TEXT,
};
use super::identity;
use super::scope::TenantScope;
use super::ApiError;

/// One deterministic memory row id.
pub fn memory_row_id(scope: &TenantScope, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("gb-migration-import:memory:{}:{}", scope.branch_id, key).as_bytes(),
    )
}

/// What one tenant already carries, in the four shapes the plan needs.
///
/// Four bounded queries instead of one per item: a bundle with a thousand
/// conversations costs four reads, not a thousand. Every query is scoped by the
/// tenant (branch or bot), so the answer can only ever describe this tenant.
pub fn existing_targets(
    state: &AppState,
    scope: &TenantScope,
    sessions: &[Uuid],
    memory_keys: &[String],
    tool_names: &[String],
    file_paths: &[String],
) -> Result<Existing, ApiError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration store: pool", error))?;
    Ok(Existing {
        sessions: query_uuids(
            &mut conn,
            "SELECT id::text AS value FROM user_sessions \
             WHERE branch_id = $1 AND id = ANY($2::uuid[])",
            scope.branch_id,
            sessions,
        )?,
        memory_keys: query_texts(
            &mut conn,
            "SELECT key AS value FROM bot_memories WHERE bot_id = $1 AND key = ANY($2::text[])",
            scope.bot_id,
            memory_keys,
        )?,
        tool_names: query_texts(
            &mut conn,
            "SELECT tool_name AS value FROM basic_tools WHERE bot_id = $1 AND tool_name = ANY($2::text[])",
            scope.bot_id,
            tool_names,
        )?,
        file_paths: query_texts(
            &mut conn,
            "SELECT path AS value FROM drive_files WHERE branch_id = $1 AND path = ANY($2::text[])",
            scope.branch_id,
            file_paths,
        )?,
    })
}

/// The identities already present in one tenant.
#[derive(Debug, Default, Clone)]
pub struct Existing {
    pub sessions: Vec<Uuid>,
    pub memory_keys: Vec<String>,
    pub tool_names: Vec<String>,
    pub file_paths: Vec<String>,
}

impl Existing {
    /// Whether an imported conversation already has its session.
    pub fn has_session(&self, session: Uuid) -> bool {
        self.sessions.contains(&session)
    }

    /// Whether an imported memory note already has its key.
    pub fn has_memory(&self, key: &str) -> bool {
        self.memory_keys.iter().any(|present| present == key)
    }

    /// Whether an imported skill already has at least one of its tools.
    pub fn has_skill(&self, names: &[String]) -> bool {
        names
            .iter()
            .any(|name| self.tool_names.iter().any(|present| present == name))
    }

    /// Whether an imported file already has its index row.
    pub fn has_file(&self, path: &str) -> bool {
        self.file_paths.iter().any(|present| present == path)
    }
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct TextRow {
    #[diesel(sql_type = Text)]
    value: String,
}

fn query_texts(
    conn: &mut diesel::PgConnection,
    sql: &str,
    scope_id: Uuid,
    values: &[String],
) -> Result<Vec<String>, ApiError> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    diesel::sql_query(sql)
        .bind::<DieselUuid, _>(scope_id)
        .bind::<Array<Text>, _>(values)
        .load::<TextRow>(conn)
        .map(|rows| rows.into_iter().map(|row| row.value).collect())
        .map_err(|error| super::api_error_internal("migration store: lookup", error))
}

fn query_uuids(
    conn: &mut diesel::PgConnection,
    sql: &str,
    scope_id: Uuid,
    values: &[Uuid],
) -> Result<Vec<Uuid>, ApiError> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    diesel::sql_query(sql)
        .bind::<DieselUuid, _>(scope_id)
        .bind::<Array<DieselUuid>, _>(values)
        .load::<TextRow>(conn)
        .map(|rows| {
            rows.into_iter()
                .filter_map(|row| Uuid::parse_str(&row.value).ok())
                .collect()
        })
        .map_err(|error| super::api_error_internal("migration store: lookup", error))
}

/// Writes one imported conversation: its session row and its messages.
///
/// Returns the session id, which is the target the report names. A re-run
/// finds the same session and the same message ids and inserts nothing.
pub fn write_conversation(
    state: &Arc<AppState>,
    scope: &TenantScope,
    source_key: &str,
    source_label: &str,
    conversation: &ConversationSource,
) -> Result<Uuid, String> {
    let mut conn = state.conn.get().map_err(|error| format!("pool: {error}"))?;
    let session = identity::session_id(scope, source_key);
    let data = json!({
        "migration": {
            "source_key": source_key,
            "source": source_label,
            "imported_at": Utc::now().to_rfc3339(),
        }
    });
    diesel::sql_query(
        "INSERT INTO user_sessions (id, user_id, bot_id, title, answer_mode, context_data, \
         current_tool, message_count, total_tokens, created_at, updated_at, last_activity, \
         tenant_id, active_email_account_id, branch_id, session_id, data, expires_at, locked, \
         lock_pin_hash) \
         VALUES ($1::uuid, $2, $3::uuid, $4, 0, '{}'::jsonb, NULL, $5, 0, NOW(), NOW(), NOW(), \
         NULL, NULL, $6::uuid, NULL, $7::jsonb, NULL, false, NULL) \
         ON CONFLICT (id) DO UPDATE SET title = EXCLUDED.title, \
         message_count = EXCLUDED.message_count, data = EXCLUDED.data, \
         updated_at = NOW(), last_activity = NOW()",
    )
    .bind::<DieselUuid, _>(session)
    // `user_sessions.user_id` is a uuid column. Binding the string made the
    // session insert fail with "column user_id is of type uuid but expression
    // is of type text" — the only item the acceptance bundle lost.
    .bind::<DieselUuid, _>(scope.user_id)
    .bind::<DieselUuid, _>(scope.bot_id)
    .bind::<Text, _>(clipped(&conversation.title, MAX_LABEL))
    .bind::<diesel::sql_types::Integer, _>(message_count(conversation))
    .bind::<DieselUuid, _>(scope.branch_id)
    .bind::<Jsonb, _>(data)
    .execute(&mut conn)
    .map_err(|error| format!("session upsert: {error}"))?;
    write_messages(&mut conn, scope, session, conversation)?;
    Ok(session)
}

/// One message per row, with the deterministic id of `(session, index)`.
fn write_messages(
    conn: &mut diesel::PgConnection,
    scope: &TenantScope,
    session: Uuid,
    conversation: &ConversationSource,
) -> Result<(), String> {
    let master_key = botsecurity_crypto::encryption::load_master_encryption_key();
    let scope_key =
        botsecurity_crypto::encryption::derive_scope_key(&master_key, "message", &scope.bot_id);
    for (index, message) in conversation.messages.iter().enumerate() {
        let encrypted = botsecurity_crypto::encryption::encrypt_field(&message.content, &scope_key)
            .map_err(|error| format!("encrypt: {error}"))?;
        let tokens = i32::try_from(message.content.chars().count().div_ceil(4)).unwrap_or(i32::MAX);
        diesel::sql_query(
            "INSERT INTO message_history (id, session_id, user_id, role, content_encrypted, \
             message_type, message_index, token_count, created_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(identity::message_id(session, index))
        .bind::<DieselUuid, _>(session)
        .bind::<DieselUuid, _>(scope.user_id)
        .bind::<diesel::sql_types::Integer, _>(message.role)
        .bind::<Text, _>(encrypted)
        .bind::<diesel::sql_types::Integer, _>(message_type_for(message.role))
        .bind::<diesel::sql_types::Integer, _>(index as i32)
        .bind::<diesel::sql_types::Integer, _>(tokens)
        .bind::<diesel::sql_types::Timestamptz, _>(message_time(message))
        .execute(conn)
        .map_err(|error| format!("message insert: {error}"))?;
    }
    Ok(())
}

/// Writes one imported memory note. The key is namespaced, so an imported note
/// can never overwrite a note the bot or the user wrote.
pub fn write_memory(
    state: &Arc<AppState>,
    scope: &TenantScope,
    memory: &MemorySource,
) -> Result<String, String> {
    let key = identity::memory_key(&memory.source_key());
    let mut conn = state.conn.get().map_err(|error| format!("pool: {error}"))?;
    diesel::sql_query(
        "INSERT INTO bot_memories (id, bot_id, key, value, created_at, updated_at, branch_id) \
         VALUES ($1::uuid, $2::uuid, $3, $4, NOW(), NOW(), $5::uuid) \
         ON CONFLICT (bot_id, key) DO UPDATE SET value = EXCLUDED.value, updated_at = NOW()",
    )
    .bind::<DieselUuid, _>(memory_row_id(scope, &key))
    .bind::<DieselUuid, _>(scope.bot_id)
    .bind::<Text, _>(key.clone())
    .bind::<Text, _>(clipped(&memory.value, MAX_TEXT))
    .bind::<DieselUuid, _>(scope.branch_id)
    .execute(&mut conn)
    .map_err(|error| format!("memory upsert: {error}"))?;
    Ok(key)
}

/// Registers the tools of one imported skill package. The upsert is the same
/// one `drive_compiler` uses, so an imported tool is indistinguishable from a
/// compiled one — which is what "the skill is callable" means.
pub fn write_skill(
    state: &Arc<AppState>,
    scope: &TenantScope,
    skill: &SkillSource,
) -> Result<Vec<String>, String> {
    let mut conn = state.conn.get().map_err(|error| format!("pool: {error}"))?;
    let mut registered = Vec::new();
    for tool in &skill.tools {
        let name = identity::tool_name(&skill.slug, &tool.name);
        let file_path = scope.key(&format!("skills/{}/{}.bas", skill.slug, tool.name));
        let ast_path = scope.key(&format!("skills/{}/{}.ast", skill.slug, tool.name));
        diesel::sql_query(
            "INSERT INTO basic_tools (bot_id, tool_name, file_path, ast_path, compiled_at, \
             is_active, branch_id) \
             VALUES ($1::uuid, $2, $3, $4, NOW(), true, $5::uuid) \
             ON CONFLICT (bot_id, tool_name) DO UPDATE SET file_path = EXCLUDED.file_path, \
             ast_path = EXCLUDED.ast_path, compiled_at = EXCLUDED.compiled_at, is_active = true",
        )
        .bind::<DieselUuid, _>(scope.bot_id)
        .bind::<Text, _>(name.clone())
        .bind::<Text, _>(file_path)
        .bind::<Text, _>(ast_path)
        .bind::<DieselUuid, _>(scope.branch_id)
        .execute(&mut conn)
        .map_err(|error| format!("tool upsert: {error}"))?;
        registered.push(name);
    }
    Ok(registered)
}

/// Indexes one imported file in `drive_files`, through the repository the rest
/// of the platform uses, so a file the importer wrote is listed exactly like a
/// file the Drive monitor indexed.
pub fn write_file_index(
    state: &Arc<AppState>,
    scope: &TenantScope,
    file: &FileSource,
) -> Result<String, String> {
    let path = identity::file_index_path(
        scope,
        &file.source_key(),
        &file.fingerprint(),
        &identity::file_name(&file.path),
    );
    let repository = botdrive::drive_files::DriveFileRepository::new(state.conn.clone());
    repository
        .upsert_file(
            &path,
            "gbdrive",
            Some(file.sha256.clone()),
            Some(Utc::now()),
            Some(scope.branch_id),
        )
        .map_err(|error| format!("file index: {error}"))?;
    // `upsert_file` writes the index row but has no size parameter, so the
    // verification spot-check compared the bundle's byte count with 0 and
    // reported a perfectly written file as `matches:false`. The bytes are
    // already in Drive at this point; record their real length and mark the
    // row indexed.
    let mut conn = state.conn.get().map_err(|error| format!("file index: pool: {error}"))?;
    let size = i64::try_from(file.bytes).unwrap_or(i64::MAX);
    diesel::sql_query(
        "UPDATE drive_files SET file_size = $3, indexed = true, updated_at = NOW() \
         WHERE branch_id = $1 AND path = $2",
    )
    .bind::<DieselUuid, _>(scope.branch_id)
    .bind::<Text, _>(&path)
    .bind::<diesel::sql_types::BigInt, _>(size)
    .execute(&mut conn)
    .map_err(|error| format!("file index size: {error}"))?;
    Ok(path)
}

/// Message count of an imported conversation, as `user_sessions` reports it.
fn message_count(conversation: &ConversationSource) -> i32 {
    i32::try_from(conversation.messages.len()).unwrap_or(i32::MAX)
}

/// `message_history.message_type` for one source role.
fn message_type_for(role: i32) -> i32 {
    match role {
        1 => 1,
        2 => 2,
        _ => 0,
    }
}

/// The message's own timestamp when the bundle declared one.
fn message_time(message: &super::bundle::MessageSource) -> DateTime<Utc> {
    message
        .created_at
        .as_deref()
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .map(|parsed| parsed.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

/// Bounded copy: a declared string can never exceed the column it lands in.
fn clipped(value: &str, max: usize) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() >= max {
            break;
        }
        out.push(character);
    }
    out
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
