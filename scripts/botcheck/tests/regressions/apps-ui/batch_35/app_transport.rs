use crate::apps_ui::batch_35::folder_root::support::{between, read};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

const ALLOWED: &[&str] = &["stateful", "hybrid", "htmx-first", "unknown"];

const EXPECTED: &[(&str, &str)] = &[
    ("chat", "stateful"), ("drive", "stateful"), ("browser", "stateful"),
    ("clock", "stateful"), ("jukebox", "stateful"), ("player", "stateful"),
    ("calculator", "stateful"), ("notes", "stateful"), ("notepad", "stateful"),
    ("photos", "stateful"), ("timer", "stateful"), ("weather", "stateful"),
    ("integrations", "stateful"), ("preview", "stateful"), ("docs", "hybrid"),
    ("sheet", "hybrid"), ("slides", "hybrid"), ("tasks", "hybrid"),
    ("calendar", "hybrid"), ("paper", "htmx-first"), ("xrm", "htmx-first"),
    ("billing", "htmx-first"), ("products", "htmx-first"), ("vault", "htmx-first"),
    ("mail", "htmx-first"),
];

fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            loop {}
        }
    }
}

fn quoted(text: &str) -> Vec<String> {
    regex(r#""([^"]*)""#)
        .captures_iter(text)
        .filter_map(|capture| capture.get(1).map(|found| found.as_str().to_string()))
        .collect()
}

fn registry_ids(source: &str) -> Vec<String> {
    let start = source.find("const APPS_REGISTRY = [").unwrap_or(0);
    let rest = &source[start..];
    let end = rest.find("];").unwrap_or(rest.len());
    regex(r#"\{ id: "([^"]+)""#)
        .captures_iter(&rest[..end])
        .filter_map(|capture| capture.get(1).map(|found| found.as_str().to_string()))
        .collect()
}

struct Transport {
    values: Vec<String>,
    classifications: BTreeMap<String, String>,
    unaudited: BTreeSet<String>,
    unaudited_reason: String,
    active_unknown_reason: String,
}

impl Transport {
    fn load() -> Self {
        let source = read("botui/ui/suite/js/app-transport.js");
        let values_block = between(&source, "var VALUES = Object.freeze([", "]);");
        let values = quoted(&values_block);
        let class_re = regex(r#""([a-z0-9-]+)"\s*:\s*"(stateful-exception|hybrid|htmx-first)""#);
        let mut classifications = BTreeMap::new();
        for capture in class_re.captures_iter(&source) {
            let id = capture.get(1).map(|found| found.as_str().to_string()).unwrap_or_default();
            let raw = capture.get(2).map(|found| found.as_str()).unwrap_or("");
            let value = if raw == "stateful-exception" { "stateful" } else { raw };
            classifications.insert(id, value.to_string());
        }
        let unknown_block = regex(r"(?s)var unauditedIds = \[(.*?)\];")
            .captures(&source)
            .and_then(|capture| capture.get(1))
            .map(|found| found.as_str().to_string())
            .unwrap_or_default();
        let unaudited: BTreeSet<String> = quoted(&unknown_block).into_iter().collect();
        let reason_capture = |name: &str| {
            regex(&format!(r#"var {name} = "([^"]*)"#))
                .captures(&source)
                .and_then(|capture| capture.get(1))
                .map(|found| found.as_str().to_string())
                .unwrap_or_default()
        };
        Self {
            values,
            classifications,
            unaudited,
            unaudited_reason: reason_capture("UNAUDITED_REASON"),
            active_unknown_reason: reason_capture("ACTIVE_UNKNOWN_REASON"),
        }
    }

    fn of(&self, id: &str) -> String {
        self.classifications
            .get(id)
            .cloned()
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn is_unknown(&self, id: &str) -> bool {
        self.of(id) == "unknown"
    }

    fn reason(&self, id: &str) -> String {
        if self.classifications.contains_key(id) {
            return String::new();
        }
        if self.unaudited.contains(id) {
            let fallback = self.unaudited_reason.clone();
            if id == "translation" && !self.active_unknown_reason.is_empty() {
                return self.active_unknown_reason.clone();
            }
            return fallback;
        }
        "Not a registered app; no transport contract recorded.".to_string()
    }
}

#[test]
fn transport_exposes_one_lookup_over_four_documented_values() {
    let transport = Transport::load();
    assert_eq!(transport.values.join(","), ALLOWED.join(","));
    let source = read("botui/ui/suite/js/app-transport.js");
    for name in ["of", "reason", "isUnknown"] {
        let first = format!("function {name}(appId)");
        let second = format!("function {name}(app_id)");
        assert!(source.contains(first.as_str()) || source.contains(second.as_str()), "missing GBAppTransport.{name}");
    }
    assert!(source.contains("window.GBAppTransport = Object.freeze({"));
}

#[test]
fn legacy_global_classifies_exactly_the_25_2337_apps() {
    let transport = Transport::load();
    assert_eq!(transport.classifications.len(), 25);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for value in transport.classifications.values() {
        *counts.entry(value.clone()).or_insert(0) += 1;
    }
    assert_eq!(counts.get("stateful"), Some(&14));
    assert_eq!(counts.get("hybrid"), Some(&5));
    assert_eq!(counts.get("htmx-first"), Some(&6));
    let source = read("botui/ui/suite/js/app-transport.js");
    assert!(source.contains("window.GB_APP_TRANSPORT = classifications;"));
}

#[test]
fn every_classification_matches_app_transport_contract() {
    let transport = Transport::load();
    for &(id, expected) in EXPECTED {
        assert!(transport.classifications.contains_key(id), "missing classification: {id}");
        assert_eq!(transport.of(id), expected, "{id} of()");
        assert_eq!(transport.reason(id), "", "{id} known app carries unknown reason");
    }
    assert_eq!(transport.classifications.len(), 25);
}

#[test]
fn source_has_no_duplicate_or_conflicting_classification() {
    let source = read("botui/ui/suite/js/app-transport.js");
    let class_re = regex(r#""([a-z0-9-]+)"\s*:\s*"(stateful-exception|hybrid|htmx-first)""#);
    let mut class_hits: BTreeMap<String, usize> = BTreeMap::new();
    for capture in class_re.captures_iter(&source) {
        if let Some(id) = capture.get(1) {
            *class_hits.entry(id.as_str().to_string()).or_insert(0) += 1;
        }
    }
    for (id, count) in &class_hits {
        assert_eq!(*count, 1, "duplicate classification in source: {id}");
    }
    assert_eq!(class_hits.len(), 25);
    let unknown_block = regex(r"(?s)var unauditedIds = \[(.*?)\];")
        .captures(&source)
        .and_then(|capture| capture.get(1))
        .map(|found| found.as_str().to_string())
        .unwrap_or_default();
    let mut unknown_hits: BTreeMap<String, usize> = BTreeMap::new();
    for id in quoted(&unknown_block) {
        *unknown_hits.entry(id).or_insert(0) += 1;
    }
    for (id, count) in &unknown_hits {
        assert_eq!(*count, 1, "duplicate unknown entry: {id}");
    }
    for id in class_hits.keys() {
        assert!(!unknown_hits.contains_key(id), "conflict: {id} both classified and unaudited");
    }
    let transport = Transport::load();
    assert_eq!(transport.of("chat"), "stateful");
    assert_eq!(transport.of("not-a-real-app"), "unknown");
    assert!(transport.is_unknown("not-a-real-app"));
}

#[test]
fn every_registry_app_resolves_to_known_or_explicit_unknown() {
    let transport = Transport::load();
    let ids = registry_ids(&read("botui/ui/suite/js/window-manager/01_registry.js"));
    assert_eq!(ids.len(), 71, "expected 71 registry apps");
    let mut seen = BTreeSet::new();
    let mut dupes = Vec::new();
    for id in &ids {
        if !seen.insert(id.clone()) {
            dupes.push(id.clone());
        }
    }
    assert!(dupes.is_empty(), "duplicate registry ids: {dupes:?}");
    let mut unknown = Vec::new();
    for id in &seen {
        let value = transport.of(id);
        assert!(ALLOWED.contains(&value.as_str()), "{id}: invalid transport {value}");
        if value == "unknown" {
            unknown.push(id.clone());
            assert!(transport.unaudited.contains(id), "{id} unknown without explicit unaudited entry");
            assert!(!transport.reason(id).is_empty(), "{id} unknown without reason");
        }
    }
    assert_eq!(unknown.len(), 46, "expected 46 explicit unknown apps");
    assert!(unknown.iter().any(|id| id == "translation"));
}

#[test]
fn window_manager_reads_lookup_instead_of_guessing_transport() {
    let open_source = read("botui/ui/suite/js/window-manager/02_class_core.js");
    let actions_source = read("botui/ui/suite/js/window-manager/08_app_actions.js");
    assert!(open_source.contains("appTransportOf"));
    assert!(actions_source.contains("GBAppTransport.of"));
    assert!(actions_source.contains("transport !== \"htmx-first\""));
    assert!(actions_source.contains("transport: transportOf"));
    let transport = Transport::load();
    let actions_transport = |id: &str| transport.of(id);
    assert_eq!(actions_transport("chat"), "stateful");
    assert_eq!(actions_transport("docs"), "hybrid");
    assert_eq!(actions_transport("mail"), "htmx-first");
    assert_eq!(actions_transport("translation"), "unknown");
    assert_eq!(actions_transport("not-a-real-app"), "unknown");
}
