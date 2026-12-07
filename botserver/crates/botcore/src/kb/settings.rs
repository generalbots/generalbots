//! Settings → Knowledge and Settings → Limits (#3237, epic #3233).
//!
//! These eight knobs were `config.csv` rows, then `bot_configuration` rows read
//! through [`ConfigManager::get_config`], which falls back to the process
//! environment (`RAG_MODE`, `HISTORY_LIMIT`, `RUN_MAX_TOKENS`, …). They are
//! stored settings now: every read below goes through
//! [`ConfigManager::get_stored_settings`], so a variable left in a unit file can
//! neither shadow nor invent a value, and the retired file is not a source.
//!
//! | key | screen | default |
//! |-----|--------|---------|
//! | `rag-mode` | Settings → Knowledge | `standard` |
//! | `history-limit` | Settings → Knowledge | `10` turns |
//! | `episodic-memory-threshold` | Settings → Knowledge | `0` (disabled) |
//! | `mention-class` | Settings → Knowledge | `all` |
//! | `website-max-depth` | Settings → Knowledge (crawl source) | the source's own depth, hard cap `3` |
//! | `website-max-pages` | Settings → Knowledge (crawl source) | the source's own budget, hard cap `50` |
//! | `run-max-tokens` | Settings → Limits | `0` (unlimited) |
//! | `run-max-seconds` | Settings → Limits | `0` (unlimited) |
//!
//! Resolution is split in two halves so the contract is testable without a
//! database: [`RetrievalSettings::from_map`], [`RunLimits::from_map`] and
//! [`CrawlLimits::from_map`] are pure, and the `*_settings` functions below are
//! the thin wrappers that read one bot's stored rows.
//!
//! The module lives in `botcore::kb` because every read site (the knowledge
//! pipeline, the crawler, the turn loop and the run-cap resolver) already
//! depends on `botcore`; `botsettings` owns the screens and depends on this
//! module, never the other way round.

use std::collections::HashMap;

use uuid::Uuid;

use crate::config::ConfigManager;
use crate::shared::utils::DbPool;

/// Retrieval strategy of the knowledge base.
pub const KEY_RAG_MODE: &str = "rag-mode";
/// Conversation turns replayed into the model prompt.
pub const KEY_HISTORY_LIMIT: &str = "history-limit";
/// Messages since the last summary before episodic memory compacts.
pub const KEY_EPISODIC_MEMORY_THRESHOLD: &str = "episodic-memory-threshold";
/// Which entity types the model may `@mention`.
pub const KEY_MENTION_CLASS: &str = "mention-class";
/// Wall-clock budget of one crawl.
pub const KEY_WEBSITE_MAX_DEPTH: &str = "website-max-depth";
/// Page budget of one crawl.
pub const KEY_WEBSITE_MAX_PAGES: &str = "website-max-pages";
/// Tokens one chat run may spend.
pub const KEY_RUN_MAX_TOKENS: &str = "run-max-tokens";
/// Seconds one chat run may last.
pub const KEY_RUN_MAX_SECONDS: &str = "run-max-seconds";

/// The six retrieval modes the pipeline implements (`RagMode`).
pub const RAG_MODES: [&str; 6] = [
    "standard",
    "hybrid",
    "corrective",
    "graph",
    "agentic",
    "multimodal",
];
/// Retrieval mode used when the bot has none stored.
pub const DEFAULT_RAG_MODE: &str = "standard";
/// Turns replayed into the prompt when the bot has none stored.
pub const DEFAULT_HISTORY_LIMIT: u32 = 10;
/// Compaction threshold when the bot has none stored: episodic memory is off.
pub const DEFAULT_EPISODIC_MEMORY_THRESHOLD: i32 = 0;
/// `all` enables every mention class, which is the behaviour before the key.
pub const MENTION_CLASS_ALL: &str = "all";
/// The mention classes the parser understands (`MentionConfig`).
pub const MENTION_CLASSES: [&str; 3] = ["crms", "kbs", "websites"];
/// A run without a stored token cap is unlimited.
pub const DEFAULT_RUN_MAX_TOKENS: u64 = 0;
/// A run without a stored time cap is unlimited.
pub const DEFAULT_RUN_MAX_SECONDS: u64 = 0;
/// Deepest crawl the indexer accepts, whatever the source asks for.
pub const MAX_CRAWL_DEPTH: usize = 3;
/// Largest page budget the indexer accepts, whatever the source asks for.
pub const MAX_CRAWL_PAGES: usize = 50;

/// The retrieval half of **Settings → Knowledge**, already validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetrievalSettings {
    /// One of [`RAG_MODES`].
    pub rag_mode: String,
    /// At least one turn.
    pub history_limit: u32,
    /// `0` disables episodic memory; never negative.
    pub episodic_memory_threshold: i32,
    /// `all` or a comma list drawn from [`MENTION_CLASSES`].
    pub mention_class: String,
}

impl Default for RetrievalSettings {
    fn default() -> Self {
        Self {
            rag_mode: DEFAULT_RAG_MODE.to_string(),
            history_limit: DEFAULT_HISTORY_LIMIT,
            episodic_memory_threshold: DEFAULT_EPISODIC_MEMORY_THRESHOLD,
            mention_class: MENTION_CLASS_ALL.to_string(),
        }
    }
}

impl RetrievalSettings {
    /// Resolve the retrieval settings from stored rows. Pure: nothing but
    /// `stored` is read, so the process environment cannot change the answer.
    pub fn from_map(stored: &HashMap<String, String>) -> Self {
        let defaults = Self::default();
        let field = |key: &str| stored.get(key).map(String::as_str);
        Self {
            rag_mode: field(KEY_RAG_MODE)
                .and_then(rag_mode)
                .unwrap_or(defaults.rag_mode),
            history_limit: field(KEY_HISTORY_LIMIT)
                .and_then(|raw| raw.trim().parse::<u32>().ok())
                .filter(|limit| *limit > 0)
                .unwrap_or(defaults.history_limit),
            episodic_memory_threshold: field(KEY_EPISODIC_MEMORY_THRESHOLD)
                .and_then(|raw| raw.trim().parse::<i32>().ok())
                .filter(|threshold| *threshold >= 0)
                .unwrap_or(defaults.episodic_memory_threshold),
            mention_class: field(KEY_MENTION_CLASS)
                .and_then(mention_class)
                .unwrap_or(defaults.mention_class),
        }
    }
}

/// Normalize a stored `rag-mode`: one of [`RAG_MODES`], or `None` when the value
/// names a mode the pipeline does not implement.
pub fn rag_mode(value: &str) -> Option<String> {
    let mode = value.trim().to_ascii_lowercase();
    RAG_MODES.contains(&mode.as_str()).then_some(mode)
}

/// Normalize a stored `mention-class`: `all`, or the known classes named in the
/// value, in the canonical order. `None` when it names no known class.
pub fn mention_class(value: &str) -> Option<String> {
    let lowered = value.to_ascii_lowercase();
    if lowered.trim() == MENTION_CLASS_ALL {
        return Some(MENTION_CLASS_ALL.to_string());
    }
    let classes: Vec<&str> = MENTION_CLASSES
        .iter()
        .copied()
        .filter(|class| lowered.split(',').any(|part| part.trim() == *class))
        .collect();
    (!classes.is_empty()).then(|| classes.join(","))
}

/// The per-run caps of **Settings → Limits**. `0` means unlimited.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunLimits {
    pub max_tokens: u64,
    pub max_seconds: u64,
}

impl RunLimits {
    /// Resolve the caps from stored rows. Pure: a stored cap wins, an absent or
    /// unparsable one is unlimited, and nothing else is consulted.
    pub fn from_map(stored: &HashMap<String, String>) -> Self {
        Self {
            max_tokens: cap(stored.get(KEY_RUN_MAX_TOKENS)).unwrap_or(DEFAULT_RUN_MAX_TOKENS),
            max_seconds: cap(stored.get(KEY_RUN_MAX_SECONDS)).unwrap_or(DEFAULT_RUN_MAX_SECONDS),
        }
    }

    /// The two rows this value is stored as, in key order.
    pub fn as_rows(&self) -> [(&'static str, String); 2] {
        [
            (KEY_RUN_MAX_TOKENS, self.max_tokens.to_string()),
            (KEY_RUN_MAX_SECONDS, self.max_seconds.to_string()),
        ]
    }
}

fn cap(value: Option<&String>) -> Option<u64> {
    value.and_then(|raw| raw.trim().parse::<u64>().ok())
}

/// The crawl budgets of **Settings → Knowledge**, already clamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrawlLimits {
    pub max_depth: usize,
    pub max_pages: usize,
}

impl CrawlLimits {
    /// Resolve one crawl's budgets. `source_depth` / `source_pages` are what the
    /// crawl source registered with — the documented default when the bot has
    /// no stored value. A stored setting wins, and both results stay under the
    /// caps that protect the indexer.
    pub fn from_map(
        stored: &HashMap<String, String>,
        source_depth: usize,
        source_pages: usize,
    ) -> Self {
        let positive = |key: &str| {
            stored
                .get(key)
                .and_then(|raw| raw.trim().parse::<usize>().ok())
                .filter(|value| *value > 0)
        };
        Self {
            max_depth: positive(KEY_WEBSITE_MAX_DEPTH)
                .unwrap_or(source_depth)
                .min(MAX_CRAWL_DEPTH),
            max_pages: positive(KEY_WEBSITE_MAX_PAGES)
                .unwrap_or(source_pages)
                .min(MAX_CRAWL_PAGES),
        }
    }
}

/// Every value **Settings** has stored for `bot_id`, and nothing else.
fn stored(bot_id: Uuid, pool: &DbPool) -> HashMap<String, String> {
    ConfigManager::new(pool.clone()).get_stored_settings(&bot_id)
}

/// **Settings → Knowledge** retrieval values of `bot_id`.
pub fn retrieval_settings(bot_id: Uuid, pool: &DbPool) -> RetrievalSettings {
    RetrievalSettings::from_map(&stored(bot_id, pool))
}

/// **Settings → Limits** per-run caps of `bot_id`.
pub fn run_limits(bot_id: Uuid, pool: &DbPool) -> RunLimits {
    RunLimits::from_map(&stored(bot_id, pool))
}

/// Crawl budgets of `bot_id`, defaulting to the source's own registration.
pub fn crawl_limits(bot_id: Uuid, pool: &DbPool, source_depth: usize, source_pages: usize) -> CrawlLimits {
    CrawlLimits::from_map(&stored(bot_id, pool), source_depth, source_pages)
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
