//! The bot's authored identity prompt, read from `.gbot` (#3239).
//!
//! Bot identity is not a `config.csv` row any more:
//!
//! - `bot-name` / `bot-description` are the bot record (`bots.name` /
//!   `bots.description`), written by the bot editor;
//! - the system prompt is `PROMPT-{CHANNEL}.md` (falling back to `PROMPT.md`)
//!   in the bot's `.gbot` directory — the same file
//!   `load_system_prompt_for_channel` hands the chat pipeline.
//!
//! The prompt is resolved through the shared cross-layout resolver, so the
//! attendant LLM assist describes the bot with the text the bot itself answers
//! with. A `bot-system-prompt` row that is still in a `config.csv` is never
//! consulted: the importer reports it instead of importing it (#3240).

use uuid::Uuid;

use crate::DbPool;

/// Wording used when the bot ships no `.gbot` prompt at all.
pub const FALLBACK_PROMPT: &str = "You are a professional customer service assistant. Be helpful, empathetic, and solution-oriented. Maintain a friendly but professional tone.";

/// Desk channel the attendant console answers on.
pub const ATTENDANT_CHANNEL: &str = "web";

/// Prompt file names to try, channel-specific first.
fn prompt_files(channel: &str) -> [String; 4] {
    [
        format!("PROMPT-{}.md", channel.to_uppercase()),
        format!("PROMPT-{}.md", channel.to_lowercase()),
        "PROMPT.md".to_string(),
        "prompt.md".to_string(),
    ]
}

/// Read the authored prompt of `bot_name` from its `.gbot` directory.
///
/// `None` means the bot ships no prompt file; the caller decides the fallback,
/// because "no prompt" and "empty prompt" are different states.
pub async fn prompt_from_gbot(work_path: &str, bot_name: &str, channel: &str) -> Option<String> {
    for file in prompt_files(channel) {
        let rel = format!("{bot_name}.gbot/{file}");
        let found =
            botcore::shared::utils::read_bot_file_across_layouts(work_path, bot_name, &rel).await;
        match found {
            Some(prompt) if !prompt.trim().is_empty() => return Some(prompt),
            _ => {}
        }
    }
    None
}

/// The prompt of `bot_id`, resolved through every name the work tree may use.
pub async fn prompt_for_bot(pool: std::sync::Arc<DbPool>, bot_id: Uuid, channel: &str) -> String {
    let work_path = botcore::shared::utils::get_work_path();
    let names = match tokio::task::spawn_blocking(move || work_names(pool.as_ref(), bot_id)).await {
        Ok(names) => names,
        Err(err) => {
            log::warn!("attendant prompt: bot name lookup task failed: {err}");
            Vec::new()
        }
    };
    for name in names {
        if let Some(prompt) = prompt_from_gbot(&work_path, &name, channel).await {
            return prompt;
        }
    }
    log::debug!(
        "attendant prompt: bot {bot_id} ships no .gbot prompt; using the generic assistant wording"
    );
    FALLBACK_PROMPT.to_string()
}

/// One row of the `bots` identity columns.
#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BotNames {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    slug: Option<String>,
}

/// Names the work tree may use for this bot: the Drive slug first (the bucket
/// layout is built from it), then the record name. Deduplicated, never empty
/// entries.
fn work_names(pool: &DbPool, bot_id: Uuid) -> Vec<String> {
    use diesel::prelude::*;

    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(err) => {
            log::warn!("attendant prompt: pool error for bot {bot_id}: {err}");
            return Vec::new();
        }
    };
    let row: Option<BotNames> = diesel::sql_query("SELECT name, slug FROM bots WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result::<BotNames>(&mut conn)
        .ok();
    let Some(row) = row else {
        log::warn!("attendant prompt: no bot record for {bot_id}");
        return Vec::new();
    };
    let mut names: Vec<String> = Vec::new();
    for candidate in [row.slug, Some(row.name)] {
        if let Some(name) = candidate {
            let name = name.trim().to_string();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod prompt_tests;
