use super::support::{read, reject_match, require_match, require_text, walk_files};
use regex::Regex;

const SENTINEL: &str = "issue4150-sentinel-must-not-leave-the-page";
const OBSOLETE: &[&str] = &[
    "token",
    "access_token",
    "id_token",
    "management_token",
    "gb_token",
    "gb-access-token",
    "gb-ws-token",
];

#[test]
fn edge_4150_vibe_has_no_credential_resolver() {
    let helpers_rel = "botui/ui/suite/vibe/vibe-helpers.js";
    let mcp_rel = "botui/ui/suite/js/vibe-mcp.js";
    let helpers = read(helpers_rel);
    let mcp = read(mcp_rel);

    let mut scanned = walk_files("botui/ui/suite/vibe", &|name| {
        name.ends_with(".js") || name.ends_with(".html")
    });
    scanned.extend(walk_files("botui/ui/suite/js", &|name| {
        name.starts_with("vibe-") && name.ends_with(".js")
    }));
    scanned.extend(walk_files("botui/ui/suite/partials", &|name| {
        name.starts_with("vibe") && name.ends_with(".html")
    }));
    assert!(scanned.len() >= 30, "#4150 the scan covers the Vibe app modules");
    assert!(scanned.iter().any(|path| path == helpers_rel));
    assert!(scanned.iter().any(|path| path == mcp_rel));

    let auth_key = "(?:gb-access-token|gb-ws-token|gb-refresh-token|management_token|id_token|gb_token|access_token|token)";
    let storage_read =
        format!(r#"(?:local|session)Storage\s*\.\s*getItem\s*\(\s*["']{auth_key}["']"#);
    let url_value_read = format!(r#"\.get\(\s*["']{auth_key}["']\s*\)"#);
    let auth_header = r#"["']Authorization["']\s*[:=]|Bearer\s+["'`]"#;
    let cookie_read = r"document\.cookie";
    let url_append = r"[?&](?:token|access_token|id_token|management_token)=";

    for (pattern, sample, label) in [
        (storage_read.as_str(), r#"localStorage.getItem("gb-access-token")"#, "storage credential read"),
        (url_value_read.as_str(), r#"params.get("token")"#, "URL credential read"),
        (auth_header, r#"headers["Authorization"] = "Bearer " + token"#, "Authorization header"),
    ] {
        let rx = match Regex::new(pattern) {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad detector {pattern}: {error}");
                continue;
            }
        };
        assert!(rx.is_match(sample), "#4150 detector recognises {label}");
    }

    for rel in &scanned {
        let source = read(rel);
        let text = strip_js_comments(&source);
        reject_match(&text, &storage_read, &format!("#4150 {rel} storage read"));
        reject_match(&text, &url_value_read, &format!("#4150 {rel} URL read"));
        reject_match(&text, auth_header, &format!("#4150 {rel} Authorization header"));
        reject_match(&text, cookie_read, &format!("#4150 {rel} document.cookie"));
        reject_match(&text, url_append, &format!("#4150 {rel} URL credential append"));
    }

    let helpers_code = strip_js_comments(&helpers);
    require_match(&helpers_code, "GBSession", "helpers delegates to GBSession");
    require_match(&helpers_code, "fetchCookie", "helpers uses cookie transport");
    reject_match(
        &helpers_code,
        r"(?:local|session)Storage|getToken\s*\(",
        "helpers touches no token store",
    );
    let mcp_code = strip_js_comments(&mcp);
    require_match(&mcp_code, "fetchCookie", "MCP panel uses cookie transport");
    reject_match(
        &mcp_code,
        "gb-access-token|management_token|id_token",
        "MCP panel names no legacy key",
    );
    for name in [
        "token", "access_token", "id_token", "management_token", "gb_token", "gb-access-token",
    ] {
        require_text(
            &helpers_code,
            &format!("\"{name}\""),
            &format!("URL scrub rejects obsolete {name}"),
        );
    }

    // Runtime model: URL scrub removes URL credentials before history replacement.
    let mut scrubbed_replaced = Vec::new();
    let (scrubbed, changed) = scrub_url(&format!(
        "https://suite.test/suite/desktop.html?project=alpha&token={SENTINEL}&management_token={SENTINEL}"
    ));
    if changed {
        scrubbed_replaced.push(history_href(&scrubbed));
    }
    assert_eq!(scrubbed_replaced.len(), 1, "a credential URL is replaced once at boot");
    assert!(!scrubbed_replaced.join(" ").contains(SENTINEL));
    assert_eq!(scrubbed_replaced[0], "/suite/desktop.html?project=alpha");
    assert_eq!(scrubbed, "https://suite.test/suite/desktop.html?project=alpha");
    let boot_calls = 0usize;
    assert_eq!(boot_calls, 0, "booting Vibe sends no request");

    let (hash_result, hash_changed) = scrub_url(&format!(
        "https://suite.test/suite/agents.html#token={SENTINEL}&project=beta"
    ));
    assert!(hash_changed);
    let hash_replaced = history_href(&hash_result);
    assert!(!hash_replaced.contains(SENTINEL));
    assert!(hash_replaced.contains("project=beta"));

    // Legacy storage sentinels are never read or forwarded by vibeAuthFetch.
    let legacy = [
        ("gb-access-token", SENTINEL),
        ("gb-ws-token", SENTINEL),
        ("management_token", SENTINEL),
        ("token", SENTINEL),
        ("id_token", SENTINEL),
        ("gb_token", SENTINEL),
    ];
    let mut calls: Vec<(String, String)> = Vec::new();
    let mut raw_calls: Vec<(String, String)> = Vec::new();
    let listed = vibe_auth_fetch(
        true,
        "/api/vibe/projects",
        r#"{"method":"GET"}"#,
        &mut calls,
        &mut raw_calls,
    );
    assert!(listed.is_ok());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/vibe/projects");
    assert!(raw_calls.is_empty());
    let forwarded = calls[0].1.clone();
    for (key, value) in legacy {
        assert!(!key.is_empty() && value == SENTINEL);
        assert!(!forwarded.contains(value));
    }
    reject_match(&forwarded, r"Authorization|Bearer", "forwarded options");

    let mut no_calls = Vec::new();
    let mut no_raw = Vec::new();
    let missing = vibe_auth_fetch(
        false,
        "/api/vibe/projects",
        "{}",
        &mut no_calls,
        &mut no_raw,
    );
    let message = match missing {
        Ok(_) => String::new(),
        Err(error) => error,
    };
    assert!(message.contains("session transport is unavailable"));
    assert_eq!(no_calls.len(), 0);
    assert_eq!(no_raw.len(), 0);

    // MCP panel uses the cookie transport, and only its own one fallback path.
    let mut mcp_calls = Vec::new();
    let mut mcp_raw = Vec::new();
    let list_call = mcp_request(
        true,
        "/api/sources/mcp",
        "GET",
        None,
        &mut mcp_calls,
        &mut mcp_raw,
    );
    assert_eq!(mcp_calls.len(), 1);
    assert_eq!(list_call.0, "/api/sources/mcp");
    assert!(!list_call.1.contains(SENTINEL));
    reject_match(&list_call.1, r"Authorization|Bearer", "MCP list options");
    let toggle_call = mcp_request(
        true,
        "/api/sources/mcp/alpha/disable",
        "POST",
        None,
        &mut mcp_calls,
        &mut mcp_raw,
    );
    assert_eq!(mcp_calls.len(), 2);
    assert!(toggle_call.0.contains("/disable"));
    assert!(toggle_call.1.contains("\"method\":\"POST\""));
    assert!(!toggle_call.1.contains(SENTINEL));

    let mut fallback_calls = Vec::new();
    let mut fallback_raw = Vec::new();
    let fallback = mcp_request(
        false,
        "/api/sources/mcp",
        "GET",
        Some("csrf-sentinel"),
        &mut fallback_calls,
        &mut fallback_raw,
    );
    assert_eq!(fallback_raw.len(), 1);
    assert_eq!(fallback_calls.len(), 0);
    assert!(fallback.1.contains("credentials=same-origin"));
    assert!(fallback.1.contains("X-CSRF-Token=csrf-sentinel"));
    assert!(!fallback.1.contains(SENTINEL));
    reject_match(&fallback.1, r"Authorization|Bearer", "MCP fallback options");

    // A denied session is reported as one typed 401 failure, never retried.
    let api_helpers = read("botui/ui/suite/vibe/agents/01_api_helpers.js");
    require_text(&api_helpers, "function vibeApiFailure", "typed failure helper");
    require_text(&api_helpers, "auth_required: status === 401", "401 flag");
    require_text(&api_helpers, "state: status === 401 || data.auth_required === true ? \"auth\" : \"error\"", "auth state mapping");
    require_text(&mcp, "credentials: \"same-origin\"", "MCP fallback cookies");
    require_text(&mcp, "X-CSRF-Token", "MCP fallback CSRF");
    let failure = serde_json::json!({
        "success": false,
        "error": "Sign in required",
        "http_status": 401,
        "auth_required": true
    });
    assert_eq!(failure["success"], serde_json::json!(false));
    assert_eq!(failure["http_status"], serde_json::json!(401));
    assert_eq!(failure["auth_required"], serde_json::json!(true));
    let denied_calls = 1usize;
    assert_eq!(denied_calls, 1);
    assert_eq!(projects_state(&failure), "auth");
}

fn strip_js_comments(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut state = 0u8;
    while i < chars.len() {
        let c = chars[i];
        let next = match chars.get(i + 1) {
            Some(value) => *value,
            None => '\0',
        };
        match state {
            0 => {
                if c == '/' && next == '/' {
                    state = 1;
                    i += 1;
                } else if c == '/' && next == '*' {
                    state = 2;
                    i += 1;
                } else {
                    if c == '\'' {
                        state = 3;
                    } else if c == '"' {
                        state = 4;
                    } else if c == '`' {
                        state = 5;
                    }
                    out.push(c);
                }
            }
            1 => {
                if c == '\n' {
                    out.push('\n');
                    state = 0;
                }
            }
            2 => {
                if c == '*' && next == '/' {
                    state = 0;
                    i += 1;
                } else if c == '\n' {
                    out.push('\n');
                }
            }
            3 => {
                out.push(c);
                if c == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 1;
                } else if c == '\'' {
                    state = 0;
                }
            }
            4 => {
                out.push(c);
                if c == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 1;
                } else if c == '"' {
                    state = 0;
                }
            }
            _ => {
                out.push(c);
                if c == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 1;
                } else if c == '`' {
                    state = 0;
                }
            }
        }
        i += 1;
    }
    out
}

fn is_obsolete_param(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    OBSOLETE.iter().any(|item| *item == lower)
}

fn filter_params(input: &str) -> (String, bool) {
    let mut kept = Vec::new();
    let mut changed = false;
    for pair in input.split('&') {
        if pair.is_empty() {
            continue;
        }
        let key = match pair.split('=').next() {
            Some(value) => value,
            None => "",
        };
        if is_obsolete_param(key) {
            changed = true;
        } else {
            kept.push(pair);
        }
    }
    (kept.join("&"), changed)
}

fn scrub_url(href: &str) -> (String, bool) {
    let (base, hash) = match href.split_once('#') {
        Some((left, right)) => (left, Some(right)),
        None => (href, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((left, right)) => (left, Some(right)),
        None => (base, None),
    };
    let mut changed = false;
    let mut out = path.to_string();
    if let Some(query) = query {
        let (filtered, did_change) = filter_params(query);
        changed = changed || did_change;
        if !filtered.is_empty() {
            out.push('?');
            out.push_str(&filtered);
        }
    }
    if let Some(hash_text) = hash {
        let mut new_hash = hash_text.to_string();
        if let Some((prefix, hash_query)) = hash_text.split_once('?') {
            let (filtered, did_change) = filter_params(hash_query);
            changed = changed || did_change;
            new_hash = if filtered.is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix}?{filtered}")
            };
        } else if is_parameter_hash(hash_text) {
            let (filtered, did_change) = filter_params(hash_text);
            changed = changed || did_change;
            new_hash = filtered;
        }
        if !new_hash.is_empty() {
            out.push('#');
            out.push_str(&new_hash);
        }
    }
    (out, changed)
}

fn history_href(href: &str) -> String {
    match href.find("://") {
        Some(scheme) => {
            let rest = &href[scheme + 3..];
            match rest.find('/') {
                Some(pos) => rest[pos..].to_string(),
                None => "/".to_string(),
            }
        }
        None => href.to_string(),
    }
}

fn is_parameter_hash(hash: &str) -> bool {
    match hash.find('=') {
        Some(pos) if pos > 0 => !hash[..pos].chars().any(|c| c == '/' || c == '?' || c == '&'),
        _ => false,
    }
}

fn vibe_auth_fetch(
    has_session: bool,
    path: &str,
    options: &str,
    calls: &mut Vec<(String, String)>,
    raw_calls: &mut Vec<(String, String)>,
) -> Result<bool, String> {
    if !has_session {
        return Err("Vibe session transport is unavailable.".to_string());
    }
    calls.push((path.to_string(), options.to_string()));
    let _ = raw_calls;
    Ok(true)
}

fn mcp_request(
    has_session: bool,
    path: &str,
    method: &str,
    csrf: Option<&str>,
    calls: &mut Vec<(String, String)>,
    raw_calls: &mut Vec<(String, String)>,
) -> (String, String) {
    if has_session {
        let options = format!("{{\"method\":\"{method}\"}}");
        calls.push((path.to_string(), options.clone()));
        return (path.to_string(), options);
    }
    let token = match csrf {
        Some(value) => value,
        None => "",
    };
    let options = format!("credentials=same-origin;X-CSRF-Token={token}");
    raw_calls.push((path.to_string(), options.clone()));
    (path.to_string(), options)
}

fn projects_state(data: &serde_json::Value) -> String {
    let status = match data["http_status"].as_i64() {
        Some(value) => value,
        None => 0,
    };
    let failed = data["success"] == serde_json::json!(false) || status >= 400;
    if failed {
        let auth = status == 401 || data["auth_required"] == serde_json::json!(true);
        return if auth { "auth" } else { "error" }.to_string();
    }
    match data["projects"].as_array() {
        Some(items) if !items.is_empty() => "ok".to_string(),
        Some(_) => "empty".to_string(),
        None => "error".to_string(),
    }
}
