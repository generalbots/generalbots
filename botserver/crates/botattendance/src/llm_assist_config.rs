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

use std::collections::HashMap;

use uuid::Uuid;

use crate::llm_assist_types::LlmAssistConfig;
use crate::DbPool;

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

#[cfg(test)]
#[path = "llm_assist_config_tests.rs"]
mod config_tests;
