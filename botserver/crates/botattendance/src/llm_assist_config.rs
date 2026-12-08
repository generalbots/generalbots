//! Attendant LLM-assist switches, read from the settings store (#3239).
//!
//! The five `attendant-*` rows used to be parsed out of `config.csv` on every
//! request. `config.csv` is retired (#3233/#3240): the importer copies those
//! rows into `bot_configuration` — the store the Settings > Agent screen writes
//! — and this module reads that store, so the switch an operator sees in
//! Settings is the switch the assist obeys. A `config.csv` row still on disk is
//! irrelevant here.
//!
//! Bot identity is not a switch: the prompt lives in `.gbot` (`crate::prompt`)
//! and the name/description in the bot record.
//!
//! The same key list drives the reader and the writer below, so a switch the
//! Settings > Agent screen saves is the switch [`LlmAssistConfig::from_lookup`]
//! reads back (#3239).

use std::collections::HashMap;

use uuid::Uuid;

use crate::llm_assist_types::LlmAssistConfig;
use crate::DbPool;

/// Request field → settings key. The field names are the ones
/// `GET /api/attendance/llm/config/{bot}` answers, so the editor reads and
/// writes one vocabulary.
pub const SWITCH_FIELDS: [(&str, &str); 5] = [
    ("tips_enabled", "attendant-llm-tips"),
    ("polish_enabled", "attendant-polish-message"),
    ("smart_replies_enabled", "attendant-smart-replies"),
    ("auto_summary_enabled", "attendant-auto-summary"),
    ("sentiment_enabled", "attendant-sentiment-analysis"),
];

/// One switch change accepted from the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchUpdate {
    /// Request field, e.g. `tips_enabled`.
    pub field: &'static str,
    /// Settings-store key, e.g. `attendant-llm-tips`.
    pub key: &'static str,
    pub enabled: bool,
}

/// Why a write was refused. The handler maps each variant to its status code;
/// the two value variants answer `422 {error, field}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchWriteError {
    /// A field that is not a switch, e.g. `bot-name`.
    UnknownField(String),
    /// A switch with a value the runtime would not read as on/off.
    NotBoolean(String),
    /// No switch in the body at all.
    NoFields,
    /// The reference names no bot of this deployment.
    BotNotFound(String),
    /// The store refused the write; the message is a database error.
    Store(String),
}

impl SwitchWriteError {
    /// The request field the refusal points at, when it points at one.
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::UnknownField(field) | Self::NotBoolean(field) => Some(field),
            Self::NoFields | Self::BotNotFound(_) | Self::Store(_) => None,
        }
    }

    /// Stable machine code for the JSON body.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownField(_) => "unknown_field",
            Self::NotBoolean(_) => "not_a_boolean",
            Self::NoFields => "no_fields",
            Self::BotNotFound(_) => "bot_not_found",
            Self::Store(_) => "store_error",
        }
    }

    /// Details for the log; never rendered to the client for `Store`.
    pub fn detail(&self) -> String {
        match self {
            Self::UnknownField(field) => format!("'{field}' is not an attendant switch"),
            Self::NotBoolean(field) => format!("'{field}' is not a boolean"),
            Self::NoFields => "the request carried no attendant switch".to_string(),
            Self::BotNotFound(reference) => format!("no bot matches '{reference}'"),
            Self::Store(error) => error.clone(),
        }
    }
}

/// The switches a request body asks to change.
///
/// Only booleans are accepted: the runtime reads `true/1/yes/on` as on, so a
/// body that says `"maybe"` would be stored and then silently read as off —
/// exactly the frozen-value bug this editor closes.
pub fn parse_updates(body: &serde_json::Value) -> Result<Vec<SwitchUpdate>, SwitchWriteError> {
    let Some(object) = body.as_object() else {
        return Err(SwitchWriteError::NoFields);
    };
    let mut updates: Vec<SwitchUpdate> = Vec::new();
    for (field, value) in object {
        let known = SWITCH_FIELDS
            .into_iter()
            .find(|(name, _)| *name == field.as_str());
        let Some((name, key)) = known else {
            return Err(SwitchWriteError::UnknownField(field.clone()));
        };
        let Some(enabled) = value.as_bool() else {
            return Err(SwitchWriteError::NotBoolean(field.clone()));
        };
        updates.push(SwitchUpdate {
            field: name,
            key,
            enabled,
        });
    }
    if updates.is_empty() {
        return Err(SwitchWriteError::NoFields);
    }
    Ok(updates)
}

/// One row of the settings store.
#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct SettingRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    config_key: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    config_value: String,
}

impl LlmAssistConfig {
    /// Build the switches from a key lookup — the pure core, so tests need no
    /// database.
    pub fn from_lookup(mut read: impl FnMut(&str) -> Option<String>) -> Self {
        Self {
            tips_enabled: is_on(read("attendant-llm-tips")),
            polish_enabled: is_on(read("attendant-polish-message")),
            smart_replies_enabled: is_on(read("attendant-smart-replies")),
            auto_summary_enabled: is_on(read("attendant-auto-summary")),
            sentiment_enabled: is_on(read("attendant-sentiment-analysis")),
        }
    }

    /// Read the switches from the bot's settings store.
    pub async fn from_settings(pool: std::sync::Arc<DbPool>, bot_id: Uuid) -> Self {
        match tokio::task::spawn_blocking(move || read_settings(pool.as_ref(), bot_id)).await {
            Ok(Ok(values)) => Self::from_lookup(|key| values.get(key).cloned()),
            Ok(Err(err)) => {
                log::warn!("attendant switches: settings store read failed, all off: {err}");
                Self::default()
            }
            Err(err) => {
                log::warn!("attendant switches: settings read task failed, all off: {err}");
                Self::default()
            }
        }
    }
}

/// Resolve the bot reference the Suite panel sends in
/// `/api/attendance/llm/config/{reference}`.
///
/// The panel passes `conv.bot_id` when it has a conversation and the literal
/// `default` when it does not, so the handler accepts a bot UUID, a bot name or
/// slug, and `default`/empty for the bot that owns the default branch. An
/// unresolvable reference yields [`Uuid::nil`], which reads the tenant-wide
/// settings instead of failing the request — the panel then simply shows every
/// switch off.
pub async fn resolve_bot_reference(
    config: &std::sync::Arc<crate::AttendanceConfig>,
    reference: &str,
) -> Uuid {
    let reference = reference.trim();
    if let Ok(bot_id) = Uuid::parse_str(reference) {
        return bot_id;
    }
    let pool = config.pool.clone();
    let get_default_bot = config.get_default_bot.clone();
    let name = reference.to_string();
    let resolved = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|err| format!("pool: {err}"))?;
        bot_for_reference(&mut conn, &get_default_bot, &name)
            .ok_or_else(|| format!("no bot matches the reference '{name}'"))
    })
    .await;
    match resolved {
        Ok(Ok(bot_id)) => bot_id,
        Ok(Err(err)) => {
            log::warn!("attendant switches: {err}; reading the tenant-wide settings");
            Uuid::nil()
        }
        Err(err) => {
            log::warn!("attendant switches: bot lookup task failed: {err}");
            Uuid::nil()
        }
    }
}

/// The bot row matching `reference`, or the default branch's first bot for
/// `default`/empty.
fn bot_for_reference(
    conn: &mut diesel::PgConnection,
    get_default_bot: &crate::GetDefaultBotFn,
    reference: &str,
) -> Option<Uuid> {
    use diesel::prelude::*;

    use crate::schema::bots;

    if !reference.is_empty() && !reference.eq_ignore_ascii_case("default") {
        return bots::table
            .filter(bots::name.eq(reference))
            .or_filter(bots::slug.eq(reference))
            .select(bots::id)
            .first::<Uuid>(conn)
            .ok();
    }
    let branch_id = (**get_default_bot)(conn);
    bots::table
        .filter(bots::branch_id.eq(branch_id))
        .order(bots::is_default_for_branch.desc())
        .select(bots::id)
        .first::<Uuid>(conn)
        .ok()
}

/// A stored switch value as a boolean: `true`, `1`, `yes` and `on` enable it.
fn is_on(value: Option<String>) -> bool {
    value.is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        )
    })
}

/// Every setting of the bot, preferring its own branch row: the Drive importer
/// writes there and a stale nil-branch duplicate must not shadow it.
fn read_settings(pool: &DbPool, bot_id: Uuid) -> Result<HashMap<String, String>, String> {
    use diesel::prelude::*;

    let mut conn = pool.get().map_err(|err| format!("pool: {err}"))?;
    let rows = diesel::sql_query(
        "SELECT c.config_key, c.config_value FROM bot_configuration c \
         JOIN bots b ON b.id = c.bot_id \
         WHERE c.bot_id = $1 \
         ORDER BY (c.branch_id = b.branch_id) DESC, c.updated_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .load::<SettingRow>(&mut conn)
    .map_err(|err| format!("settings query for bot {bot_id}: {err}"))?;

    let mut values: HashMap<String, String> = HashMap::new();
    for row in rows {
        values.entry(row.config_key).or_insert(row.config_value);
    }
    Ok(values)
}

/// Why the bot lookup failed: the store was unreachable, or no bot matched.
enum LocateError {
    Pool(String),
    Missing(String),
}

/// Write the switches the editor sent into `bot_configuration` and answer the
/// switches the runtime will now read (#3239).
///
/// The bot is resolved server-side — a UUID, a name/slug, or `default` — and
/// the row is written under **that bot's own branch**, so the read in
/// [`read_settings`] cannot be shadowed by a nil-branch duplicate. The branch
/// never comes from the request.
pub async fn save_switches(
    config: &std::sync::Arc<crate::AttendanceConfig>,
    reference: &str,
    updates: Vec<SwitchUpdate>,
) -> Result<(Uuid, LlmAssistConfig), SwitchWriteError> {
    let reference = reference.trim().to_string();
    let pool = config.pool.clone();
    let get_default_bot = config.get_default_bot.clone();

    let located = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|err| LocateError::Pool(format!("pool: {err}")))?;
        bot_and_branch(&mut conn, &get_default_bot, &reference)
            .ok_or_else(|| LocateError::Missing(reference.clone()))
    })
    .await;

    let (bot_id, branch_id) = match located {
        Ok(Ok(pair)) => pair,
        Ok(Err(LocateError::Missing(reference))) => {
            return Err(SwitchWriteError::BotNotFound(reference))
        }
        Ok(Err(LocateError::Pool(err))) => return Err(SwitchWriteError::Store(err)),
        Err(err) => {
            return Err(SwitchWriteError::Store(format!(
                "bot lookup task failed: {err}"
            )))
        }
    };

    upsert_switches(&config.pool, bot_id, branch_id, &updates).await?;
    let switches = LlmAssistConfig::from_settings(config.pool.clone(), bot_id).await;
    Ok((bot_id, switches))
}

/// Upsert one `bot_configuration` row per switch, in the bot's own branch.
async fn upsert_switches(
    pool: &std::sync::Arc<DbPool>,
    bot_id: Uuid,
    branch_id: Uuid,
    updates: &[SwitchUpdate],
) -> Result<(), SwitchWriteError> {
    let pool = pool.clone();
    let rows: Vec<(&'static str, &'static str)> = updates
        .iter()
        .map(|update| (update.key, if update.enabled { "true" } else { "false" }))
        .collect();

    let written = tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;

        let mut conn = pool.get().map_err(|err| format!("pool: {err}"))?;
        for (key, value) in rows {
            // `uq_bot_configuration_bot_key` (migration 6.5.55) is the same
            // conflict target `ConfigManager::write_db_value` uses, so the
            // editor and the importer update the same row.
            diesel::sql_query(
                "INSERT INTO bot_configuration (id, bot_id, branch_id, config_key, config_value, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, NOW(), NOW()) \
                 ON CONFLICT (bot_id, config_key) DO UPDATE SET \
                   config_value = EXCLUDED.config_value, \
                   branch_id = EXCLUDED.branch_id, \
                   updated_at = NOW()",
            )
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Text, _>(key)
            .bind::<diesel::sql_types::Text, _>(value)
            .execute(&mut conn)
            .map_err(|err| format!("upsert '{key}' for bot {bot_id}: {err}"))?;
        }
        Ok::<(), String>(())
    })
    .await;

    match written {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(SwitchWriteError::Store(err)),
        Err(err) => Err(SwitchWriteError::Store(format!(
            "settings write task failed: {err}"
        ))),
    }
}

/// The bot and its own branch, resolved from the database for a write.
fn bot_and_branch(
    conn: &mut diesel::PgConnection,
    get_default_bot: &crate::GetDefaultBotFn,
    reference: &str,
) -> Option<(Uuid, Uuid)> {
    use diesel::prelude::*;

    use crate::schema::bots;

    if !reference.is_empty() && !reference.eq_ignore_ascii_case("default") {
        return bots::table
            .filter(bots::name.eq(reference))
            .or_filter(bots::slug.eq(reference))
            .select((bots::id, bots::branch_id))
            .first::<(Uuid, Uuid)>(conn)
            .ok();
    }
    let branch_id = (**get_default_bot)(conn);
    bots::table
        .filter(bots::branch_id.eq(branch_id))
        .order(bots::is_default_for_branch.desc())
        .select((bots::id, bots::branch_id))
        .first::<(Uuid, Uuid)>(conn)
        .ok()
}

#[cfg(test)]
#[path = "llm_assist_config_tests.rs"]
mod config_tests;
