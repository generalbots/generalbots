//! What **Settings → Knowledge** and **Settings → Limits** show and store
//! (#3237, epic #3233).
//!
//! Pure: no handler, no database. [`knowledge_payload`] and [`limits_payload`]
//! build the panel bodies from the rows the bot has stored, and the two update
//! types turn a request into the rows to write — refusing a value the runtime
//! would silently replace instead of storing a setting nobody reads.
//!
//! The values, their defaults and their validation live in
//! [`botcore::kb::settings`], the same module every read site uses, so the panel
//! cannot disagree with the pipeline about what `rag-mode` accepts.

use std::collections::HashMap;

use botcore::kb::settings::{
    self, RetrievalSettings, RunLimits, DEFAULT_EPISODIC_MEMORY_THRESHOLD, DEFAULT_HISTORY_LIMIT,
    DEFAULT_RAG_MODE, DEFAULT_RUN_MAX_SECONDS, DEFAULT_RUN_MAX_TOKENS, KEY_EPISODIC_MEMORY_THRESHOLD,
    KEY_HISTORY_LIMIT, KEY_MENTION_CLASS, KEY_RAG_MODE, KEY_RUN_MAX_SECONDS, KEY_RUN_MAX_TOKENS,
    KEY_WEBSITE_MAX_DEPTH, KEY_WEBSITE_MAX_PAGES, MAX_CRAWL_DEPTH, MAX_CRAWL_PAGES,
    MENTION_CLASS_ALL, MENTION_CLASSES, RAG_MODES,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// A request field the panel refuses, with the code the UI turns into a hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// Wire name of the field (`rag_mode`, `history_limit`, …).
    pub field: &'static str,
    /// Stable error code (`invalid_rag_mode`, …).
    pub code: &'static str,
}

impl Refused {
    fn new(field: &'static str, code: &'static str) -> Self {
        Self { field, code }
    }
}

/// Fields **Settings → Knowledge** may send. An absent field keeps the stored
/// value; a value outside the accepted set is refused, never silently defaulted.
#[derive(Debug, Default, Deserialize)]
pub struct KnowledgeUpdate {
    pub rag_mode: Option<String>,
    pub history_limit: Option<u32>,
    pub episodic_memory_threshold: Option<i32>,
    pub mention_class: Option<String>,
    /// `0` clears the override and lets the crawl source keep its own depth.
    pub website_max_depth: Option<u32>,
    /// `0` clears the override and lets the crawl source keep its own budget.
    pub website_max_pages: Option<u32>,
}

impl KnowledgeUpdate {
    /// The rows to store, normalized, or the first field the runtime would not
    /// be able to honour.
    pub fn rows(&self) -> Result<Vec<(&'static str, String)>, Refused> {
        let mut rows = Vec::new();
        if let Some(value) = &self.rag_mode {
            let mode = settings::rag_mode(value)
                .ok_or(Refused::new("rag_mode", "invalid_rag_mode"))?;
            rows.push((KEY_RAG_MODE, mode));
        }
        if let Some(limit) = self.history_limit {
            if limit == 0 {
                return Err(Refused::new("history_limit", "invalid_history_limit"));
            }
            rows.push((KEY_HISTORY_LIMIT, limit.to_string()));
        }
        if let Some(threshold) = self.episodic_memory_threshold {
            if threshold < 0 {
                return Err(Refused::new(
                    "episodic_memory_threshold",
                    "invalid_episodic_memory_threshold",
                ));
            }
            rows.push((KEY_EPISODIC_MEMORY_THRESHOLD, threshold.to_string()));
        }
        if let Some(value) = &self.mention_class {
            let class = settings::mention_class(value)
                .ok_or(Refused::new("mention_class", "invalid_mention_class"))?;
            rows.push((KEY_MENTION_CLASS, class));
        }
        if let Some(depth) = self.website_max_depth {
            if depth as usize > MAX_CRAWL_DEPTH {
                return Err(Refused::new("website_max_depth", "invalid_website_max_depth"));
            }
            rows.push((KEY_WEBSITE_MAX_DEPTH, depth.to_string()));
        }
        if let Some(pages) = self.website_max_pages {
            if pages as usize > MAX_CRAWL_PAGES {
                return Err(Refused::new("website_max_pages", "invalid_website_max_pages"));
            }
            rows.push((KEY_WEBSITE_MAX_PAGES, pages.to_string()));
        }
        Ok(rows)
    }
}

/// Fields **Settings → Limits** may send. `0` means unlimited.
#[derive(Debug, Default, Deserialize)]
pub struct LimitsUpdate {
    pub run_max_tokens: Option<u64>,
    pub run_max_seconds: Option<u64>,
}

impl LimitsUpdate {
    /// The rows to store; every value is a cap, and `0` is the documented way to
    /// say "no cap".
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if let Some(tokens) = self.run_max_tokens {
            rows.push((KEY_RUN_MAX_TOKENS, tokens.to_string()));
        }
        if let Some(seconds) = self.run_max_seconds {
            rows.push((KEY_RUN_MAX_SECONDS, seconds.to_string()));
        }
        rows
    }
}

/// **Settings → Knowledge** body.
pub fn knowledge_payload(bot_id: uuid::Uuid, stored: &HashMap<String, String>) -> Value {
    let retrieval = RetrievalSettings::from_map(stored);
    json!({
        "bot_id": bot_id,
        // What the pipeline will use on the next turn, after defaults.
        "settings": {
            "rag_mode": retrieval.rag_mode,
            "history_limit": retrieval.history_limit,
            "episodic_memory_threshold": retrieval.episodic_memory_threshold,
            "mention_class": retrieval.mention_class,
            // 0 means "keep the crawl source's own value", which is the default.
            "website_max_depth": stored_number(stored, KEY_WEBSITE_MAX_DEPTH),
            "website_max_pages": stored_number(stored, KEY_WEBSITE_MAX_PAGES),
        },
        "defaults": {
            "rag_mode": DEFAULT_RAG_MODE,
            "history_limit": DEFAULT_HISTORY_LIMIT,
            "episodic_memory_threshold": DEFAULT_EPISODIC_MEMORY_THRESHOLD,
            "mention_class": MENTION_CLASS_ALL,
            "website_max_depth": 0,
            "website_max_pages": 0,
        },
        // The hard caps the crawler enforces whatever is stored.
        "crawl_limits": {
            "max_depth": MAX_CRAWL_DEPTH,
            "max_pages": MAX_CRAWL_PAGES,
        },
        "options": {
            "rag_modes": RAG_MODES,
            "mention_classes": MENTION_CLASSES,
        },
        "stored": stored_flags(stored, &[
            KEY_RAG_MODE,
            KEY_HISTORY_LIMIT,
            KEY_EPISODIC_MEMORY_THRESHOLD,
            KEY_MENTION_CLASS,
            KEY_WEBSITE_MAX_DEPTH,
            KEY_WEBSITE_MAX_PAGES,
        ]),
        // Retrieved and crawled per turn: the next message already uses it.
        "restart_required": false,
    })
}

/// **Settings → Limits** body.
pub fn limits_payload(bot_id: uuid::Uuid, stored: &HashMap<String, String>) -> Value {
    let limits = RunLimits::from_map(stored);
    json!({
        "bot_id": bot_id,
        "settings": {
            "run_max_tokens": limits.max_tokens,
            "run_max_seconds": limits.max_seconds,
        },
        "defaults": {
            "run_max_tokens": DEFAULT_RUN_MAX_TOKENS,
            "run_max_seconds": DEFAULT_RUN_MAX_SECONDS,
        },
        // Both zero: the run is not capped. A group policy can still tighten it.
        "unlimited_value": 0,
        "stored": stored_flags(stored, &[KEY_RUN_MAX_TOKENS, KEY_RUN_MAX_SECONDS]),
        "restart_required": false,
    })
}

/// The stored integer for `key`, or `0` — the documented "keep the crawl
/// source's value" value. `stored` distinguishes the two, so the panel can show
/// the field as inherited.
fn stored_number(stored: &HashMap<String, String>, key: &str) -> u32 {
    stored
        .get(key)
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

/// Which of `keys` the operator has actually stored, so the panel can mark a
/// field as inherited rather than set.
fn stored_flags(stored: &HashMap<String, String>, keys: &[&str]) -> HashMap<String, bool> {
    keys.iter()
        .map(|key| ((*key).to_string(), stored.contains_key(*key)))
        .collect()
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
