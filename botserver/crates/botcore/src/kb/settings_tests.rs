//! Pins the resolution contract of **Settings → Knowledge / Limits** (#3237).
//!
//! Three invariants, checked without a database so they cannot be skipped by a
//! stack that has none:
//!
//! 1. a stored value wins;
//! 2. an absent or invalid value becomes the documented default;
//! 3. nothing but the stored map is consulted — an environment variable left in
//!    a unit file cannot supply or shadow a value, and a value written under a
//!    different spelling is not picked up.

use std::collections::HashMap;

use super::*;

fn map(rows: &[(&str, &str)]) -> HashMap<String, String> {
    rows.iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

#[test]
fn a_stored_value_wins_over_the_default() {
    let stored = map(&[
        (KEY_RAG_MODE, "graph"),
        (KEY_HISTORY_LIMIT, "42"),
        (KEY_EPISODIC_MEMORY_THRESHOLD, "7"),
        (KEY_MENTION_CLASS, "websites, crms"),
        (KEY_RUN_MAX_TOKENS, "1500"),
        (KEY_RUN_MAX_SECONDS, "90"),
    ]);

    let retrieval = RetrievalSettings::from_map(&stored);
    assert_eq!(retrieval.rag_mode, "graph");
    assert_eq!(retrieval.history_limit, 42);
    assert_eq!(retrieval.episodic_memory_threshold, 7);
    // Canonical order, whatever order the operator typed.
    assert_eq!(retrieval.mention_class, "crms,websites");

    let limits = RunLimits::from_map(&stored);
    assert_eq!(limits.max_tokens, 1500);
    assert_eq!(limits.max_seconds, 90);
}

#[test]
fn an_absent_setting_uses_the_documented_default() {
    let retrieval = RetrievalSettings::from_map(&HashMap::new());
    assert_eq!(retrieval, RetrievalSettings::default());
    assert_eq!(retrieval.rag_mode, "standard");
    assert_eq!(retrieval.history_limit, 10);
    assert_eq!(retrieval.episodic_memory_threshold, 0);
    assert_eq!(retrieval.mention_class, "all");

    let limits = RunLimits::from_map(&HashMap::new());
    assert_eq!(limits, RunLimits::default());
    assert!(limits.max_tokens == 0 && limits.max_seconds == 0);
}

#[test]
fn an_invalid_setting_falls_back_to_the_default() {
    let stored = map(&[
        (KEY_RAG_MODE, "semantic"),      // not one of the six modes
        (KEY_HISTORY_LIMIT, "0"),        // a prompt needs a turn
        (KEY_EPISODIC_MEMORY_THRESHOLD, "-3"), // only 0 or more are meaningful
        (KEY_MENTION_CLASS, "invoices"), // not a mention class
        (KEY_RUN_MAX_TOKENS, "lots"),
        (KEY_RUN_MAX_SECONDS, ""),
    ]);

    let retrieval = RetrievalSettings::from_map(&stored);
    assert_eq!(retrieval, RetrievalSettings::default());
    assert_eq!(RunLimits::from_map(&stored), RunLimits::default());
}

#[test]
fn a_cap_of_zero_stays_unlimited() {
    let stored = map(&[(KEY_RUN_MAX_TOKENS, "0"), (KEY_RUN_MAX_SECONDS, "0")]);
    let limits = RunLimits::from_map(&stored);
    assert_eq!(limits, RunLimits::default());
    assert_eq!(limits.as_rows(), [("run-max-tokens", "0".to_string()), ("run-max-seconds", "0".to_string())]);
}

/// The key half of #3237: the old read fell back to `RUN_MAX_TOKENS` /
/// `RAG_MODE` through `ConfigManager::get_config`. The Settings read must not.
#[test]
fn the_environment_cannot_supply_a_value() {
    std::env::set_var("RUN_MAX_TOKENS", "999");
    std::env::set_var("RAG_MODE", "hybrid");
    let limits = RunLimits::from_map(&HashMap::new());
    let retrieval = RetrievalSettings::from_map(&HashMap::new());
    std::env::remove_var("RUN_MAX_TOKENS");
    std::env::remove_var("RAG_MODE");

    assert_eq!(limits.max_tokens, 0, "an env value must not cap a run");
    assert_eq!(retrieval.rag_mode, "standard", "an env value must not pick a mode");
}

/// The stored map is keyed by the exact setting name: a value written under a
/// different spelling (the retired spreadsheet column, a stray prefix) is not a
/// setting and cannot silently win.
#[test]
fn only_the_setting_name_is_consulted() {
    let stored = map(&[
        ("history_limit", "99"),
        ("RAG-MODE", "graph"),
        ("run-max-token", "5"),
        ("run_max_seconds", "5"),
    ]);
    let retrieval = RetrievalSettings::from_map(&stored);
    assert_eq!(retrieval.history_limit, DEFAULT_HISTORY_LIMIT);
    assert_eq!(retrieval.rag_mode, DEFAULT_RAG_MODE);
    assert_eq!(RunLimits::from_map(&stored), RunLimits::default());
}

#[test]
fn crawl_limits_keep_the_source_value_and_the_hard_caps() {
    // Nothing stored: the source's own registration is the documented default.
    let unset = CrawlLimits::from_map(&HashMap::new(), 2, 20);
    assert_eq!(unset, CrawlLimits { max_depth: 2, max_pages: 20 });

    // A stored setting wins over the source.
    let stored = map(&[(KEY_WEBSITE_MAX_DEPTH, "1"), (KEY_WEBSITE_MAX_PAGES, "12")]);
    assert_eq!(
        CrawlLimits::from_map(&stored, 3, 50),
        CrawlLimits { max_depth: 1, max_pages: 12 }
    );

    // Neither can exceed what the indexer accepts.
    let oversized = map(&[(KEY_WEBSITE_MAX_DEPTH, "40"), (KEY_WEBSITE_MAX_PAGES, "4000")]);
    assert_eq!(
        CrawlLimits::from_map(&oversized, 1, 1),
        CrawlLimits { max_depth: MAX_CRAWL_DEPTH, max_pages: MAX_CRAWL_PAGES }
    );

    // A zero is "use the source", not "crawl nothing".
    let zero = map(&[(KEY_WEBSITE_MAX_DEPTH, "0"), (KEY_WEBSITE_MAX_PAGES, "0")]);
    assert_eq!(
        CrawlLimits::from_map(&zero, 2, 30),
        CrawlLimits { max_depth: 2, max_pages: 30 }
    );
}

#[test]
fn the_six_implemented_modes_are_the_only_accepted_ones() {
    for mode in RAG_MODES {
        assert_eq!(rag_mode(mode).as_deref(), Some(mode));
    }
    assert_eq!(rag_mode("  Hybrid ").as_deref(), Some("hybrid"));
    assert_eq!(rag_mode("plain-vector"), None);
    assert_eq!(RAG_MODES.len(), 6);
}

#[test]
fn mention_class_normalizes_and_rejects() {
    assert_eq!(mention_class("all").as_deref(), Some("all"));
    assert_eq!(mention_class(" ALL ").as_deref(), Some("all"));
    assert_eq!(mention_class("kbs,crms").as_deref(), Some("crms,kbs"));
    assert_eq!(mention_class("kbs,kbs").as_deref(), Some("kbs"));
    assert_eq!(mention_class(""), None);
    assert_eq!(mention_class("crms,sms").as_deref(), Some("crms"));
    assert_eq!(mention_class("sms"), None);
}
