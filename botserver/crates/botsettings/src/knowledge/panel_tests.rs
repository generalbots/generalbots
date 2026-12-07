//! Pins the two panels of **Settings → Knowledge / Limits** (#3237).
//!
//! The payloads are pure, so the shapes the suite UI relies on — resolved
//! value, documented default, accepted options, which fields are stored — are
//! checked here instead of in a browser run.

use super::*;
use botcore::kb::settings::{CrawlLimits, DEFAULT_RAG_MODE};
use std::collections::HashMap;
use uuid::Uuid;

fn map(rows: &[(&str, &str)]) -> HashMap<String, String> {
    rows.iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

#[test]
fn an_empty_knowledge_panel_shows_the_defaults() {
    let payload = knowledge_payload(Uuid::nil(), &HashMap::new());
    assert_eq!(payload["settings"]["rag_mode"], DEFAULT_RAG_MODE);
    assert_eq!(payload["settings"]["history_limit"], DEFAULT_HISTORY_LIMIT);
    assert_eq!(
        payload["settings"]["episodic_memory_threshold"],
        DEFAULT_EPISODIC_MEMORY_THRESHOLD
    );
    assert_eq!(payload["settings"]["mention_class"], MENTION_CLASS_ALL);
    assert_eq!(payload["settings"]["website_max_depth"], 0);
    assert_eq!(payload["defaults"]["website_max_depth"], 0);
    // Nothing is stored, so every field shows "inherited".
    let stored = payload["stored"].as_object().expect("stored is an object");
    assert_eq!(stored.len(), 6);
    assert!(stored.values().all(|flag| flag == &Value::Bool(false)));
}

#[test]
fn the_knowledge_panel_offers_the_six_implemented_modes() {
    let payload = knowledge_payload(Uuid::nil(), &HashMap::new());
    let modes = payload["options"]["rag_modes"]
        .as_array()
        .expect("rag_modes is an array");
    assert_eq!(modes.len(), 6);
    assert!(modes.contains(&json!("graph")));
    assert!(!modes.contains(&json!("semantic")));
}

#[test]
fn a_stored_value_is_shown_and_marked_as_stored() {
    let stored = map(&[
        (KEY_RAG_MODE, "hybrid"),
        (KEY_HISTORY_LIMIT, "25"),
        (KEY_MENTION_CLASS, "kbs"),
        (KEY_WEBSITE_MAX_DEPTH, "2"),
    ]);
    let payload = knowledge_payload(Uuid::nil(), &stored);
    assert_eq!(payload["settings"]["rag_mode"], "hybrid");
    assert_eq!(payload["settings"]["history_limit"], 25);
    assert_eq!(payload["settings"]["mention_class"], "kbs");
    assert_eq!(payload["settings"]["website_max_depth"], 2);
    assert_eq!(payload["stored"][KEY_RAG_MODE], Value::Bool(true));
    assert_eq!(payload["stored"][KEY_EPISODIC_MEMORY_THRESHOLD], Value::Bool(false));
}

#[test]
fn the_limits_panel_reports_unlimited_and_the_group_note() {
    let payload = limits_payload(Uuid::nil(), &HashMap::new());
    assert_eq!(payload["settings"]["run_max_tokens"], 0);
    assert_eq!(payload["settings"]["run_max_seconds"], 0);
    assert_eq!(payload["unlimited_value"], 0);
    assert_eq!(payload["defaults"]["run_max_tokens"], 0);

    let stored = map(&[(KEY_RUN_MAX_TOKENS, "1500"), (KEY_RUN_MAX_SECONDS, "90")]);
    let payload = limits_payload(Uuid::nil(), &stored);
    assert_eq!(payload["settings"]["run_max_tokens"], 1500);
    assert_eq!(payload["settings"]["run_max_seconds"], 90);
}

#[test]
fn an_update_keeps_absent_fields_alone() {
    let update = KnowledgeUpdate {
        rag_mode: Some("Graph".to_string()),
        ..KnowledgeUpdate::default()
    };
    let rows = update.rows().expect("a known mode is accepted");
    assert_eq!(rows, vec![(KEY_RAG_MODE, "graph".to_string())]);
}

#[test]
fn an_unknown_mode_is_refused_not_defaulted() {
    let update = KnowledgeUpdate {
        rag_mode: Some("semantic".to_string()),
        ..KnowledgeUpdate::default()
    };
    assert_eq!(
        update.rows(),
        Err(Refused::new("rag_mode", "invalid_rag_mode"))
    );
}

#[test]
fn every_out_of_range_knowledge_field_is_refused() {
    let cases = [
        (
            KnowledgeUpdate {
                history_limit: Some(0),
                ..KnowledgeUpdate::default()
            },
            "history_limit",
            "invalid_history_limit",
        ),
        (
            KnowledgeUpdate {
                episodic_memory_threshold: Some(-1),
                ..KnowledgeUpdate::default()
            },
            "episodic_memory_threshold",
            "invalid_episodic_memory_threshold",
        ),
        (
            KnowledgeUpdate {
                mention_class: Some("sms".to_string()),
                ..KnowledgeUpdate::default()
            },
            "mention_class",
            "invalid_mention_class",
        ),
        (
            KnowledgeUpdate {
                website_max_depth: Some(4),
                ..KnowledgeUpdate::default()
            },
            "website_max_depth",
            "invalid_website_max_depth",
        ),
        (
            KnowledgeUpdate {
                website_max_pages: Some(51),
                ..KnowledgeUpdate::default()
            },
            "website_max_pages",
            "invalid_website_max_pages",
        ),
    ];
    for (update, field, code) in cases {
        assert_eq!(update.rows(), Err(Refused::new(field, code)), "{field}");
    }
}

#[test]
fn a_crawler_update_zero_clears_the_override() {
    let update = KnowledgeUpdate {
        website_max_depth: Some(0),
        website_max_pages: Some(0),
        ..KnowledgeUpdate::default()
    };
    let rows = update.rows().expect("zero is the way to clear");
    assert_eq!(
        rows,
        vec![
            (KEY_WEBSITE_MAX_DEPTH, "0".to_string()),
            (KEY_WEBSITE_MAX_PAGES, "0".to_string()),
        ]
    );
    // And the runtime reads a stored zero as "use the source's value".
    let stored = map(&rows.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
    assert_eq!(
        CrawlLimits::from_map(&stored, 2, 20),
        CrawlLimits {
            max_depth: 2,
            max_pages: 20
        }
    );
}

#[test]
fn a_limits_update_stores_every_cap_including_zero() {
    let update = LimitsUpdate {
        run_max_tokens: Some(250),
        run_max_seconds: Some(0),
    };
    assert_eq!(
        update.rows(),
        vec![
            (KEY_RUN_MAX_TOKENS, "250".to_string()),
            (KEY_RUN_MAX_SECONDS, "0".to_string()),
        ]
    );
    assert!(LimitsUpdate::default().rows().is_empty());
}
