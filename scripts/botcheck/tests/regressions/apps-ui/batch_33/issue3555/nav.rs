//! Deep-link, public catalog and discovery tests for `issue3555.rs`.

use super::Compat;
use crate::apps_ui::batch_33::batch_common::common::{has_re, read_repo, read_suite, suite_root};
use std::collections::BTreeMap;
use std::fs;

struct NavState {
    fetch: Vec<String>,
    opened: Vec<(String, String)>,
    injected: Vec<(String, String)>,
    closed: Vec<String>,
    admin: bool,
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn open_deep_link(
    compat: &mut Compat,
    state: &mut NavState,
    app_id: &str,
    params: &BTreeMap<String, String>,
) {
    let resolved = compat.resolve_app_id(app_id, params, "deep-link");
    let target = if resolved.id.is_empty() {
        app_id.to_string()
    } else {
        resolved.id.clone()
    };
    let app = compat.find_app(&target).cloned();
    if let Some(entry) = &app {
        if entry.admin && !state.admin {
            state.opened.push((target.clone(), entry.title.clone()));
            state.injected.push((
                target,
                "<div class=\"gb-state\"><p>This console is available to administrator accounts only.</p></div>"
                    .to_string(),
            ));
            return;
        }
    }
    let title = app
        .as_ref()
        .map(|entry| entry.title.clone())
        .unwrap_or_else(|| target.clone());
    let hx_get = app
        .as_ref()
        .and_then(|entry| entry.hx_get.clone())
        .or(resolved.url.clone())
        .unwrap_or_else(|| format!("/suite/partials/{target}.html"));
    state.opened.push((target.clone(), title));
    let mut query_parts: Vec<String> = resolved
        .params
        .iter()
        .map(|(key, value)| format!("{}={}", encode_uri_component(key), encode_uri_component(value)))
        .collect();
    let sep = if hx_get.contains('?') { "&" } else { "?" };
    query_parts.push("_=0".to_string());
    state.fetch.push(format!("{hx_get}{sep}{}", query_parts.join("&")));
    let _ = &resolved.status;
    let _ = &resolved.from;
}

#[test]
fn navigation_resolves_registry_host_only_and_unknown_ids() {
    let mut compat = Compat::load();
    let mut state = NavState {
        fetch: Vec::new(),
        opened: Vec::new(),
        injected: Vec::new(),
        closed: Vec::new(),
        admin: false,
    };
    open_deep_link(&mut compat, &mut state, "clock", &BTreeMap::new());
    assert_eq!(state.fetch.len(), 1);
    assert!(state.fetch[0].starts_with("/suite/clock/clock.html?"));

    state.fetch.clear();
    open_deep_link(&mut compat, &mut state, "dashboards", &BTreeMap::new());
    assert_eq!(state.fetch.len(), 1);
    assert!(state.fetch[0].starts_with("/suite/dashboards/dashboards.html?"));

    state.fetch.clear();
    open_deep_link(&mut compat, &mut state, "mystery", &BTreeMap::new());
    assert_eq!(state.fetch.len(), 1);
    assert!(state.fetch[0].starts_with("/suite/partials/mystery.html?"));
    assert!(compat.unmatched_app_ids().iter().any(|key| key.as_str() == "deep-link:mystery"));
}
