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
