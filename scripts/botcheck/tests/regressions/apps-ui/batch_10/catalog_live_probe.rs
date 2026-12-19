//! Port of botui/tests/lib/catalog_live_probe.js — offline/local catalog probe.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;

use crate::apps_ui::batch_10::common;

pub struct CatalogResponse {
    pub status: u16,
    pub body: String,
}

pub struct LiveProbeOptions<'a> {
    pub base: Option<&'a str>,
    pub token: Option<&'a str>,
    pub removed: &'a [String],
    pub admin_title: &'a str,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeOutcome {
    pub skipped: bool,
    pub messages: Vec<String>,
    pub errors: Vec<String>,
}

pub fn catalog_url(base: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    let catalog = Regex::new(r"/api/apps/catalog$").ok();
    let api = Regex::new(r"/api$").ok();
    if catalog
        .as_ref()
        .map(|pattern| pattern.is_match(trimmed))
        .unwrap_or(false)
    {
        return trimmed.to_string();
    }
    if api
        .as_ref()
        .map(|pattern| pattern.is_match(trimmed))
        .unwrap_or(false)
    {
        return format!("{trimmed}/apps/catalog");
    }
    format!("{trimmed}/api/apps/catalog")
}

fn request_json_inner(
    url_string: &str,
    token: &str,
    timeout_ms: u64,
    max_body: Option<usize>,
) -> Result<CatalogResponse, String> {
    let parsed = common::parse_url(url_string, 80)
        .map_err(|_| format!("invalid GB_CATALOG_URL: {url_string}"))?;
    if parsed.scheme != "http" {
        return Err(format!(
            "unsupported catalog URL protocol for offline probe: {}:",
            parsed.scheme
        ));
    }
    let authorization = format!("Bearer {token}");
    let headers = [
        ("authorization", authorization.as_str()),
        ("accept", "application/json"),
    ];
    let limit = max_body.map(|value| (value, "catalog response is larger than 5 MiB"));
    match common::http_request(url_string, "GET", &headers, timeout_ms, limit) {
        Ok(response) => Ok(CatalogResponse {
            status: response.status,
            body: response.body,
        }),
        Err(error) if error.code == "TIMEOUT" => Err("catalog request timed out".to_string()),
        Err(error) => Err(error.message),
    }
}

pub fn request_json(url_string: &str, token: &str) -> Result<CatalogResponse, String> {
    request_json_inner(url_string, token, 15000, Some(5 * 1024 * 1024))
}

pub fn request_json_with_timeout(
    url_string: &str,
    token: &str,
    timeout_ms: u64,
) -> Result<CatalogResponse, String> {
    request_json_inner(url_string, token, timeout_ms, Some(5 * 1024 * 1024))
}

pub fn request_json_with_limit(
    url_string: &str,
    token: &str,
    timeout_ms: u64,
    max_body: Option<usize>,
) -> Result<CatalogResponse, String> {
    request_json_inner(url_string, token, timeout_ms, max_body)
}

fn truthy(value: Option<&str>) -> bool {
    value.map(|item| !item.is_empty()).unwrap_or(false)
}

pub fn run_live_probe(
    options: &LiveProbeOptions,
    check: &mut dyn FnMut(bool, &str, Option<&str>) -> bool,
) -> ProbeOutcome {
    let mut outcome = ProbeOutcome::default();
    if !truthy(options.base) && !truthy(options.token) {
        outcome.messages.push(
            "live probe skipped (set GB_CATALOG_URL and GB_TEST_TOKEN to probe a deployed catalog)"
                .to_string(),
        );
        outcome.skipped = true;
        return outcome;
    }
    if !truthy(options.base) || !truthy(options.token) {
        check(
            false,
            "live probe needs both GB_CATALOG_URL and GB_TEST_TOKEN",
            None,
        );
        return outcome;
    }
    let base = options.base.unwrap_or("");
    let token = options.token.unwrap_or("");
    let url = catalog_url(base);
    let response = match request_json(&url, token) {
        Ok(value) => value,
        Err(error) => {
            check(false, &format!("live catalog request to {url}"), Some(error.as_str()));
            return outcome;
        }
    };
    if response.status < 200 || response.status >= 300 {
        let status_text = response.status.to_string();
        check(
            false,
            &format!("live catalog HTTP status at {url}"),
            Some(status_text.as_str()),
        );
        return outcome;
    }
    let payload: Value = match serde_json::from_str(&response.body) {
        Ok(value) => value,
        Err(error) => {
            let parse_error = error.to_string();
            check(
                false,
                "live catalog response is JSON",
                Some(parse_error.as_str()),
            );
            return outcome;
        }
    };
    let apps = payload.get("apps").and_then(Value::as_array);
    if !check(
        apps.is_some(),
        "live catalog has an apps array",
        None,
    ) {
        return outcome;
    }
    let apps = match apps {
        Some(items) => items,
        None => return outcome,
    };
    let mut by_id: HashMap<String, &Value> = HashMap::new();
    for entry in apps {
        if let Some(id) = entry.get("id").and_then(Value::as_str) {
            by_id.entry(id.to_string()).or_insert(entry);
        }
    }

    for id in options.removed {
        match by_id.get(id) {
            None => {
                check(
                    true,
                    &format!("live catalog does not emit \"{id}\""),
                    None,
                );
            }
            Some(entry) => {
                let entry: &Value = *entry;
                let detail = entry.to_string();
                let pinned = entry.get("launcher_default").and_then(Value::as_bool) == Some(true)
                    || entry.get("launcher_visibility").and_then(Value::as_str) == Some("always");
                check(
                    !pinned,
                    &format!("live catalog still advertises removed launcher id \"{id}\""),
                    Some(detail.as_str()),
                );
                if pinned {
                    outcome.errors.push(format!("Offending entry: {detail}"));
                }
            }
        }
    }

    let events = by_id.get("events").copied();
    let events_detail = events.map(|entry| entry.to_string());
    check(
        events
            .map(|entry| entry.get("title").and_then(Value::as_str) == Some(options.admin_title))
            .unwrap_or(false),
        &format!("live Events title is \"{}\"", options.admin_title),
        events_detail.as_deref(),
    );
    check(
        events
            .map(|entry| {
                entry.get("launcher_visibility").and_then(Value::as_str) == Some("admin")
                    && entry.get("launcher_default").and_then(Value::as_bool) != Some(true)
            })
            .unwrap_or(false),
        "live Events is admin-only and not launcher-pinned (#3436)",
        events_detail.as_deref(),
    );

    for id in ["preview", "minutes"] {
        let entry = by_id.get(id).copied();
        let detail = entry.map(|item| item.to_string());
        check(
            entry
                .map(|item| {
                    item.get("launcher_visibility").and_then(Value::as_str) == Some("internal")
                        && item.get("launcher_default").and_then(Value::as_bool) != Some(true)
                })
                .unwrap_or(false),
            &format!("live {id} is internal and not launcher-pinned (#3377/#3378)"),
            detail.as_deref(),
        );
    }

    let clocks = apps
        .iter()
        .filter(|entry| entry.get("id").and_then(Value::as_str) == Some("clock"))
        .collect::<Vec<_>>();
    let clock_count = clocks.len().to_string();
    check(
        clocks.len() == 1,
        "live catalog emits Clock exactly once (#3424)",
        Some(clock_count.as_str()),
    );
    let clock_detail = if clocks.len() == 1 {
        clocks[0].to_string()
    } else {
        String::new()
    };
    check(
        clocks.len() == 1
            && clocks[0].get("launcher_visibility").and_then(Value::as_str) == Some("always"),
        "live Clock is the always-visible replacement (#3424)",
        Some(clock_detail.as_str()),
    );
    outcome
}
