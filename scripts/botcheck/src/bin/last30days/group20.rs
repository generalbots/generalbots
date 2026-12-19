//! Rust port of the last30days research library modules (cluster 20):
//! normalize, parallel_mcp, permission_preflight, perplexity, pinterest,
//! pipeline, planner, polymarket, preflight, prescriptions, providers,
//! quality_nudge, query, reddit, reddit_arctic, reddit_enrich, reddit_keyless,
//! reddit_listing.

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map as JsonMap, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub mod support {
    use super::*;

    pub type JsonObject = JsonMap<String, Value>;

    pub fn get_str(value: &Value, key: &str) -> String {
        match value.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    }

    pub fn get_opt_str(value: &Value, key: &str) -> Option<String> {
        match value.get(key) {
            Some(Value::Null) | None => None,
            Some(Value::String(s)) if s.is_empty() => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::Bool(b)) => Some(b.to_string()),
            _ => None,
        }
    }

    pub fn value_str(value: Option<&Value>) -> String {
        match value {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    }

    pub fn get_i64(value: &Value, key: &str) -> i64 {
        get_f64(value, key) as i64
    }

    pub fn get_f64(value: &Value, key: &str) -> f64 {
        match value.get(key) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
            Some(Value::Bool(b)) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    pub fn get_bool(value: &Value, key: &str) -> bool {
        match value.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().map(|v| v != 0.0).unwrap_or(false),
            Some(Value::String(s)) => {
                matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
            }
            _ => false,
        }
    }

    pub fn config_str(config: &Value, key: &str) -> String {
        get_str(config, key)
    }

    pub fn config_opt(config: &Value, key: &str) -> Option<String> {
        get_opt_str(config, key)
    }

    pub fn config_bool(config: &Value, key: &str) -> bool {
        get_bool(config, key)
    }

    pub fn array_of<'a>(value: &'a Value, key: &str) -> &'a [Value] {
        match value.get(key) {
            Some(Value::Array(items)) => items.as_slice(),
            _ => &[],
        }
    }

    pub fn string_list(value: Option<&Value>) -> Vec<String> {
        match value {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| match item {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect(),
            Some(Value::String(s)) if !s.trim().is_empty() => s
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn map_insert(obj: &mut JsonObject, key: &str, value: Value) {
        obj.insert(key.to_string(), value);
    }

    pub fn json_str(value: Option<&Value>, key: &str) -> String {
        match value {
            Some(v) => get_str(v, key),
            None => String::new(),
        }
    }

    pub fn now_epoch_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn now_iso() -> String {
        format!("{}T00:00:00Z", today_ymd())
    }

    pub fn floor_div(a: i64, b: i64) -> i64 {
        let q = a / b;
        let r = a % b;
        if r != 0 && ((r < 0) != (b < 0)) {
            q - 1
        } else {
            q
        }
    }

    pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
    }

    pub fn format_ymd(days: i64) -> String {
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    }

    pub fn parse_ymd(value: &str) -> Option<(i64, i64, i64)> {
        let text = value.trim();
        if text.is_empty() {
            return None;
        }
        if text.len() >= 10 && text.as_bytes().get(4).copied() == Some(b'-') {
            let y = text.get(0..4)?.parse::<i64>().ok()?;
            let m = text.get(5..7)?.parse::<u32>().ok()?;
            let d = text.get(8..10)?.parse::<u32>().ok()?;
            if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
                return None;
            }
            let days = days_from_civil(y, m, d);
            let check = civil_from_days(days);
            if check.0 == y && check.1 == m && check.2 == d {
                return Some((y as i64, m as i64, d as i64));
            }
            return None;
        }
        let ts = text.parse::<f64>().ok()?;
        if ts <= 0.0 {
            return None;
        }
        let days = floor_div(ts as i64, 86400);
        let (y, m, d) = civil_from_days(days);
        Some((y, m as i64, d as i64))
    }

    pub fn parse_ymd_days(value: &str) -> Option<i64> {
        let (y, m, d) = parse_ymd(value)?;
        Some(days_from_civil(y, m as u32, d as u32))
    }

    pub fn today_days() -> i64 {
        (now_epoch_secs() / 86400) as i64
    }

    pub fn today_ymd() -> String {
        format_ymd(today_days())
    }

    pub fn get_date_range(days: i64, as_of_date: Option<&str>) -> (String, String) {
        let end_days = as_of_date
            .and_then(parse_ymd_days)
            .unwrap_or_else(today_days);
        (format_ymd(end_days - days), format_ymd(end_days))
    }

    pub fn normalize_date_string(value: &str) -> Option<String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Ok(ts) = trimmed.parse::<f64>() {
            if ts == 0.0 {
                return None;
            }
            let days = floor_div(ts as i64, 86400);
            return Some(format_ymd(days));
        }
        if let Some(days) = parse_ymd_days(trimmed) {
            return Some(format_ymd(days));
        }
        let cleaned = trimmed.replace('Z', "+00:00");
        let date_part = cleaned.get(0..10)?;
        if let Some(days) = parse_ymd_days(date_part) {
            return Some(format_ymd(days));
        }
        None
    }

    pub fn date_confidence_value(date_str: Option<&str>, from_date: &str, to_date: &str) -> String {
        let Some(value) = date_str else {
            return "low".to_string();
        };
        let Some(dt) = parse_ymd_days(value) else {
            return "low".to_string();
        };
        let (Some(start), Some(end)) = (parse_ymd_days(from_date), parse_ymd_days(to_date)) else {
            return "low".to_string();
        };
        if start <= dt && dt <= end {
            "high".to_string()
        } else {
            "low".to_string()
        }
    }

    pub fn timestamp_to_date(value: Option<&Value>) -> Option<String> {
        let raw = value?;
        match raw {
            Value::Number(n) => n.as_f64().map(|ts| format_ymd(floor_div(ts as i64, 86400))),
            Value::String(s) => normalize_date_string(s),
            _ => None,
        }
    }

    pub fn domain_from_url(url: &str) -> Option<String> {
        if url.trim().is_empty() {
            return None;
        }
        let parsed = url::Url::parse(url.trim()).ok()?;
        let host = parsed.host_str()?.trim().to_ascii_lowercase();
        if host.is_empty() { None } else { Some(host) }
    }

    pub fn quote_component(value: &str) -> String {
        let mut out = String::new();
        for byte in value.as_bytes() {
            match *byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(*byte as char)
                }
                other => out.push_str(&format!("%{other:02X}")),
            }
        }
        out
    }

    pub fn query_string(params: &[(&str, &str)]) -> String {
        params
            .iter()
            .map(|(k, v)| format!("{}={}", quote_component(k), quote_component(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    pub struct HttpError {
        pub status_code: Option<u16>,
        pub message: String,
        pub outcome_state: String,
        pub deadline_exceeded: bool,
    }

    impl HttpError {
        pub fn new(message: impl Into<String>) -> Self {
            Self {
                status_code: None,
                message: message.into(),
                outcome_state: "error".to_string(),
                deadline_exceeded: false,
            }
        }
    }

    pub fn classify_failure(status_code: Option<u16>, message: &str) -> String {
        let lowered = message.to_ascii_lowercase();
        if let Some(code) = status_code {
            match code {
                401 | 403 => return "auth-failed".to_string(),
                402 => return "payment-required".to_string(),
                429 => return "rate-limited".to_string(),
                408 | 504 => return "timeout".to_string(),
                500..=599 => return "error".to_string(),
                _ => {}
            }
        }
        if lowered.contains("timed out") || lowered.contains("timeout") {
            return "timeout".to_string();
        }
        if lowered.contains("rate limit") || lowered.contains("too many requests") || lowered.contains("http 429") {
            return "rate-limited".to_string();
        }
        if lowered.contains("unauthorized") || lowered.contains("forbidden") || lowered.contains("http 401") || lowered.contains("http 403") {
            return "auth-failed".to_string();
        }
        if lowered.contains("payment required") || lowered.contains("http 402") || lowered.contains("credits exhausted") {
            return "payment-required".to_string();
        }
        if lowered.contains("not configured") || lowered.contains("no api key") || lowered.contains("not installed") {
            return "skipped-unconfigured".to_string();
        }
        if lowered.contains("unreachable") || lowered.contains("connection refused") || lowered.contains("network") {
            return "unreachable".to_string();
        }
        "error".to_string()
    }

    pub fn http_request(
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&Value>,
        timeout: u64,
        retries: usize,
    ) -> Result<Value, HttpError> {
        let attempts = retries.max(1);
        let mut last_error = HttpError::new("request failed");
        for attempt in 0..attempts {
            let mut command = std::process::Command::new("curl");
            command
                .arg("-sS")
                .arg("-X")
                .arg(method)
                .arg("--max-time")
                .arg(timeout.to_string())
                .arg("-w")
                .arg("\n%{http_code}");
            for (key, value) in headers {
                command.arg("-H").arg(format!("{key}: {value}"));
            }
            if let Some(payload) = body {
                match serde_json::to_string(payload) {
                    Ok(text) => {
                        command.arg("-H").arg("Content-Type: application/json").arg("-d").arg(text);
                    }
                    Err(err) => {
                        return Err(HttpError::new(format!("json encode failed: {err}")));
                    }
                }
            }
            command.arg(url);
            let output = match command.output() {
                Ok(output) => output,
                Err(err) => {
                    last_error = HttpError::new(format!("curl failed: {err}"));
                    last_error.outcome_state = "unreachable".to_string();
                    if attempt + 1 < attempts {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    continue;
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let mut split = stdout.rsplitn(2, '\n');
            let code_text = split.next().unwrap_or("");
            let response_body = split.next().unwrap_or("");
            let status = code_text.trim().parse::<u16>().ok();
            if let Some(status) = status {
                if (200..300).contains(&status) {
                    if response_body.trim().is_empty() {
                        return Ok(json!({}));
                    }
                    match serde_json::from_str::<Value>(response_body) {
                        Ok(value) => return Ok(value),
                        Err(err) => {
                            last_error = HttpError::new(format!("invalid JSON response: {err}"));
                            last_error.status_code = Some(status);
                            last_error.outcome_state = "schema-drift".to_string();
                        }
                    }
                } else {
                    last_error = HttpError::new(format!(
                        "HTTP {status}: {}",
                        if stderr.is_empty() { response_body.trim() } else { &stderr }
                    ));
                    last_error.status_code = Some(status);
                    last_error.outcome_state = classify_failure(Some(status), &last_error.message);
                    if status < 500 && status != 429 && status != 408 {
                        return Err(last_error);
                    }
                }
            } else {
                last_error = HttpError::new(format!("curl error: {stderr}"));
                last_error.outcome_state = "unreachable".to_string();
            }
            if attempt + 1 < attempts {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        if last_error.deadline_exceeded {
            last_error.outcome_state = "timeout".to_string();
        }
        Err(last_error)
    }

    pub fn http_get_json(
        url: &str,
        headers: &[(String, String)],
        timeout: u64,
        retries: usize,
    ) -> Result<Value, HttpError> {
        http_request("GET", url, headers, None, timeout, retries)
    }

    pub fn http_post_json(
        url: &str,
        body: &Value,
        headers: &[(String, String)],
        timeout: u64,
        retries: usize,
    ) -> Result<Value, HttpError> {
        http_request("POST", url, headers, Some(body), timeout, retries)
    }

    pub const USER_AGENT: &str = "last30days-skill/3.0";
    pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

    pub fn stopwords() -> HashSet<&'static str> {
        [
            "the", "a", "an", "to", "for", "how", "is", "in", "of", "on", "and", "with",
            "from", "by", "at", "this", "that", "it", "my", "your", "i", "me", "we", "you",
            "what", "are", "do", "can", "its", "be", "or", "not", "no", "so", "if", "but",
            "about", "all", "just", "get", "has", "have", "was", "will", "את", "של", "על",
            "עם", "אל", "כי", "לא", "הוא", "היא", "הם", "הן", "אנו", "אנחנו", "זה", "זו",
            "זאת", "כל", "יש", "אין", "כבר", "רק", "גם", "כן", "אם", "או", "אבל", "כך",
            "מה", "מי", "איך", "למה", "כמה", "היה", "הייתה", "היו", "יהיה", "יהיו", "ה",
            "ב", "ל", "מ", "כ", "ו", "ש",
        ]
        .into_iter()
        .collect()
    }

    pub fn low_signal_query_tokens() -> HashSet<&'static str> {
        [
            "advice", "animation", "animations", "best", "chance", "chances", "code", "compare",
            "comparison", "differences", "explain", "guide", "guides", "how", "latest", "news",
            "odds", "opinion", "opinions", "prediction", "predictions", "probability",
            "probabilities", "prompt", "prompting", "prompts", "rate", "review", "reviews",
            "thoughts", "tip", "tips", "tutorial", "tutorials", "update", "updates", "use",
            "using", "versus", "vs", "worth", "30", "current", "days", "describing",
            "especially", "evidence", "exist", "follow", "hands", "last", "matter", "most",
            "new", "people", "real", "recent", "relevant", "running", "up", "world",
        ]
        .into_iter()
        .collect()
    }

    pub fn synonyms_for(token: &str) -> &'static [&'static str] {
        match token {
            "hip" | "hop" | "hiphop" => &["rap", "hiphop"],
            "rap" => &["hip", "hop", "hiphop"],
            "js" => &["javascript"],
            "javascript" => &["js"],
            "ts" => &["typescript"],
            "typescript" => &["ts"],
            "ai" => &["artificial", "intelligence"],
            "ml" => &["machine", "learning"],
            "react" | "reactjs" => &["reactjs"],
            "svelte" | "sveltejs" => &["sveltejs"],
            "vue" | "vuejs" => &["vuejs"],
            _ => &[],
        }
    }

    pub fn token_list(text: &str) -> Vec<String> {
        let lowered = text.to_ascii_lowercase();
        let mut words: Vec<String> = Vec::new();
        let mut current = String::new();
        let push_current = |current: &mut String, words: &mut Vec<String>| {
            if !current.is_empty() {
                words.push(std::mem::take(current));
            }
        };
        for ch in lowered.chars() {
            if ch.is_alphanumeric() || ch == '_' {
                current.push(ch);
            } else {
                push_current(&mut current, &mut words);
            }
        }
        push_current(&mut current, &mut words);
        words
    }

    pub fn tokenize(text: &str) -> HashSet<String> {
        let stops = stopwords();
        let mut tokens: HashSet<String> = HashSet::new();
        for word in token_list(text) {
            if word.chars().count() > 1 && !stops.contains(word.as_str()) {
                tokens.insert(word);
            }
        }
        let base: Vec<String> = tokens.iter().cloned().collect();
        for token in base {
            for syn in synonyms_for(&token) {
                tokens.insert((*syn).to_string());
            }
        }
        tokens
    }

    pub fn normalize_phrase(text: &str) -> String {
        let cleaned: String = text
            .to_ascii_lowercase()
            .chars()
            .map(|ch| if ch.is_alphanumeric() || ch.is_whitespace() { ch } else { ' ' })
            .collect();
        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[derive(Debug, Clone)]
    pub struct PreparedQuery {
        pub raw: String,
        pub q_tokens: HashSet<String>,
        pub informative_q_tokens: HashSet<String>,
        pub normalized_phrase: String,
    }

    impl PreparedQuery {
        pub fn new(query: &str) -> Self {
            let q_tokens = tokenize(query);
            let low_signal = low_signal_query_tokens();
            let informative: HashSet<String> = q_tokens
                .iter()
                .filter(|token| !low_signal.contains(token.as_str()))
                .cloned()
                .collect();
            let informative_q_tokens = if informative.is_empty() {
                q_tokens.clone()
            } else {
                informative
            };
            Self {
                raw: query.to_string(),
                q_tokens,
                informative_q_tokens,
                normalized_phrase: normalize_phrase(query),
            }
        }
    }

    pub fn token_overlap_relevance_prepared(
        prepared: &PreparedQuery,
        text: &str,
        hashtags: &[String],
    ) -> f64 {
        let mut combined = text.to_string();
        if !hashtags.is_empty() {
            combined.push(' ');
            combined.push_str(&hashtags.join(" "));
        }
        let mut t_tokens = tokenize(&combined);
        for tag in hashtags {
            let lower = tag.to_ascii_lowercase();
            for qt in &prepared.q_tokens {
                if lower.contains(qt.as_str()) && qt.as_str() != lower.as_str() {
                    t_tokens.insert(qt.clone());
                }
            }
        }
        if prepared.q_tokens.is_empty() {
            return 0.5;
        }
        let overlap_tokens: HashSet<&String> = prepared
            .q_tokens
            .iter()
            .filter(|token| t_tokens.contains(*token))
            .collect();
        let overlap = overlap_tokens.len() as f64;
        if overlap == 0.0 {
            return 0.0;
        }
        let q_len = prepared.q_tokens.len() as f64;
        let informative_len = prepared.informative_q_tokens.len() as f64;
        let informative_overlap = prepared
            .informative_q_tokens
            .iter()
            .filter(|token| t_tokens.contains(*token))
            .count() as f64;
        let coverage = overlap / q_len;
        let informative_ratio = if informative_len > 0.0 {
            informative_overlap / informative_len
        } else {
            0.0
        };
        let precision_denominator = (t_tokens.len().min(prepared.q_tokens.len() + 4)) as f64;
        let precision = overlap / if precision_denominator > 0.0 { precision_denominator } else { 1.0 };
        let normalized_text = normalize_phrase(&combined);
        let mut phrase_bonus = 0.0;
        if !prepared.normalized_phrase.is_empty() && normalized_text.contains(&prepared.normalized_phrase) {
            phrase_bonus = if prepared.normalized_phrase.split_whitespace().count() > 1 {
                0.12
            } else {
                0.16
            };
        }
        let base = 0.55 * coverage.powf(1.35) + 0.25 * informative_ratio + 0.20 * precision;
        let has_informative = prepared
            .informative_q_tokens
            .iter()
            .any(|token| t_tokens.contains(token));
        let value = if !prepared.informative_q_tokens.is_empty() && !has_informative {
            base.min(0.24)
        } else {
            (base + phrase_bonus).min(1.0)
        };
        (value * 100.0).round() / 100.0
    }

    pub fn token_overlap_relevance(query: &str, text: &str) -> f64 {
        token_overlap_relevance_prepared(&PreparedQuery::new(query), text, &[])
    }

    pub fn token_overlap_relevance_hashtags(
        query: &str,
        text: &str,
        hashtags: &[String],
    ) -> f64 {
        token_overlap_relevance_prepared(&PreparedQuery::new(query), text, hashtags)
    }

    pub fn truthy_config(value: Option<&Value>) -> bool {
        match value {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().map(|v| v != 0.0).unwrap_or(false),
            Some(Value::String(s)) => matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            ),
            _ => false,
        }
    }

    pub fn templated_config_keys(config: &Value) -> Vec<String> {
        let mut keys: Vec<String> = string_list(config.get("_TEMPLATE_CONFIG_KEYS"));
        keys.sort();
        keys
    }

    pub fn x_backend_pin(config: &Value) -> String {
        config_str(config, "LAST30DAYS_X_BACKEND")
            .trim()
            .to_ascii_lowercase()
    }

    pub fn x_policy_official_only(config: &Value) -> bool {
        config_str(config, "LAST30DAYS_HOST")
            .trim()
            .to_ascii_lowercase()
            == "grok-bot"
    }

    pub fn x_auto_chain(config: &Value) -> Vec<String> {
        if x_policy_official_only(config) {
            vec![
                "connector".to_string(),
                "bird".to_string(),
                "xapi".to_string(),
                "xai".to_string(),
            ]
        } else {
            vec![
                "grok".to_string(),
                "bird".to_string(),
                "xapi".to_string(),
                "xurl".to_string(),
                "xquik".to_string(),
                "xai".to_string(),
            ]
        }
    }

    pub fn x_host_lane_declared(config: &Value) -> bool {
        truthy_config(config.get("LAST30DAYS_X_HOST_LANE"))
    }

    pub fn x_pending_browser_auth(config: &Value, local_only: bool) -> bool {
        if !local_only {
            let mode = config_str(config, "_BROWSER_COOKIE_MODE");
            if mode == "read" {
                return false;
            }
        }
        let browsers = string_list(config.get("_BROWSER_COOKIE_BROWSERS"));
        !browsers.is_empty()
    }

    pub fn x_backend_chain(config: &Value, local_only: bool) -> Vec<String> {
        let pin = x_backend_pin(config);
        let known = ["grok", "bird", "xapi", "xurl", "xquik", "xai"];
        if !pin.is_empty() && known.contains(&pin.as_str()) {
            let available = match pin.as_str() {
                "xai" => config_str(config, "XAI_API_KEY").trim().len() > 0,
                "xapi" => config_str(config, "X_BEARER_TOKEN").trim().len() > 0,
                "xquik" => config_str(config, "XQUIK_API_KEY").trim().len() > 0 || !local_only,
                "bird" => {
                    config_str(config, "AUTH_TOKEN").trim().len() > 0
                        || config_str(config, "CT0").trim().len() > 0
                        || !local_only
                }
                _ => true,
            };
            if available {
                return vec![pin];
            }
            return Vec::new();
        }
        let mut chain = Vec::new();
        for backend in x_auto_chain(config) {
            let available = match backend.as_str() {
                "xai" => config_str(config, "XAI_API_KEY").trim().len() > 0,
                "xapi" => config_str(config, "X_BEARER_TOKEN").trim().len() > 0,
                "xquik" => config_str(config, "XQUIK_API_KEY").trim().len() > 0,
                "grok" => config_str(config, "GROK_CLI_AVAILABLE").trim().len() > 0,
                "bird" => {
                    (config_str(config, "AUTH_TOKEN").trim().len() > 0
                        && config_str(config, "CT0").trim().len() > 0)
                        || (!local_only && config_str(config, "_BROWSER_COOKIE_MODE") == "read")
                }
                "connector" => x_host_lane_declared(config),
                "xurl" => !local_only,
                _ => false,
            };
            if available {
                chain.push(backend);
            }
        }
        chain
    }

    pub fn get_x_source(config: &Value, local_only: bool) -> Option<String> {
        x_backend_chain(config, local_only).into_iter().next()
    }

    pub fn get_x_source_status(config: &Value, probe: bool) -> Value {
        let chain = x_backend_chain(config, !probe);
        let source = chain.first().cloned();
        let bird_installed = config_str(config, "BIRD_INSTALLED").trim() == "1";
        json!({
            "source": source,
            "bird_installed": bird_installed,
            "bird_authenticated": config_str(config, "AUTH_TOKEN").trim().len() > 0,
            "bird_username": config_str(config, "BIRD_USERNAME"),
            "xquik_available": config_str(config, "XQUIK_API_KEY").trim().len() > 0,
            "xquik_working": Value::Null,
            "xquik_status": ""
        })
    }

    pub fn is_native_search(config: &Value) -> bool {
        ["BRAVE_API_KEY", "EXA_API_KEY", "SERPER_API_KEY", "PARALLEL_API_KEY"]
            .iter()
            .any(|key| config_str(config, key).trim().len() > 0)
    }

    pub fn keyless_web_allowed(config: &Value) -> bool {
        let disabled = config_str(config, "LAST30DAYS_DISABLE_KEYLESS_WEB")
            .trim()
            .to_ascii_lowercase();
        !matches!(disabled.as_str(), "1" | "true" | "yes")
    }

    pub fn which(command: &str) -> bool {
        let Some(paths) = std::env::var_os("PATH") else {
            return false;
        };
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(command);
            if candidate.is_file() {
                return true;
            }
        }
        false
    }

    pub fn sha1_placeholder(value: &str) -> String {
        format!("{:x}", value.len())
    }

    pub fn shell_safe(value: &str) -> String {
        value.replace('\n', " ")
    }

    pub fn format_float(value: f64) -> String {
        if (value.fract()).abs() < 1e-12 {
            format!("{}", value as i64)
        } else {
            format!("{value:.1}")
        }
    }

    pub fn dirname(path: &str) -> String {
        match path.rfind('/') {
            Some(0) => "/".to_string(),
            Some(index) => path[..index].to_string(),
            None => String::new(),
        }
    }

    pub fn clamp_unit(value: f64) -> f64 {
        if value < 0.0 {
            0.0
        } else if value > 1.0 {
            1.0
        } else {
            value
        }
    }

    pub fn round_to(value: f64, places: i32) -> f64 {
        let factor = 10_f64.powi(places);
        (value * factor).round() / factor
    }

    pub fn local_iso_date() -> String {
        today_ymd()
    }

    pub fn date_add_days(ymd: &str, delta: i64) -> String {
        match parse_ymd_days(ymd) {
            Some(days) => format_ymd(days + delta),
            None => ymd.to_string(),
        }
    }

    pub fn date_diff_days(from_date: &str, to_date: &str) -> i64 {
        match (parse_ymd_days(from_date), parse_ymd_days(to_date)) {
            (Some(a), Some(b)) => (b - a).max(0),
            _ => 0,
        }
    }

    pub fn current_unix_millis() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }

    pub fn utf8_slice(value: &str, max_chars: usize) -> String {
        value.chars().take(max_chars).collect()
    }

    pub fn strip_nulls(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut out = JsonMap::new();
                for (key, item) in map {
                    if !item.is_null() {
                        out.insert(key.clone(), strip_nulls(item));
                    }
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(items.iter().map(strip_nulls).collect()),
            other => other.clone(),
        }
    }

    pub fn now_iso_precise() -> String {
        format!("{}T00:00:00Z", today_ymd())
    }

    pub fn html_unescape_basic(value: &str) -> String {
        value
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&#x27;", "'")
            .replace("&nbsp;", " ")
    }

    pub fn parse_json_or_empty(text: &str) -> Value {
        serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!({}))
    }

    pub fn array_from(value: Option<&Value>) -> Vec<Value> {
        match value {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    pub fn object_entries(value: Option<&Value>) -> Vec<(String, Value)> {
        match value {
            Some(Value::Object(map)) => map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            _ => Vec::new(),
        }
    }

    pub fn first_non_empty_str(values: &[Option<&Value>]) -> Option<String> {
        for value in values {
            if let Some(v) = value {
                let text = value_str(Some(v));
                if !text.trim().is_empty() {
                    return Some(text);
                }
            }
        }
        None
    }

    pub fn bool_from_config(config: &Value, key: &str) -> bool {
        truthy_config(config.get(key))
    }

    pub fn value_to_f64(value: Option<&Value>, default: f64) -> f64 {
        match value {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(default),
            Some(Value::Bool(b)) => {
                if *b { 1.0 } else { 0.0 }
            }
            _ => default,
        }
    }

    pub fn value_to_i64(value: Option<&Value>, default: i64) -> i64 {
        match value {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(default),
            Some(Value::Bool(b)) => {
                if *b { 1 } else { 0 }
            }
            _ => default,
        }
    }

    pub fn positive_int(
        raw: Option<&Value>,
        default: i64,
        min_value: i64,
        max_value: Option<i64>,
    ) -> i64 {
        let parsed = match raw {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(default),
            Some(Value::Bool(b)) => {
                if *b { 1 } else { 0 }
            }
            _ => default,
        };
        let mut value = parsed.max(min_value);
        if let Some(max) = max_value {
            value = value.min(max);
        }
        value
    }

    pub fn json_contains(value: &Value, key: &str) -> bool {
        value.get(key).is_some()
    }

    pub fn nested_str(value: &Value, path: &[&str]) -> String {
        let mut current = value;
        for key in path {
            match current.get(*key) {
                Some(next) => current = next,
                None => return String::new(),
            }
        }
        value_str(Some(current))
    }

    pub fn parse_date_value(value: Option<&Value>) -> Option<String> {
        match value {
            Some(Value::Null) | None => None,
            Some(Value::Number(n)) => n
                .as_f64()
                .filter(|v| *v > 0.0)
                .map(|ts| format_ymd(floor_div(ts as i64, 86400))),
            Some(Value::String(s)) => normalize_date_string(s),
            _ => None,
        }
    }

    pub fn iso_timestamp_to_days(value: &str) -> Option<i64> {
        let trimmed = value.trim();
        if trimmed.len() < 10 {
            return None;
        }
        parse_ymd_days(&trimmed[..10])
    }

    pub fn strip_punctuation_edges(value: &str) -> String {
        value
            .trim_matches(|c: char| ",.:;!?\"'`()[]{}“”‘’".contains(c))
            .to_string()
    }

    pub fn log_stderr(tag: &str, message: &str) {
        eprintln!("[{tag}] {message}");
    }

    pub fn http_get_text(
        url: &str,
        headers: &[(String, String)],
        timeout: u64,
        retries: usize,
    ) -> Result<String, HttpError> {
        let attempts = retries.max(1);
        let mut last_error = HttpError::new("request failed");
        for attempt in 0..attempts {
            let mut command = std::process::Command::new("curl");
            command
                .arg("-sS")
                .arg("-L")
                .arg("--max-time")
                .arg(timeout.to_string())
                .arg("-w")
                .arg("\n%{http_code}");
            for (key, value) in headers {
                command.arg("-H").arg(format!("{key}: {value}"));
            }
            command.arg(url);
            let output = match command.output() {
                Ok(output) => output,
                Err(err) => {
                    last_error = HttpError::new(format!("curl failed: {err}"));
                    last_error.outcome_state = "unreachable".to_string();
                    continue;
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let mut split = stdout.rsplitn(2, '\n');
            let code_text = split.next().unwrap_or("");
            let body = split.next().unwrap_or("");
            let status = code_text.trim().parse::<u16>().ok();
            if let Some(status) = status {
                if (200..300).contains(&status) {
                    return Ok(body.to_string());
                }
                last_error = HttpError::new(format!("HTTP {status}"));
                last_error.status_code = Some(status);
                last_error.outcome_state = classify_failure(Some(status), &last_error.message);
                if status < 500 && status != 429 && status != 408 {
                    return Err(last_error);
                }
            } else {
                last_error = HttpError::new(format!(
                    "curl error: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
                last_error.outcome_state = "unreachable".to_string();
            }
            if attempt + 1 < attempts {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        Err(last_error)
    }
}

pub mod schema {
    use super::support::*;
    use super::*;

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct ProviderRuntime {
        pub reasoning_provider: String,
        pub planner_model: String,
        pub rerank_model: String,
        pub x_search_backend: Option<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct SubQuery {
        pub label: String,
        pub search_query: String,
        pub ranking_query: String,
        pub sources: Vec<String>,
        pub weight: f64,
    }

    impl SubQuery {
        pub fn new(
            label: impl Into<String>,
            search_query: impl Into<String>,
            ranking_query: impl Into<String>,
            sources: Vec<String>,
            weight: f64,
        ) -> Self {
            Self {
                label: label.into(),
                search_query: search_query.into(),
                ranking_query: ranking_query.into(),
                sources,
                weight,
            }
        }
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct QueryPlan {
        pub intent: String,
        pub freshness_mode: String,
        pub cluster_mode: String,
        pub raw_topic: String,
        pub subqueries: Vec<SubQuery>,
        pub source_weights: BTreeMap<String, f64>,
        pub notes: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct SourceItem {
        pub item_id: String,
        pub source: String,
        pub title: String,
        pub body: String,
        pub url: String,
        pub author: Option<String>,
        pub container: Option<String>,
        pub published_at: Option<String>,
        pub date_confidence: String,
        pub engagement: JsonObject,
        pub relevance_hint: f64,
        pub why_relevant: String,
        pub snippet: String,
        pub metadata: JsonObject,
        pub local_relevance: Option<f64>,
        pub freshness: Option<i64>,
        pub engagement_score: Option<f64>,
        pub source_quality: Option<f64>,
        pub local_rank_score: Option<f64>,
    }

    impl SourceItem {
        pub fn engagement_i64(&self, key: &str) -> i64 {
            value_to_i64(self.engagement.get(key), 0)
        }

        pub fn engagement_f64(&self, key: &str) -> f64 {
            value_to_f64(self.engagement.get(key), 0.0)
        }
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct Candidate {
        pub candidate_id: String,
        pub item_id: String,
        pub source: String,
        pub title: String,
        pub url: String,
        pub snippet: String,
        pub subquery_labels: Vec<String>,
        pub native_ranks: BTreeMap<String, i64>,
        pub local_relevance: f64,
        pub freshness: i64,
        pub engagement: Option<f64>,
        pub source_quality: f64,
        pub rrf_score: f64,
        pub sources: Vec<String>,
        pub source_items: Vec<SourceItem>,
        pub rerank_score: Option<f64>,
        pub final_score: f64,
        pub explanation: Option<String>,
        pub fun_score: Option<f64>,
        pub fun_explanation: Option<String>,
        pub cluster_id: Option<String>,
        pub metadata: JsonObject,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct Cluster {
        pub cluster_id: String,
        pub title: String,
        pub candidate_ids: Vec<String>,
        pub representative_ids: Vec<String>,
        pub sources: Vec<String>,
        pub score: f64,
        pub uncertainty: Option<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct DiscoveryPlan {
        pub domain: String,
        pub category: Option<String>,
        pub subreddits: Vec<String>,
        pub sources: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct SourceOutcome {
        pub source: String,
        pub state: String,
        pub items_returned: i64,
        pub attempted: bool,
        pub detail: Option<String>,
        pub at: String,
        pub lane_failure_state: Option<String>,
        pub fix_hint: Option<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct RetrievalBundle {
        pub items_by_source: BTreeMap<String, Vec<SourceItem>>,
        pub items_by_source_and_query: BTreeMap<(String, String), Vec<SourceItem>>,
        pub source_status: BTreeMap<String, SourceOutcome>,
        pub errors_by_source: BTreeMap<String, String>,
        pub artifacts: BTreeMap<String, Value>,
    }

    impl RetrievalBundle {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn mark_attempted(&mut self, source: &str) {
            let entry = self
                .source_status
                .entry(source.to_string())
                .or_insert_with(|| SourceOutcome {
                    source: source.to_string(),
                    state: "no-results".to_string(),
                    items_returned: 0,
                    attempted: true,
                    detail: None,
                    at: now_iso(),
                    lane_failure_state: None,
                    fix_hint: None,
                });
            entry.attempted = true;
        }

        pub fn add_items(&mut self, label: &str, source: &str, items: Vec<SourceItem>) {
            self.mark_attempted(source);
            let count = items.len();
            self.items_by_source_and_query
                .entry((label.to_string(), source.to_string()))
                .or_default()
                .extend(items.clone());
            self.items_by_source
                .entry(source.to_string())
                .or_default()
                .extend(items);
            let entry = self
                .source_status
                .entry(source.to_string())
                .or_insert_with(|| SourceOutcome {
                    source: source.to_string(),
                    state: "no-results".to_string(),
                    items_returned: 0,
                    attempted: true,
                    detail: None,
                    at: now_iso(),
                    lane_failure_state: None,
                    fix_hint: None,
                });
            entry.items_returned = self.items_by_source.get(source).map(|v| v.len()).unwrap_or(count) as i64;
            if entry.items_returned > 0 && entry.state == "no-results" {
                entry.state = "ok".to_string();
            }
        }

        pub fn record_failure(&mut self, source: &str, state: &str, detail: &str, attempted: bool) {
            let existing = self.source_status.get(source).cloned();
            let items_count = self.items_by_source.get(source).map(|v| v.len()).unwrap_or(0) as i64;
            let mut next = existing.unwrap_or_else(|| SourceOutcome {
                source: source.to_string(),
                state: state.to_string(),
                items_returned: items_count,
                attempted,
                detail: Some(detail.to_string()),
                at: now_iso(),
                lane_failure_state: None,
                fix_hint: None,
            });
            next.attempted = attempted;
            next.detail = Some(detail.to_string());
            if items_count == 0 {
                next.state = state.to_string();
            } else {
                next.lane_failure_state = Some(state.to_string());
                if next.state == "no-results" {
                    next.state = "ok".to_string();
                }
            }
            self.source_status.insert(source.to_string(), next);
        }

        pub fn record_detail(&mut self, source: &str, detail: &str, state: Option<&str>) {
            if let Some(entry) = self.source_status.get_mut(source) {
                entry.detail = Some(detail.to_string());
                if let Some(state) = state {
                    entry.lane_failure_state = Some(state.to_string());
                }
            }
        }
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct DiscoveryTopic {
        pub rank: i64,
        pub name: String,
        pub why_spiking: String,
        pub momentum: String,
        pub velocity_score: f64,
        pub sources: Vec<String>,
        pub engagement_by_source: BTreeMap<String, Value>,
        pub command: String,
        pub evidence_urls: Vec<String>,
        pub top_comment: Option<String>,
        pub corroboration_count: usize,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct DiscoveryReport {
        pub domain: String,
        pub range_from: String,
        pub range_to: String,
        pub generated_at: String,
        pub plan: DiscoveryPlan,
        pub topics: Vec<DiscoveryTopic>,
        pub source_status: BTreeMap<String, SourceOutcome>,
        pub warnings: Vec<String>,
        pub outcome: String,
        pub weak_signal: Option<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct LibraryContext {
        pub topic: String,
        pub published_date: String,
        pub headline: String,
        pub summary: String,
        pub source_kind: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct Report {
        pub topic: String,
        pub range_from: String,
        pub range_to: String,
        pub generated_at: String,
        pub provider_runtime: ProviderRuntime,
        pub query_plan: QueryPlan,
        pub clusters: Vec<Cluster>,
        pub ranked_candidates: Vec<Candidate>,
        pub items_by_source: BTreeMap<String, Vec<SourceItem>>,
        pub errors_by_source: BTreeMap<String, String>,
        pub source_status: BTreeMap<String, SourceOutcome>,
        pub warnings: Vec<String>,
        pub artifacts: BTreeMap<String, Value>,
        pub library_context: Vec<LibraryContext>,
        pub drill_of: Option<String>,
    }

    pub fn candidate_sources(candidate: &Candidate) -> Vec<String> {
        if !candidate.sources.is_empty() {
            return candidate.sources.clone();
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        if !candidate.source.is_empty() {
            seen.insert(candidate.source.clone());
            out.push(candidate.source.clone());
        }
        for item in &candidate.source_items {
            if seen.insert(item.source.clone()) {
                out.push(item.source.clone());
            }
        }
        out
    }

    pub fn candidate_out_of_window(candidate: &Candidate) -> bool {
        let has_dated = candidate
            .source_items
            .iter()
            .any(|item| item.published_at.as_ref().map(|d| !d.is_empty()).unwrap_or(false));
        let all_dated = candidate
            .source_items
            .iter()
            .all(|item| item.published_at.as_ref().map(|d| !d.is_empty()).unwrap_or(false));
        has_dated && all_dated && candidate.freshness < 0
    }
}

pub use support::JsonObject;

pub mod query {
    use super::*;

    pub const PREFIXES: &[&str] = &[
        "what are the best",
        "what is the best",
        "what are the latest",
        "what are people saying about",
        "what do people think about",
        "how do i use",
        "how to use",
        "how to",
        "what are",
        "what is",
        "tips for",
        "best practices for",
        "מה יש חדש ב",
        "מה יש חדש על",
        "מה אנשים אומרים על",
        "מה חדש ב",
        "מה חדש על",
        "איך להשתמש ב",
        "מהם המוצרים של",
        "מה הם",
        "מהם",
    ];

    pub const SUFFIXES: &[&str] = &[
        "best practices",
        "use cases",
        "prompt techniques",
        "prompting techniques",
        "prompting tips",
    ];

    pub fn noise_words() -> HashSet<String> {
        [
            "a", "an", "the", "is", "are", "was", "were", "and", "or", "of", "in", "on",
            "for", "with", "about", "to", "how", "what", "which", "who", "why", "when",
            "where", "does", "should", "could", "would", "best", "top", "good", "great",
            "awesome", "killer", "latest", "new", "news", "update", "updates", "trendiest",
            "trending", "hottest", "hot", "popular", "viral", "practices", "features",
            "guide", "tutorial", "recommendations", "advice", "review", "reviews",
            "usecases", "examples", "comparison", "versus", "vs", "plugin", "plugins",
            "skill", "skills", "tool", "tools", "prompt", "prompts", "prompting",
            "techniques", "tips", "tricks", "methods", "strategies", "approaches",
            "using", "uses", "use", "people", "saying", "think", "said", "lately", "מה",
            "מי", "איך", "למה", "איפה", "מתי", "כמה", "האם", "של", "על", "עם", "אל",
            "את", "בין", "כי", "כן", "לא", "יש", "אין", "כבר", "רק", "גם", "אבל", "כך",
            "זה", "זו", "חדש", "חדשים", "טוב", "טובים", "הכי", "ביותר", "מוצרים",
            "מבצע", "מבצעים", "חדשות", "עדכונים",
        ]
        .into_iter()
        .map(|word| word.to_string())
        .collect()
    }

    pub fn social_noise() -> HashSet<String> {
        [
            "best", "top", "good", "great", "awesome", "latest", "new", "news", "update",
            "updates", "trending", "hottest", "popular", "viral", "practices", "features",
            "recommendations", "advice", "or", "and",
        ]
        .into_iter()
        .map(|word| word.to_string())
        .collect()
    }

    pub fn viral_noise() -> HashSet<String> {
        let mut set = social_noise();
        for word in [
            "killer", "prompt", "prompts", "prompting", "methods", "strategies",
            "approaches",
        ] {
            set.insert(word.to_string());
        }
        set
    }

    pub fn extract_core_subject_with(
        topic: &str,
        noise: Option<&HashSet<String>>,
        max_words: Option<usize>,
        strip_suffixes: bool,
    ) -> String {
        let mut text = topic.trim().to_ascii_lowercase();
        if text.is_empty() {
            return text;
        }
        for prefix in PREFIXES {
            let needle = format!("{prefix} ");
            if text.starts_with(&needle) {
                text = text[prefix.len()..].trim().to_string();
                break;
            }
        }
        if strip_suffixes {
            for suffix in SUFFIXES {
                let needle = format!(" {suffix}");
                if text.ends_with(&needle) {
                    let cut = text.len().saturating_sub(suffix.len());
                    text = text[..cut].trim().to_string();
                    break;
                }
            }
        }
        let default_noise;
        let noise_set = match noise {
            Some(set) => set,
            None => {
                default_noise = noise_words();
                &default_noise
            }
        };
        let words: Vec<String> = text.split_whitespace().map(|word| word.to_string()).collect();
        let mut filtered: Vec<String> = words
            .iter()
            .filter(|word| !noise_set.contains(*word))
            .cloned()
            .collect();
        if let Some(max) = max_words {
            if !filtered.is_empty() {
                filtered.truncate(max);
            }
        }
        let mut result = if filtered.is_empty() {
            text.clone()
        } else {
            filtered.join(" ")
        };
        if max_words.is_none() {
            result = result
                .trim_end_matches(|c: char| c == '?' || c == '!' || c == '.')
                .to_string();
        } else if result.is_empty() {
            result = topic.trim().to_ascii_lowercase();
        }
        result
    }

    pub fn extract_core_subject(topic: &str) -> String {
        extract_core_subject_with(topic, None, None, false)
    }

    pub fn extract_core_subject_opts(
        topic: &str,
        noise: Option<&HashSet<String>>,
        max_words: Option<usize>,
        strip_suffixes: bool,
    ) -> String {
        extract_core_subject_with(topic, noise, max_words, strip_suffixes)
    }

    pub fn infer_query_intent(topic: &str) -> String {
        let text = topic.trim().to_ascii_lowercase();
        let patterns: &[(&str, &str)] = &[
            (r"\b(vs|versus|compare|difference between)\b", "comparison"),
            (
                r"\b(how to|tutorial|guide|setup|step by step|deploy|install|configuration|configure|troubleshoot|troubleshooting|error|errors|fix|debug)\b",
                "how_to",
            ),
            (r"\b(thoughts on|worth it|should i|opinion|review)\b", "opinion"),
            (r"\b(pricing|feature|features|best .* for)\b", "product"),
            (r"\b(predict|prediction|odds|forecast|chance)\b", "prediction"),
        ];
        for (pattern, intent) in patterns {
            if let Ok(re) = Regex::new(pattern) {
                if re.is_match(&text) {
                    return (*intent).to_string();
                }
            }
        }
        "breaking_news".to_string()
    }

    pub fn extract_compound_terms(topic: &str) -> Vec<String> {
        let mut terms = Vec::new();
        if let Ok(re) = Regex::new(r"\b\w+-\w+(?:-\w+)*\b") {
            for matched in re.find_iter(topic) {
                terms.push(matched.as_str().to_string());
            }
        }
        if let Ok(re) = Regex::new(r"(?:[A-Z][a-z]+\s+){1,}[A-Z][a-z]+") {
            for matched in re.find_iter(topic) {
                terms.push(matched.as_str().to_string());
            }
        }
        terms
    }

    pub fn leading_mentions(text: Option<&str>) -> Vec<String> {
        let mut out = Vec::new();
        for token in text.unwrap_or("").split_whitespace() {
            let tok = token.trim_matches(|c: char| ",.:;!?".contains(c));
            if tok.starts_with('@') && tok.len() > 1 {
                out.push(tok[1..].to_ascii_lowercase());
            } else {
                break;
            }
        }
        out
    }
}

pub mod preflight {
    use super::*;

    pub fn has_qualifier(topic: &str) -> bool {
        let qualifier_patterns = [
            r"\$\d+",
            r"\bbudget\b",
            r"\bwho\s+(loves|likes|is\s+into|enjoys)\b",
            r"\bhobbies?\b",
            r"\b(cooking|running|reading|gaming|golf|woodworking|coding|hiking|cycling|fishing|music)[\s-]?(obsessed|enthusiast|fan|lover)\b",
        ];
        for pattern in qualifier_patterns {
            if let Ok(re) = Regex::new(&format!("(?i){pattern}")) {
                if re.is_match(topic) {
                    return true;
                }
            }
        }
        let relationship_words: HashSet<&str> = [
            "husband", "wife", "dad", "mom", "father", "mother", "brother", "sister",
            "friend", "boss", "coworker", "son", "daughter", "grandma", "grandpa", "aunt",
            "uncle", "nephew", "niece", "partner", "boyfriend", "girlfriend",
        ]
        .into_iter()
        .collect();
        if let Ok(re) = Regex::new(r"(?i)\byear[\s-]?old\s+(\w+)") {
            if let Some(caps) = re.captures(topic) {
                if let Some(noun) = caps.get(1) {
                    if !relationship_words.contains(noun.as_str().to_ascii_lowercase().as_str()) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn check_class_1_trap(topic: &str) -> Option<String> {
        if topic.is_empty() {
            return None;
        }
        let patterns = [
            r"(?i)^\s*(birthday\s+)?(gift|gifts|present|presents)\s+(for|ideas\s+for)\s+(a\s+|my\s+)?\d+[\s-]?year[\s-]?old\b",
            r"(?i)^\s*(best|top)\s+[\w\s-]+?\s+for\s+(men|women|kids|guys|girls|teens|dads|moms|husbands|wives|brothers|sisters|friends)\b",
            r"(?i)^\s*what\s+to\s+(buy|get|gift)\s+(for\s+)?(a\s+|my\s+)?(\d+[\s-]?year[\s-]?old|husband|wife|dad|mom|brother|sister|friend|boss|coworker)\b",
            r"(?i)^\s*(present|presents|gift|gifts)\s+for\s+(a\s+|my\s+)?(husband|wife|dad|mom|brother|sister|friend|boss|coworker)\b",
        ];
        let matched = patterns.iter().any(|pattern| {
            Regex::new(pattern)
                .map(|re| re.is_match(topic))
                .unwrap_or(false)
        });
        if !matched || has_qualifier(topic) {
            return None;
        }
        Some(refuse_message(topic.trim()))
    }

    pub fn refuse_message(topic: &str) -> String {
        format!(
            "[last30days] REFUSE: topic \"{topic}\" matches Class 1 keyword-trap pattern (demographic shopping).\n\nThe literal phrase is not the vocabulary of actual gift discussions on Reddit, X, or TikTok. Running the engine will return low-signal generic posts (the 2026-04-18 validation run returned r/todayilearned and unrelated drama).\n\nAsk the user for at least one of:\n  - hobbies (cooks / runs / reads / gaming / outdoors / golf / music)\n  - relationship (husband / dad / friend / boss / brother)\n  - budget range\n\nThen re-run with the enriched query. If the user insists 'just run it',\nre-invoke with LAST30DAYS_SKIP_PREFLIGHT=1 to bypass this gate.\n"
        )
    }
}

pub mod normalize {
    use super::schema::SourceItem;
    use super::support::*;
    use super::*;

    pub fn filter_by_date_range(
        items: Vec<SourceItem>,
        from_date: &str,
        to_date: &str,
        require_date: bool,
    ) -> Vec<SourceItem> {
        let mut filtered = Vec::new();
        for item in items {
            match item.published_at.as_ref() {
                None => {
                    if !require_date {
                        filtered.push(item);
                    }
                }
                Some(published) if published.is_empty() => {
                    if !require_date {
                        filtered.push(item);
                    }
                }
                Some(published) => {
                    if published.as_str() >= from_date && published.as_str() <= to_date {
                        filtered.push(item);
                    }
                }
            }
        }
        filtered
    }

    fn first_present(d: &Value, keys: &[&str], default: Value) -> Value {
        for key in keys {
            if let Some(value) = d.get(*key) {
                if !value.is_null() && value != &Value::String(String::new()) {
                    return value.clone();
                }
            }
        }
        default
    }

    fn remap_comments(
        raw: &[Value],
        score_keys: &[&str],
        excerpt_keys: &[&str],
        preserve_absent_score: bool,
    ) -> Vec<Value> {
        let mut out = Vec::new();
        for raw_c in raw {
            if !raw_c.is_object() {
                continue;
            }
            let score_value = first_present(
                raw_c,
                score_keys,
                if preserve_absent_score {
                    Value::Null
                } else {
                    json!(0)
                },
            );
            let excerpt = first_present(raw_c, excerpt_keys, json!(""));
            let normalized_score = if score_value.is_null() && preserve_absent_score {
                Value::Null
            } else if let Some(n) = score_value.as_i64() {
                json!(n)
            } else if let Some(f) = score_value.as_f64() {
                json!(f as i64)
            } else if let Some(s) = score_value.as_str() {
                json!(s.trim().parse::<i64>().unwrap_or(0))
            } else if score_value.as_bool() == Some(true) {
                json!(1)
            } else {
                json!(0)
            };
            let excerpt_text = value_str(Some(&excerpt));
            let mut entry = serde_json::Map::new();
            entry.insert("score".to_string(), normalized_score);
            entry.insert("excerpt".to_string(), json!(utf8_slice(&excerpt_text, 400)));
            entry.insert("author".to_string(), json!(get_str(raw_c, "author")));
            entry.insert("date".to_string(), json!(get_str(raw_c, "date")));
            let url = get_str(raw_c, "url");
            if !url.is_empty() {
                entry.insert("url".to_string(), json!(url));
            }
            out.push(Value::Object(entry));
        }
        out
    }

    fn join_comment_excerpts(top_comments: &[Value], key: &str, limit: usize) -> String {
        top_comments
            .iter()
            .take(limit)
            .filter_map(|comment| {
                if comment.is_object() {
                    Some(get_str(comment, key).trim().to_string())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn date_confidence_for(item: &Value, from_date: &str, to_date: &str, default: &str) -> String {
        let explicit = get_opt_str(item, "date_confidence");
        if let Some(value) = explicit {
            return value;
        }
        let date_value = get_opt_str(item, "date");
        match date_value {
            None => default.to_string(),
            Some(raw) => match parse_date_value(Some(&Value::String(raw))) {
                Some(normalized) => date_confidence_value(Some(&normalized), from_date, to_date),
                None => "low".to_string(),
            },
        }
    }

    #[derive(Default)]
    struct ItemSeed {
        item_id: String,
        source: String,
        title: String,
        body: String,
        url: String,
        published_at: Option<String>,
        date_confidence: String,
        relevance_hint: f64,
        why_relevant: String,
        author: Option<String>,
        container: Option<String>,
        engagement: JsonObject,
        snippet: String,
        metadata: JsonObject,
    }

    fn build_item(seed: ItemSeed) -> SourceItem {
        let title_trimmed = seed.title.trim().to_string();
        let body_trimmed = seed.body.trim().to_string();
        let final_title = if !title_trimmed.is_empty() {
            title_trimmed
        } else if !body_trimmed.is_empty() {
            utf8_slice(&body_trimmed, 160)
        } else {
            seed.item_id.clone()
        };
        let author = seed
            .author
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let container = seed
            .container
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        SourceItem {
            item_id: seed.item_id,
            source: seed.source,
            title: final_title,
            body: body_trimmed,
            url: seed.url.trim().to_string(),
            author,
            container,
            published_at: seed.published_at,
            date_confidence: seed.date_confidence,
            engagement: seed.engagement,
            relevance_hint: clamp_unit(seed.relevance_hint),
            why_relevant: seed.why_relevant.trim().to_string(),
            snippet: seed.snippet.trim().to_string(),
            metadata: seed.metadata,
            local_relevance: None,
            freshness: None,
            engagement_score: None,
            source_quality: None,
            local_rank_score: None,
        }
    }

    fn item_date(item: &Value) -> Option<String> {
        parse_date_value(item.get("date"))
    }

    fn engagement_map(item: &Value) -> JsonObject {
        match item.get("engagement") {
            Some(Value::Object(map)) => map.clone(),
            _ => JsonObject::new(),
        }
    }

    fn metadata_map(item: &Value) -> JsonObject {
        match item.get("metadata") {
            Some(Value::Object(map)) => map.clone(),
            _ => JsonObject::new(),
        }
    }

    fn relevance_hint(item: &Value, default: f64) -> f64 {
        match item.get("relevance") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(default),
            _ => default,
        }
    }

    pub fn normalize_stocktwits(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let meta = metadata_map(item);
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("ST{}", index + 1),
        };
        let title = get_str(item, "title");
        let snippet = get_str(item, "snippet");
        let symbol = get_str(&Value::Object(meta.clone()), "symbol");
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body: snippet.clone(),
            url: get_str(item, "url"),
            author: get_opt_str(item, "author"),
            container: if symbol.is_empty() { None } else { Some(symbol) },
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.7),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&snippet, 400),
            metadata: meta,
        })
    }

    pub fn normalize_dripstack(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let mut meta = metadata_map(item);
        let publication_slug = meta.get("publication_slug").cloned().unwrap_or(Value::Null);
        meta.insert("publication_slug".to_string(), publication_slug.clone());
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("DS{}", index + 1),
        };
        let body = if !get_str(item, "body").is_empty() {
            get_str(item, "body")
        } else if !get_str(item, "snippet").is_empty() {
            get_str(item, "snippet")
        } else {
            get_str(item, "title")
        };
        let container = match publication_slug {
            Value::String(s) if !s.is_empty() => Some(s),
            _ => None,
        };
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: get_str(item, "title"),
            body,
            url: get_str(item, "url"),
            author: get_opt_str(item, "author"),
            container,
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: JsonObject::new(),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&get_str(item, "snippet"), 400),
            metadata: meta,
        })
    }

    pub fn normalize_reddit(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let top_comments = array_from(item.get("top_comments"));
        let comment_text = join_comment_excerpts(&top_comments, "excerpt", 3);
        let title = get_str(item, "title");
        let selftext = get_str(item, "selftext");
        let parts: Vec<String> = [title.trim().to_string(), selftext.trim().to_string(), comment_text.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let body = parts.join("\n");
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("R{}", index + 1),
        };
        let snippet = if !comment_text.is_empty() {
            comment_text
        } else {
            utf8_slice(&selftext, 400)
        };
        let mut metadata = JsonObject::new();
        metadata.insert("top_comments".to_string(), Value::Array(top_comments));
        metadata.insert(
            "comment_insights".to_string(),
            Value::Array(array_from(item.get("comment_insights"))),
        );
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body,
            url: get_str(item, "url"),
            author: None,
            container: get_opt_str(item, "subreddit"),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet,
            metadata,
        })
    }

    pub fn normalize_x(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let text = get_str(item, "text").trim().to_string();
        let mentioned = array_from(item.get("mentioned_handles"));
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("X{}", index + 1),
        };
        let title = if text.is_empty() {
            format!("X post {}", index + 1)
        } else {
            utf8_slice(&text, 140)
        };
        let author = get_str(item, "author_handle").trim_start_matches('@').to_string();
        let mut metadata = JsonObject::new();
        if !mentioned.is_empty() {
            metadata.insert("mentioned_handles".to_string(), Value::Array(mentioned));
        }
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body: text,
            url: get_str(item, "url"),
            author: if author.is_empty() { None } else { Some(author) },
            container: None,
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: String::new(),
            metadata,
        })
    }

    pub fn normalize_jobs(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let description = if !get_str(item, "description").is_empty() {
            get_str(item, "description")
        } else {
            get_str(item, "snippet")
        }
        .trim()
        .to_string();
        let title = get_str(item, "title").trim().to_string();
        let department = get_str(item, "department").trim().to_string();
        let location = get_str(item, "location").trim().to_string();
        let provider = get_str(item, "provider").trim().to_string();
        let body = [title.clone(), department.clone(), location.clone(), description.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("J{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("Job posting {}", index + 1)
        } else {
            title
        };
        let mut engagement = JsonObject::new();
        engagement.insert("open_roles".to_string(), json!(1));
        let mut metadata = JsonObject::new();
        metadata.insert("provider".to_string(), json!(provider.clone()));
        metadata.insert("department".to_string(), json!(department.clone()));
        let departments = match item.get("departments") {
            Some(Value::Array(list)) if !list.is_empty() => Value::Array(list.clone()),
            _ => {
                if department.is_empty() {
                    json!([])
                } else {
                    json!([department.clone()])
                }
            }
        };
        metadata.insert("departments".to_string(), departments);
        metadata.insert("location".to_string(), json!(location.clone()));
        metadata.insert(
            "offices".to_string(),
            Value::Array(array_from(item.get("offices"))),
        );
        metadata.insert("board_token".to_string(), json!(get_str(item, "board_token")));
        metadata.insert("source_url".to_string(), json!(get_str(item, "source_url")));
        let source_domain = if !get_str(item, "source_domain").is_empty() {
            get_str(item, "source_domain")
        } else {
            domain_from_url(&get_str(item, "url")).unwrap_or_default()
        };
        metadata.insert("source_domain".to_string(), json!(source_domain));
        let why = if get_str(item, "why_relevant").is_empty() {
            "Public job posting".to_string()
        } else {
            get_str(item, "why_relevant")
        };
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: if provider.is_empty() { None } else { Some(provider) },
            container: if department.is_empty() { None } else { Some(department) },
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement,
            relevance_hint: relevance_hint(item, 0.65),
            why_relevant: why,
            snippet: utf8_slice(&description, 500),
            metadata,
        })
    }

    pub fn normalize_youtube(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let transcript = get_str(item, "transcript_snippet").trim().to_string();
        let description = get_str(item, "description").trim().to_string();
        let title = get_str(item, "title").trim().to_string();
        let highlights = array_from(item.get("transcript_highlights"));
        let mut metadata = JsonObject::new();
        if !highlights.is_empty() {
            metadata.insert("transcript_highlights".to_string(), Value::Array(highlights));
        }
        if get_bool(item, "captions_disabled") {
            metadata.insert("captions_disabled".to_string(), json!(true));
        }
        let top_comments = remap_comments(
            &array_from(item.get("top_comments")),
            &["score", "likes"],
            &["excerpt", "text"],
            false,
        );
        metadata.insert("top_comments".to_string(), Value::Array(top_comments));
        let id = match get_opt_str(item, "video_id").or_else(|| get_opt_str(item, "id")) {
            Some(value) => value,
            None => format!("YT{}", index + 1),
        };
        let body = [title.clone(), description.clone(), transcript.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body,
            url: get_str(item, "url"),
            author: Some(get_str(item, "channel_name")),
            container: None,
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: transcript,
            metadata,
        })
    }

    pub fn normalize_shortform_video(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
        id_prefix: &str,
        default_title: &str,
    ) -> SourceItem {
        let caption = get_str(item, "caption_snippet").trim().to_string();
        let text = get_str(item, "text").trim().to_string();
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("{id_prefix}{}", index + 1),
        };
        let title = if !text.is_empty() {
            utf8_slice(&text, 140)
        } else if !caption.is_empty() {
            utf8_slice(&caption, 140)
        } else {
            format!("{default_title} {}", index + 1)
        };
        let body = [text, caption.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let mut metadata = JsonObject::new();
        metadata.insert("hashtags".to_string(), Value::Array(array_from(item.get("hashtags"))));
        let top_comments = remap_comments(
            &array_from(item.get("top_comments")),
            &["score", "comment_like_count", "digg_count", "likes"],
            &["excerpt", "text"],
            false,
        );
        metadata.insert("top_comments".to_string(), Value::Array(top_comments));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body,
            url: get_str(item, "url"),
            author: Some(get_str(item, "author_name")),
            container: None,
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: caption,
            metadata,
        })
    }

    pub fn normalize_pinterest(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let description = get_str(item, "description").trim().to_string();
        let id = match get_opt_str(item, "pin_id").or_else(|| get_opt_str(item, "id")) {
            Some(value) => value,
            None => format!("PI{}", index + 1),
        };
        let title = if description.is_empty() {
            format!("Pinterest pin {}", index + 1)
        } else {
            utf8_slice(&description, 140)
        };
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body: description.clone(),
            url: get_str(item, "url"),
            author: Some(get_str(item, "author")),
            container: get_opt_str(item, "board"),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&description, 400),
            metadata: JsonObject::new(),
        })
    }

    pub fn normalize_hackernews(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let top_comments = remap_comments(
            &array_from(item.get("top_comments")),
            &["points", "score"],
            &["text", "excerpt"],
            true,
        );
        let comment_text = join_comment_excerpts(&top_comments, "excerpt", 3);
        let title = get_str(item, "title").trim().to_string();
        let text = get_str(item, "text").trim().to_string();
        let body = [title.clone(), text, comment_text.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("HN{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("HN story {}", index + 1)
        } else {
            title
        };
        let url = if !get_str(item, "url").is_empty() {
            get_str(item, "url")
        } else {
            get_str(item, "hn_url")
        };
        let mut metadata = JsonObject::new();
        metadata.insert("hn_url".to_string(), item.get("hn_url").cloned().unwrap_or(Value::Null));
        metadata.insert("top_comments".to_string(), Value::Array(top_comments));
        metadata.insert(
            "comment_insights".to_string(),
            Value::Array(array_from(item.get("comment_insights"))),
        );
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url,
            author: Some(get_str(item, "author")),
            container: Some("Hacker News".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: comment_text,
            metadata,
        })
    }

    pub fn normalize_microblog(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
        id_prefix: &str,
        default_title: &str,
    ) -> SourceItem {
        let text = get_str(item, "text").trim().to_string();
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("{id_prefix}{}", index + 1),
        };
        let title = if text.is_empty() {
            format!("{default_title} {}", index + 1)
        } else {
            utf8_slice(&text, 140)
        };
        let handle = if !get_str(item, "handle").is_empty() {
            get_str(item, "handle")
        } else {
            get_str(item, "author_handle")
        };
        let author = handle.trim_start_matches('@').to_string();
        let mut metadata = JsonObject::new();
        metadata.insert(
            "display_name".to_string(),
            item.get("display_name").cloned().unwrap_or(Value::Null),
        );
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body: text,
            url: get_str(item, "url"),
            author: if author.is_empty() { None } else { Some(author) },
            container: None,
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: String::new(),
            metadata,
        })
    }

    pub fn normalize_digg(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let tldr = get_str(item, "tldr").trim().to_string();
        let body = [title.clone(), tldr.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let posts = array_from(item.get("posts"));
        let cluster_url_id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("DG{}", index + 1),
        };
        let url = if !get_str(item, "url").is_empty() {
            get_str(item, "url")
        } else {
            format!("https://di.gg/ai/{cluster_url_id}")
        };
        let engagement = engagement_map(item);
        let mut metadata = JsonObject::new();
        metadata.insert("clusterUrlId".to_string(), json!(cluster_url_id));
        metadata.insert("tldr".to_string(), json!(tldr));
        for key in ["rank", "uniqueAuthors", "postCount"] {
            metadata.insert(key.to_string(), engagement.get(key).cloned().unwrap_or(Value::Null));
        }
        metadata.insert(
            "firstPostAge".to_string(),
            item.get("first_post_age").cloned().unwrap_or(Value::Null),
        );
        metadata.insert("posts".to_string(), Value::Array(posts));
        let title_out = if title.is_empty() {
            format!("Digg cluster {}", index + 1)
        } else {
            title
        };
        build_item(ItemSeed {
            item_id: cluster_url_id,
            source: source.to_string(),
            title: title_out,
            body,
            url,
            author: None,
            container: Some("Digg".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement,
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&tldr, 400),
            metadata,
        })
    }

    pub fn normalize_arxiv(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let summary = get_str(item, "summary").trim().to_string();
        let body = [title.clone(), summary.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let authors = array_from(item.get("authors"));
        let paper_id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("AX{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("arXiv paper {}", index + 1)
        } else {
            title
        };
        let mut metadata = JsonObject::new();
        metadata.insert("authors".to_string(), Value::Array(authors));
        metadata.insert("summary".to_string(), json!(summary));
        build_item(ItemSeed {
            item_id: paper_id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: get_opt_str(item, "author"),
            container: Some("arXiv".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: JsonObject::new(),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&summary, 400),
            metadata,
        })
    }

    pub fn normalize_techmeme(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let source_name = get_str(item, "source_name").trim().to_string();
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("TM{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("Techmeme headline {}", index + 1)
        } else {
            title.clone()
        };
        let container = if source_name.is_empty() {
            "Techmeme".to_string()
        } else {
            source_name.clone()
        };
        let mut metadata = JsonObject::new();
        metadata.insert("publication".to_string(), json!(source_name));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body: title.clone(),
            url: get_str(item, "url"),
            author: if source_name.is_empty() { None } else { Some(source_name) },
            container: Some(container),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: JsonObject::new(),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&title, 400),
            metadata,
        })
    }

    pub fn normalize_meta_ads(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let body = get_str(item, "text").trim().to_string();
        let transcript = get_str(item, "transcript").trim().to_string();
        let advertiser = get_str(item, "advertiser").trim().to_string();
        let cta = get_str(item, "cta").trim().to_string();
        let landing = get_str(item, "landing_url").trim().to_string();
        let placements: Vec<Value> = array_from(item.get("placements"))
            .into_iter()
            .map(|p| Value::String(value_str(Some(&p))))
            .collect();
        let promo = get_str(item, "promo_code").trim().to_string();
        let snippet_parts: Vec<String> = [body.clone(), transcript.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let running = get_bool(item, "is_active");
        let ended_on = get_str(item, "ended_on").trim().to_string();
        let state_word = if running {
            "Running paid creative".to_string()
        } else if !ended_on.is_empty() {
            format!("Paid creative that ran until {ended_on}")
        } else {
            "Paid creative that has since ended".to_string()
        };
        let default_why = if advertiser.is_empty() {
            state_word
        } else {
            format!("{state_word} from {advertiser}")
        };
        let context_parts: Vec<String> = [
            cta.clone(),
            if promo.is_empty() { String::new() } else { format!("code {promo}") },
            landing.clone(),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
        let context = context_parts.join(" │ ");
        let variants = match item.get("variants") {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(1),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(1),
            _ => 1,
        };
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("MA{}", index + 1),
        };
        let title = if !get_str(item, "title").trim().is_empty() {
            get_str(item, "title").trim().to_string()
        } else if !body.is_empty() {
            utf8_slice(&body, 140)
        } else {
            format!("Meta ad {}", index + 1)
        };
        let why = if get_str(item, "why_relevant").is_empty() {
            default_why
        } else {
            get_str(item, "why_relevant")
        };
        let mut engagement = JsonObject::new();
        engagement.insert("variants".to_string(), json!(variants));
        let mut metadata = JsonObject::new();
        metadata.insert("grounding_exempt".to_string(), json!(true));
        metadata.insert("advertiser".to_string(), json!(advertiser));
        metadata.insert("page_id".to_string(), json!(get_str(item, "page_id")));
        metadata.insert("is_active".to_string(), json!(running));
        metadata.insert("ended_on".to_string(), item.get("ended_on").cloned().unwrap_or(Value::Null));
        metadata.insert("display_format".to_string(), json!(get_str(item, "display_format")));
        metadata.insert("placements".to_string(), Value::Array(placements));
        metadata.insert("cta".to_string(), json!(cta));
        metadata.insert("landing_url".to_string(), json!(landing));
        metadata.insert("promo_code".to_string(), json!(promo));
        metadata.insert("variants".to_string(), json!(variants));
        metadata.insert("has_video".to_string(), json!(get_bool(item, "has_video")));
        metadata.insert("transcript_snippet".to_string(), json!(utf8_slice(&transcript, 400)));
        metadata.insert("ad_context".to_string(), json!(context));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body,
            url: get_str(item, "url").trim().to_string(),
            author: Some(advertiser),
            container: Some("Meta Ad Library".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement,
            relevance_hint: 0.8,
            why_relevant: why,
            snippet: utf8_slice(&snippet_parts.join(" "), 400),
            metadata,
        })
    }

    pub fn normalize_trustpilot(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let name = get_str(item, "name").trim().to_string();
        let summary = get_str(item, "summary").trim().to_string();
        let body = [title.clone(), summary.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("TP{}", index + 1),
        };
        let title_out = if !title.is_empty() {
            title
        } else if !name.is_empty() {
            format!("{name} on Trustpilot")
        } else {
            format!("Trustpilot reviews {}", index + 1)
        };
        let mut metadata = JsonObject::new();
        metadata.insert("name".to_string(), json!(name));
        metadata.insert("trustScore".to_string(), item.get("trustScore").cloned().unwrap_or(Value::Null));
        metadata.insert("reviewCount".to_string(), item.get("reviewCount").cloned().unwrap_or(Value::Null));
        metadata.insert("aiSummary".to_string(), json!(summary));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: if name.is_empty() { None } else { Some(name) },
            container: Some("Trustpilot".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.6),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&summary, 400),
            metadata,
        })
    }

    pub fn normalize_amazon(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let name = get_str(item, "name").trim().to_string();
        let brand = get_str(item, "brand").trim().to_string();
        let top_comments = array_from(item.get("top_comments"));
        let comment_text = join_comment_excerpts(&top_comments, "excerpt", 3);
        let rating = item
            .get("product_rating")
            .filter(|v| !v.is_null())
            .or_else(|| item.get("rating"))
            .cloned();
        let ratings_total = item
            .get("product_rating_count")
            .filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0)
            .or_else(|| item.get("num_ratings").filter(|v| !v.is_null()))
            .map(|v| value_to_i64(Some(v), 0))
            .unwrap_or(0);
        let mut headline_parts = Vec::new();
        if let Some(r) = rating.as_ref().filter(|v| !v.is_null()) {
            headline_parts.push(format!("{}/5", value_str(Some(r))));
        }
        if ratings_total != 0 {
            headline_parts.push(format!("({} ratings)", ratings_total));
        }
        let headline = headline_parts.join(" ");
        let product_label = if !brand.is_empty() && !name.to_ascii_lowercase().starts_with(&brand.to_ascii_lowercase()) {
            format!("{brand} {name}").trim().to_string()
        } else if !name.is_empty() {
            name.clone()
        } else {
            brand.clone()
        };
        let title = [product_label.clone(), headline]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" - ");
        let body = [title.clone(), comment_text.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let id = match get_opt_str(item, "asin") {
            Some(value) => value,
            None => format!("AMZ{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("Amazon product {}", index + 1)
        } else {
            title
        };
        let mut engagement = engagement_map(item);
        if engagement.is_empty() {
            engagement.insert("ratings".to_string(), json!(ratings_total));
        }
        let mut metadata = JsonObject::new();
        metadata.insert("asin".to_string(), json!(get_str(item, "asin")));
        metadata.insert("name".to_string(), json!(name));
        metadata.insert("short_name".to_string(), json!(get_str(item, "short_name")));
        metadata.insert("brand".to_string(), json!(brand));
        metadata.insert("rating".to_string(), item.get("rating").cloned().unwrap_or(Value::Null));
        metadata.insert("num_ratings".to_string(), json!(value_to_i64(item.get("num_ratings"), 0)));
        metadata.insert("price".to_string(), item.get("price").cloned().unwrap_or(Value::Null));
        metadata.insert("currency".to_string(), json!(get_str(item, "currency")));
        metadata.insert("badge".to_string(), json!(get_str(item, "badge")));
        metadata.insert("sponsored".to_string(), json!(get_bool(item, "sponsored")));
        metadata.insert("top_comments".to_string(), Value::Array(top_comments));
        metadata.insert("product_rating".to_string(), item.get("product_rating").cloned().unwrap_or(Value::Null));
        metadata.insert("product_rating_count".to_string(), json!(ratings_total));
        metadata.insert(
            "star_distribution".to_string(),
            item.get("star_distribution").cloned().unwrap_or_else(|| json!({})),
        );
        metadata.insert("grounding_exempt".to_string(), json!(true));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: if brand.is_empty() { None } else { Some(brand) },
            container: Some("Amazon".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement,
            relevance_hint: relevance_hint(item, 0.6),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&comment_text, 400),
            metadata,
        })
    }

    pub fn normalize_polymarket(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let question = get_str(item, "question").trim().to_string();
        let mut engagement = JsonObject::new();
        let volume = item
            .get("volume1mo")
            .filter(|v| !v.is_null())
            .or_else(|| item.get("volume24hr").filter(|v| !v.is_null()))
            .cloned()
            .unwrap_or(json!(0));
        engagement.insert("volume".to_string(), volume);
        engagement.insert(
            "liquidity".to_string(),
            item.get("liquidity").cloned().unwrap_or(json!(0)),
        );
        let id = match get_opt_str(item, "event_id").or_else(|| get_opt_str(item, "id")) {
            Some(value) => value,
            None => format!("PM{}", index + 1),
        };
        let title_out = if !title.is_empty() {
            title.clone()
        } else if !question.is_empty() {
            question.clone()
        } else {
            format!("Polymarket event {}", index + 1)
        };
        let movement = get_str(item, "price_movement");
        let body = [title.clone(), question.clone(), movement.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let mut metadata = JsonObject::new();
        metadata.insert("event_id".to_string(), item.get("event_id").cloned().unwrap_or(Value::Null));
        metadata.insert("question".to_string(), json!(question));
        metadata.insert("end_date".to_string(), item.get("end_date").cloned().unwrap_or(Value::Null));
        metadata.insert(
            "outcome_prices".to_string(),
            item.get("outcome_prices").cloned().unwrap_or_else(|| json!([])),
        );
        metadata.insert(
            "outcomes_remaining".to_string(),
            item.get("outcomes_remaining").cloned().unwrap_or(Value::Null),
        );
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: None,
            container: Some("Polymarket".to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement,
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet: movement,
            metadata,
        })
    }

    pub fn normalize_github(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let snippet_text = get_str(item, "snippet").trim().to_string();
        let metadata = metadata_map(item);
        let top_comments = match metadata.get("top_comments") {
            Some(Value::Array(list)) => list.clone(),
            _ => Vec::new(),
        };
        let comment_text = join_comment_excerpts(&top_comments, "excerpt", 3);
        let body = [title.clone(), snippet_text.clone(), comment_text.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("GH{}", index + 1),
        };
        let title_out = if title.is_empty() {
            format!("GitHub item {}", index + 1)
        } else {
            title
        };
        let snippet = if !comment_text.is_empty() {
            comment_text
        } else {
            utf8_slice(&snippet_text, 400)
        };
        let mut out_meta = JsonObject::new();
        out_meta.insert("top_comments".to_string(), Value::Array(top_comments));
        out_meta.insert(
            "labels".to_string(),
            metadata.get("labels").cloned().unwrap_or_else(|| json!([])),
        );
        out_meta.insert(
            "state".to_string(),
            metadata.get("state").cloned().unwrap_or_else(|| json!("")),
        );
        out_meta.insert(
            "is_pr".to_string(),
            metadata.get("is_pr").cloned().unwrap_or_else(|| json!(false)),
        );
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url: get_str(item, "url"),
            author: Some(get_str(item, "author")),
            container: get_opt_str(item, "container"),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "high"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet,
            metadata: out_meta,
        })
    }

    pub fn normalize_grounding(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let title = get_str(item, "title").trim().to_string();
        let snippet = get_str(item, "snippet").trim().to_string();
        let url = get_str(item, "url").trim().to_string();
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("W{}", index + 1),
        };
        let domain = domain_from_url(&url);
        let title_out = if !title.is_empty() {
            title.clone()
        } else if let Some(dom) = domain.clone() {
            dom
        } else {
            format!("Web result {}", index + 1)
        };
        let body = [title.clone(), snippet.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let container = if !get_str(item, "source_domain").is_empty() {
            get_str(item, "source_domain")
        } else {
            domain.unwrap_or_default()
        };
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title: title_out,
            body,
            url,
            author: None,
            container: Some(container),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "low"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, 0.5),
            why_relevant: get_str(item, "why_relevant"),
            snippet,
            metadata: metadata_map(item),
        })
    }

    pub fn normalize_linkedin(
        source: &str,
        item: &Value,
        index: usize,
        from_date: &str,
        to_date: &str,
    ) -> SourceItem {
        let text = get_str(item, "text").trim().to_string();
        let author = get_str(item, "author").trim().to_string();
        let url = get_str(item, "url").trim().to_string();
        let is_article = get_bool(item, "is_article") || url.to_ascii_lowercase().contains("/pulse/");
        let kind = if is_article { "article" } else { "post" };
        let default_relevance = if is_article { 0.9 } else { 0.5 };
        let id = match get_opt_str(item, "id") {
            Some(value) => value,
            None => format!("LI{}", index + 1),
        };
        let title = if text.is_empty() {
            format!("LinkedIn {kind} {}", index + 1)
        } else {
            utf8_slice(&text, 140)
        };
        let mut metadata = JsonObject::new();
        metadata.insert("author_display".to_string(), json!(author));
        metadata.insert("is_article".to_string(), json!(is_article));
        build_item(ItemSeed {
            item_id: id,
            source: source.to_string(),
            title,
            body: text.clone(),
            url,
            author: if author.is_empty() { None } else { Some(author) },
            container: Some(if is_article { "LinkedIn Article" } else { "LinkedIn" }.to_string()),
            published_at: item_date(item),
            date_confidence: date_confidence_for(item, from_date, to_date, "medium"),
            engagement: engagement_map(item),
            relevance_hint: relevance_hint(item, default_relevance),
            why_relevant: get_str(item, "why_relevant"),
            snippet: utf8_slice(&text, 200),
            metadata,
        })
    }

    pub fn normalize_source_items(
        source: &str,
        items: &[Value],
        from_date: &str,
        to_date: &str,
        freshness_mode: &str,
    ) -> Result<Vec<SourceItem>, String> {
        let source_lower = source.to_ascii_lowercase();
        let normalized: Vec<SourceItem> = items
            .iter()
            .enumerate()
            .map(|(index, item)| match source_lower.as_str() {
                "reddit" => normalize_reddit(&source_lower, item, index, from_date, to_date),
                "x" | "xquik" => normalize_x(&source_lower, item, index, from_date, to_date),
                "youtube" => normalize_youtube(&source_lower, item, index, from_date, to_date),
                "tiktok" => normalize_shortform_video(&source_lower, item, index, from_date, to_date, "TK", "TikTok post"),
                "instagram" => normalize_shortform_video(&source_lower, item, index, from_date, to_date, "IG", "Instagram reel"),
                "hackernews" => normalize_hackernews(&source_lower, item, index, from_date, to_date),
                "stocktwits" => normalize_stocktwits(&source_lower, item, index, from_date, to_date),
                "dripstack" => normalize_dripstack(&source_lower, item, index, from_date, to_date),
                "bluesky" => normalize_microblog(&source_lower, item, index, from_date, to_date, "BS", "Bluesky post"),
                "truthsocial" => normalize_microblog(&source_lower, item, index, from_date, to_date, "TS", "Truth Social post"),
                "threads" => normalize_microblog(&source_lower, item, index, from_date, to_date, "TH", "Threads post"),
                "telegram" => normalize_microblog(&source_lower, item, index, from_date, to_date, "TG", "Telegram post"),
                "pinterest" => normalize_pinterest(&source_lower, item, index, from_date, to_date),
                "polymarket" => normalize_polymarket(&source_lower, item, index, from_date, to_date),
                "digg" => normalize_digg(&source_lower, item, index, from_date, to_date),
                "arxiv" => normalize_arxiv(&source_lower, item, index, from_date, to_date),
                "techmeme" => normalize_techmeme(&source_lower, item, index, from_date, to_date),
                "trustpilot" => normalize_trustpilot(&source_lower, item, index, from_date, to_date),
                "amazon" => normalize_amazon(&source_lower, item, index, from_date, to_date),
                "meta_ads" => normalize_meta_ads(&source_lower, item, index, from_date, to_date),
                "grounding" | "xiaohongshu" | "perplexity" => {
                    normalize_grounding(&source_lower, item, index, from_date, to_date)
                }
                "github" => normalize_github(&source_lower, item, index, from_date, to_date),
                "jobs" => normalize_jobs(&source_lower, item, index, from_date, to_date),
                "linkedin" => normalize_linkedin(&source_lower, item, index, from_date, to_date),
                _ => normalize_grounding(&source_lower, item, index, from_date, to_date),
            })
            .collect();
        let known = matches!(
            source_lower.as_str(),
            "reddit" | "x" | "xquik" | "youtube" | "tiktok" | "instagram" | "hackernews"
                | "stocktwits" | "dripstack" | "bluesky" | "truthsocial" | "threads"
                | "telegram" | "pinterest" | "polymarket" | "digg" | "arxiv" | "techmeme"
                | "trustpilot" | "amazon" | "meta_ads" | "grounding" | "xiaohongshu"
                | "perplexity" | "github" | "jobs" | "linkedin"
        );
        if !known {
            return Err(format!("Unsupported source: {source_lower}"));
        }
        if source_lower == "arxiv" || source_lower == "jobs" {
            return Ok(normalized);
        }
        let require_date = source_lower == "grounding";
        let filtered = filter_by_date_range(normalized.clone(), from_date, to_date, require_date);
        if !filtered.is_empty() {
            return Ok(filtered);
        }
        if source_lower == "youtube" && !normalized.is_empty() {
            let transcribed: Vec<SourceItem> = normalized
                .iter()
                .filter(|item| !item.snippet.trim().is_empty())
                .cloned()
                .collect();
            if !transcribed.is_empty() {
                if require_date {
                    let dated: Vec<SourceItem> = transcribed
                        .iter()
                        .filter(|item| item.published_at.is_some())
                        .cloned()
                        .collect();
                    return Ok(if dated.is_empty() { transcribed } else { dated });
                }
                return Ok(transcribed);
            }
        }
        if freshness_mode == "evergreen_ok" && source_lower == "youtube" {
            if require_date {
                return Ok(normalized
                    .into_iter()
                    .filter(|item| item.published_at.is_some())
                    .collect());
            }
            return Ok(normalized);
        }
        Ok(filtered)
    }
}

pub mod permission_preflight {
    use super::support::*;
    use super::*;

    pub const ENDPOINT_OVERRIDE_KEYS: &[&str] = &[
        "BSKY_SEARCH_HOST",
        "LAST30DAYS_SEARXNG_URL",
        "LAST30DAYS_YOUTUBE_SSH_HOST",
        "OPENAI_BASE_URL",
        "OPENROUTER_BASE_URL",
        "XAI_BASE_URL",
        "XIAOHONGSHU_API_BASE",
    ];

    pub const PROVIDER_CREDENTIALS: &[(&str, &str)] = &[
        ("google", "Google/Gemini API key"),
        ("openai", "OpenAI API key"),
        ("xai", "xAI API key"),
        ("openrouter", "OpenRouter API key"),
        ("perplexity", "Perplexity API key"),
        ("scrapecreators", "ScrapeCreators API key"),
        ("github", "GitHub token or gh auth"),
        ("x_bearer", "X API bearer token"),
    ];

    fn truthy(value: Option<&Value>) -> bool {
        truthy_config(value)
    }

    fn status(value: bool) -> &'static str {
        if value { "available" } else { "unavailable" }
    }

    fn write_key(write: &Value) -> (String, String) {
        (get_str(write, "kind"), get_str(write, "path"))
    }

    fn dedupe_writes(writes: Vec<Value>) -> Vec<Value> {
        let mut deduped = Vec::new();
        let mut seen = HashSet::new();
        for write in writes {
            let key = write_key(&write);
            if seen.insert(key) {
                deduped.push(write);
            }
        }
        deduped
    }

    pub fn build(
        config: &Value,
        diagnose: &Value,
        planned_save_dir: Option<&str>,
        report_on_save_dir: Option<&str>,
    ) -> Value {
        let browser = diagnose.get("browser_cookies").cloned().unwrap_or_else(|| json!({}));
        let browser_mode = {
            let mode = get_str(&browser, "mode");
            if mode.is_empty() { "off".to_string() } else { mode }
        };
        let browser_browsers = string_list(browser.get("browsers"));
        let browser_enabled = (browser_mode == "read" || browser_mode == "plan_only")
            && !browser_browsers.is_empty();
        let browser_status = if browser_enabled { "enabled_by_config" } else { "off" };
        let ignored_project_config = diagnose.get("ignored_project_config").cloned().unwrap_or(Value::Null);
        let config_source = {
            let source = get_str(diagnose, "config_source");
            if source.is_empty() { "env_only".to_string() } else { source }
        };
        let project_config_active = config_source.starts_with("project:");
        let project_status = if project_config_active {
            "trusted_active"
        } else if truthy(diagnose.get("ignored_project_config")) {
            "ignored_untrusted"
        } else {
            "not_active"
        };
        let mut local_writes: Vec<Value> = match planned_save_dir {
            Some(dir) if !dir.is_empty() => vec![json!({"kind": "report", "path": dir})],
            _ => array_from(diagnose.get("local_writes")),
        };
        local_writes = dedupe_writes(local_writes);
        let local_write_paths: HashSet<String> = local_writes
            .iter()
            .map(|write| get_str(write, "path"))
            .collect();
        let mut conditional_writes = Vec::new();
        if let Some(save_dir) = report_on_save_dir {
            if !save_dir.is_empty()
                && planned_save_dir.map(|v| v.is_empty()).unwrap_or(true)
                && !local_write_paths.contains(save_dir)
            {
                conditional_writes.push(json!({"kind": "report_on_save", "path": save_dir}));
            }
        }
        conditional_writes = dedupe_writes(conditional_writes);
        let providers = diagnose.get("providers").cloned().unwrap_or_else(|| json!({}));
        let credential_value = |label: &str, present: bool| {
            json!({"present": present, "label": label})
        };
        let mut credentials = serde_json::Map::new();
        for (name, label) in PROVIDER_CREDENTIALS {
            let present = match *name {
                "google" | "openai" | "xai" | "openrouter" | "perplexity" => truthy(providers.get(*name)),
                "scrapecreators" => truthy(diagnose.get("has_scrapecreators")),
                "github" => truthy(diagnose.get("has_github")),
                "x_bearer" => !get_str(config, "X_BEARER_TOKEN").trim().is_empty(),
                _ => false,
            };
            credentials.insert((*name).to_string(), credential_value(label, present));
        }
        let mut active_endpoint_overrides: Vec<String> = ENDPOINT_OVERRIDE_KEYS
            .iter()
            .filter(|key| truthy(config.get(**key)))
            .map(|key| (*key).to_string())
            .collect();
        active_endpoint_overrides.sort();
        let mut ignored_endpoint_overrides = string_list(diagnose.get("ignored_endpoint_overrides"));
        ignored_endpoint_overrides.sort();
        let mut external_commands = serde_json::Map::new();
        let mut command_entries: Vec<(String, bool)> = match diagnose.get("external_commands") {
            Some(Value::Object(map)) => map
                .iter()
                .map(|(name, value)| (name.clone(), truthy(Some(value))))
                .collect(),
            _ => Vec::new(),
        };
        command_entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, available) in command_entries {
            external_commands.insert(name, json!({"status": status(available)}));
        }
        let mut action_items = Vec::new();
        if truthy(diagnose.get("ignored_project_config")) {
            action_items.push("Project config was ignored; set LAST30DAYS_TRUST_PROJECT_CONFIG=1 to trust it.".to_string());
        }
        let templated_keys = templated_config_keys(config);
        if !templated_keys.is_empty() {
            action_items.push(format!(
                "Unsubstituted config template(s) count as unset: {}. Replace each with a real value or remove it.",
                format_names(&templated_keys)
            ));
        }
        let mut network = serde_json::Map::new();
        network.insert(
            "available_sources".to_string(),
            Value::Array(array_from(diagnose.get("available_sources"))),
        );
        network.insert("native_search".to_string(), json!(truthy(diagnose.get("native_search"))));
        network.insert(
            "endpoint_overrides".to_string(),
            Value::Array(active_endpoint_overrides.into_iter().map(Value::String).collect()),
        );
        network.insert(
            "ignored_endpoint_overrides".to_string(),
            Value::Array(ignored_endpoint_overrides.into_iter().map(Value::String).collect()),
        );
        let mut project = serde_json::Map::new();
        project.insert("status".to_string(), json!(project_status));
        project.insert("trusted".to_string(), json!(project_config_active));
        project.insert("ignored_path".to_string(), ignored_project_config);
        project.insert(
            "ignored_keys".to_string(),
            Value::Array(array_from(diagnose.get("ignored_project_config_keys"))),
        );
        let mut browser_obj = serde_json::Map::new();
        browser_obj.insert("status".to_string(), json!(browser_status));
        browser_obj.insert("mode".to_string(), json!(browser_mode));
        browser_obj.insert(
            "browsers".to_string(),
            Value::Array(browser_browsers.into_iter().map(Value::String).collect()),
        );
        browser_obj.insert("reads_values".to_string(), json!(false));
        let mut reads = serde_json::Map::new();
        reads.insert("config_source".to_string(), json!(config_source));
        reads.insert("project_config".to_string(), Value::Object(project));
        reads.insert("browser_cookies".to_string(), Value::Object(browser_obj));
        let mut out = serde_json::Map::new();
        out.insert(
            "status".to_string(),
            json!(if action_items.is_empty() { "ready" } else { "action_needed" }),
        );
        out.insert("safe".to_string(), json!(truthy(diagnose.get("safe"))));
        out.insert("local_reads".to_string(), Value::Object(reads));
        out.insert("local_writes".to_string(), Value::Array(local_writes));
        out.insert("conditional_writes".to_string(), Value::Array(conditional_writes));
        out.insert("external_commands".to_string(), Value::Object(external_commands));
        out.insert("credentials".to_string(), Value::Object(credentials));
        out.insert("network".to_string(), Value::Object(network));
        out.insert(
            "action_items".to_string(),
            Value::Array(action_items.into_iter().map(Value::String).collect()),
        );
        Value::Object(out)
    }

    pub fn format_names(names: &[String]) -> String {
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    }

    pub fn render_text(preflight: &Value) -> String {
        let mut lines: Vec<String> = vec!["last30days preflight".to_string()];
        if get_str(preflight, "status") == "ready" {
            lines.push("Status: Ready to research with safe defaults.".to_string());
        } else {
            lines.push("Status: Ready, with item(s) to review.".to_string());
        }
        let reads = preflight.get("local_reads").cloned().unwrap_or_else(|| json!({}));
        let project = reads.get("project_config").cloned().unwrap_or_else(|| json!({}));
        let browser = reads.get("browser_cookies").cloned().unwrap_or_else(|| json!({}));
        let writes = array_from(preflight.get("local_writes"));
        let conditional_writes = array_from(preflight.get("conditional_writes"));
        let commands = preflight.get("external_commands").cloned().unwrap_or_else(|| json!({}));
        let credentials = preflight.get("credentials").cloned().unwrap_or_else(|| json!({}));
        let network = preflight.get("network").cloned().unwrap_or_else(|| json!({}));
        lines.push(String::new());
        lines.push("Local reads:".to_string());
        let config_source = {
            let value = get_str(&reads, "config_source");
            if value.is_empty() { "env_only".to_string() } else { value }
        };
        lines.push(format!("- Config source: {config_source}"));
        let project_status = get_str(&project, "status");
        if project_status == "ignored_untrusted" {
            let ignored_keys = format_names(&string_list(project.get("ignored_keys")));
            lines.push(format!("- Project config: ignored untrusted file ({ignored_keys})"));
        } else if project_status == "trusted_active" {
            lines.push("- Project config: trusted and active".to_string());
        } else {
            lines.push("- Project config: not active".to_string());
        }
        if get_str(&browser, "status") == "enabled_by_config" {
            lines.push(format!(
                "- Browser cookies: enabled by config for {}; preflight did not read cookie values",
                format_names(&string_list(browser.get("browsers")))
            ));
        } else {
            lines.push("- Browser cookies: off; no browser stores will be read".to_string());
        }
        lines.push(String::new());
        lines.push("Local writes:".to_string());
        if writes.is_empty() {
            lines.push("- none planned".to_string());
        } else {
            for write in &writes {
                let kind = {
                    let value = get_str(write, "kind");
                    if value.is_empty() { "file".to_string() } else { value }
                };
                lines.push(format!("- {kind}: {}", get_str(write, "path")));
            }
        }
        for write in &conditional_writes {
            if get_str(write, "kind") == "report_on_save" {
                lines.push(format!("- Report (if saved): {}", get_str(write, "path")));
            } else {
                let kind = {
                    let value = get_str(write, "kind");
                    if value.is_empty() { "file".to_string() } else { value }
                };
                lines.push(format!("- {kind} (conditional): {}", get_str(write, "path")));
            }
        }
        let mut present_credentials = Vec::new();
        if let Value::Object(map) = &credentials {
            for (name, info) in map {
                if truthy(info.get("present")) {
                    let label = get_str(info, "label");
                    present_credentials.push(if label.is_empty() { name.clone() } else { label });
                }
            }
        }
        lines.push(String::new());
        lines.push("Credentials:".to_string());
        lines.push(format!("- Present: {}", format_names(&present_credentials)));
        lines.push("- Values are not printed or written by preflight".to_string());
        let mut unavailable_commands = Vec::new();
        if let Value::Object(map) = &commands {
            for (name, info) in map {
                if get_str(info, "status") == "unavailable" {
                    unavailable_commands.push(name.clone());
                }
            }
        }
        lines.push(String::new());
        if unavailable_commands.is_empty() {
            lines.push("Optional commands: available".to_string());
        } else {
            lines.push(format!(
                "Optional commands unavailable: {}",
                format_names(&unavailable_commands)
            ));
        }
        lines.push(String::new());
        lines.push("Network:".to_string());
        lines.push(format!(
            "- Available sources: {}",
            format_names(&string_list(network.get("available_sources")))
        ));
        let endpoint_overrides = string_list(network.get("endpoint_overrides"));
        if !endpoint_overrides.is_empty() {
            lines.push(format!(
                "- Endpoint overrides active: {}",
                format_names(&endpoint_overrides)
            ));
        }
        let ignored_overrides = string_list(network.get("ignored_endpoint_overrides"));
        if !ignored_overrides.is_empty() {
            lines.push(format!(
                "- Endpoint overrides ignored: {}",
                format_names(&ignored_overrides)
            ));
        }
        lines.push(String::new());
        let action_items = string_list(preflight.get("action_items"));
        if action_items.is_empty() {
            lines.push("Next: run research normally, or configure optional sources if you need more coverage.".to_string());
        } else {
            lines.push("Next:".to_string());
            for item in action_items {
                lines.push(format!("- {item}"));
            }
        }
        format!("{}\n", lines.join("\n"))
    }
}

pub mod pinterest {
    use super::query;
    use super::support::*;
    use super::*;

    pub const SCRAPECREATORS_BASE: &str = "https://api.scrapecreators.com/v1/pinterest";

    pub fn depth_config(depth: &str) -> i64 {
        match depth {
            "quick" => 10,
            "deep" => 40,
            _ => 20,
        }
    }

    pub fn extract_core_subject(topic: &str) -> String {
        let noise = query::viral_noise();
        query::extract_core_subject_with(topic, Some(&noise), None, false)
    }

    fn scrapecreators_headers(token: &str) -> Vec<(String, String)> {
        vec![
            ("x-api-key".to_string(), token.to_string()),
            ("User-Agent".to_string(), USER_AGENT.to_string()),
        ]
    }

    pub fn parse_items(raw_items: &[Value], core_topic: &str) -> Vec<Value> {
        let mut items = Vec::new();
        for raw in raw_items {
            if !raw.is_object() {
                continue;
            }
            let pin_id = match get_opt_str(raw, "id").or_else(|| get_opt_str(raw, "pin_id")) {
                Some(value) => value,
                None => get_str(raw, "pin_id"),
            };
            let description = if !get_str(raw, "description").is_empty() {
                get_str(raw, "description")
            } else {
                get_str(raw, "title")
            };
            let save_count = raw
                .get("save_count")
                .filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0)
                .or_else(|| raw.get("saves").filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0))
                .or_else(|| raw.get("repin_count").filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0))
                .cloned()
                .unwrap_or(json!(0));
            let comment_count = raw
                .get("comment_count")
                .filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0)
                .or_else(|| raw.get("comments").filter(|v| !v.is_null() && value_to_i64(Some(v), 0) != 0))
                .cloned()
                .unwrap_or(json!(0));
            let pinner = raw
                .get("pinner")
                .or_else(|| raw.get("creator"))
                .or_else(|| raw.get("user"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let author_name = match &pinner {
                Value::Object(_) => {
                    if !get_str(&pinner, "username").is_empty() {
                        get_str(&pinner, "username")
                    } else {
                        get_str(&pinner, "full_name")
                    }
                }
                Value::String(s) => s.clone(),
                _ => String::new(),
            };
            let mut url = if !get_str(raw, "link").is_empty() {
                get_str(raw, "link")
            } else {
                get_str(raw, "url")
            };
            if url.is_empty() && !pin_id.is_empty() {
                url = format!("https://www.pinterest.com/pin/{pin_id}/");
            }
            let board_name = match raw.get("board") {
                Some(Value::Object(board)) => get_str(&Value::Object(board.clone()), "name"),
                _ => String::new(),
            };
            let relevance = token_overlap_relevance(core_topic, &description);
            let why = if !description.is_empty() {
                format!("Pinterest: {}", utf8_slice(&description, 60))
            } else {
                format!("Pinterest: {core_topic}")
            };
            items.push(json!({
                "pin_id": pin_id,
                "description": description,
                "url": url,
                "author": author_name,
                "board": board_name,
                "engagement": {"saves": save_count, "comments": comment_count},
                "relevance": relevance,
                "why_relevant": why
            }));
        }
        items
    }

    pub fn parse_pinterest_response(response: &Value) -> Vec<Value> {
        array_from(response.get("items"))
    }

    pub fn search_pinterest(
        topic: &str,
        _from_date: &str,
        _to_date: &str,
        depth: &str,
        token: Option<&str>,
    ) -> Value {
        let Some(token) = token.filter(|value| !value.trim().is_empty()) else {
            return json!({"items": [], "error": "No SCRAPECREATORS_API_KEY configured"});
        };
        let count = depth_config(depth);
        let core_topic = extract_core_subject(topic);
        let url = format!("{SCRAPECREATORS_BASE}/search?{}", query_string(&[("query", &core_topic)]));
        let data = match http_get_json(&url, &scrapecreators_headers(token), 30, 2) {
            Ok(value) => value,
            Err(err) => {
                return json!({"items": [], "error": format!("HTTPError: {}", err.message)});
            }
        };
        let raw_items: Vec<Value> = {
            let mut found = Vec::new();
            for key in ["pins", "results", "data", "items"] {
                if let Some(Value::Array(list)) = data.get(key) {
                    if !list.is_empty() {
                        found = list.iter().take(count as usize).cloned().collect();
                        break;
                    }
                }
            }
            found
        };
        let mut items = parse_items(&raw_items, &core_topic);
        items.sort_by(|a, b| {
            let sa = a
                .get("engagement")
                .map(|e| get_i64(e, "saves"))
                .unwrap_or(0);
            let sb = b
                .get("engagement")
                .map(|e| get_i64(e, "saves"))
                .unwrap_or(0);
            sb.cmp(&sa)
        });
        json!({"items": items})
    }
}

pub mod parallel_mcp {
    use super::support::*;
    use super::*;

    pub const PARALLEL_MCP_URL: &str = "https://search.parallel.ai/mcp";
    pub const PROTOCOL_VERSION: &str = "2025-03-26";
    pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

    pub fn matching_response(payload: &[u8], request_id: Option<i64>) -> Result<Option<Value>, String> {
        let text = String::from_utf8_lossy(payload);
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        let messages: Vec<&Value> = match &value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for message in messages {
            if !message.is_object() || get_str(message, "jsonrpc") != "2.0" {
                return Err("Parallel MCP returned an invalid JSON-RPC response".to_string());
            }
            let id_matches = match (message.get("id"), request_id) {
                (Some(Value::Number(n)), Some(expected)) => n.as_i64() == Some(expected),
                (None, None) => true,
                _ => false,
            };
            if id_matches && (message.get("result").is_some() || message.get("error").is_some()) {
                return Ok(Some(message.clone()));
            }
        }
        Ok(None)
    }

    pub fn read_response(payload: &[u8], content_type: &str, request_id: Option<i64>) -> Result<Value, String> {
        if !content_type.to_ascii_lowercase().contains("text/event-stream") {
            if payload.len() > MAX_RESPONSE_BYTES {
                return Err("Parallel MCP response exceeded 4 MiB".to_string());
            }
            if request_id.is_none() && payload.is_empty() {
                return Ok(json!({}));
            }
            if let Some(result) = matching_response(payload, request_id)? {
                return Ok(result);
            }
        } else {
            let text = String::from_utf8_lossy(payload);
            let mut data: Vec<String> = Vec::new();
            let mut total = 0usize;
            for raw_line in text.lines() {
                let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
                total += line.len();
                if total > MAX_RESPONSE_BYTES {
                    return Err("Parallel MCP response exceeded 4 MiB".to_string());
                }
                if line.is_empty() && !data.is_empty() {
                    let joined = data.join("\n");
                    if let Some(result) = matching_response(joined.as_bytes(), request_id)? {
                        return Ok(result);
                    }
                    data.clear();
                } else if let Some(rest) = line.strip_prefix("data:") {
                    let value = rest.strip_prefix(' ').unwrap_or(rest);
                    data.push(value.to_string());
                }
            }
        }
        Err("Parallel MCP response is missing the requested JSON-RPC result".to_string())
    }

    fn curl_mcp(
        message: Option<&Value>,
        api_key: Option<&str>,
        session_id: Option<&str>,
    ) -> Result<(Value, Option<String>), String> {
        let mut command = std::process::Command::new("curl");
        command
            .arg("-sS")
            .arg("-D")
            .arg("-")
            .arg("--max-time")
            .arg("60");
        let method = if message.is_some() { "POST" } else { "DELETE" };
        command.arg("-X").arg(method);
        command.arg("-H").arg("Accept: application/json, text/event-stream");
        command.arg("-H").arg("Content-Type: application/json");
        command.arg("-H").arg(format!("User-Agent: {USER_AGENT}"));
        if let Some(key) = api_key.filter(|v| !v.trim().is_empty()) {
            command.arg("-H").arg(format!("Authorization: Bearer {key}"));
        }
        if let Some(session) = session_id.filter(|v| !v.trim().is_empty()) {
            command.arg("-H").arg(format!("Mcp-Session-Id: {session}"));
        }
        let is_initialize = message
            .map(|m| get_str(m, "method") == "initialize")
            .unwrap_or(false);
        if !is_initialize {
            command.arg("-H").arg(format!("MCP-Protocol-Version: {PROTOCOL_VERSION}"));
        }
        if let Some(msg) = message {
            let encoded = serde_json::to_string(msg).map_err(|err| err.to_string())?;
            command.arg("-d").arg(encoded);
        }
        command.arg(PARALLEL_MCP_URL);
        let output = command.output().map_err(|err| err.to_string())?;
        let raw = String::from_utf8_lossy(&output.stdout).to_string();
        let (header_part, body_part) = match raw.find("\r\n\r\n") {
            Some(index) => (&raw[..index], &raw[index + 4..]),
            None => match raw.find("\n\n") {
                Some(index) => (&raw[..index], &raw[index + 2..]),
                None => ("", raw.as_str()),
            },
        };
        let mut content_type = String::new();
        let mut new_session = session_id.map(str::to_string);
        for line in header_part.lines() {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("content-type:") {
                content_type = line[13..].trim().to_string();
            }
            if lower.starts_with("mcp-session-id:") {
                new_session = Some(line[15..].trim().to_string());
            }
        }
        if message.is_none() {
            return Ok((json!({}), new_session));
        }
        let request_id = message.and_then(|m| m.get("id")).and_then(|v| v.as_i64());
        let result = read_response(body_part.as_bytes(), &content_type, request_id)?;
        Ok((result, new_session))
    }

    pub fn result_of(response: &Value) -> Result<Value, String> {
        if let Some(error) = response.get("error").filter(|v| !v.is_null()) {
            let detail = if error.is_object() {
                get_str(error, "message")
            } else {
                value_str(Some(error))
            };
            return Err(format!("Parallel MCP error: {detail}"));
        }
        match response.get("result") {
            Some(Value::Object(map)) => Ok(Value::Object(map.clone())),
            _ => Err("Parallel MCP response is missing its result".to_string()),
        }
    }

    pub fn search_rows(tool_result: &Value) -> Result<Vec<Value>, String> {
        let mut payloads: Vec<Value> = vec![
            tool_result
                .get("structuredContent")
                .cloned()
                .unwrap_or(Value::Null),
        ];
        for content in array_from(tool_result.get("content")) {
            if get_str(&content, "type") != "text" {
                continue;
            }
            if let Ok(parsed) = serde_json::from_str::<Value>(&get_str(&content, "text")) {
                payloads.push(parsed);
            }
        }
        for candidates in payloads {
            let mut candidates_value = candidates;
            if candidates_value.is_object()
                && candidates_value.get("data").is_some()
                && candidates_value.get("results").is_none()
            {
                candidates_value = candidates_value.get("data").cloned().unwrap_or(Value::Null);
            }
            if candidates_value.is_object() {
                candidates_value = candidates_value
                    .get("results")
                    .cloned()
                    .unwrap_or(Value::Null);
            }
            if let Value::Array(rows) = candidates_value {
                return Ok(rows.into_iter().filter(|row| row.is_object()).collect());
            }
        }
        Err("Parallel MCP web_search returned no results array".to_string())
    }

    pub fn request(
        message: Option<&Value>,
        api_key: Option<&str>,
        session_id: Option<&str>,
    ) -> Result<(Value, Option<String>), String> {
        curl_mcp(message, api_key, session_id)
    }

    pub fn search(
        query: &str,
        date_range: (&str, &str),
        api_key: Option<&str>,
        count: usize,
    ) -> Result<(Vec<Value>, Value), String> {
        let init = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "last30days-skill", "version": "3"}
            }
        });
        let (initialized, session_id) = request(Some(&init), api_key, None)?;
        let initialized_result = result_of(&initialized)?;
        if get_str(&initialized_result, "protocolVersion") != PROTOCOL_VERSION {
            return Err("Parallel MCP negotiated an unsupported protocol version".to_string());
        }
        let notification = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        });
        let _ = request(Some(&notification), api_key, session_id.as_deref());
        let mut request_id = 2i64;
        let mut params = json!({});
        let mut seen_cursors: HashSet<String> = HashSet::new();
        loop {
            let tools_request = json!({
                "jsonrpc": "2.0",
                "id": request_id,
                "method": "tools/list",
                "params": params
            });
            let (tools_response, _) = request(Some(&tools_request), api_key, session_id.as_deref())?;
            request_id += 1;
            let page = result_of(&tools_response)?;
            let tools = array_from(page.get("tools"));
            if tools.iter().any(|tool| get_str(tool, "name") == "web_search") {
                break;
            }
            let cursor = get_str(&page, "nextCursor");
            if cursor.is_empty() || seen_cursors.contains(&cursor) || seen_cursors.len() >= 20 {
                return Err("Parallel MCP did not advertise web_search".to_string());
            }
            seen_cursors.insert(cursor.clone());
            params = json!({"cursor": cursor});
        }
        let objective = format!(
            "Find useful public web evidence about {query} from {} through {}.",
            date_range.0, date_range.1
        );
        let call_request = json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": "tools/call",
            "params": {
                "name": "web_search",
                "arguments": {"objective": objective, "search_queries": [query]}
            }
        });
        let called = request(Some(&call_request), api_key, session_id.as_deref());
        let cleanup_session = session_id.clone();
        if let Some(session) = cleanup_session.as_deref() {
            let _ = request(None, api_key, Some(session));
        }
        let (called_response, _) = called?;
        let tool_result = result_of(&called_response)?;
        if get_bool(&tool_result, "isError") {
            return Err("Parallel MCP web_search reported an error".to_string());
        }
        let mut items = Vec::new();
        for row in search_rows(&tool_result)? {
            if items.len() >= count {
                break;
            }
            let url = get_str(&row, "url");
            let parsed = match url::Url::parse(&url) {
                Ok(parsed) => parsed,
                Err(_) => continue,
            };
            let scheme = parsed.scheme();
            if scheme != "http" && scheme != "https" {
                continue;
            }
            let Some(netloc) = parsed.host_str().map(str::to_string) else {
                continue;
            };
            if netloc.is_empty() {
                continue;
            }
            let raw_date = row.get("publish_date").and_then(Value::as_str).unwrap_or("");
            let short_date = if raw_date.len() >= 10 { &raw_date[..10] } else { raw_date };
            let pub_date = match normalize_date_string(short_date) {
                Some(date) => date,
                None => continue,
            };
            if pub_date.as_str() < date_range.0 || pub_date.as_str() > date_range.1 {
                continue;
            }
            let excerpt_text = match row.get("excerpts") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(values)) => values
                    .iter()
                    .filter(|v| truthy_config(Some(v)))
                    .map(|v| value_str(Some(v)))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            let title = {
                let value = get_str(&row, "title");
                if value.is_empty() { netloc.clone() } else { value }
            };
            items.push(json!({
                "id": format!("WPM{}", items.len() + 1),
                "title": title,
                "url": url,
                "source_domain": netloc.trim().to_ascii_lowercase(),
                "snippet": utf8_slice(&excerpt_text, 500),
                "date": pub_date,
                "relevance": 0.8,
                "why_relevant": "Parallel Search MCP result"
            }));
        }
        let artifact = json!({
            "label": "parallel-mcp",
            "webSearchQueries": [query],
            "resultCount": items.len()
        });
        Ok((items, artifact))
    }
}

pub mod providers {
    use super::schema::{ProviderRuntime, SubQuery};
    use super::support::*;
    use super::*;

    pub const GEMINI_FLASH_LITE: &str = "gemini-3.1-flash-lite";
    pub const GEMINI_PRO: &str = "gemini-3.1-pro-preview";
    pub const OPENAI_DEFAULT: &str = "gpt-5.4-nano";
    pub const XAI_DEFAULT: &str = "grok-4-1-fast";
    pub const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}";
    pub const OPENAI_RESPONSES_URL: &str = "https://api.openai.com/v1/responses";
    pub const XAI_RESPONSES_URL: &str = "https://api.x.ai/v1/responses";
    pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
    pub const OPENROUTER_DEFAULT: &str = "google/gemini-3.1-flash-lite-preview";

    pub fn endpoint_path(default_url: &str) -> Option<&'static str> {
        match default_url {
            OPENAI_RESPONSES_URL | XAI_RESPONSES_URL => Some("/responses"),
            OPENROUTER_URL => Some("/chat/completions"),
            _ => None,
        }
    }

    pub fn resolve_endpoint_with_env(
        env_var: &str,
        default_url: &str,
        override_value: Option<&str>,
    ) -> String {
        let override_text = override_value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| std::env::var(env_var).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()));
        let Some(mut value) = override_text else {
            return default_url.to_string();
        };
        value = value.trim_end_matches('/').to_string();
        let Some(path) = endpoint_path(default_url) else {
            return value;
        };
        if value.ends_with(path) {
            value
        } else {
            format!("{value}{path}")
        }
    }

    pub fn resolve_endpoint(env_var: &str, default_url: &str) -> String {
        resolve_endpoint_with_env(env_var, default_url, None)
    }

    pub trait ReasoningClient {
        fn name(&self) -> &'static str;
        fn generate_text(
            &self,
            model: &str,
            prompt: &str,
            tools: Option<&Value>,
            response_mime_type: Option<&str>,
        ) -> Result<String, String>;

        fn generate_json(
            &self,
            model: &str,
            prompt: &str,
            tools: Option<&Value>,
        ) -> Result<Value, String> {
            let text = self.generate_text(model, prompt, tools, Some("application/json"))?;
            extract_json(&text)
        }
    }

    pub struct GeminiClient {
        pub api_key: String,
    }

    impl GeminiClient {
        pub fn new(api_key: impl Into<String>) -> Self {
            Self { api_key: api_key.into() }
        }

        pub fn generate_content(
            &self,
            model: &str,
            prompt: &str,
            tools: Option<&Value>,
            response_mime_type: Option<&str>,
        ) -> Result<Value, String> {
            let mut generation_config = serde_json::Map::new();
            generation_config.insert("temperature".to_string(), json!(0));
            if let Some(mime) = response_mime_type {
                generation_config.insert("responseMimeType".to_string(), json!(mime));
            }
            let mut body = serde_json::Map::new();
            body.insert(
                "contents".to_string(),
                json!([{"parts": [{"text": prompt}]}]),
            );
            body.insert(
                "generationConfig".to_string(),
                Value::Object(generation_config),
            );
            if let Some(tool_list) = tools {
                body.insert("tools".to_string(), tool_list.clone());
            }
            let url = GEMINI_URL
                .replace("{model}", model)
                .replace("{api_key}", &self.api_key);
            let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
            http_post_json(&url, &Value::Object(body), &headers, 90, 1)
                .map_err(|err| err.message)
        }
    }

    impl ReasoningClient for GeminiClient {
        fn name(&self) -> &'static str {
            "gemini"
        }

        fn generate_text(
            &self,
            model: &str,
            prompt: &str,
            tools: Option<&Value>,
            response_mime_type: Option<&str>,
        ) -> Result<String, String> {
            let payload = self.generate_content(model, prompt, tools, response_mime_type)?;
            Ok(extract_gemini_text(&payload))
        }
    }

    pub struct OpenAIClient {
        pub token: String,
    }

    impl OpenAIClient {
        pub fn new(token: impl Into<String>) -> Self {
            Self { token: token.into() }
        }
    }

    impl ReasoningClient for OpenAIClient {
        fn name(&self) -> &'static str {
            "openai"
        }

        fn generate_text(
            &self,
            model: &str,
            prompt: &str,
            _tools: Option<&Value>,
            _response_mime_type: Option<&str>,
        ) -> Result<String, String> {
            let payload = json!({
                "model": model,
                "store": false,
                "input": prompt,
                "temperature": 0
            });
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {}", self.token)),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let response = http_post_json(
                &resolve_endpoint("OPENAI_BASE_URL", OPENAI_RESPONSES_URL),
                &payload,
                &headers,
                90,
                1,
            )
            .map_err(|err| err.message)?;
            Ok(extract_openai_text(&response))
        }
    }

    pub struct XAIClient {
        pub api_key: String,
    }

    impl XAIClient {
        pub fn new(api_key: impl Into<String>) -> Self {
            Self { api_key: api_key.into() }
        }
    }

    impl ReasoningClient for XAIClient {
        fn name(&self) -> &'static str {
            "xai"
        }

        fn generate_text(
            &self,
            model: &str,
            prompt: &str,
            _tools: Option<&Value>,
            _response_mime_type: Option<&str>,
        ) -> Result<String, String> {
            let payload = json!({
                "model": model,
                "input": [{"role": "user", "content": prompt}]
            });
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {}", self.api_key)),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let response = http_post_json(
                &resolve_endpoint("XAI_BASE_URL", XAI_RESPONSES_URL),
                &payload,
                &headers,
                90,
                1,
            )
            .map_err(|err| err.message)?;
            Ok(extract_openai_text(&response))
        }
    }

    pub struct OpenRouterClient {
        pub api_key: String,
    }

    impl OpenRouterClient {
        pub fn new(api_key: impl Into<String>) -> Self {
            Self { api_key: api_key.into() }
        }
    }

    impl ReasoningClient for OpenRouterClient {
        fn name(&self) -> &'static str {
            "openrouter"
        }

        fn generate_text(
            &self,
            model: &str,
            prompt: &str,
            _tools: Option<&Value>,
            _response_mime_type: Option<&str>,
        ) -> Result<String, String> {
            let payload = json!({
                "model": model,
                "messages": [{"role": "user", "content": prompt}],
                "temperature": 0
            });
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {}", self.api_key)),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let response = http_post_json(
                &resolve_endpoint("OPENROUTER_BASE_URL", OPENROUTER_URL),
                &payload,
                &headers,
                90,
                1,
            )
            .map_err(|err| err.message)?;
            Ok(extract_openai_text(&response))
        }
    }

    fn model_defaults(provider_name: &str) -> (&'static str, &'static str) {
        match provider_name {
            "gemini" => (GEMINI_FLASH_LITE, GEMINI_FLASH_LITE),
            "openai" => (OPENAI_DEFAULT, OPENAI_DEFAULT),
            "xai" => (XAI_DEFAULT, XAI_DEFAULT),
            "openrouter" => (OPENROUTER_DEFAULT, OPENROUTER_DEFAULT),
            _ => (GEMINI_FLASH_LITE, GEMINI_FLASH_LITE),
        }
    }

    pub fn require_gemini_31(model: &str, role: &str) -> Result<(), String> {
        if model.starts_with("gemini-3.1-") {
            Ok(())
        } else {
            Err(format!("{role} must use a Gemini 3.1 model. Got: {model}"))
        }
    }

    pub fn resolve_model_pins(
        config: &Value,
        depth: &str,
        provider_name: &str,
    ) -> Result<(String, String), String> {
        let (default_planner, mut default_rerank) = model_defaults(provider_name);
        if depth == "deep" && provider_name == "gemini" {
            default_rerank = GEMINI_PRO;
        }
        let planner_override = config_str(config, "LAST30DAYS_PLANNER_MODEL");
        let rerank_override = config_str(config, "LAST30DAYS_RERANK_MODEL");
        let planner_model = if planner_override.is_empty() {
            default_planner.to_string()
        } else {
            planner_override
        };
        let rerank_model = if rerank_override.is_empty() {
            default_rerank.to_string()
        } else {
            rerank_override
        };
        if provider_name == "gemini" {
            require_gemini_31(&planner_model, "planner")?;
            require_gemini_31(&rerank_model, "rerank")?;
        }
        Ok((planner_model, rerank_model))
    }

    pub fn mock_runtime(config: &Value, depth: &str) -> Result<ProviderRuntime, String> {
        let mut provider_name = config_str(config, "LAST30DAYS_REASONING_PROVIDER")
            .trim()
            .to_ascii_lowercase();
        if provider_name.is_empty() {
            provider_name = "gemini".to_string();
        }
        if provider_name == "auto" {
            provider_name = "gemini".to_string();
        }
        if !matches!(provider_name.as_str(), "gemini" | "openai" | "xai" | "openrouter") {
            return Err(format!("Unsupported reasoning provider: {provider_name}"));
        }
        let (planner_model, rerank_model) = resolve_model_pins(config, depth, &provider_name)?;
        Ok(ProviderRuntime {
            reasoning_provider: provider_name,
            planner_model,
            rerank_model,
            x_search_backend: get_x_source(config, false),
        })
    }

    pub fn resolve_runtime(
        config: &Value,
        depth: &str,
    ) -> Result<(ProviderRuntime, Option<Box<dyn ReasoningClient>>), String> {
        let mut provider_name = config_str(config, "LAST30DAYS_REASONING_PROVIDER")
            .trim()
            .to_ascii_lowercase();
        if provider_name.is_empty() {
            provider_name = "auto".to_string();
        }
        let google_key = {
            let key = config_str(config, "GOOGLE_API_KEY");
            if !key.is_empty() {
                key
            } else {
                let gemini = config_str(config, "GEMINI_API_KEY");
                if !gemini.is_empty() {
                    gemini
                } else {
                    config_str(config, "GOOGLE_GENAI_API_KEY")
                }
            }
        };
        let openai_token = config_str(config, "OPENAI_API_KEY");
        let xai_key = config_str(config, "XAI_API_KEY");
        let auth_ok = config_str(config, "OPENAI_AUTH_STATUS") == "ok";
        if provider_name == "auto" {
            if !google_key.is_empty() {
                provider_name = "gemini".to_string();
            } else if !openai_token.is_empty() && auth_ok {
                provider_name = "openai".to_string();
            } else if !xai_key.is_empty() {
                provider_name = "xai".to_string();
            } else if !config_str(config, "OPENROUTER_API_KEY").is_empty() {
                provider_name = "openrouter".to_string();
            } else {
                return Ok((
                    ProviderRuntime {
                        reasoning_provider: "local".to_string(),
                        planner_model: "deterministic".to_string(),
                        rerank_model: "local-score".to_string(),
                        x_search_backend: get_x_source(config, false),
                    },
                    None,
                ));
            }
        }
        let (planner_model, rerank_model) = resolve_model_pins(config, depth, &provider_name)?;
        let x_backend = get_x_source(config, false);
        let runtime = ProviderRuntime {
            reasoning_provider: provider_name.clone(),
            planner_model,
            rerank_model,
            x_search_backend: x_backend,
        };
        match provider_name.as_str() {
            "gemini" => {
                if google_key.is_empty() {
                    return Err("Gemini selected but no Google API key is configured.".to_string());
                }
                Ok((runtime, Some(Box::new(GeminiClient::new(google_key)))))
            }
            "openai" => {
                if openai_token.is_empty() || !auth_ok {
                    return Err("OpenAI selected but no valid OpenAI auth is configured.".to_string());
                }
                Ok((runtime, Some(Box::new(OpenAIClient::new(openai_token)))))
            }
            "xai" => {
                if xai_key.is_empty() {
                    return Err("xAI selected but XAI_API_KEY is not configured.".to_string());
                }
                Ok((runtime, Some(Box::new(XAIClient::new(xai_key)))))
            }
            "openrouter" => {
                let openrouter_key = config_str(config, "OPENROUTER_API_KEY");
                if openrouter_key.is_empty() {
                    return Err("OpenRouter selected but OPENROUTER_API_KEY is not configured.".to_string());
                }
                Ok((runtime, Some(Box::new(OpenRouterClient::new(openrouter_key)))))
            }
            other => Err(format!("Unsupported reasoning provider: {other}")),
        }
    }

    pub fn extract_json(text: &str) -> Result<Value, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Expected JSON response, got empty text".to_string());
        }
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            return Ok(value);
        }
        if let Ok(re) = Regex::new(r"(?s)\{.*\}") {
            if let Some(matched) = re.find(trimmed) {
                return serde_json::from_str::<Value>(matched.as_str()).map_err(|err| err.to_string());
            }
        }
        Err("Expected JSON response".to_string())
    }

    pub fn extract_gemini_text(payload: &Value) -> String {
        for candidate in array_from(payload.get("candidates")) {
            let content = candidate.get("content").cloned().unwrap_or_else(|| json!({}));
            for part in array_from(content.get("parts")) {
                let text = get_str(&part, "text");
                if !text.is_empty() {
                    return text;
                }
            }
        }
        String::new()
    }

    pub fn extract_openai_text(payload: &Value) -> String {
        if let Some(Value::String(text)) = payload.get("output_text") {
            return text.clone();
        }
        let output = payload
            .get("output")
            .filter(|v| !v.is_null())
            .or_else(|| payload.get("choices"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        for item in array_from(Some(&output)) {
            if let Some(text) = item.as_str() {
                return text.to_string();
            }
            if item.is_object() {
                if let Some(Value::String(text)) = item.get("text") {
                    return text.clone();
                }
                let content = item.get("content").cloned().unwrap_or_else(|| json!([]));
                if let Some(parts) = content.as_array() {
                    for part in parts {
                        if let Some(Value::String(text)) = part.get("text") {
                            return text.clone();
                        }
                    }
                }
                if let Some(Value::String(text)) = item.get("message").and_then(|m| m.get("content")) {
                    return text.clone();
                }
            }
        }
        String::new()
    }

    pub fn _placeholder_subquery(_sq: &SubQuery) {}
}

pub mod prescriptions {
    use super::support::*;
    use super::*;

    pub const ENGINE_CLI: &str = "python3 skills/last30days/scripts/last30days.py";
    pub const SETUP_BROWSER_COOKIES_CLI: &str = "python3 skills/last30days/scripts/last30days.py setup --allow-browser-cookies";
    pub const SETUP_GITHUB_CLI: &str = "python3 skills/last30days/scripts/last30days.py setup --github";
    pub const GENERIC_FIX_NL: &str = "see CONFIGURATION.md for setup options for this source";

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct Prescription {
        pub source: String,
        pub failure: String,
        pub cause: String,
        pub fix_nl: String,
        pub fix_cli: String,
        pub alt_cli: Vec<String>,
        pub anchor: String,
    }

    #[derive(Debug, Clone, Default)]
    pub struct DependencyProbe {
        pub name: String,
        pub status: String,
        pub ok: bool,
        pub off_path: bool,
        pub detail: Option<String>,
        pub prescription: Option<String>,
    }

    fn rx(source: &str, failure: &str, cause: &str, fix_nl: &str, fix_cli: &str, alt_cli: &[&str], anchor: &str) -> Prescription {
        Prescription {
            source: source.to_string(),
            failure: failure.to_string(),
            cause: cause.to_string(),
            fix_nl: fix_nl.to_string(),
            fix_cli: fix_cli.to_string(),
            alt_cli: alt_cli.iter().map(|s| (*s).to_string()).collect(),
            anchor: anchor.to_string(),
        }
    }

    pub fn registry() -> Vec<Prescription> {
        vec![
            rx(
                "x", "cookies_missing",
                "X browser cookies (AUTH_TOKEN/CT0) are not configured",
                "log into x.com in your browser and re-run (cookies detected automatically), or add XAI_API_KEY to your .env (get key at api.x.ai), or add XQUIK_API_KEY to your .env (get key at xquik.com)",
                SETUP_BROWSER_COOKIES_CLI, &[], "api-keys-env",
            ),
            rx(
                "x", "cookies_expired",
                "X errored this run: cookies are configured but likely expired or revoked",
                "log into x.com in your browser, then re-run",
                SETUP_BROWSER_COOKIES_CLI, &[], "api-keys-env",
            ),
            rx(
                "x", "grok_cli_missing",
                "the Grok CLI is not installed, so the keyless X path is unavailable",
                "install the Grok CLI (curl -fsSL https://x.ai/cli/install.sh | bash) and sign in with `grok login` to search X without any X credential",
                "npm install -g @xai-official/grok", &[], "api-keys-env",
            ),
            rx(
                "x", "grok_not_authenticated",
                "the Grok CLI is installed but not signed in",
                "sign in to Grok once; no X account or API key is needed after that",
                "grok login", &[], "api-keys-env",
            ),
            rx(
                "x", "bearer_missing",
                "no official X path is configured (X connector, X_BEARER_TOKEN, or XAI_API_KEY)",
                "add the X for Grok Bot plugin and connect X in Grok Bot settings (full 30-day coverage), or set X_BEARER_TOKEN from the X developer console (about a week of search coverage; refresh when it expires), or set XAI_API_KEY from console.x.ai",
                "X_BEARER_TOKEN=<your-x-api-bearer-token>", &[], "grok-bot",
            ),
            rx(
                "x", "bearer_invalid",
                "the X API rejected X_BEARER_TOKEN (401/403)",
                "set a valid X_BEARER_TOKEN from the X developer console (about a week of search coverage; refresh when it expires), or add the X for Grok Bot plugin and connect X in Grok Bot settings (full 30-day coverage)",
                "X_BEARER_TOKEN=<your-x-api-bearer-token>", &[], "grok-bot",
            ),
            rx(
                "x", "payment_required",
                "X API credits are exhausted (HTTP 402)",
                "top up X API credits in the X developer console, or connect X in Grok Bot settings (full 30-day coverage)",
                "X_BEARER_TOKEN=<bearer-from-a-project-with-credits>", &[], "grok-bot",
            ),
            rx(
                "x", "connector_missing",
                "the X connector lane was declared but no connector result was passed to the engine",
                "add the X for Grok Bot plugin and connect X in Grok Bot settings (full 30-day coverage) and pass the connector's posts with --x-posts, or set X_BEARER_TOKEN from the X developer console (about a week of search coverage; refresh when it expires)",
                &format!("{ENGINE_CLI} \"<topic>\" --x-posts <path-to-x-posts.json>"), &[], "grok-bot",
            ),
            rx(
                "scrapecreators", "key_missing",
                "SCRAPECREATORS_API_KEY is not set",
                "ask the agent to run setup with the GitHub device flow (free 10,000-call signup; the key is persisted automatically)",
                SETUP_GITHUB_CLI, &[], "api-keys-env",
            ),
            rx(
                "bluesky", "app_password_missing",
                "BSKY_HANDLE and/or BSKY_APP_PASSWORD are not set",
                "generate an app password at bsky.app/settings/app-passwords and add BSKY_HANDLE plus BSKY_APP_PASSWORD to ~/.config/last30days/.env",
                "BSKY_HANDLE=<your-handle> BSKY_APP_PASSWORD=<xxxx-xxxx-xxxx-xxxx>", &[], "bluesky-app-password-format-and-search-host",
            ),
            rx(
                "youtube", "transcription_key_missing",
                "no transcription provider key for the caption-free transcript backstop (GROQ_API_KEY or OPENAI_API_KEY)",
                "add a free Groq key from console.groq.com to ~/.config/last30days/.env so caption-free videos still get transcripts (OPENAI_API_KEY also works as the paid backstop)",
                "GROQ_API_KEY=<your-groq-key>", &[], "api-keys-env",
            ),
            rx(
                "digg", "pp_cli_missing",
                "digg-pp-cli is not installed",
                "install the Digg CLI through the Printing Press library, then re-run setup so the source activates",
                "pipx install digg-pp-cli", &[], "first-run-onboarding",
            ),
            rx(
                "digg", "pp_cli_broken",
                "digg-pp-cli resolves on PATH but won't execute (broken or hanging binary left behind by a bad install)",
                "reinstall the Digg CLI (re-run the Printing Press install) so the binary actually executes; it is installed but not serving",
                "pipx install digg-pp-cli", &[], "first-run-onboarding",
            ),
            rx(
                "digg", "pp_cli_off_path",
                "digg-pp-cli is installed but its directory is not on the agent-subprocess PATH",
                "add the install directory (default ~/.local/bin) to the PATH the agent subprocess uses; the engine gate only activates the source when the binary resolves on PATH",
                "export PATH=\"$HOME/.local/bin:$PATH\"", &[], "first-run-onboarding",
            ),
            rx(
                "youtube", "ytdlp_missing",
                "yt-dlp is not installed on the agent-subprocess PATH",
                "install yt-dlp to enable the free local YouTube lane",
                "brew install yt-dlp", &["scoop install yt-dlp", "pip install -U yt-dlp"], "",
            ),
            rx(
                "youtube", "ytdlp_stale",
                "yt-dlp is installed but stale: YouTube's caption format changes frequently and old binaries silently fail every transcript",
                "update yt-dlp via your package manager",
                "brew upgrade yt-dlp", &["scoop update yt-dlp", "pip install -U yt-dlp"], "",
            ),
            rx(
                "youtube", "ytdlp_broken",
                "yt-dlp resolves on PATH but won't execute (the stale-shim class: a wrapper left behind by an interpreter upgrade)",
                "reinstall yt-dlp so the binary actually executes; a plain install reads as a no-op because the broken shim is still present",
                "brew reinstall yt-dlp", &["pipx reinstall yt-dlp"], "",
            ),
            rx(
                "truthsocial", "token_missing",
                "TRUTHSOCIAL_TOKEN is not set",
                "log into truthsocial.com in your browser and let setup read the session cookie, or copy the bearer token from your browser's dev tools into ~/.config/last30days/.env",
                SETUP_BROWSER_COOKIES_CLI, &[], "api-keys-env",
            ),
            rx(
                "xiaohongshu", "service_unreachable",
                "Xiaohongshu browser-session service is unreachable or not logged in; last30days auto-probes http://localhost:18060 and http://host.docker.internal:18060 unless XIAOHONGSHU_API_BASE is set",
                "start a local x-mcp browser plugin or xpzouying/xiaohongshu-mcp service that can see your logged-in Xiaohongshu browser session; set XIAOHONGSHU_API_BASE only when it runs on a custom host/port",
                "XIAOHONGSHU_API_BASE=http://your-host:18060  # only for a custom host; leave unset to auto-probe localhost and host.docker.internal", &[], "api-keys-env",
            ),
        ]
    }

    pub fn lookup(source: &str, failure: &str) -> Option<Prescription> {
        registry()
            .into_iter()
            .find(|entry| entry.source == source && entry.failure == failure)
    }

    pub fn official_x_failure(failure: &str) -> Option<&'static str> {
        match failure {
            "cookies_missing" => Some("bearer_missing"),
            "cookies_expired" => Some("bearer_invalid"),
            "grok_cli_missing" => Some("bearer_missing"),
            "grok_not_authenticated" => Some("bearer_missing"),
            _ => None,
        }
    }

    pub fn for_x(config: &Value, failure: &str) -> Prescription {
        let resolved = if x_policy_official_only(config) {
            official_x_failure(failure).unwrap_or(failure)
        } else {
            failure
        };
        get("x", resolved)
    }

    pub fn get(source: &str, failure: &str) -> Prescription {
        lookup(source, failure).unwrap_or_else(|| Prescription {
            source: source.to_string(),
            failure: failure.to_string(),
            cause: format!("{source}: {}", failure.replace('_', " ")),
            fix_nl: GENERIC_FIX_NL.to_string(),
            fix_cli: format!("{ENGINE_CLI} setup"),
            alt_cli: Vec::new(),
            anchor: String::new(),
        })
    }

    pub fn dependency_failure(probe: &DependencyProbe) -> Option<(&'static str, &'static str)> {
        if probe.name == "yt-dlp" {
            if probe.status == "missing" {
                return Some(("youtube", "ytdlp_missing"));
            }
            return Some(("youtube", "ytdlp_broken"));
        }
        if probe.name == "digg-pp-cli" {
            if probe.status == "missing" {
                if probe.off_path {
                    return Some(("digg", "pp_cli_off_path"));
                }
                return Some(("digg", "pp_cli_missing"));
            }
            return Some(("digg", "pp_cli_broken"));
        }
        None
    }

    pub fn for_dependency_probe(probe: &DependencyProbe) -> Option<Prescription> {
        if probe.ok {
            return None;
        }
        let key = dependency_failure(probe);
        let entry = key.and_then(|(source, failure)| lookup(source, failure));
        match entry {
            None => Some(Prescription {
                source: probe.name.clone(),
                failure: probe.status.clone(),
                cause: probe
                    .detail
                    .clone()
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| format!("{}: {}", probe.name, probe.status)),
                fix_nl: format!("repair the {} install; {}", probe.name, GENERIC_FIX_NL),
                fix_cli: probe
                    .prescription
                    .clone()
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| format!("{ENGINE_CLI} setup")),
                alt_cli: Vec::new(),
                anchor: String::new(),
            }),
            Some(mut entry) => {
                if let Some(detail) = probe.detail.as_ref().filter(|value| !value.is_empty()) {
                    entry.cause = detail.clone();
                }
                if let Some(prescription) = probe
                    .prescription
                    .as_ref()
                    .filter(|value| !value.is_empty() && value.as_str() != entry.fix_cli.as_str())
                {
                    entry.fix_cli = prescription.clone();
                }
                Some(entry)
            }
        }
    }
}

pub mod quality_nudge {
    use super::prescriptions;
    use super::support::*;
    use super::*;

    pub const CORE_SOURCES: &[&str] = &["hn", "polymarket", "x", "youtube", "reddit"];
    pub const DEFAULT_DEGRADED_TRANSCRIPT_THRESHOLD: f64 = 0.5;

    pub fn source_label(source: &str) -> &'static str {
        match source {
            "hn" => "Hacker News",
            "polymarket" => "Polymarket",
            "x" => "X/Twitter",
            "youtube" => "YouTube",
            "reddit" => "Reddit",
            _ => "",
        }
    }

    pub fn has_x_credentials(config: &Value) -> bool {
        if !config_str(config, "AUTH_TOKEN").is_empty()
            || !config_str(config, "XAI_API_KEY").is_empty()
            || !config_str(config, "XQUIK_API_KEY").is_empty()
        {
            return true;
        }
        if !config_str(config, "X_BEARER_TOKEN").is_empty() {
            return x_auto_chain(config).iter().any(|backend| backend == "xapi")
                || x_backend_pin(config) == "xapi";
        }
        false
    }

    pub fn is_x_active(config: &Value, research_results: &Value) -> bool {
        let active_sources = string_list(research_results.get("active_sources"));
        if active_sources.iter().any(|s| s == "x") {
            return !truthy_config(research_results.get("x_error"));
        }
        if !has_x_credentials(config) {
            return false;
        }
        !truthy_config(research_results.get("x_error"))
    }

    pub fn x_error_prescription(config: &Value, research_results: &Value) -> prescriptions::Prescription {
        let message = get_str(research_results, "x_error");
        if message.starts_with("[X] Connector posts were not passed") {
            return prescriptions::for_x(config, "connector_missing");
        }
        let mut failure = "cookies_expired";
        if x_policy_official_only(config)
            && classify_failure(None, &message) == prescriptions::get("x", "payment_required").failure
        {
            failure = "payment_required";
        } else if x_policy_official_only(config) && classify_failure(None, &message) == "payment-required" {
            failure = "payment_required";
        }
        prescriptions::for_x(config, failure)
    }

    pub fn has_ytdlp() -> bool {
        which("yt-dlp")
    }

    pub fn youtube_returned_data(research_results: &Value) -> bool {
        let videos = get_i64(research_results, "youtube_videos_count");
        let transcripts = get_i64(research_results, "youtube_transcripts_count");
        videos > 0 || transcripts > 0
    }

    pub fn is_youtube_active(
        _config: &Value,
        research_results: &Value,
        has_ytdlp_flag: bool,
    ) -> bool {
        if !has_ytdlp_flag {
            return false;
        }
        !truthy_config(research_results.get("youtube_error"))
    }

    pub fn is_youtube_degraded(research_results: &Value, threshold: f64) -> bool {
        let videos = get_i64(research_results, "youtube_videos_count");
        let transcripts = get_i64(research_results, "youtube_transcripts_count");
        let captions_disabled = get_i64(research_results, "youtube_captions_disabled_count");
        if videos <= 0 {
            return false;
        }
        let fetch_attempts = get_i64(research_results, "youtube_transcript_fetch_attempts");
        let fetch_failures = get_i64(research_results, "youtube_transcript_fetch_failures");
        if fetch_attempts > 0 && fetch_failures == 0 {
            return false;
        }
        let eligible = videos - captions_disabled;
        if eligible <= 0 {
            return false;
        }
        (transcripts as f64 / eligible as f64) < threshold
    }

    pub fn is_instagram_silent_failure(config: &Value, research_results: &Value) -> bool {
        if config_str(config, "SCRAPECREATORS_API_KEY").is_empty() {
            return false;
        }
        let excluded: HashSet<String> = config_str(config, "EXCLUDE_SOURCES")
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let included: HashSet<String> = config_str(config, "INCLUDE_SOURCES")
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if excluded.contains("instagram")
            || (!included.is_empty() && !included.contains("instagram"))
        {
            return false;
        }
        match research_results.get("instagram_items_count") {
            None | Some(Value::Null) => false,
            Some(value) => value_to_i64(Some(value), 0) == 0,
        }
    }

    pub fn compute_quality_score(config: &Value, research_results: &Value) -> Value {
        let mut core_active: Vec<String> = vec![
            "hn".to_string(),
            "polymarket".to_string(),
            "reddit".to_string(),
        ];
        let mut core_missing = Vec::new();
        let mut core_errored = Vec::new();
        let mut core_degraded = Vec::new();
        let mut bonus_errored = Vec::new();
        let mut optional_omitted = Vec::new();
        let active_sources = string_list(research_results.get("active_sources"));
        let x_configured = has_x_credentials(config) || active_sources.iter().any(|s| s == "x");
        if is_x_active(config, research_results) {
            core_active.push("x".to_string());
        } else if x_configured && truthy_config(research_results.get("x_error")) {
            core_missing.push("x".to_string());
            core_errored.push("x".to_string());
        } else {
            optional_omitted.push("x".to_string());
        }
        let has_ytdlp_flag = has_ytdlp();
        let yt_active = is_youtube_active(config, research_results, has_ytdlp_flag);
        let yt_returned = youtube_returned_data(research_results);
        if yt_active {
            core_active.push("youtube".to_string());
            let threshold = value_to_f64(config.get("DEGRADED_TRANSCRIPT_THRESHOLD"), 0.0);
            let threshold = if threshold > 0.0 { threshold } else { DEFAULT_DEGRADED_TRANSCRIPT_THRESHOLD };
            if is_youtube_degraded(research_results, threshold) {
                core_degraded.push("youtube".to_string());
            }
        } else if yt_returned && !truthy_config(research_results.get("youtube_error")) {
            core_active.push("youtube".to_string());
            core_degraded.push("youtube".to_string());
        } else {
            core_missing.push("youtube".to_string());
            if has_ytdlp_flag && truthy_config(research_results.get("youtube_error")) {
                core_errored.push("youtube".to_string());
            }
        }
        if is_instagram_silent_failure(config, research_results) {
            bonus_errored.push("instagram".to_string());
        }
        let scored_source_count = CORE_SOURCES.len().saturating_sub(optional_omitted.len());
        let score_pct = if scored_source_count > 0 {
            ((core_active.len() as f64 / scored_source_count as f64) * 100.0) as i64
        } else {
            0
        };
        let has_sc = !config_str(config, "SCRAPECREATORS_API_KEY").is_empty();
        let x_fix = if core_errored.iter().any(|s| s == "x") {
            Some(x_error_prescription(config, research_results))
        } else {
            None
        };
        let nudge_text = if !core_missing.is_empty() || !core_degraded.is_empty() || !bonus_errored.is_empty() {
            Some(build_nudge_text(
                &core_missing,
                &core_errored,
                &core_degraded,
                Some(research_results),
                has_sc,
                &active_sources,
                &bonus_errored,
                has_ytdlp_flag,
                Some(scored_source_count),
                x_fix.as_ref(),
            ))
        } else {
            None
        };
        json!({
            "score_pct": score_pct,
            "core_active": core_active,
            "core_missing": core_missing,
            "core_errored": core_errored,
            "core_degraded": core_degraded,
            "bonus_errored": bonus_errored,
            "nudge_text": nudge_text
        })
    }

    pub fn build_nudge_text(
        core_missing: &[String],
        core_errored: &[String],
        core_degraded: &[String],
        research_results: Option<&Value>,
        has_sc: bool,
        active_sources: &[String],
        bonus_errored: &[String],
        has_ytdlp_flag: bool,
        core_total: Option<usize>,
        x_fix: Option<&prescriptions::Prescription>,
    ) -> String {
        let empty = json!({});
        let results = research_results.unwrap_or(&empty);
        let mut lines: Vec<String> = Vec::new();
        let mut missed_parts: Vec<String> = Vec::new();
        for src in core_missing {
            let label = source_label(src);
            if core_errored.iter().any(|s| s == src) {
                missed_parts.push(format!("{label} (errored this run)"));
            } else {
                missed_parts.push(label.to_string());
            }
        }
        let effective_total = core_total.unwrap_or(CORE_SOURCES.len());
        let active_count = effective_total.saturating_sub(core_missing.len());
        lines.push(format!("Research quality: {active_count}/{effective_total} core sources."));
        if !missed_parts.is_empty() {
            lines.push(format!("Missing: {}.", missed_parts.join(", ")));
        }
        if !core_degraded.is_empty() {
            let labels = core_degraded
                .iter()
                .map(|s| source_label(s).to_string())
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("Degraded: {labels}."));
        }
        if !bonus_errored.is_empty() {
            let labels = bonus_errored
                .iter()
                .map(|s| {
                    let mut chars = s.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("Bonus source silent: {labels}."));
        }
        lines.push(String::new());
        let mut free_suggestions: Vec<String> = Vec::new();
        if core_missing.iter().any(|s| s == "x") && core_errored.iter().any(|s| s == "x") {
            let fallback = prescriptions::get("x", "cookies_expired");
            let fix = x_fix.unwrap_or(&fallback);
            free_suggestions.push(format!("X/Twitter errored - {}.", fix.fix_nl));
        }
        if core_missing.iter().any(|s| s == "youtube") {
            if core_errored.iter().any(|s| s == "youtube") {
                let fix = prescriptions::get("youtube", "ytdlp_stale");
                free_suggestions.push(format!("YouTube errored - update yt-dlp: {}", fix.fix_cli));
            } else {
                let fix = prescriptions::get("youtube", "ytdlp_missing");
                free_suggestions.push(format!(
                    "YouTube: video transcripts with key moments - often the deepest explanations on any topic. Install yt-dlp: {} (free)",
                    fix.fix_cli
                ));
            }
        }
        if core_degraded.iter().any(|s| s == "youtube") {
            let videos = get_i64(results, "youtube_videos_count");
            let transcripts = get_i64(results, "youtube_transcripts_count");
            let captions_disabled = get_i64(results, "youtube_captions_disabled_count");
            if !has_ytdlp_flag && youtube_returned_data(results) {
                let install = prescriptions::get("youtube", "ytdlp_missing");
                let scoop = install.alt_cli.get(0).cloned().unwrap_or_else(|| install.fix_cli.clone());
                let pip = install.alt_cli.get(1).cloned().unwrap_or_else(|| scoop.clone());
                free_suggestions.push(format!(
                    "YouTube returned {videos} videos and {transcripts} transcripts through a fallback/provider path, but local yt-dlp is not installed. Install yt-dlp to enable the free local YouTube lane and reduce reliance on fallback providers: {} (macOS), {scoop} (Windows), or {pip}.",
                    install.fix_cli
                ));
            } else {
                let captions_note = if captions_disabled > 0 {
                    format!(" ({captions_disabled} of those had captions disabled by the uploader, which is a separate cause and not fixable on your end)")
                } else {
                    String::new()
                };
                let update = prescriptions::get("youtube", "ytdlp_stale");
                let scoop = update.alt_cli.get(0).cloned().unwrap_or_else(|| update.fix_cli.clone());
                let pip = update.alt_cli.get(1).cloned().unwrap_or_else(|| scoop.clone());
                free_suggestions.push(format!(
                    "YouTube returned {videos} videos but only {transcripts} transcripts captured{captions_note}. The most common remaining cause is a stale yt-dlp binary - YouTube's caption format changes frequently and old binaries silently fail every transcript. Update via your package manager: {scoop} (Windows), {} (macOS), or {pip}.",
                    update.fix_cli
                ));
            }
        }
        if bonus_errored.iter().any(|s| s == "instagram") {
            free_suggestions.push(
                "Instagram returned 0 reels despite SC being configured. SC's v2 reels endpoint wraps Google Search and 500's frequently on multi-token queries. The skill now retries with hashtag-form automatically; if zero items still appear, the topic may have no reel coverage on Instagram. Try a single-word topic like the most distinctive noun in your query.".to_string()
            );
        }
        if has_sc {
            let mut bonus_hints = Vec::new();
            if !active_sources.iter().any(|s| s == "threads") {
                bonus_hints.push("Threads");
            }
            if !active_sources.iter().any(|s| s == "pinterest") {
                bonus_hints.push("Pinterest");
            }
            if !bonus_hints.is_empty() {
                free_suggestions.push(format!(
                    "Your SC key also powers {} and YouTube comments. Add them to INCLUDE_SOURCES in your .env to enable.",
                    bonus_hints.join(", ")
                ));
            }
        }
        if !free_suggestions.is_empty() {
            lines.push("Free fixes:".to_string());
            for suggestion in free_suggestions {
                lines.push(format!("  - {suggestion}"));
            }
            lines.push(String::new());
        }
        if !has_sc {
            lines.push("Bonus: TikTok and Instagram are available with a free ScrapeCreators key at scrapecreators.com (no affiliation).".to_string());
        } else {
            lines.push("last30days has no affiliation with any API provider.".to_string());
        }
        lines.join("\n")
    }
}

pub mod planner {
    use super::providers;
    use super::query;
    use super::schema::*;
    use super::support::*;
    use super::*;

    pub const DISCOVERY_SOURCE_ORDER: &[&str] = &["reddit", "hackernews", "digg", "x"];
    pub const COMPARISON_ENTITY_MAX: usize = 5;
    pub const ALLOWED_INTENTS: &[&str] = &[
        "factual", "product", "concept", "opinion", "how_to", "comparison",
        "breaking_news", "prediction",
    ];
    pub const ALLOWED_CLUSTER_MODES: &[&str] = &["none", "story", "workflow", "market", "debate"];

    pub fn detect_language(text: &str) -> Option<&'static str> {
        if let Ok(re) = Regex::new(r"[\u{0590}-\u{05FF}]") {
            if re.is_match(text) {
                return Some("he");
            }
        }
        None
    }

    pub fn category_peers(category: &str) -> Vec<String> {
        let subs: &[&str] = match category {
            "ai_image_generation" => &["StableDiffusion", "midjourney", "dalle2", "aiArt", "PromptEngineering", "MediaSynthesis"],
            "ai_video_generation" => &["aivideo", "StableDiffusion", "runwayml", "singularity", "MediaSynthesis"],
            "ai_music_generation" => &["SunoAI", "udiomusic", "aimusic", "artificial"],
            "ai_coding_agent" => &["ChatGPTCoding", "LocalLLaMA", "singularity", "PromptEngineering"],
            "ai_agent_framework" => &["LangChain", "LocalLLaMA", "AI_Agents", "MachineLearning"],
            "ai_chat_model" => &["LocalLLaMA", "ChatGPT", "ClaudeAI", "singularity", "artificial"],
            "saas_screen_recording" => &["SaaS", "screenrecording", "productivity", "Entrepreneur"],
            "saas_productivity" => &["productivity", "SaaS", "ObsidianMD", "Notion"],
            "prediction_markets" => &["Polymarket", "Kalshi", "predictionmarkets"],
            "crypto_defi" => &["defi", "ethfinance", "CryptoCurrency", "ethereum"],
            "dev_tool_cli" => &["commandline", "programming", "webdev"],
            _ => &[],
        };
        subs.iter().map(|s| (*s).to_string()).collect()
    }

    fn category_table() -> Vec<(&'static str, &'static [&'static str])> {
        vec![
            ("ai_image_generation", &["image generation", "image gen", "text to image", "text-to-image", "gpt image", "gpt-image", "nano banana", "midjourney", "stable diffusion", "stablediffusion", "dall-e", "dalle", "flux.1", "flux schnell", "imagen", "seedance", "ideogram", "recraft"]),
            ("ai_video_generation", &["video generation", "text to video", "text-to-video", "sora", "veo 3", "veo3", "runway gen", "kling", "pika labs", "luma dream machine", "hailuo"]),
            ("ai_music_generation", &["music generation", "ai music", "suno", "udio", "riffusion", "stable audio"]),
            ("ai_coding_agent", &["claude code", "cursor ide", "github copilot", "windsurf", "aider", "cline", "openclaw", "hermes agent", "continue.dev", "codeium", "sweep ai", "devin ai", "coding agent", "coding assistant"]),
            ("ai_agent_framework", &["ai agent", "ai agents", "agent framework", "agentic framework", "langchain", "langgraph", "crewai", "autogen", "llamaindex", "dspy", "smolagents"]),
            ("ai_chat_model", &["gpt-5", "gpt-4", "claude opus", "claude sonnet", "claude haiku", "gemini pro", "gemini flash", "llama 3", "llama 4", "deepseek", "qwen", "mistral large", "grok"]),
            ("saas_screen_recording", &["screen recording", "screen recorder", "loom video", "tella screen", "vidyard", "screen capture tool"]),
            ("saas_productivity", &["notion app", "obsidian plugin", "obsidian app", "linear app", "asana", "clickup", "productivity app"]),
            ("prediction_markets", &["polymarket", "kalshi", "prediction market", "event contracts", "manifold markets"]),
            ("crypto_defi", &["defi protocol", "yield farming", "liquidity pool", "stablecoin", "ethereum layer", "layer 2", "l2 rollup"]),
            ("dev_tool_cli", &["cli tool", "command line tool", "terminal app", "dev tool"]),
        ]
    }

    pub fn detect_category(topic: Option<&str>) -> Option<String> {
        let Some(topic) = topic else {
            return None;
        };
        if topic.is_empty() {
            return None;
        }
        let lowered = topic.to_ascii_lowercase();
        for (category_id, patterns) in category_table() {
            for pattern in patterns {
                let escaped = regex::escape(pattern);
                if let Ok(re) = Regex::new(&format!("(?<![a-z0-9]){escaped}(?![a-z0-9])")) {
                    if re.is_match(&lowered) {
                        return Some(category_id.to_string());
                    }
                }
            }
        }
        None
    }

    pub fn peer_subs_for(category: Option<&str>) -> Vec<String> {
        match category {
            Some(value) => category_peers(value),
            None => Vec::new(),
        }
    }

    pub fn build_discovery_plan(
        domain: &str,
        available_sources: Option<&[String]>,
        subreddits: Option<&[String]>,
    ) -> Result<DiscoveryPlan, String> {
        let normalized_domain = domain.split_whitespace().collect::<Vec<_>>().join(" ");
        let available_list: Vec<String> = available_sources
            .map(|list| list.to_vec())
            .unwrap_or_else(|| DISCOVERY_SOURCE_ORDER.iter().map(|s| (*s).to_string()).collect());
        if normalized_domain.is_empty() {
            let raw_subs = subreddits
                .map(|list| list.to_vec())
                .unwrap_or_else(|| vec!["all".to_string()]);
            let mut resolved = Vec::new();
            for sub in raw_subs {
                let cleaned = sub.trim().trim_start_matches("r/").trim().to_string();
                if !cleaned.is_empty() {
                    resolved.push(cleaned);
                }
            }
            if resolved.is_empty() {
                resolved.push("all".to_string());
            }
            let sources: Vec<String> = DISCOVERY_SOURCE_ORDER
                .iter()
                .filter(|s| **s != "x" && available_list.iter().any(|item| item.as_str() == **s))
                .map(|s| (*s).to_string())
                .collect();
            if sources.is_empty() {
                return Err("No listing sources are available for global trending".to_string());
            }
            return Ok(DiscoveryPlan {
                domain: String::new(),
                category: None,
                subreddits: resolved,
                sources,
            });
        }
        let category = detect_category(Some(&normalized_domain));
        let candidate_subreddits = match subreddits {
            Some(list) => list.to_vec(),
            None => peer_subs_for(category.as_deref()),
        };
        let mut seen = HashSet::new();
        let mut resolved_subreddits = Vec::new();
        for subreddit in candidate_subreddits {
            let normalized = subreddit.trim().trim_start_matches("r/").trim().to_string();
            let key = normalized.to_ascii_lowercase();
            if normalized.is_empty() || !seen.insert(key) {
                continue;
            }
            resolved_subreddits.push(normalized);
        }
        if resolved_subreddits.is_empty() {
            resolved_subreddits.push("all".to_string());
        }
        let sources: Vec<String> = DISCOVERY_SOURCE_ORDER
            .iter()
            .filter(|s| available_list.iter().any(|item| item.as_str() == **s))
            .map(|s| (*s).to_string())
            .collect();
        if sources.is_empty() {
            return Err(format!("No listing sources are available for {normalized_domain:?}"));
        }
        Ok(DiscoveryPlan {
            domain: normalized_domain,
            category,
            subreddits: resolved_subreddits,
            sources,
        })
    }

    pub fn quick_source_priority(intent: &str) -> Vec<&'static str> {
        match intent {
            "factual" => vec!["hackernews", "reddit", "x", "xquik", "youtube"],
            "product" => vec!["jobs", "youtube", "reddit", "x", "xquik", "tiktok"],
            "concept" => vec!["hackernews", "reddit", "x", "xquik", "youtube"],
            "opinion" => vec!["reddit", "x", "xquik", "youtube", "hackernews"],
            "how_to" => vec!["youtube", "reddit", "x", "xquik", "hackernews"],
            "comparison" => vec!["reddit", "x", "xquik", "hackernews", "youtube"],
            "breaking_news" => vec!["x", "xquik", "reddit", "hackernews", "youtube", "polymarket"],
            "prediction" => vec!["polymarket", "x", "xquik", "hackernews", "reddit", "youtube"],
            _ => vec!["x", "reddit"],
        }
    }

    pub fn source_capabilities(source: &str) -> HashSet<&'static str> {
        let list: &[&str] = match source {
            "reddit" | "x" | "xquik" => &["discussion", "social"],
            "youtube" => &["video", "video_longform", "discussion"],
            "tiktok" | "instagram" | "xiaohongshu" => &["video", "video_shortform", "social"],
            "hackernews" => &["discussion", "link"],
            "bluesky" => &["discussion", "social"],
            "truthsocial" => &["discussion", "social"],
            "polymarket" => &["market"],
            "stocktwits" => &["social", "market", "finance_social"],
            "dripstack" | "arxiv" => &["reference", "analysis", "link"],
            "digg" => &["discussion", "social", "link"],
            "techmeme" => &["discussion", "link", "reference"],
            "trustpilot" => &["reference", "company_signal", "social"],
            "amazon" | "meta_ads" => &["reference", "company_signal", "product_signal"],
            "telegram" => &["discussion", "social"],
            "github" => &["discussion", "link"],
            "grounding" => &["web", "reference", "link"],
            "perplexity" => &["web", "reference", "analysis"],
            "jobs" => &["jobs", "company_signal", "link"],
            "corpus" => &["reference", "analysis"],
            _ => &[],
        };
        list.iter().map(|s| (*s).to_string()).collect::<HashSet<String>>()
            .into_iter()
            .map(|s| match s.as_str() {
                "discussion" => "discussion",
                "social" => "social",
                "video" => "video",
                "video_longform" => "video_longform",
                "video_shortform" => "video_shortform",
                "link" => "link",
                "market" => "market",
                "finance_social" => "finance_social",
                "reference" => "reference",
                "analysis" => "analysis",
                "company_signal" => "company_signal",
                "product_signal" => "product_signal",
                "web" => "web",
                "jobs" => "jobs",
                _ => "reference",
            })
            .collect()
    }

    pub fn validate_external_plan(raw: &Value) -> Result<(), String> {
        if !raw.is_object() {
            return Err("top-level plan must be an object".to_string());
        }
        for field in ["intent", "freshness_mode", "cluster_mode", "subqueries"] {
            if raw.get(field).is_none() {
                return Err(format!("missing required field '{field}'"));
            }
        }
        for field in ["intent", "freshness_mode", "cluster_mode"] {
            match raw.get(field) {
                Some(Value::String(s)) if !s.trim().is_empty() => {}
                _ => return Err(format!("field '{field}' must be a non-empty string")),
            }
        }
        if let Some(source_weights) = raw.get("source_weights") {
            if !source_weights.is_null() {
                let Some(map) = source_weights.as_object() else {
                    return Err("field 'source_weights' must be an object when provided".to_string());
                };
                for (source, weight) in map {
                    if source.trim().is_empty() || weight.is_boolean() || !(weight.is_number()) {
                        return Err("field 'source_weights' must map source names to numbers".to_string());
                    }
                }
            }
        }
        let Some(subqueries) = raw.get("subqueries").and_then(Value::as_array) else {
            return Err("field 'subqueries' must be a non-empty array".to_string());
        };
        if subqueries.is_empty() {
            return Err("field 'subqueries' must be a non-empty array".to_string());
        }
        for (index, subquery) in subqueries.iter().enumerate() {
            if !subquery.is_object() {
                return Err(format!("subqueries[{index}] must be an object"));
            }
            for field in ["search_query", "ranking_query"] {
                match subquery.get(field) {
                    Some(Value::String(s)) if !s.trim().is_empty() => {}
                    _ => return Err(format!("subqueries[{index}].{field} must be a non-empty string")),
                }
            }
            let sources_ok = match subquery.get("sources") {
                Some(Value::Array(list)) => !list.is_empty() && list.iter().all(|s| s.as_str().map(|v| !v.trim().is_empty()).unwrap_or(false)),
                _ => false,
            };
            if !sources_ok {
                return Err(format!("subqueries[{index}].sources must be a non-empty string array"));
            }
            if let Some(weight) = subquery.get("weight") {
                if !weight.is_null() && (weight.is_boolean() || !weight.is_number()) {
                    return Err(format!("subqueries[{index}].weight must be a number when provided"));
                }
            }
        }
        Ok(())
    }

    pub fn default_intent_capabilities(intent: &str) -> Option<HashSet<&'static str>> {
        match intent {
            "comparison" => Some(["discussion", "video", "web", "reference", "social", "link", "market"].into_iter().collect()),
            "how_to" => Some(["discussion", "video", "web", "reference", "link"].into_iter().collect()),
            _ => None,
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DrillTargetError {
        pub message: String,
    }


    impl std::fmt::Display for DrillTargetError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.message)
        }
    }

    fn drill_error(target: &str, clusters: &[Cluster]) -> DrillTargetError {
        let candidates = clusters
            .iter()
            .enumerate()
            .map(|(index, cluster)| format!("{}. {}", index + 1, cluster.title))
            .collect::<Vec<_>>()
            .join(", ");
        let candidates = if candidates.is_empty() {
            "(no clusters in the cached report)".to_string()
        } else {
            candidates
        };
        DrillTargetError {
            message: format!("No cluster matched {target:?}. Available clusters: {candidates}"),
        }
    }

    fn extract_text_entities(text: &str) -> Vec<String> {
        let mut entities = Vec::new();
        let mut seen = HashSet::new();
        if let Ok(re) = Regex::new(r"\b[A-Z][A-Za-z0-9.+#-]{1,}\b|\d+(?:\.\d+)?") {
            for m in re.find_iter(text) {
                let lower = m.as_str().to_ascii_lowercase();
                if seen.insert(lower.clone()) {
                    entities.push(lower);
                }
            }
        }
        if let Ok(re) = Regex::new(r"@([A-Za-z0-9_]{1,15})") {
            for caps in re.captures_iter(text) {
                if let Some(m) = caps.get(1) {
                    let lower = m.as_str().to_ascii_lowercase();
                    if seen.insert(lower.clone()) {
                        entities.push(lower);
                    }
                }
            }
        }
        entities
    }

    fn entity_overlap(a: &[String], b: &[String]) -> f64 {
        if a.is_empty() || b.is_empty() {
            return 0.0;
        }
        let set_b: HashSet<&String> = b.iter().collect();
        let overlap = a.iter().filter(|item| set_b.contains(*item)).count() as f64;
        overlap / a.len() as f64
    }

    fn drill_cluster_text(report: &Report, cluster: &Cluster) -> String {
        let mut candidates = HashMap::new();
        for candidate in &report.ranked_candidates {
            candidates.insert(candidate.candidate_id.clone(), candidate);
        }
        let mut parts = vec![cluster.title.clone()];
        for candidate_id in &cluster.candidate_ids {
            if let Some(candidate) = candidates.get(candidate_id) {
                parts.push(candidate.title.clone());
                parts.push(candidate.snippet.clone());
            }
        }
        parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn resolve_drill_clusters(
        report: &Report,
        target: &str,
    ) -> Result<Vec<Cluster>, DrillTargetError> {
        let cleaned = target.trim();
        if let Ok(re) = Regex::new(r"(?i)^(?:cluster\s*)?#?(\d+)$") {
            if let Some(caps) = re.captures(cleaned) {
                if let Some(number) = caps.get(1).and_then(|m| m.as_str().parse::<usize>().ok()) {
                    if number >= 1 && number <= report.clusters.len() {
                        return Ok(vec![report.clusters[number - 1].clone()]);
                    }
                    return Err(drill_error(target, &report.clusters));
                }
            }
        }
        let target_entities = extract_text_entities(cleaned);
        let mut scored: Vec<(f64, Cluster)> = Vec::new();
        for cluster in &report.clusters {
            let cluster_text = drill_cluster_text(report, cluster);
            let title_score = token_overlap_relevance(cleaned, &cluster.title);
            let body_score = token_overlap_relevance(cleaned, &cluster_text);
            let entity_score = entity_overlap(&target_entities, &extract_text_entities(&cluster_text));
            let score = title_score.max(0.75 * body_score + 0.25 * entity_score);
            scored.push((score, cluster.clone()));
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        match scored.first() {
            Some((score, cluster)) if *score >= 0.35 => Ok(vec![cluster.clone()]),
            _ => Err(drill_error(target, &report.clusters)),
        }
    }

    pub fn build_drill_plan(
        report: &Report,
        target: &str,
        clusters: Option<&[Cluster]>,
    ) -> Result<QueryPlan, DrillTargetError> {
        let matched: Vec<Cluster> = match clusters {
            Some(list) if !list.is_empty() => list.to_vec(),
            _ => resolve_drill_clusters(report, target)?,
        };
        let mut candidate_map = HashMap::new();
        for candidate in &report.ranked_candidates {
            candidate_map.insert(candidate.candidate_id.clone(), candidate);
        }
        let mut sources: Vec<String> = Vec::new();
        for cluster in &matched {
            for source in &cluster.sources {
                if !source.is_empty() && !sources.contains(source) {
                    sources.push(source.clone());
                }
            }
            for candidate_id in &cluster.candidate_ids {
                if let Some(candidate) = candidate_map.get(candidate_id) {
                    for source in candidate_sources(candidate) {
                        if !source.is_empty() && !sources.contains(&source) {
                            sources.push(source);
                        }
                    }
                }
            }
        }
        if sources.is_empty() {
            return Err(drill_error(target, &report.clusters));
        }
        let mut titles: Vec<String> = Vec::new();
        let mut entity_counts: BTreeMap<String, i64> = BTreeMap::new();
        for cluster in &matched {
            titles.push(cluster.title.clone());
            for entity in extract_text_entities(&cluster.title) {
                *entity_counts.entry(entity).or_insert(0) += 1;
            }
            for candidate_id in &cluster.representative_ids {
                if let Some(candidate) = candidate_map.get(candidate_id) {
                    titles.push(candidate.title.clone());
                    for entity in extract_text_entities(&candidate.title) {
                        *entity_counts.entry(entity).or_insert(0) += 1;
                    }
                }
            }
        }
        let mut entities_sorted: Vec<(String, i64)> = entity_counts.into_iter().collect();
        entities_sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let entity_query = entities_sorted
            .into_iter()
            .take(8)
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
            .join(" ");
        let mut candidates_queries: Vec<String> = Vec::new();
        let count = matched.len();
        let title_join = titles.iter().take(count).cloned().collect::<Vec<_>>().join(" ");
        candidates_queries.push(title_join);
        candidates_queries.push(entity_query);
        for title in titles.iter().skip(count) {
            candidates_queries.push(title.clone());
        }
        let mut queries: Vec<String> = Vec::new();
        for raw_query in candidates_queries {
            let query_text = raw_query.split_whitespace().collect::<Vec<_>>().join(" ");
            if !query_text.is_empty()
                && !queries
                    .iter()
                    .any(|existing| existing.to_ascii_lowercase() == query_text.to_ascii_lowercase())
            {
                queries.push(query_text);
            }
            if queries.len() == 3 {
                break;
            }
        }
        let mut subqueries = Vec::new();
        for (index, search_query) in queries.into_iter().enumerate() {
            subqueries.push(SubQuery {
                label: format!("drill-{}", index + 1),
                search_query: search_query.clone(),
                ranking_query: format!(
                    "What deeper evidence, firsthand discussion, comments, and transcripts explain {search_query}?"
                ),
                sources: sources.clone(),
                weight: if index == 0 { 1.0 } else { 0.85 },
            });
        }
        let source_weights: BTreeMap<String, f64> = sources
            .iter()
            .map(|source| {
                let weight = report
                    .query_plan
                    .source_weights
                    .get(source)
                    .copied()
                    .unwrap_or(1.0);
                (source.clone(), weight)
            })
            .collect();
        Ok(QueryPlan {
            intent: report.query_plan.intent.clone(),
            freshness_mode: report.query_plan.freshness_mode.clone(),
            cluster_mode: report.query_plan.cluster_mode.clone(),
            raw_topic: report.topic.clone(),
            subqueries,
            source_weights,
            notes: vec![
                "drill-mode".to_string(),
                format!(
                    "drill-targets:{}",
                    matched
                        .iter()
                        .map(|cluster| cluster.cluster_id.clone())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            ],
        })
    }

    pub fn build_prompt(
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
    ) -> String {
        let requested = match requested_sources {
            Some(list) if !list.is_empty() => list.join(", "),
            _ => "auto".to_string(),
        };
        format!(
            "You are the query planner for a live last-30-days research pipeline.\n\nTopic: {topic}\nDepth: {depth}\nAvailable sources: {}\nRequested sources: {requested}\n\nReturn JSON only with this shape:\n{{\n  \"intent\": \"factual|product|concept|opinion|how_to|comparison|breaking_news|prediction\",\n  \"freshness_mode\": \"strict_recent|balanced_recent|evergreen_ok\",\n  \"cluster_mode\": \"none|story|workflow|market|debate\",\n  \"source_weights\": {{\"source_name\": 0.0}},\n  \"subqueries\": [\n    {{\n      \"label\": \"short label\",\n      \"search_query\": \"keyword style query for search APIs\",\n      \"ranking_query\": \"natural language rewrite for reranking\",\n      \"sources\": [\"reddit\", \"x\", \"grounding\"],\n      \"weight\": 1.0\n    }}\n  ],\n  \"notes\": [\"optional short notes\"]\n}}\n\nRules:\n- emit 1 to 5 subqueries (how_to/opinion/product/breaking_news intents benefit from 4-5; factual/concept from 2)\n- every subquery must include both search_query and ranking_query\n- sources must be drawn from Available sources only\n- use cluster_mode=none for factual or many how-to queries\n- use strict_recent for breaking news and most predictions\n- use debate for comparison/opinion, market for prediction, workflow for how_to, story for breaking_news\n- search_query should be concise and keyword-heavy\n- ranking_query should read like a natural-language question\n- preserve exact proper nouns and entity strings from the topic\n- NEVER include temporal phrases in search_query: no 'last 30 days', 'recent', month names, year numbers\n- NEVER include meta-research phrases: no 'news', 'updates', 'public appearances', 'latest developments'\n- INTENT-MODIFIER HANDLING: when the topic contains one of {{use cases, use case, workflows, workflow, examples, tutorial, tutorials, review, reviews, comparison, applications, in practice, production, production use, how i use}}, STRIP that phrase from every search_query (keep its meaning in ranking_query). Emit 4-5 paraphrased subqueries that each express the intent differently (e.g., 'production', 'workflow OR pipeline', 'review OR experience', 'vs COMPETITOR', 'community discussion'). Broad retrieval, narrow ranking.\n- DO NOT quote the user's full topic verbatim in search_query. Quote only multi-word proper nouns like \"Hermes Agent\", \"Claude Code\", \"Nous Research\". Bare keywords OR'd together retrieve more than exact-phrase searches.\n- search_query should match how content is TITLED on platforms\n- GitHub (Issues/PRs) is best for engineering, developer tools, and open source topics: 'kanye west bully' not 'kanye west album news March 2026'",
            available_sources.join(", ")
        )
    }

    pub fn infer_intent(topic: &str) -> String {
        let text = topic.trim().to_ascii_lowercase();
        let checks: &[(&str, &str)] = &[
            (r"\b(vs|versus|compare|compared to|difference between)\b", "comparison"),
            (r"\b(odds|predict|prediction|forecast|chance|probability|will .* win)\b", "prediction"),
            (r"\b(how to|tutorial|guide|setup|step by step|deploy|install)\b", "how_to"),
            (r"\b(what is|what are|who is|who acquired|when did|parameter count|release date)\b", "factual"),
            (r"\b(thoughts on|worth it|should i|opinion|review)\b", "opinion"),
            (r"\b(latest|news|announced|just shipped|launched|released|update)\b", "breaking_news"),
            (r"\b(pricing|feature|features|best .* for|top .* for)\b", "product"),
            (r"\b(explain|concept|protocol|architecture|what does)\b", "concept"),
            (r"\b(tournament|championship|playoffs|march madness|world cup|olympics|super bowl|final four|ceremony|awards|keynote)\b", "breaking_news"),
            (r"\b(trending|this week|right now|today|this month)\b", "breaking_news"),
        ];
        for (pattern, intent) in checks {
            if let Ok(re) = Regex::new(pattern) {
                if re.is_match(&text) {
                    return (*intent).to_string();
                }
            }
        }
        if !topic.to_ascii_lowercase().contains("http://")
            && !topic.to_ascii_lowercase().contains("https://")
        {
            if let Ok(re) = Regex::new(r"\b[A-Z][a-z]{2,}(?:/[A-Z][a-z]{2,})+\b") {
                if re.is_match(topic) {
                    return "comparison".to_string();
                }
            }
        }
        "concept".to_string()
    }

    fn default_freshness(intent: &str) -> String {
        match intent {
            "breaking_news" | "prediction" => "strict_recent".to_string(),
            "concept" | "how_to" => "evergreen_ok".to_string(),
            _ => "balanced_recent".to_string(),
        }
    }

    fn default_cluster_mode(intent: &str) -> String {
        match intent {
            "breaking_news" => "story",
            "comparison" | "opinion" => "debate",
            "prediction" => "market",
            "how_to" => "workflow",
            _ => "none",
        }
        .to_string()
    }

    fn default_source_weights(intent: &str, sources: &[String]) -> BTreeMap<String, f64> {
        let mut base: BTreeMap<String, f64> = sources.iter().map(|s| (s.clone(), 1.0)).collect();
        let bonuses: &[(&str, f64)] = match intent {
            "prediction" => &[("polymarket", 2.5), ("x", 1.3)],
            "breaking_news" => &[("x", 1.5), ("reddit", 1.3), ("hackernews", 0.8)],
            "how_to" => &[("youtube", 2.0), ("hackernews", 0.8)],
            "factual" => &[("reddit", 0.8), ("x", 0.5)],
            "product" => &[("jobs", 0.8), ("youtube", 0.5)],
            _ => &[],
        };
        for (source, bonus) in bonuses {
            if let Some(value) = base.get_mut(*source) {
                *value += *bonus;
            }
        }
        base
    }

    fn normalize_weights(weights: BTreeMap<String, f64>) -> BTreeMap<String, f64> {
        let total: f64 = weights.values().map(|w| w.max(0.0)).sum();
        let divisor = if total == 0.0 { 1.0 } else { total };
        weights
            .into_iter()
            .map(|(source, weight)| (source, weight.max(0.0) / divisor))
            .collect()
    }

    fn normalize_subquery_weights(subqueries: Vec<SubQuery>) -> Vec<SubQuery> {
        let total: f64 = subqueries.iter().map(|sq| sq.weight).sum();
        let divisor = if total == 0.0 { 1.0 } else { total };
        subqueries
            .into_iter()
            .map(|mut sq| {
                sq.weight /= divisor;
                sq
            })
            .collect()
    }

    fn keyword_query(topic: &str, core: &str) -> String {
        let compounds = query::extract_compound_terms(topic);
        let title_re = Regex::new(r"^(?:[A-Z][a-z]+\s+){1,}[A-Z][a-z]+$").ok();
        let title_cased: Vec<String> = compounds
            .into_iter()
            .filter(|term| title_re.as_ref().map(|re| re.is_match(term)).unwrap_or(false))
            .collect();
        let selected: Vec<String> = title_cased.into_iter().take(2).collect();
        let quoted = selected
            .iter()
            .map(|term| format!("\"{term}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let mut remainder = if !core.trim().is_empty() {
            core.trim().to_string()
        } else {
            topic.trim().to_string()
        };
        if !selected.is_empty() && !remainder.is_empty() {
            let mut phrase_words = HashSet::new();
            for term in &selected {
                for word in term.split_whitespace() {
                    phrase_words.insert(word.to_ascii_lowercase());
                }
            }
            remainder = remainder
                .split_whitespace()
                .filter(|word| {
                    let cleaned = word.trim_matches('"').to_ascii_lowercase();
                    !phrase_words.contains(&cleaned)
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
        [quoted.trim().to_string(), remainder.trim().to_string()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    }

    fn ranking_query(topic: &str, core: &str) -> String {
        let trimmed = topic.trim();
        if trimmed.ends_with('?') {
            return trimmed.to_string();
        }
        if !core.is_empty() && core.to_ascii_lowercase() != topic.to_ascii_lowercase() {
            return format!(
                "What recent evidence from the last 30 days is most relevant to {topic}, especially about {core}?"
            );
        }
        format!("What recent evidence from the last 30 days is most relevant to {topic}?")
    }

    pub fn comparison_entities(topic: &str, uncapped: bool) -> Vec<String> {
        if infer_intent(topic) != "comparison" {
            return Vec::new();
        }
        let mut normalized = topic.to_string();
        if let Ok(re) = Regex::new(r"(?i)\bdifference between\s+(.+?)\s+and\s+") {
            if let Some(caps) = re.captures(&normalized) {
                if let (Some(whole), Some(group)) = (caps.get(0), caps.get(1)) {
                    let replacement = format!("{} vs ", group.as_str());
                    normalized = format!(
                        "{}{}{}",
                        &normalized[..whole.start()],
                        replacement,
                        &normalized[whole.end()..]
                    );
                }
            }
        }
        if let Ok(re) = Regex::new(r"(?i)\b(compared to)\b") {
            normalized = re.replace_all(&normalized, " vs ").to_string();
        }
        let separator = r"(?<!\S)(?:(?P<standalone>vs\.?|versus)(?!\S)|vs\.(?=\S))";
        let has_sep = Regex::new(&format!("(?i){separator}"))
            .map(|re| re.is_match(&normalized))
            .unwrap_or(false);
        if !has_sep {
            if normalized.to_ascii_lowercase().contains("http://")
                || normalized.to_ascii_lowercase().contains("https://")
            {
                return Vec::new();
            }
            if let Ok(re) = Regex::new(r"\b[A-Z][a-z]{2,}(?:/[A-Z][a-z]{2,})+\b") {
                normalized = re
                    .replace_all(&normalized, |caps: &regex::Captures| {
                        caps.get(0)
                            .map(|m| m.as_str().replace('/', " vs "))
                            .unwrap_or_default()
                    })
                    .to_string();
            }
        }
        let trim_chars = " \t\r\n?.,:;!()[]{}\"'";
        let mut parts: Vec<String> = Vec::new();
        let separator_re = Regex::new(&format!("(?i){separator}")).ok();
        let mut part_start = 0usize;
        let mut spans: Vec<(usize, usize, bool)> = Vec::new();
        if let Some(re) = &separator_re {
            for caps in re.captures_iter(&normalized) {
                if let Some(whole) = caps.get(0) {
                    let standalone = caps.name("standalone").is_some();
                    spans.push((whole.start(), whole.end(), standalone));
                }
            }
        }
        for (start, end, standalone) in spans {
            let part = normalized[part_start..start].trim_matches(|c: char| trim_chars.contains(c)).to_string();
            if !part.is_empty() {
                parts.push(part);
            }
            if !parts.is_empty() || standalone || part_start < start {
                part_start = end;
            }
            if parts.is_empty() && standalone {
                part_start = end;
            }
        }
        let last_part = normalized[part_start..]
            .trim_matches(|c: char| trim_chars.contains(c))
            .to_string();
        if !last_part.is_empty() {
            parts.push(last_part);
        }
        if parts.len() < 2 {
            return Vec::new();
        }
        let trailing_re = Regex::new(r"(?i)\s+\b(?:for|in|on|at|to|with|about|from|by|during|since|after|before|using|via)\b.*$").ok();
        let cleaned: Vec<String> = parts
            .into_iter()
            .map(|part| match &trailing_re {
                Some(re) => {
                    let next = re.replace(&part, "").trim().to_string();
                    if next.is_empty() { part } else { next }
                }
                None => part,
            })
            .collect();
        let mut deduped = Vec::new();
        for part in cleaned {
            if !part.is_empty() && !deduped.contains(&part) {
                deduped.push(part);
            }
        }
        if uncapped {
            deduped
        } else {
            deduped.into_iter().take(COMPARISON_ENTITY_MAX).collect()
        }
    }

    pub fn should_force_deterministic_plan(topic: &str) -> bool {
        infer_intent(topic) == "comparison" && comparison_entities(topic, false).len() >= 2
    }

    pub fn has_intent_modifier(topic: &str) -> bool {
        let text = topic.to_ascii_lowercase();
        [
            "use cases", "use case", "workflows", "workflow", "examples", "example",
            "tutorial", "tutorials", "review", "reviews", "comparison", "applications",
            "in practice", "production use", "production", "how i use",
        ]
        .iter()
        .any(|pattern| text.contains(pattern))
    }

    fn intent_modifier_subqueries(
        topic: &str,
        core: &str,
        sources: &BTreeMap<String, f64>,
    ) -> Vec<SubQuery> {
        let entity = if core.is_empty() { topic.trim() } else { core };
        let source_list: Vec<String> = sources.keys().cloned().collect();
        vec![
            SubQuery {
                label: "workflows".to_string(),
                search_query: format!("{entity} workflow pipeline"),
                ranking_query: format!("What real-world workflows or pipelines are people running with {entity}?"),
                sources: source_list.clone(),
                weight: 0.6,
            },
            SubQuery {
                label: "production".to_string(),
                search_query: format!("{entity} production real-world"),
                ranking_query: format!("What production deployments or real-world use cases of {entity} are people describing?"),
                sources: source_list.clone(),
                weight: 0.55,
            },
            SubQuery {
                label: "experience".to_string(),
                search_query: format!("{entity} experience review"),
                ranking_query: format!("What hands-on experience reports or reviews of {entity} exist in the last 30 days?"),
                sources: source_list,
                weight: 0.5,
            },
        ]
    }

    pub fn max_subqueries(intent: &str, topic: Option<&str>) -> usize {
        if intent == "comparison" {
            return COMPARISON_ENTITY_MAX + 1;
        }
        if topic.map(has_intent_modifier).unwrap_or(false) {
            return 5;
        }
        match intent {
            "factual" | "concept" => 2,
            _ => 5,
        }
    }

    pub fn how_to_sources(available_sources: &[String]) -> Vec<String> {
        let roles: &[&[&str]] = &[
            &["web", "reference"],
            &["video_longform"],
            &["video"],
            &["discussion"],
        ];
        let mut selected: HashSet<String> = HashSet::new();
        let mut has_video = false;
        for role in roles {
            let is_video_role = role.contains(&"video") || role.contains(&"video_longform");
            if is_video_role && has_video {
                continue;
            }
            for source in available_sources {
                if selected.contains(source) {
                    continue;
                }
                let caps = source_capabilities(source);
                if role.iter().any(|cap| caps.contains(*cap)) {
                    selected.insert(source.clone());
                    if is_video_role {
                        has_video = true;
                    }
                    break;
                }
            }
        }
        if let Some(how_to_caps) = default_intent_capabilities("how_to") {
            for source in available_sources {
                if selected.contains(source) {
                    continue;
                }
                let caps = source_capabilities(source);
                if caps.iter().any(|cap| how_to_caps.contains(*cap)) {
                    selected.insert(source.clone());
                }
            }
        }
        if selected.is_empty() {
            return available_sources.to_vec();
        }
        available_sources
            .iter()
            .filter(|source| selected.contains(*source))
            .cloned()
            .collect()
    }

    pub fn default_sources_for_intent(intent: &str, available_sources: &[String]) -> Vec<String> {
        let sources: Vec<String> = if intent == "how_to" {
            how_to_sources(available_sources)
        } else {
            match default_intent_capabilities(intent) {
                None => available_sources.to_vec(),
                Some(target_caps) => {
                    let matched: Vec<String> = available_sources
                        .iter()
                        .filter(|source| {
                            let caps = source_capabilities(source);
                            caps.iter().any(|cap| target_caps.contains(*cap))
                        })
                        .cloned()
                        .collect();
                    if matched.is_empty() {
                        available_sources.to_vec()
                    } else {
                        matched
                    }
                }
            }
        };
        if matches!(intent, "concept" | "how_to") {
            let filtered: Vec<String> = sources
                .iter()
                .filter(|source| source.as_str() != "polymarket")
                .cloned()
                .collect();
            if !filtered.is_empty() {
                return filtered;
            }
        }
        sources
    }

    fn trim_subqueries_for_depth(
        subqueries: Vec<SubQuery>,
        intent: &str,
        depth: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        honor_plan_sources: bool,
    ) -> Vec<SubQuery> {
        if depth != "quick" && !honor_plan_sources {
            let expanded = default_sources_for_intent(intent, available_sources);
            return subqueries
                .into_iter()
                .map(|mut sq| {
                    sq.sources = expanded.clone();
                    sq
                })
                .collect();
        }
        if depth != "quick" {
            return subqueries;
        }
        let priority = quick_source_priority(intent);
        let limit = 2usize;
        let mut ranked_sources: Vec<String> = priority
            .iter()
            .filter(|source| available_sources.iter().any(|item| item.as_str() == **source))
            .map(|source| (*source).to_string())
            .collect();
        if ranked_sources.is_empty() {
            ranked_sources = available_sources.to_vec();
        }
        let mut trimmed = Vec::new();
        for subquery in subqueries {
            let mut plan_sources: Vec<String> = ranked_sources
                .iter()
                .filter(|source| subquery.sources.contains(*source))
                .cloned()
                .collect();
            for source in &subquery.sources {
                if !plan_sources.contains(source) {
                    plan_sources.push(source.clone());
                }
            }
            if plan_sources.is_empty() {
                plan_sources = ranked_sources.iter().take(limit).cloned().collect();
            }
            let mut preferred: Vec<String> = Vec::new();
            if let Some(requested) = requested_sources {
                for source in requested {
                    if available_sources.contains(source)
                        && subquery.sources.contains(source)
                        && !preferred.contains(source)
                    {
                        preferred.push(source.clone());
                        if preferred.len() >= limit {
                            break;
                        }
                    }
                }
            }
            for source in plan_sources {
                if preferred.len() >= limit {
                    break;
                }
                if !preferred.contains(&source) {
                    preferred.push(source);
                }
            }
            let mut next = subquery;
            next.sources = preferred;
            trimmed.push(next);
        }
        trimmed
    }

    pub fn fallback_plan(
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
        note: &str,
    ) -> QueryPlan {
        let intent = infer_intent(topic);
        let mut available = available_sources.to_vec();
        let mut requested = requested_sources.cloned();
        if detect_language(topic) == Some("he")
            && available.iter().any(|s| s == "grounding")
        {
            let mut ordered = vec!["grounding".to_string()];
            ordered.extend(available.iter().filter(|s| s.as_str() != "grounding").cloned());
            available = ordered;
            if let Some(req) = requested.as_mut() {
                let mut ordered_req = vec!["grounding".to_string()];
                ordered_req.extend(req.iter().filter(|s| s.as_str() != "grounding").cloned());
                *req = ordered_req;
            }
        }
        let allowed_sources: Vec<String> = requested.clone().unwrap_or_else(|| available.clone());
        let source_weights = default_source_weights(&intent, &allowed_sources);
        let core = query::extract_core_subject_with(topic, None, Some(6), true);
        let base_search = keyword_query(topic, &core);
        let base_ranking = ranking_query(topic, &core);
        let source_list: Vec<String> = source_weights.keys().cloned().collect();
        let mut subqueries = vec![SubQuery {
            label: "primary".to_string(),
            search_query: base_search.clone(),
            ranking_query: base_ranking,
            sources: source_list.clone(),
            weight: 1.0,
        }];
        if depth != "quick" && intent == "comparison" {
            let entities = comparison_entities(topic, false);
            if !entities.is_empty() {
                for (index, entity) in entities.into_iter().enumerate() {
                    subqueries.push(SubQuery {
                        label: format!("entity-{}", index + 1),
                        search_query: entity.clone(),
                        ranking_query: format!(
                            "What recent evidence from the last 30 days is most relevant to {entity} in the comparison '{topic}'?"
                        ),
                        sources: source_list.clone(),
                        weight: 0.65,
                    });
                }
            }
        } else if depth != "quick" && intent == "prediction" {
            let allowed = ["polymarket", "grounding", "x", "reddit"];
            let mut sources: Vec<String> = source_list
                .iter()
                .filter(|s| allowed.contains(&s.as_str()))
                .cloned()
                .collect();
            if sources.is_empty() {
                sources = source_list.clone();
            }
            subqueries.push(SubQuery {
                label: "odds".to_string(),
                search_query: format!("{base_search} odds forecast"),
                ranking_query: format!(
                    "What are the current odds, forecasts, or market signals about {topic}?"
                ),
                sources,
                weight: 0.7,
            });
        } else if depth != "quick" && intent == "breaking_news" {
            let allowed = ["x", "reddit", "grounding", "hackernews"];
            let mut sources: Vec<String> = source_list
                .iter()
                .filter(|s| allowed.contains(&s.as_str()))
                .cloned()
                .collect();
            if sources.is_empty() {
                sources = source_list.clone();
            }
            subqueries.push(SubQuery {
                label: "reaction".to_string(),
                search_query: format!("{base_search} reaction update"),
                ranking_query: format!(
                    "What new reactions or follow-up reporting from the last 30 days matter for {topic}?"
                ),
                sources,
                weight: 0.7,
            });
        }
        if depth != "quick"
            && intent != "comparison"
            && intent != "prediction"
            && has_intent_modifier(topic)
        {
            subqueries.extend(intent_modifier_subqueries(topic, &core, &source_weights));
        }
        let max = max_subqueries(&intent, Some(topic));
        subqueries.truncate(max);
        let weights_vec: Vec<String> = source_weights.keys().cloned().collect();
        let trimmed = trim_subqueries_for_depth(
            subqueries,
            &intent,
            depth,
            &weights_vec,
            requested_sources,
            false,
        );
        let normalized_weights = normalize_weights(source_weights.clone());
        QueryPlan {
            intent: intent.clone(),
            freshness_mode: default_freshness(&intent),
            cluster_mode: default_cluster_mode(&intent),
            raw_topic: topic.to_string(),
            subqueries: normalize_subquery_weights(trimmed),
            source_weights: normalized_weights,
            notes: vec![note.to_string()],
        }
    }

    pub fn sanitize_plan(
        raw: &Value,
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
        honor_plan_sources: bool,
    ) -> Result<QueryPlan, String> {
        let inferred = infer_intent(topic);
        let mut intent = get_str(raw, "intent");
        if intent.trim().is_empty() {
            intent = inferred.clone();
        }
        intent = intent.trim().to_string();
        if !ALLOWED_INTENTS.contains(&intent.as_str()) {
            intent = inferred.clone();
        }
        let requested: HashSet<String> = requested_sources
            .map(|list| list.iter().cloned().collect())
            .unwrap_or_default();
        let available: HashSet<String> = available_sources.iter().cloned().collect();
        let eligible_sources: Vec<String> = available_sources
            .iter()
            .filter(|source| requested.is_empty() || requested.contains(*source))
            .cloned()
            .collect();
        let mut source_weights: BTreeMap<String, f64> = BTreeMap::new();
        if let Some(map) = raw.get("source_weights").and_then(Value::as_object) {
            for (source, weight) in map {
                if available.contains(source) && (requested.is_empty() || requested.contains(source)) {
                    if let Some(number) = weight.as_f64() {
                        source_weights.insert(source.clone(), number);
                    }
                }
            }
        }
        if source_weights.is_empty() {
            source_weights = default_source_weights(&inferred, &eligible_sources);
        }
        for source in &eligible_sources {
            source_weights.entry(source.clone()).or_insert(1.0);
        }
        if default_intent_capabilities(&intent).is_some() && depth != "quick" {
            for source in default_sources_for_intent(&intent, &eligible_sources) {
                source_weights.entry(source).or_insert(1.0);
            }
        }
        let source_weights = normalize_weights(source_weights);
        let max_sub = max_subqueries(&intent, Some(topic));
        let mut subqueries: Vec<SubQuery> = Vec::new();
        if let Some(raw_subqueries) = raw.get("subqueries").and_then(Value::as_array) {
            for (idx, subquery) in raw_subqueries.iter().take(max_sub).enumerate() {
                if !subquery.is_object() {
                    continue;
                }
                let mut sources: Vec<String> = string_list(subquery.get("sources"))
                    .into_iter()
                    .filter(|source| source_weights.contains_key(source))
                    .collect();
                if !requested.is_empty() {
                    sources.retain(|source| requested.contains(source));
                }
                if sources.is_empty() {
                    if honor_plan_sources {
                        continue;
                    }
                    sources = source_weights.keys().cloned().collect();
                }
                let search_query = get_str(subquery, "search_query").trim().to_string();
                let ranking_query_text = get_str(subquery, "ranking_query").trim().to_string();
                if search_query.is_empty() || ranking_query_text.is_empty() {
                    continue;
                }
                let label_raw = get_str(subquery, "label").trim().to_string();
                let label = if label_raw.is_empty() {
                    format!("q{}", idx + 1)
                } else {
                    label_raw
                };
                let weight_raw = value_to_f64(subquery.get("weight"), 1.0);
                let weight = if weight_raw <= 0.0 { 1.0 } else { weight_raw }.max(0.05);
                subqueries.push(SubQuery {
                    label,
                    search_query,
                    ranking_query: ranking_query_text,
                    sources,
                    weight,
                });
            }
        }
        if depth == "quick" && !subqueries.is_empty() {
            subqueries.truncate(1);
        }
        if subqueries.is_empty() {
            if honor_plan_sources {
                return Err("No available planned sources remain. Enable a source named in --plan or revise the plan/source configuration; no retrieval was started.".to_string());
            }
            return Ok(fallback_plan(
                topic,
                available_sources,
                requested_sources,
                depth,
                "fallback-plan",
            ));
        }
        let mut freshness_mode = get_str(raw, "freshness_mode").trim().to_string();
        if freshness_mode.is_empty() {
            freshness_mode = default_freshness(&intent);
        }
        if intent == "how_to" {
            freshness_mode = "evergreen_ok".to_string();
        }
        let mut cluster_mode = get_str(raw, "cluster_mode").trim().to_string();
        if cluster_mode.is_empty() {
            cluster_mode = default_cluster_mode(&intent);
        }
        if !ALLOWED_CLUSTER_MODES.contains(&cluster_mode.as_str()) {
            cluster_mode = default_cluster_mode(&intent);
        }
        let trimmed = trim_subqueries_for_depth(
            subqueries,
            &intent,
            depth,
            &eligible_sources,
            requested_sources,
            honor_plan_sources,
        );
        let notes = string_list(raw.get("notes"))
            .into_iter()
            .map(|note| note.trim().to_string())
            .filter(|note| !note.is_empty())
            .collect();
        Ok(QueryPlan {
            intent,
            freshness_mode,
            cluster_mode,
            raw_topic: topic.to_string(),
            subqueries: normalize_subquery_weights(trimmed),
            source_weights,
            notes,
        })
    }

    pub fn plan_query(
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
        provider: Option<&dyn providers::ReasoningClient>,
        model: Option<&str>,
        context: &str,
        internal_subrun: bool,
    ) -> QueryPlan {
        if should_force_deterministic_plan(topic) {
            return fallback_plan(
                topic,
                available_sources,
                requested_sources,
                depth,
                "deterministic-comparison-plan",
            );
        }
        let mut prompt = build_prompt(topic, available_sources, requested_sources, depth);
        if !context.is_empty() {
            prompt.push_str(&format!("\n\nCurrent context (from web search): {context}"));
        }
        if let (Some(provider), Some(model)) = (provider, model) {
            match provider.generate_json(model, &prompt, None) {
                Ok(raw) => match sanitize_plan(
                    &raw,
                    topic,
                    available_sources,
                    requested_sources,
                    depth,
                    false,
                ) {
                    Ok(plan) if !plan.subqueries.is_empty() => return plan,
                    Ok(_) => {}
                    Err(err) => {
                        eprintln!("[Planner] LLM planning failed, using deterministic fallback: {err}");
                        return fallback_plan(
                            topic,
                            available_sources,
                            requested_sources,
                            depth,
                            "fallback-plan (LLM error: ValueError)",
                        );
                    }
                },
                Err(err) => {
                    eprintln!("[Planner] LLM planning failed, using deterministic fallback: {err}");
                    return fallback_plan(
                        topic,
                        available_sources,
                        requested_sources,
                        depth,
                        "fallback-plan (LLM error)",
                    );
                }
            }
        }
        if !internal_subrun {
            eprintln!(
                "[Planner] No --plan passed. If you are the reasoning model hosting this skill (Claude Code, Codex, Hermes, Gemini, or any agent runtime), YOU ARE the planner: generate a JSON query plan yourself and pass it via --plan. You do not need an API key or credentials; you ARE the LLM. The deterministic fallback below is the headless/cron path only. See LAW 7 in SKILL.md and Step 0.75 in references/research-runbook.md for the plan schema."
            );
        }
        fallback_plan(topic, available_sources, requested_sources, depth, "fallback-plan")
    }

    pub fn _fallback_plan(
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
    ) -> QueryPlan {
        fallback_plan(topic, available_sources, requested_sources, depth, "fallback-plan")
    }

    pub fn _sanitize_plan(
        raw: &Value,
        topic: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        depth: &str,
    ) -> Result<QueryPlan, String> {
        sanitize_plan(raw, topic, available_sources, requested_sources, depth, false)
    }

    pub fn _normalize_subquery_weights(subqueries: Vec<SubQuery>) -> Vec<SubQuery> {
        normalize_subquery_weights(subqueries)
    }

    pub fn _normalize_weights(weights: BTreeMap<String, f64>) -> BTreeMap<String, f64> {
        normalize_weights(weights)
    }

    pub fn _trim_subqueries_for_depth(
        subqueries: Vec<SubQuery>,
        intent: &str,
        depth: &str,
        available_sources: &[String],
        requested_sources: Option<&Vec<String>>,
        honor_plan_sources: bool,
    ) -> Vec<SubQuery> {
        trim_subqueries_for_depth(
            subqueries,
            intent,
            depth,
            available_sources,
            requested_sources,
            honor_plan_sources,
        )
    }

    pub fn _infer_intent(topic: &str) -> String {
        infer_intent(topic)
    }

    pub fn _default_freshness(intent: &str) -> String {
        default_freshness(intent)
    }

    pub fn _default_cluster_mode(intent: &str) -> String {
        default_cluster_mode(intent)
    }

    pub fn _default_source_weights(intent: &str, sources: &[String]) -> BTreeMap<String, f64> {
        default_source_weights(intent, sources)
    }

    pub fn _keyword_query(topic: &str, core: &str) -> String {
        keyword_query(topic, core)
    }

    pub fn _ranking_query(topic: &str, core: &str) -> String {
        ranking_query(topic, core)
    }

    pub fn _comparison_entities(topic: &str, uncapped: bool) -> Vec<String> {
        comparison_entities(topic, uncapped)
    }

    pub fn _should_force_deterministic_plan(topic: &str) -> bool {
        should_force_deterministic_plan(topic)
    }

    pub fn _has_intent_modifier(topic: &str) -> bool {
        has_intent_modifier(topic)
    }

    pub fn _intent_modifier_subqueries(
        topic: &str,
        core: &str,
        base_search: &str,
        source_weights: &BTreeMap<String, f64>,
    ) -> Vec<SubQuery> {
        let _ = base_search;
        intent_modifier_subqueries(topic, core, source_weights)
    }

    pub fn _max_subqueries(intent: &str, topic: Option<&str>) -> usize {
        max_subqueries(intent, topic)
    }

    pub fn _default_sources_for_intent(intent: &str, available_sources: &[String]) -> Vec<String> {
        default_sources_for_intent(intent, available_sources)
    }

    pub fn _how_to_sources(available_sources: &[String]) -> Vec<String> {
        how_to_sources(available_sources)
    }
}

pub mod polymarket {
    use super::schema::SourceItem;
    use super::support::*;
    use super::*;

    pub const GAMMA_SEARCH_URL: &str = "https://gamma-api.polymarket.com/public-search";
    pub const GAMMA_EVENTS_URL: &str = "https://gamma-api.polymarket.com/events";

    pub fn depth_config(depth: &str) -> i64 {
        match depth {
            "quick" => 1,
            "deep" => 4,
            _ => 3,
        }
    }

    pub fn result_cap(depth: &str) -> usize {
        match depth {
            "quick" => 5,
            "deep" => 25,
            _ => 15,
        }
    }

    pub fn extract_core_subject(topic: &str) -> String {
        let mut current = topic.trim().to_string();
        let prefixes = [
            r"(?i)^last \d+ days?\s+",
            r"(?i)^what(?:'s| is| are) (?:people saying about|happening with|going on with)\s+",
            r"(?i)^how (?:is|are)\s+",
            r"(?i)^tell me about\s+",
            r"(?i)^research\s+",
        ];
        for pattern in prefixes {
            if let Ok(re) = Regex::new(pattern) {
                current = re.replace(&current, "").to_string();
            }
        }
        current.trim().to_string()
    }

    fn noise_words() -> HashSet<&'static str> {
        [
            "the", "a", "an", "in", "on", "at", "of", "for", "and", "or", "to", "is", "are",
            "was", "were", "will", "be", "by", "with", "from", "as", "it", "its", "not", "no",
            "but", "if", "so", "do", "has", "had", "have", "this", "that", "what", "who",
            "west", "east", "north", "south", "central", "southern", "northern", "eastern",
            "western", "champion", "championship", "league", "division", "conference", "cup",
            "series", "team", "game", "match", "season", "win", "winner", "finals", "club",
            "island", "city", "park", "hill", "lake", "bay", "beach", "valley", "river",
            "mountain", "county", "state", "village", "town", "point", "creek", "springs",
            "heights", "ridge", "bridge", "harbor", "port", "station", "center", "square",
            "field", "forest", "garden", "tower", "school", "church", "camp", "ranch",
            "crossing", "shore", "rock", "summit", "falls", "grove", "haven", "market", "odds",
            "prediction", "forecast", "chance", "probability", "vs", "versus", "cli", "mcp",
            "protocol", "tool", "app", "code", "model", "ai", "api", "software", "plugin",
            "skill", "agent", "bot", "search", "research",
        ]
        .into_iter()
        .collect()
    }

    fn domain_words() -> HashSet<&'static str> {
        [
            "cli", "mcp", "protocol", "tool", "app", "code", "model", "ai", "api",
            "software", "plugin", "skill", "agent", "bot", "search", "research",
        ]
        .into_iter()
        .collect()
    }

    fn sweep_residue() -> HashSet<&'static str> {
        [
            "frontier", "developments", "development", "news", "trends", "trend", "latest",
            "industry", "space", "ecosystem", "landscape", "overview", "updates", "update",
            "future", "outlook", "sector", "field", "world",
        ]
        .into_iter()
        .collect()
    }

    fn low_signal_tokens() -> HashSet<&'static str> {
        low_signal_query_tokens()
    }

    pub fn expand_queries(topic: &str) -> Vec<String> {
        let core = extract_core_subject(topic);
        let mut queries = vec![core.clone()];
        let words: Vec<String> = core.split_whitespace().map(str::to_string).collect();
        let noise = noise_words();
        let low = low_signal_tokens();
        if words.len() >= 2 {
            for word in &words {
                let lower = word.to_ascii_lowercase();
                if word.len() > 1 && !low.contains(lower.as_str()) && !noise.contains(lower.as_str()) {
                    queries.push(word.clone());
                }
            }
        }
        if topic.trim().to_ascii_lowercase() != core.to_ascii_lowercase() {
            queries.push(topic.trim().to_string());
        }
        let mut seen = HashSet::new();
        let mut unique = Vec::new();
        for q in queries {
            let lower = q.trim().to_ascii_lowercase();
            if !lower.is_empty() && seen.insert(lower) {
                unique.push(q.trim().to_string());
            }
        }
        unique.truncate(6);
        unique
    }

    pub fn domain_stem(word: &str) -> Option<String> {
        let domains = domain_words();
        if domains.contains(word) {
            return Some(word.to_string());
        }
        if word.ends_with("ies") && word.len() > 4 {
            let stem = format!("{}y", &word[..word.len() - 3]);
            if domains.contains(stem.as_str()) {
                return Some(stem);
            }
        }
        if word.len() > 3 && word.ends_with("es") {
            let stem = &word[..word.len() - 2];
            if domains.contains(stem) {
                return Some(stem.to_string());
            }
        }
        if word.len() > 2 && word.ends_with('s') {
            let stem = &word[..word.len() - 1];
            if domains.contains(stem) {
                return Some(stem.to_string());
            }
        }
        None
    }

    pub fn informative_words(core_words: &[String]) -> Vec<String> {
        let noise = noise_words();
        core_words
            .iter()
            .filter(|w| !noise.contains(w.as_str()) && domain_stem(w).is_none())
            .cloned()
            .collect()
    }

    pub fn domain_word_fallback_allows(
        core_words: &[String],
        informative: &[String],
        title_lower: &str,
        title_words: &HashSet<String>,
    ) -> bool {
        let residue = sweep_residue();
        if informative.iter().any(|w| !residue.contains(w.as_str())) {
            return false;
        }
        let mut domain_stems = Vec::new();
        let mut seen = HashSet::new();
        for word in core_words {
            if let Some(stem) = domain_stem(word) {
                if seen.insert(stem.clone()) {
                    domain_stems.push(stem);
                }
            }
        }
        if domain_stems.is_empty() {
            return false;
        }
        for word in domain_stems {
            if title_words.contains(&word)
                || title_words.contains(&format!("{word}s"))
                || title_words.contains(&format!("{word}es"))
            {
                return true;
            }
            if word.len() >= 4 && title_lower.contains(&word) {
                return true;
            }
        }
        false
    }

    pub fn acronym_credit(core_words: &[String], title_words: &HashSet<String>) -> usize {
        let informative: HashSet<String> = informative_words(core_words).into_iter().collect();
        let mut credit = 0usize;
        let mut run: Vec<String> = Vec::new();
        for word in core_words.iter().chain(std::iter::once(&String::new())) {
            if informative.contains(word) {
                run.push(word.clone());
                continue;
            }
            if run.len() >= 3 {
                let acronym: String = run
                    .iter()
                    .filter_map(|w| w.chars().next())
                    .collect::<String>()
                    .to_ascii_lowercase();
                if acronym.chars().count() >= 3 && title_words.contains(&acronym) {
                    credit = credit.max(run.len());
                }
            }
            run.clear();
        }
        credit
    }

    fn normalized_words(value: &str) -> Vec<String> {
        let lowered = value.to_ascii_lowercase();
        let mapped: String = lowered
            .chars()
            .map(|ch| if ch.is_alphanumeric() || ch == '_' || ch.is_whitespace() { ch } else { ' ' })
            .collect();
        mapped
            .split_whitespace()
            .map(str::to_string)
            .collect()
    }

    pub fn passes_topic_filter(topic: &str, event_title: &str) -> bool {
        let core = extract_core_subject(topic).to_ascii_lowercase();
        let core_words: Vec<String> = normalized_words(&core)
            .into_iter()
            .filter(|w| w.chars().count() > 1)
            .collect();
        if core_words.is_empty() {
            return true;
        }
        let informative = informative_words(&core_words);
        if informative.is_empty() {
            return true;
        }
        let title_words_vec = normalized_words(event_title);
        let title_lower = title_words_vec.join(" ");
        let title_words: HashSet<String> = title_words_vec.into_iter().collect();
        let mut match_count = 0usize;
        for word in &informative {
            if title_words.contains(word) {
                match_count += 1;
                continue;
            }
            if word.chars().count() >= 4 && title_lower.contains(word.as_str()) {
                match_count += 1;
            }
        }
        if match_count < 2 {
            match_count = match_count.max(acronym_credit(&core_words, &title_words));
        }
        let min_matches = if informative.len() >= 3 { 2 } else { 1 };
        if match_count >= min_matches {
            return true;
        }
        domain_word_fallback_allows(&core_words, &informative, &title_lower, &title_words)
    }

    pub fn passes_any_informative_word(topic: &str, event_title: &str) -> bool {
        let core = extract_core_subject(topic).to_ascii_lowercase();
        let core_words: Vec<String> = normalized_words(&core)
            .into_iter()
            .filter(|w| w.chars().count() > 1)
            .collect();
        if core_words.is_empty() {
            return true;
        }
        let informative = informative_words(&core_words);
        if informative.is_empty() {
            return true;
        }
        let title_words_vec = normalized_words(event_title);
        let title_lower = title_words_vec.join(" ");
        let title_words: HashSet<String> = title_words_vec.into_iter().collect();
        for word in &informative {
            if title_words.contains(word) {
                return true;
            }
            if word.chars().count() >= 4 && title_lower.contains(word.as_str()) {
                return true;
            }
        }
        domain_word_fallback_allows(&core_words, &informative, &title_lower, &title_words)
    }

    pub fn filter_items_against_topic(topic: &str, items: &[Value]) -> Vec<Value> {
        if topic.is_empty() {
            return items.to_vec();
        }
        let filtered: Vec<Value> = items
            .iter()
            .filter(|item| {
                let title = get_str(item, "title");
                passes_any_informative_word(topic, &title)
            })
            .cloned()
            .collect();
        let dropped = items.len().saturating_sub(filtered.len());
        if dropped > 0 {
            log_stderr("PM", &format!("Post-merge topic filter dropped {dropped} Polymarket items against full topic '{topic}'"));
        }
        filtered
    }

    pub fn filter_source_items_against_topic(topic: &str, items: &[SourceItem]) -> Vec<SourceItem> {
        if topic.is_empty() {
            return items.to_vec();
        }
        items
            .iter()
            .filter(|item| passes_any_informative_word(topic, &item.title))
            .cloned()
            .collect()
    }

    pub fn filter_items_against_keywords(items: &[Value], keywords: &[String]) -> Vec<Value> {
        if keywords.is_empty() {
            return items.to_vec();
        }
        let normalized: Vec<String> = keywords
            .iter()
            .map(|kw| kw.trim().to_ascii_lowercase())
            .filter(|kw| !kw.is_empty())
            .collect();
        if normalized.is_empty() {
            return items.to_vec();
        }
        let filtered: Vec<Value> = items
            .iter()
            .filter(|item| {
                let title = get_str(item, "title").to_ascii_lowercase();
                normalized.iter().any(|kw| title.contains(kw))
            })
            .cloned()
            .collect();
        let dropped = items.len().saturating_sub(filtered.len());
        if dropped > 0 {
            log_stderr(
                "PM",
                &format!("Keyword filter dropped {dropped} Polymarket items; kept {} matching {normalized:?}", filtered.len()),
            );
        }
        filtered
    }

    pub fn filter_source_items_against_keywords(
        items: &[SourceItem],
        keywords: &[String],
    ) -> Vec<SourceItem> {
        if keywords.is_empty() {
            return items.to_vec();
        }
        let normalized: Vec<String> = keywords
            .iter()
            .map(|kw| kw.trim().to_ascii_lowercase())
            .filter(|kw| !kw.is_empty())
            .collect();
        if normalized.is_empty() {
            return items.to_vec();
        }
        items
            .iter()
            .filter(|item| {
                let title = item.title.to_ascii_lowercase();
                normalized.iter().any(|kw| title.contains(kw))
            })
            .cloned()
            .collect()
    }

    fn generic_tags() -> HashSet<&'static str> {
        ["sports", "politics", "crypto", "science", "culture", "pop culture"]
            .into_iter()
            .collect()
    }

    pub fn extract_domain_queries(topic: &str, events: &[Value]) -> Vec<String> {
        let query_words: HashSet<String> = extract_core_subject(topic)
            .to_ascii_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let generic = generic_tags();
        let mut tag_counts: BTreeMap<String, i64> = BTreeMap::new();
        for event in events {
            for tag in array_from(event.get("tags")) {
                let label = if tag.is_object() {
                    get_str(&tag, "label")
                } else {
                    value_str(Some(&tag))
                };
                if label.is_empty() {
                    continue;
                }
                let lower = label.to_ascii_lowercase();
                if generic.contains(lower.as_str()) || query_words.contains(&lower) {
                    continue;
                }
                *tag_counts.entry(label).or_insert(0) += 1;
            }
        }
        let mut sorted: Vec<(String, i64)> = tag_counts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1));
        sorted
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .take(2)
            .map(|(label, _)| label)
            .collect()
    }

    pub fn infer_query_intent(topic: &str) -> String {
        let text = topic.trim().to_ascii_lowercase();
        if let Ok(re) = Regex::new(r"\b(predict|prediction|odds|forecast|chance|probability|will .* win)\b") {
            if re.is_match(&text) {
                return "prediction".to_string();
            }
        }
        "breaking_news".to_string()
    }

    pub fn search_single_query(query: &str, page: i64) -> Value {
        let url = format!(
            "{GAMMA_SEARCH_URL}?{}",
            query_string(&[
                ("q", query),
                ("page", &page.to_string()),
                ("events_status", "active"),
                ("keep_closed_markets", "0"),
            ])
        );
        match http_get_json(&url, &[], 15, 2) {
            Ok(value) => value,
            Err(err) => {
                log_stderr("PM", &format!("Search failed for '{query}' page {page}: {}", err.message));
                json!({"events": [], "error": err.message})
            }
        }
    }

    pub fn run_queries_parallel(
        queries: &[String],
        pages: i64,
        all_events: &mut BTreeMap<String, (Value, usize)>,
        errors: &mut Vec<String>,
        start_idx: usize,
    ) {
        for (offset, query) in queries.iter().enumerate() {
            let query_idx = start_idx + offset;
            for page in 1..=pages {
                let response = search_single_query(query, page);
                if let Some(error) = response.get("error").filter(|v| truthy_config(Some(v))) {
                    errors.push(value_str(Some(error)));
                }
                for event in array_from(response.get("events")) {
                    let event_id = get_str(&event, "id");
                    if event_id.is_empty() {
                        continue;
                    }
                    match all_events.get(&event_id) {
                        Some((_, existing_idx)) if *existing_idx <= query_idx => {}
                        _ => {
                            all_events.insert(event_id, (event, query_idx));
                        }
                    }
                }
            }
        }
    }

    pub fn search_polymarket(
        topic: &str,
        _from_date: &str,
        _to_date: &str,
        depth: &str,
    ) -> Value {
        let pages = depth_config(depth);
        let cap = result_cap(depth);
        let queries = expand_queries(topic);
        let mut all_events: BTreeMap<String, (Value, usize)> = BTreeMap::new();
        let mut errors = Vec::new();
        run_queries_parallel(&queries, pages, &mut all_events, &mut errors, 0);
        let first_pass_events: Vec<Value> = all_events.values().map(|(event, _)| event.clone()).collect();
        let seen_queries: HashSet<String> = queries.iter().map(|q| q.to_ascii_lowercase()).collect();
        let domain_queries: Vec<String> = extract_domain_queries(topic, &first_pass_events)
            .into_iter()
            .filter(|dq| !seen_queries.contains(&dq.to_ascii_lowercase()))
            .collect();
        if !domain_queries.is_empty() {
            run_queries_parallel(
                &domain_queries,
                1,
                &mut all_events,
                &mut errors,
                queries.len(),
            );
        }
        let mut sorted_events: Vec<(Value, usize)> = all_events.into_values().collect();
        sorted_events.sort_by_key(|entry| entry.1);
        let merged_events: Vec<Value> = sorted_events.into_iter().map(|entry| entry.0).collect();
        let mut result = serde_json::Map::new();
        result.insert("events".to_string(), Value::Array(merged_events.clone()));
        result.insert("_cap".to_string(), json!(cap));
        if !errors.is_empty() && merged_events.is_empty() {
            result.insert("error".to_string(), json!(errors.iter().take(2).cloned().collect::<Vec<_>>().join("; ")));
        }
        Value::Object(result)
    }

    pub fn format_price_movement(market: &Value) -> Option<String> {
        let mut changes = vec![
            (get_f64(market, "oneDayPriceChange").abs(), get_f64(market, "oneDayPriceChange"), "today"),
            (get_f64(market, "oneWeekPriceChange").abs(), get_f64(market, "oneWeekPriceChange"), "this week"),
            (get_f64(market, "oneMonthPriceChange").abs(), get_f64(market, "oneMonthPriceChange"), "this month"),
        ];
        changes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let (abs_change, raw_change, period) = changes[0];
        if abs_change < 0.01 {
            return None;
        }
        let direction = if raw_change > 0.0 { "up" } else { "down" };
        Some(format!("{direction} {:.1}% {period}", abs_change * 100.0))
    }

    pub fn parse_outcome_prices(market: &Value) -> Vec<(String, f64)> {
        let outcomes_raw = market.get("outcomes").cloned().unwrap_or_else(|| json!([]));
        let prices_raw = market.get("outcomePrices").cloned().unwrap_or(Value::Null);
        if prices_raw.is_null() || prices_raw == json!("") {
            return Vec::new();
        }
        let outcomes: Vec<Value> = match &outcomes_raw {
            Value::String(s) => serde_json::from_str::<Value>(s)
                .ok()
                .map(|v| array_from(Some(&v)))
                .unwrap_or_default(),
            Value::Array(list) => list.clone(),
            _ => Vec::new(),
        };
        let prices: Vec<Value> = match &prices_raw {
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Array(list)) => list,
                _ => return Vec::new(),
            },
            Value::Array(list) => list.clone(),
            _ => return Vec::new(),
        };
        let mut result = Vec::new();
        for (index, price) in prices.iter().enumerate() {
            let Ok(p) = value_str(Some(price)).trim().parse::<f64>() else {
                continue;
            };
            let name = outcomes
                .get(index)
                .map(|v| value_str(Some(v)))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| format!("Outcome {}", index + 1));
            result.push((name, p));
        }
        result
    }

    pub fn shorten_question(question: &str) -> String {
        let q = question.trim().trim_end_matches('?').to_string();
        if let Ok(re) = Regex::new(r"(?i)^Will\s+(.+?)\s+(?:win|be|make|reach|have|lose|qualify|advance|strike|agree|pass|sign|get|become|remain|stay|leave|survive|next)\b") {
            if let Some(caps) = re.captures(&q) {
                if let Some(group) = caps.get(1) {
                    return group.as_str().trim().to_string();
                }
            }
        }
        if let Ok(re) = Regex::new(r"(?i)^Will\s+(.+?)\s+") {
            if let Some(caps) = re.captures(&q) {
                if let Some(group) = caps.get(1) {
                    if group.as_str().split_whitespace().count() <= 4 {
                        return group.as_str().trim().to_string();
                    }
                }
            }
        }
        let text: String = q.chars().take(40).collect();
        match Regex::new(r"(?i)^(?:a|an|the)\s+") {
            Ok(re) => re.replace(&text, "").to_string(),
            Err(_) => text,
        }
    }

    pub fn strong_phrase_match(core: &str, candidate: &str) -> bool {
        let candidate_norm = normalized_words(&candidate.to_ascii_lowercase()).join(" ");
        let core_norm = normalized_words(&core.to_ascii_lowercase()).join(" ");
        if candidate_norm.is_empty() || core_norm.is_empty() {
            return false;
        }
        let candidate_tokens: Vec<&str> = candidate_norm.split_whitespace().collect();
        let core_tokens: HashSet<&str> = core_norm.split_whitespace().collect();
        if candidate_tokens.len() >= 2 {
            return core_norm.contains(&candidate_norm) || candidate_norm.contains(&core_norm);
        }
        let token = candidate_tokens.first().copied().unwrap_or("");
        token.chars().count() > 2 && core_tokens.contains(token)
    }

    pub fn compute_text_similarity(topic: &str, title: &str, outcomes: Option<&[String]>) -> f64 {
        let core = extract_core_subject(topic).to_ascii_lowercase();
        let title_lower = title.to_ascii_lowercase();
        if core.is_empty() {
            return 0.5;
        }
        if title_lower.contains(&core) {
            return 1.0;
        }
        let core_words: Vec<String> = normalized_words(&core)
            .into_iter()
            .filter(|w| w.chars().count() > 1)
            .collect();
        let title_words: HashSet<String> = normalized_words(&title_lower).into_iter().collect();
        if acronym_credit(&core_words, &title_words) > 0 {
            return 1.0;
        }
        let query_type = infer_query_intent(topic);
        let title_score = token_overlap_relevance(&core, title);
        let mut best_score = title_score;
        if let Some(outcomes) = outcomes {
            for outcome_name in outcomes {
                let outcome_lower = outcome_name.to_ascii_lowercase();
                let mut outcome_score = token_overlap_relevance(&core, outcome_name);
                if strong_phrase_match(&core, &outcome_lower) {
                    let bonus = if outcome_lower.split_whitespace().count() >= 2 { 0.92 } else { 0.88 };
                    outcome_score = outcome_score.max(bonus);
                }
                if title_score < 0.3 {
                    let cap = if query_type == "prediction" { 0.55 } else { 0.24 };
                    outcome_score = outcome_score.min(cap);
                } else {
                    outcome_score = title_score.max(0.75 * title_score + 0.25 * outcome_score);
                }
                best_score = best_score.max(outcome_score);
            }
        }
        ((best_score * 100.0).round()) / 100.0
    }

    pub fn safe_float(val: Option<&Value>, default: f64) -> f64 {
        match val {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(default),
            Some(Value::Bool(_)) => default,
            _ => default,
        }
    }

    pub fn parse_polymarket_response(
        response: &Value,
        topic: &str,
        include_all_outcomes: bool,
        include_closed: bool,
    ) -> Vec<Value> {
        let events = array_from(response.get("events"));
        let mut items: Vec<Value> = Vec::new();
        let mut filtered_count = 0usize;
        for event in events {
            let event_id = get_str(&event, "id");
            let title = get_str(&event, "title");
            let slug = get_str(&event, "slug");
            if !include_closed {
                if get_bool(&event, "closed") {
                    continue;
                }
                if event.get("active").is_some() && !get_bool(&event, "active") {
                    continue;
                }
            }
            if !topic.is_empty() && !passes_topic_filter(topic, &title) {
                filtered_count += 1;
                continue;
            }
            let markets = array_from(event.get("markets"));
            if markets.is_empty() {
                continue;
            }
            let mut active_markets: Vec<Value> = Vec::new();
            for market in markets {
                if !include_closed {
                    if get_bool(&market, "closed") {
                        continue;
                    }
                    if market.get("active").is_some() && !get_bool(&market, "active") {
                        continue;
                    }
                }
                let liq = safe_float(market.get("liquidity"), 0.0);
                if include_closed || liq > 0.0 {
                    active_markets.push(market);
                }
            }
            if active_markets.is_empty() {
                continue;
            }
            active_markets.sort_by(|a, b| {
                safe_float(b.get("volume"), 0.0)
                    .partial_cmp(&safe_float(a.get("volume"), 0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let top_market = active_markets[0].clone();
            let mut all_outcome_names: Vec<String> = Vec::new();
            for market in &active_markets {
                for (name, price) in parse_outcome_prices(market) {
                    if price > 0.01 && !all_outcome_names.contains(&name) {
                        all_outcome_names.push(name);
                    }
                }
                let question = get_str(market, "question");
                if !question.is_empty() && question != title {
                    all_outcome_names.push(question);
                }
            }
            let mut outcome_prices = parse_outcome_prices(&top_market);
            let top_outcomes_are_binary = outcome_prices.len() == 2
                && outcome_prices
                    .iter()
                    .all(|(n, _)| matches!(n.to_ascii_lowercase().as_str(), "yes" | "no"))
                && outcome_prices
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case("yes"))
                && outcome_prices
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case("no"));
            if top_outcomes_are_binary && active_markets.len() > 1 {
                let mut synth: Vec<(String, f64)> = Vec::new();
                for market in &active_markets {
                    let q = get_str(market, "question");
                    if q.is_empty() {
                        continue;
                    }
                    let pairs = parse_outcome_prices(market);
                    if let Some((_, yes_price)) = pairs
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case("yes"))
                    {
                        if *yes_price > 0.005 {
                            synth.push((q, *yes_price));
                        }
                    }
                }
                if !synth.is_empty() {
                    synth.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                    outcome_prices = synth
                        .into_iter()
                        .map(|(q, p)| (shorten_question(&q), p))
                        .collect();
                }
            }
            let price_movement = format_price_movement(&top_market);
            let event_volume1mo = safe_float(event.get("volume1mo"), 0.0);
            let event_volume1wk = safe_float(event.get("volume1wk"), 0.0);
            let event_liquidity = safe_float(event.get("liquidity"), 0.0);
            let event_competitive = safe_float(event.get("competitive"), 0.0);
            let mut volume24hr = safe_float(event.get("volume24hr"), 0.0);
            if volume24hr == 0.0 {
                volume24hr = safe_float(top_market.get("volume24hr"), 0.0);
            }
            let mut liquidity = event_liquidity;
            if liquidity == 0.0 {
                liquidity = safe_float(top_market.get("liquidity"), 0.0);
            }
            let url = if !slug.is_empty() {
                format!("https://polymarket.com/event/{slug}")
            } else {
                format!("https://polymarket.com/event/{event_id}")
            };
            let updated_at = get_str(&event, "updatedAt");
            let date_str = if updated_at.len() >= 10 {
                Some(updated_at[..10].to_string())
            } else {
                None
            };
            let end_date = match top_market.get("endDate") {
                Some(Value::String(s)) if s.len() >= 10 => Some(s[..10].to_string()),
                _ => None,
            };
            let text_score = if topic.is_empty() {
                0.5
            } else {
                compute_text_similarity(
                    topic,
                    &title,
                    if all_outcome_names.is_empty() {
                        None
                    } else {
                        Some(all_outcome_names.as_slice())
                    },
                )
            };
            let vol_raw = if event_volume1mo != 0.0 {
                event_volume1mo
            } else if event_volume1wk != 0.0 {
                event_volume1wk
            } else {
                volume24hr
            };
            let vol_score = (vol_raw.ln_1p() / 16.0).min(1.0);
            let liq_score = (liquidity.ln_1p() / 14.0).min(1.0);
            let day_change = get_f64(&top_market, "oneDayPriceChange").abs() * 3.0;
            let week_change = get_f64(&top_market, "oneWeekPriceChange").abs() * 2.0;
            let month_change = get_f64(&top_market, "oneMonthPriceChange").abs();
            let max_change = day_change.max(week_change).max(month_change);
            let movement_score = (max_change * 5.0).min(1.0);
            let competitive_score = event_competitive;
            let market_quality = 0.50 * vol_score
                + 0.25 * liq_score
                + 0.15 * movement_score
                + 0.10 * competitive_score;
            let relevance = (text_score * (0.75 + 0.25 * market_quality)).min(1.0);
            if !topic.is_empty() && !outcome_prices.is_empty() {
                let core = extract_core_subject(topic).to_ascii_lowercase();
                let core_tokens: HashSet<&str> = core.split_whitespace().collect();
                let mut reordered = Vec::new();
                let mut rest = Vec::new();
                for pair in outcome_prices.iter().cloned() {
                    let name_lower = pair.0.to_ascii_lowercase();
                    let matched = core.contains(&name_lower)
                        || name_lower.contains(&core)
                        || core_tokens
                            .iter()
                            .any(|tok| tok.chars().count() > 2 && name_lower.contains(*tok));
                    if matched {
                        reordered.push(pair);
                    } else {
                        rest.push(pair);
                    }
                }
                if !reordered.is_empty() {
                    reordered.extend(rest);
                    outcome_prices = reordered;
                }
            }
            let top_outcomes: Vec<Value> = if include_all_outcomes {
                outcome_prices
                    .iter()
                    .map(|(n, p)| json!([n, p]))
                    .collect()
            } else {
                outcome_prices
                    .iter()
                    .take(3)
                    .map(|(n, p)| json!([n, p]))
                    .collect()
            };
            let remaining = outcome_prices.len().saturating_sub(3);
            let top_question = {
                let q = get_str(&top_market, "question");
                if q.is_empty() { title.clone() } else { q }
            };
            items.push(json!({
                "event_id": event_id,
                "title": title,
                "question": top_question,
                "url": url,
                "outcome_prices": top_outcomes,
                "outcomes_remaining": remaining,
                "price_movement": price_movement,
                "volume24hr": volume24hr,
                "volume1mo": event_volume1mo,
                "liquidity": liquidity,
                "date": date_str,
                "end_date": end_date,
                "relevance": ((relevance * 100.0).round()) / 100.0,
                "why_relevant": format!("Prediction market: {}", utf8_slice(&title, 60))
            }));
        }
        if filtered_count > 0 {
            log_stderr("PM", &format!("Filtered {filtered_count} noise events (topic: '{topic}')"));
        }
        items.sort_by(|a, b| {
            get_f64(b, "relevance")
                .partial_cmp(&get_f64(a, "relevance"))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if items.first().map(|item| get_f64(item, "relevance")).unwrap_or(0.0) < 0.15 && !items.is_empty() {
            return Vec::new();
        }
        items.retain(|item| get_f64(item, "relevance") >= 0.10);
        let cap = response.get("_cap").and_then(Value::as_u64).map(|v| v as usize).unwrap_or(items.len());
        items.truncate(cap);
        items
    }

    pub fn refetch_datum(item: &Value, datum_key: &str) -> Result<Value, String> {
        let event_id = {
            let metadata = item.get("metadata").cloned().unwrap_or_else(|| json!({}));
            get_str(&metadata, "event_id").trim().to_string()
        };
        let url = get_str(item, "url");
        let slug_re = Regex::new(r"/event/([^/?#]+)").ok();
        let slug_match = slug_re.as_ref().and_then(|re| re.captures(&url)).and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
        let cached_item_id = get_str(item, "item_id").trim().to_string();
        let expected_id = if event_id.is_empty()
            && !cached_item_id.is_empty()
            && cached_item_id.chars().all(|c| c.is_ascii_digit())
        {
            cached_item_id.clone()
        } else {
            String::new()
        };
        let payload: Value = if !event_id.is_empty() {
            http_get_json(
                &format!("{GAMMA_EVENTS_URL}/{}", quote_component(&event_id)),
                &[],
                10,
                2,
            )
            .map_err(|err| err.message)?
        } else if let Some(slug) = slug_match.as_ref() {
            if expected_id.is_empty() {
                return Err("Polymarket item carries no event id; slug equality alone cannot verify event identity".to_string());
            }
            http_get_json(
                &format!("{GAMMA_EVENTS_URL}?{}", query_string(&[("slug", slug)])),
                &[],
                10,
                2,
            )
            .map_err(|err| err.message)?
        } else {
            return Err("Polymarket item has no event id or slug".to_string());
        };
        let requested_slug = slug_match.clone();
        let matches_identity = |entry: &Value| -> bool {
            if let Some(slug) = requested_slug.as_ref() {
                if get_str(entry, "slug").trim() != slug.as_str() {
                    return false;
                }
            }
            if !expected_id.is_empty() && get_str(entry, "id").trim() != expected_id {
                return false;
            }
            true
        };
        let pick_event = |events: &[Value]| -> Option<Value> {
            let candidates: Vec<&Value> = events.iter().filter(|entry| entry.is_object()).collect();
            if requested_slug.is_none() {
                return candidates.first().map(|v| (*v).clone());
            }
            for entry in candidates {
                if matches_identity(entry) {
                    return Some(entry.clone());
                }
            }
            None
        };
        let event: Option<Value> = if let Some(list) = payload.as_array() {
            pick_event(list)
        } else if let Some(list) = payload.get("events").and_then(Value::as_array) {
            pick_event(list)
        } else if payload.is_object() {
            let slug_ok = requested_slug
                .as_ref()
                .map(|slug| {
                    let existing = get_str(&payload, "slug");
                    existing.is_empty() || existing.trim() == slug.as_str()
                })
                .unwrap_or(true);
            let id_ok = if expected_id.is_empty() {
                true
            } else {
                let existing = get_str(&payload, "id");
                existing.is_empty() || existing.trim() == expected_id
            };
            if slug_ok && id_ok {
                Some(payload.clone())
            } else {
                None
            }
        } else {
            None
        };
        let Some(event) = event else {
            return Err("Polymarket event was not found".to_string());
        };
        let markets = array_from(event.get("markets"));
        let has_active = markets.iter().any(|market| {
            market.is_object()
                && market.get("active").map(|v| truthy_config(Some(v))).unwrap_or(true)
                && !get_bool(market, "closed")
        });
        let parsed = parse_polymarket_response(
            &json!({"events": [event.clone()]}),
            "",
            true,
            !has_active,
        );
        let Some(refreshed) = parsed.first() else {
            return Err("Polymarket event is closed, unavailable, or malformed".to_string());
        };
        let pairs: Vec<(String, f64)> = array_from(refreshed.get("outcome_prices"))
            .into_iter()
            .filter_map(|pair| {
                let list = pair.as_array()?;
                let name = value_str(list.first());
                let price = value_to_f64(list.get(1), 0.0);
                Some((name, price))
            })
            .collect();
        let mut outcome_totals: BTreeMap<String, usize> = BTreeMap::new();
        for (name, _) in &pairs {
            *outcome_totals.entry(name.to_lowercase()).or_insert(0) += 1;
        }
        let mut outcome_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut values = serde_json::Map::new();
        for (name, price) in &pairs {
            let normalized = name.to_lowercase();
            let occurrence = outcome_counts.get(&normalized).copied().unwrap_or(0);
            outcome_counts.insert(normalized.clone(), occurrence + 1);
            let key = if outcome_totals.get(&normalized).copied().unwrap_or(0) > 1 {
                format!("{name}\u{1f}{occurrence}")
            } else {
                name.clone()
            };
            values.insert(key, json!(price));
        }
        if let Some(end_date) = refreshed.get("end_date").filter(|v| !v.is_null()) {
            values.insert("end_date".to_string(), end_date.clone());
        }
        let value: Value = if datum_key == "end_date" {
            values.get("end_date").cloned().unwrap_or(Value::Null)
        } else {
            let (outcome_name, occurrence) = if let Some((name, raw)) = datum_key.rsplit_once('\u{1f}') {
                (name.to_string(), raw.parse::<usize>().unwrap_or(0))
            } else {
                (datum_key.to_string(), 0)
            };
            let matches: Vec<f64> = pairs
                .iter()
                .filter(|(name, _)| name.to_lowercase() == outcome_name.to_lowercase())
                .map(|(_, price)| *price)
                .collect();
            matches.get(occurrence).map(|p| json!(p)).unwrap_or(Value::Null)
        };
        if value.is_null() {
            return Err(format!("Polymarket datum {datum_key:?} was not found"));
        }
        Ok(json!({
            "value": value,
            "values": Value::Object(values),
            "url": get_str(item, "url"),
            "timestamp": event.get("updatedAt").cloned().unwrap_or(Value::Null)
        }))
    }
}

pub mod reddit_arctic {
    use super::support::*;
    use super::*;
    use std::sync::{Mutex, OnceLock};

    pub const API: &str = "https://arctic-shift.photon-reddit.com/api/posts/ids";
    pub const SEARCH_API: &str = "https://arctic-shift.photon-reddit.com/api/posts/search";
    pub const BATCH: usize = 50;
    pub const TIMEOUT: u64 = 15;
    pub const MAX_BATCHES: usize = 3;
    pub const PACE_SECONDS: f64 = 0.4;
    pub const CACHE_MAX: usize = 4096;
    pub const LISTING_DEPTH_LIMITS_QUICK: usize = 10;
    pub const LISTING_DEPTH_LIMITS_DEFAULT: usize = 25;
    pub const LISTING_DEPTH_LIMITS_DEEP: usize = 50;

    fn cache() -> &'static Mutex<BTreeMap<String, JsonObject>> {
        static CACHE: OnceLock<Mutex<BTreeMap<String, JsonObject>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    pub fn clear_cache() {
        if let Ok(mut guard) = cache().lock() {
            guard.clear();
        }
    }

    pub fn fetch_scores(post_ids: &[String]) -> BTreeMap<String, JsonObject> {
        let mut out: BTreeMap<String, JsonObject> = BTreeMap::new();
        let mut todo: Vec<String> = Vec::new();
        if let Ok(guard) = cache().lock() {
            for pid in post_ids {
                if pid.is_empty() {
                    continue;
                }
                if let Some(entry) = guard.get(pid) {
                    out.insert(pid.clone(), entry.clone());
                } else if !todo.contains(pid) {
                    todo.push(pid.clone());
                }
            }
        }
        let mut batches: Vec<&[String]> = todo.chunks(BATCH).take(MAX_BATCHES).collect();
        for (index, batch) in batches.drain(..).enumerate() {
            if index > 0 {
                std::thread::sleep(Duration::from_secs_f64(PACE_SECONDS));
            }
            let url = format!("{API}?ids={}", batch.join(","));
            let headers = vec![("User-Agent".to_string(), BROWSER_USER_AGENT.to_string())];
            let data = match http_get_json(&url, &headers, TIMEOUT, 1) {
                Ok(value) => value,
                Err(err) => {
                    log_stderr("ArcticShift", &format!("lookup failed ({}); {} ids left unscored", err.message, batch.len()));
                    break;
                }
            };
            let Some(rows) = data.get("data").and_then(Value::as_array) else {
                log_stderr("ArcticShift", "unexpected response (rate-limited?)");
                break;
            };
            for row in rows {
                if !row.is_object() {
                    continue;
                }
                let rid = get_str(row, "id").trim_start_matches("t3_").to_string();
                if rid.is_empty() {
                    continue;
                }
                let mut entry = JsonObject::new();
                entry.insert("score".to_string(), json!(value_to_i64(row.get("score"), 0)));
                entry.insert("num_comments".to_string(), json!(value_to_i64(row.get("num_comments"), 0)));
                if let Ok(mut guard) = cache().lock() {
                    if guard.len() < CACHE_MAX {
                        guard.insert(rid.clone(), entry.clone());
                    }
                }
                out.insert(rid, entry);
            }
        }
        out
    }

    pub fn epoch_to_date(value: Option<&Value>) -> Option<String> {
        match value {
            Some(Value::Number(n)) => n
                .as_f64()
                .map(|ts| format_ymd(floor_div(ts as i64, 86400))),
            Some(Value::String(s)) => {
                let ts = s.trim().parse::<f64>().ok()?;
                Some(format_ymd(floor_div(ts as i64, 86400)))
            }
            _ => None,
        }
    }

    pub fn normalize_listing_row(row: &Value, query: &str) -> Value {
        let pid = get_str(row, "id").trim_start_matches("t3_").to_string();
        let permalink = get_str(row, "permalink");
        let title = get_str(row, "title");
        let score = value_to_i64(row.get("score"), 0);
        let num_comments = value_to_i64(row.get("num_comments"), 0);
        let mut author = get_str(row, "author");
        if author.is_empty() || author == "[deleted]" || author == "[removed]" {
            author = "[deleted]".to_string();
        }
        let url = if permalink.starts_with('/') {
            format!("https://www.reddit.com{permalink}")
        } else {
            permalink.clone()
        };
        let relevance = if query.is_empty() {
            0.0
        } else {
            ((token_overlap_relevance(query, &title) * 1000.0).round()) / 1000.0
        };
        let created_utc = row.get("created_utc").cloned().unwrap_or(Value::Null);
        let date = epoch_to_date(row.get("created_utc"));
        json!({
            "id": "",
            "title": title,
            "url": url,
            "score": score,
            "num_comments": num_comments,
            "subreddit": get_str(row, "subreddit"),
            "created_utc": created_utc,
            "author": author,
            "selftext": get_str(row, "selftext"),
            "date": date,
            "engagement": {"score": score, "num_comments": num_comments, "upvote_ratio": null},
            "relevance": relevance,
            "why_relevant": "Reddit listing (arctic-shift)",
            "metadata": {"post_id": pid}
        })
    }

    pub fn fetch_listings(
        subreddits: &[String],
        depth: &str,
        query: &str,
        sorts: Option<&Vec<String>>,
        _timeframe: &str,
        limit: Option<usize>,
    ) -> Vec<Value> {
        if subreddits.is_empty() {
            return Vec::new();
        }
        let base = limit.unwrap_or(match depth {
            "quick" => LISTING_DEPTH_LIMITS_QUICK,
            "deep" => LISTING_DEPTH_LIMITS_DEEP,
            _ => LISTING_DEPTH_LIMITS_DEFAULT,
        });
        let n = if sorts.map(|list| list.len() > 1).unwrap_or(false) {
            base * 2
        } else {
            base
        };
        let mut out: Vec<Value> = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(45);
        let mut fetched_count = 0usize;
        for raw_sub in subreddits {
            if std::time::Instant::now() >= deadline {
                break;
            }
            let sub = raw_sub.trim_start_matches("r/").trim().to_string();
            if sub.is_empty() || sub.eq_ignore_ascii_case("all") {
                continue;
            }
            if fetched_count > 0 {
                std::thread::sleep(Duration::from_secs_f64(PACE_SECONDS));
            }
            fetched_count += 1;
            let url = format!("{SEARCH_API}?{}", query_string(&[
                ("subreddit", &sub),
                ("limit", &n.to_string()),
                ("sort", "desc"),
            ]));
            let headers = vec![("User-Agent".to_string(), BROWSER_USER_AGENT.to_string())];
            let data = match http_get_json(&url, &headers, TIMEOUT, 1) {
                Ok(value) => value,
                Err(err) => {
                    log_stderr("ArcticShift", &format!("listing search failed r/{sub}: {}", err.message));
                    continue;
                }
            };
            let Some(rows) = data.get("data").and_then(Value::as_array) else {
                continue;
            };
            for row in rows {
                if !row.is_object() {
                    continue;
                }
                let post = normalize_listing_row(row, query);
                if !get_str(&post, "url").is_empty() {
                    out.push(post);
                }
            }
        }
        let mut seen = HashSet::new();
        let mut unique = Vec::new();
        for post in out {
            let url = get_str(&post, "url");
            if seen.insert(url) {
                unique.push(post);
            }
        }
        unique
    }
}

pub mod reddit_enrich {
    use super::support::*;
    use super::*;

    #[derive(Debug, Clone)]
    pub struct RedditRateLimitError {
        pub message: String,
    }

    impl std::fmt::Display for RedditRateLimitError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.message)
        }
    }

    pub fn extract_reddit_path(url: &str) -> Option<String> {
        let parsed = url::Url::parse(url).ok()?;
        let host = parsed.host_str()?.to_lowercase();
        if !host.contains("reddit.com") {
            return None;
        }
        Some(parsed.path().to_string())
    }

    pub fn fetch_thread_data(
        url: &str,
        mock_data: Option<&Value>,
        timeout: u64,
        retries: usize,
    ) -> Result<Option<Value>, RedditRateLimitError> {
        if let Some(mock) = mock_data {
            return Ok(Some(mock.clone()));
        }
        let Some(path) = extract_reddit_path(url) else {
            return Ok(None);
        };
        let json_url = if path.ends_with(".json") {
            format!("https://www.reddit.com{path}")
        } else {
            format!("https://www.reddit.com{}/.json", path.trim_end_matches('/'))
        };
        let headers = vec![("User-Agent".to_string(), BROWSER_USER_AGENT.to_string())];
        match http_get_json(&json_url, &headers, timeout, retries) {
            Ok(value) => Ok(Some(value)),
            Err(err) => {
                if err.status_code == Some(429) {
                    Err(RedditRateLimitError {
                        message: format!("Reddit rate limited (429) fetching {url}"),
                    })
                } else {
                    Ok(None)
                }
            }
        }
    }

    pub fn parse_thread_data(data: &Value) -> Value {
        let mut result = serde_json::Map::new();
        result.insert("submission".to_string(), Value::Null);
        result.insert("comments".to_string(), json!([]));
        let Some(items) = data.as_array() else {
            return Value::Object(result);
        };
        if items.is_empty() {
            return Value::Object(result);
        }
        if let Some(children) = items[0].get("data").and_then(|d| d.get("children")).and_then(Value::as_array) {
            if let Some(first) = children.first() {
                let sub_data = first.get("data").cloned().unwrap_or_else(|| json!({}));
                let selftext = get_str(&sub_data, "selftext");
                result.insert(
                    "submission".to_string(),
                    json!({
                        "score": sub_data.get("score").cloned().unwrap_or(Value::Null),
                        "num_comments": sub_data.get("num_comments").cloned().unwrap_or(Value::Null),
                        "upvote_ratio": sub_data.get("upvote_ratio").cloned().unwrap_or(Value::Null),
                        "created_utc": sub_data.get("created_utc").cloned().unwrap_or(Value::Null),
                        "permalink": sub_data.get("permalink").cloned().unwrap_or(Value::Null),
                        "title": sub_data.get("title").cloned().unwrap_or(Value::Null),
                        "selftext": utf8_slice(&selftext, 500)
                    }),
                );
            }
        }
        let mut comments: Vec<Value> = Vec::new();
        if items.len() >= 2 {
            if let Some(children) = items[1].get("data").and_then(|d| d.get("children")).and_then(Value::as_array) {
                for child in children {
                    if get_str(child, "kind") != "t1" {
                        continue;
                    }
                    let c_data = child.get("data").cloned().unwrap_or_else(|| json!({}));
                    let body = get_str(&c_data, "body");
                    if body.is_empty() {
                        continue;
                    }
                    let author = {
                        let value = get_str(&c_data, "author");
                        if value.is_empty() { "[deleted]".to_string() } else { value }
                    };
                    comments.push(json!({
                        "score": c_data.get("score").map(|v| value_to_i64(Some(v), 0)).unwrap_or(0),
                        "created_utc": c_data.get("created_utc").cloned().unwrap_or(Value::Null),
                        "author": author,
                        "body": utf8_slice(&body, 300),
                        "permalink": c_data.get("permalink").cloned().unwrap_or(Value::Null)
                    }));
                }
            }
        }
        result.insert("comments".to_string(), Value::Array(comments));
        Value::Object(result)
    }

    pub fn get_top_comments(comments: &[Value], limit: usize) -> Vec<Value> {
        let mut valid: Vec<Value> = comments
            .iter()
            .filter(|c| {
                let author = get_str(c, "author");
                author != "[deleted]" && author != "[removed]"
            })
            .cloned()
            .collect();
        valid.sort_by(|a, b| get_i64(b, "score").cmp(&get_i64(a, "score")));
        valid.truncate(limit);
        valid
    }

    pub fn extract_comment_insights(comments: &[Value], limit: usize) -> Vec<String> {
        let mut insights = Vec::new();
        let skip_patterns = [
            r"(?i)^(this|same|agreed|exactly|yep|nope|yes|no|thanks|thank you)\.?$",
            r"(?i)^lol|lmao|haha",
            r"(?i)^\[deleted\]",
            r"(?i)^\[removed\]",
        ];
        for comment in comments.iter().take(limit * 2) {
            let body = get_str(comment, "body").trim().to_string();
            if body.is_empty() || body.chars().count() < 30 {
                continue;
            }
            let lower = body.to_ascii_lowercase();
            let skip = skip_patterns.iter().any(|pattern| {
                Regex::new(pattern)
                    .map(|re| re.is_match(&lower))
                    .unwrap_or(false)
            });
            if skip {
                continue;
            }
            let mut insight = utf8_slice(&body, 150);
            if body.chars().count() > 150 {
                let mut found = false;
                for (i, ch) in insight.chars().enumerate() {
                    if (ch == '.' || ch == '!' || ch == '?') && i > 50 {
                        insight = insight.chars().take(i + 1).collect();
                        found = true;
                        break;
                    }
                }
                if !found {
                    insight = format!("{}...", insight.trim_end());
                }
            }
            insights.push(insight);
            if insights.len() >= limit {
                break;
            }
        }
        insights
    }

    pub fn enrich_reddit_item(
        item: &mut JsonObject,
        mock_thread_data: Option<&Value>,
        timeout: u64,
        retries: usize,
    ) -> Result<(), RedditRateLimitError> {
        let url = item.get("url").map(|v| value_str(Some(v))).unwrap_or_default();
        let Some(thread_data) = fetch_thread_data(&url, mock_thread_data, timeout, retries)? else {
            return Ok(());
        };
        let parsed = parse_thread_data(&thread_data);
        let submission = parsed.get("submission").cloned().unwrap_or(Value::Null);
        let comments = array_from(parsed.get("comments"));
        if submission.is_object() {
            let mut engagement = JsonObject::new();
            engagement.insert("score".to_string(), submission.get("score").cloned().unwrap_or(Value::Null));
            engagement.insert("num_comments".to_string(), submission.get("num_comments").cloned().unwrap_or(Value::Null));
            engagement.insert("upvote_ratio".to_string(), submission.get("upvote_ratio").cloned().unwrap_or(Value::Null));
            item.insert("engagement".to_string(), Value::Object(engagement));
            if let Some(date) = timestamp_to_date(submission.get("created_utc")) {
                item.insert("date".to_string(), json!(date));
            }
        }
        let top_comments = get_top_comments(&comments, 10);
        let mut comment_values = Vec::new();
        for c in &top_comments {
            let permalink = get_str(c, "permalink");
            let comment_url = if permalink.is_empty() {
                String::new()
            } else {
                format!("https://reddit.com{permalink}")
            };
            comment_values.push(json!({
                "score": get_i64(c, "score"),
                "date": timestamp_to_date(c.get("created_utc")),
                "author": get_str(c, "author"),
                "excerpt": utf8_slice(&get_str(c, "body"), 200),
                "url": comment_url
            }));
        }
        item.insert("top_comments".to_string(), Value::Array(comment_values));
        item.insert(
            "comment_insights".to_string(),
            json!(extract_comment_insights(&top_comments, 7)),
        );
        Ok(())
    }

    pub fn enrich_reddit_item_sc(item: &mut JsonObject, token: &str, _timeout: u64) -> bool {
        let url = item.get("url").map(|v| value_str(Some(v))).unwrap_or_default();
        if url.is_empty() {
            return false;
        }
        let raw_comments = super::reddit::fetch_post_comments(&url, token, None, false);
        if raw_comments.is_empty() {
            return false;
        }
        let mut top_comments: Vec<(i64, String, Option<String>, String, String)> = Vec::new();
        for c in raw_comments.iter().take(10) {
            let body = get_str(c, "body");
            if body.is_empty() || body == "[deleted]" || body == "[removed]" {
                continue;
            }
            let mut score = get_i64(c, "ups");
            if score == 0 {
                score = get_i64(c, "score");
            }
            let author = {
                let value = get_str(c, "author");
                if value.is_empty() { "[deleted]".to_string() } else { value }
            };
            let permalink = get_str(c, "permalink");
            let comment_url = if permalink.is_empty() {
                String::new()
            } else {
                format!("https://reddit.com{permalink}")
            };
            let date = timestamp_to_date(c.get("created_utc"));
            top_comments.push((score, author, date, utf8_slice(&body, 200), comment_url));
        }
        top_comments.sort_by(|a, b| b.0.cmp(&a.0));
        let comment_values: Vec<Value> = top_comments
            .iter()
            .map(|(score, author, date, excerpt, url)| {
                json!({"score": score, "date": date, "author": author, "excerpt": excerpt, "url": url})
            })
            .collect();
        let insights_input: Vec<Value> = top_comments
            .iter()
            .map(|(_, author, _, excerpt, _)| json!({"body": excerpt, "author": author}))
            .collect();
        item.insert("top_comments".to_string(), Value::Array(comment_values));
        item.insert(
            "comment_insights".to_string(),
            json!(extract_comment_insights(&insights_input, 7)),
        );
        true
    }
}

pub mod reddit_listing {
    use super::support::*;
    use super::*;

    pub const LISTING_SORTS_QUICK: &[&str] = &["top"];
    pub const LISTING_SORTS_DEFAULT: &[&str] = &["top", "hot"];
    pub const LISTING_SORTS_DEEP: &[&str] = &["top", "hot", "new"];
    pub const TIMEFRAME: &str = "month";
    pub const MAX_WORKERS: usize = 4;
    pub const LISTING_TIMEOUT: u64 = 15;

    pub fn listing_sorts(depth: &str) -> Vec<String> {
        let list = match depth {
            "quick" => LISTING_SORTS_QUICK,
            "deep" => LISTING_SORTS_DEEP,
            _ => LISTING_SORTS_DEFAULT,
        };
        list.iter().map(|s| (*s).to_string()).collect()
    }

    pub fn depth_limit(depth: &str) -> usize {
        match depth {
            "quick" => 10,
            "deep" => 50,
            _ => 25,
        }
    }

    fn generic_domain_terms() -> HashSet<&'static str> {
        ["ai", "artificial", "intelligence", "tech", "technology", "trending", "trend"]
            .into_iter()
            .collect()
    }

    pub fn matches_discovery_domain(domain: &str, text: &str) -> bool {
        let terms = |value: &str| -> HashSet<String> {
            let mut words = HashSet::new();
            for word in tokenize(value) {
                if word.len() > 4 && word.ends_with('s') && !word.ends_with("ss") {
                    words.insert(word[..word.len() - 1].to_string());
                }
                words.insert(word);
            }
            words
        };
        let domain_terms = terms(domain);
        let generic = generic_domain_terms();
        let anchors: HashSet<String> = domain_terms
            .iter()
            .filter(|word| !generic.contains(word.as_str()))
            .cloned()
            .collect();
        let search = if anchors.is_empty() { &domain_terms } else { &anchors };
        let text_terms = terms(text);
        search.iter().any(|word| text_terms.contains(word))
    }

    pub fn attr(tag: &str, name: &str) -> Option<String> {
        let pattern = format!(r#"\b{name}="([^"]*)""#);
        let re = Regex::new(&pattern).ok()?;
        let caps = re.captures(tag)?;
        let raw = caps.get(1)?.as_str();
        Some(html_unescape_basic(raw))
    }

    fn to_date(value: Option<&str>) -> Option<String> {
        normalize_date_string(value?)
    }

    fn to_epoch(value: Option<&str>) -> Option<f64> {
        let text = value?.trim();
        let days = parse_ymd_days(text)?;
        let secs = days * 86400;
        if text.contains('T') {
            if let Some(time_part) = text.split('T').nth(1) {
                let stripped = time_part.trim_end_matches('Z');
                let hms = stripped.split(|c: char| c == '+' || c == '-').next().unwrap_or(stripped);
                let pieces: Vec<&str> = hms.split(':').collect();
                let hours = pieces.first().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                let minutes = pieces.get(1).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                let seconds = pieces
                    .get(2)
                    .and_then(|v| v.split('.').next())
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(0);
                return Some((secs + hours * 3600 + minutes * 60 + seconds) as f64);
            }
        }
        Some(secs as f64)
    }

    pub fn post_id(permalink: &str) -> String {
        match Regex::new(r"/comments/([A-Za-z0-9]+)") {
            Ok(re) => re
                .captures(permalink)
                .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
                .unwrap_or_default(),
            Err(_) => String::new(),
        }
    }

    pub fn shreddit_error_recovered(error: &str, successes: &HashSet<(String, String)>) -> bool {
        let Ok(re) = Regex::new(r"(?i)^r/(\S+)\s+(\S+):") else {
            return false;
        };
        let Some(caps) = re.captures(error) else {
            return false;
        };
        let sub = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        let sort = caps.get(2).map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        successes.contains(&(sub, sort))
    }

    pub fn parse_cards(html_text: &str, query: &str) -> Vec<Value> {
        let mut posts = Vec::new();
        let Ok(card_re) = Regex::new(r"<shreddit-post(?=[\s>])[^>]*>") else {
            return posts;
        };
        for m in card_re.find_iter(html_text) {
            let tag = m.as_str();
            let permalink = attr(tag, "permalink").unwrap_or_default();
            if !permalink.contains("/comments/") {
                continue;
            }
            let score = attr(tag, "score").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let num_comments = attr(tag, "comment-count").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let title = attr(tag, "post-title").unwrap_or_default();
            let author_raw = attr(tag, "author").unwrap_or_else(|| "[deleted]".to_string());
            let author = if author_raw == "[deleted]" || author_raw == "[removed]" {
                "[deleted]".to_string()
            } else {
                author_raw
            };
            let subreddit = attr(tag, "subreddit-name").unwrap_or_default();
            let created = attr(tag, "created-timestamp");
            let url = format!("https://www.reddit.com{permalink}");
            let relevance = if query.is_empty() {
                0.0
            } else {
                ((token_overlap_relevance(query, &title) * 1000.0).round()) / 1000.0
            };
            posts.push(json!({
                "id": "",
                "title": title,
                "url": url,
                "score": score,
                "num_comments": num_comments,
                "subreddit": subreddit,
                "created_utc": to_epoch(created.as_deref()),
                "author": author,
                "selftext": "",
                "date": to_date(created.as_deref()),
                "engagement": {"score": score, "num_comments": num_comments, "upvote_ratio": null},
                "relevance": relevance,
                "why_relevant": "Reddit listing",
                "metadata": {"post_id": post_id(&permalink)}
            }));
        }
        posts
    }

    pub fn listing_url(subreddit: &str, sort: &str, timeframe: &str) -> String {
        let sub = subreddit.trim_start_matches("r/").trim();
        if sub.eq_ignore_ascii_case("all") {
            let mut url = format!("https://www.reddit.com/r/all/{sort}/");
            if sort == "top" {
                url.push_str(&format!("?t={timeframe}"));
            }
            return url;
        }
        let mut url = format!("https://www.reddit.com/svc/shreddit/community-more-posts/{sort}/?name={sub}");
        if sort == "top" {
            url.push_str(&format!("&t={timeframe}"));
        }
        url
    }

    pub fn fetch_one_with_status(
        subreddit: &str,
        sort: &str,
        query: &str,
        timeframe: &str,
    ) -> (Vec<Value>, Option<String>) {
        let url = listing_url(subreddit, sort, timeframe);
        let headers = vec![("User-Agent".to_string(), BROWSER_USER_AGENT.to_string()), ("Accept".to_string(), "text/html".to_string())];
        match http_get_text(&url, &headers, LISTING_TIMEOUT, 1) {
            Ok(text) => (parse_cards(&text, query), None),
            Err(err) => {
                let detail = if err.status_code == Some(403) {
                    "HTTP 403 forbidden".to_string()
                } else {
                    err.message
                };
                log_stderr("RedditListing", &format!("listing fetch failed r/{subreddit} {sort}: {detail}"));
                (Vec::new(), Some(detail.to_string()))
            }
        }
    }

    pub fn fetch_one(subreddit: &str, sort: &str, query: &str, timeframe: &str) -> Vec<Value> {
        fetch_one_with_status(subreddit, sort, query, timeframe).0
    }

    pub fn fetch_listings(
        subreddits: &[String],
        depth: &str,
        query: &str,
        sorts: Option<&Vec<String>>,
        timeframe: &str,
    ) -> Vec<Value> {
        if subreddits.is_empty() {
            return Vec::new();
        }
        let sort_list: Vec<String> = match sorts {
            Some(list) if !list.is_empty() => list.clone(),
            _ => listing_sorts(depth),
        };
        let mut all_posts: Vec<Value> = Vec::new();
        for sub in subreddits {
            for sort in &sort_list {
                let (items, _) = fetch_one_with_status(sub, sort, query, timeframe);
                all_posts.extend(items);
            }
        }
        let mut seen = HashSet::new();
        let mut unique = Vec::new();
        for post in all_posts {
            let url = get_str(&post, "url");
            if seen.insert(url) {
                unique.push(post);
            }
        }
        unique
    }

    pub fn fetch_discovery_listings(
        subreddits: &[String],
        query: &str,
        depth: &str,
    ) -> Value {
        if subreddits.is_empty() {
            return json!({"items": [], "errors": []});
        }
        let mut items: Vec<Value> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut successes: HashSet<(String, String)> = HashSet::new();
        for sub in subreddits {
            for sort in ["rising", "top"] {
                let (fetched, error) = fetch_one_with_status(sub, sort, query, "week");
                items.extend(fetched.clone());
                if let Some(err) = error {
                    errors.push(format!("r/{sub} {sort}: {err}"));
                } else if !fetched.is_empty() {
                    successes.insert((sub.to_ascii_lowercase(), sort.to_string()));
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut unique: Vec<Value> = Vec::new();
        for item in items {
            let url = get_str(&item, "url");
            if seen.insert(url) {
                unique.push(item);
            }
        }
        let sorts_vec = vec!["rising".to_string(), "top".to_string()];
        let mut arctic_items = super::reddit_arctic::fetch_listings(
            subreddits,
            depth,
            query,
            Some(&sorts_vec),
            "week",
            None,
        );
        if !query.is_empty() {
            arctic_items.retain(|item| {
                matches_discovery_domain(
                    query,
                    &format!("{} {}", get_str(item, "title"), get_str(item, "selftext")),
                )
            });
        }
        for item in arctic_items {
            let url = get_str(&item, "url");
            if seen.insert(url) {
                unique.push(item);
            }
        }
        if !errors.is_empty() && !successes.is_empty() {
            errors.retain(|error| !shreddit_error_recovered(error, &successes));
        }
        json!({"items": unique, "errors": errors})
    }

    pub fn score_index(subreddits: &[String], depth: &str) -> BTreeMap<String, JsonObject> {
        let mut index = BTreeMap::new();
        for post in fetch_listings(subreddits, depth, "", None, TIMEFRAME) {
            let pid = {
                let from_meta = post
                    .get("metadata")
                    .map(|m| get_str(m, "post_id"))
                    .unwrap_or_default();
                if from_meta.is_empty() {
                    post_id(&get_str(&post, "url"))
                } else {
                    from_meta
                }
            };
            if !pid.is_empty() {
                let mut entry = JsonObject::new();
                entry.insert("score".to_string(), json!(get_i64(&post, "score")));
                entry.insert("num_comments".to_string(), json!(get_i64(&post, "num_comments")));
                index.insert(pid, entry);
            }
        }
        index
    }
}

pub mod reddit_keyless {
    use super::support::*;
    use super::*;

    pub const ENRICH_BUDGET: i64 = 45;
    pub const MAX_ENRICH_WORKERS: usize = 4;
    pub const ENRICH_LIMITS_QUICK: usize = 4;
    pub const ENRICH_LIMITS_DEFAULT: usize = 8;
    pub const ENRICH_LIMITS_DEEP: usize = 12;
    pub const DEDICATED_SORTS: &[&str] = &["top", "hot", "new"];
    const RELEVANCE_FLOOR: f64 = 0.1;
    const MIN_ON_TOPIC: usize = 5;

    pub fn enrich_limit(depth: &str) -> usize {
        match depth {
            "quick" => ENRICH_LIMITS_QUICK,
            "deep" => ENRICH_LIMITS_DEEP,
            _ => ENRICH_LIMITS_DEFAULT,
        }
    }

    pub fn relevance_rank_key(post: &Value) -> f64 {
        let engagement = post.get("engagement").cloned().unwrap_or_else(|| json!({}));
        let total = get_f64(&engagement, "score") + get_f64(&engagement, "num_comments");
        let relevance = get_f64(post, "relevance");
        relevance + ((total.max(0.0) + 1.0).log10() / 20.0).min(0.25)
    }

    pub fn apply_scores(post: &mut Value, scored: &JsonObject) {
        if !post.is_object() {
            return;
        }
        let score = scored.get("score").cloned().unwrap_or(json!(0));
        let num_comments = scored.get("num_comments").cloned().unwrap_or(json!(0));
        if let Some(map) = post.as_object_mut() {
            map.insert("score".to_string(), score.clone());
            map.insert("num_comments".to_string(), num_comments.clone());
            let engagement = map
                .entry("engagement".to_string())
                .or_insert_with(|| json!({}));
            if let Some(eng_map) = engagement.as_object_mut() {
                eng_map.insert("score".to_string(), score);
                eng_map.insert("num_comments".to_string(), num_comments);
            }
        }
    }

    pub fn scored_listings(
        subreddits: &[String],
        depth: &str,
        query: &str,
        sorts: Option<&Vec<String>>,
    ) -> Vec<Value> {
        let mut posts = super::reddit_listing::fetch_listings(
            subreddits,
            depth,
            query,
            sorts,
            super::reddit_listing::TIMEFRAME,
        );
        if !subreddits.is_empty() {
            let arctic = super::reddit_arctic::fetch_listings(
                subreddits,
                depth,
                query,
                sorts,
                "month",
                None,
            );
            if !arctic.is_empty() {
                let mut seen: HashSet<String> = posts.iter().map(|p| get_str(p, "url")).collect();
                for p in arctic {
                    let url = get_str(&p, "url");
                    if seen.insert(url) {
                        posts.push(p);
                    }
                }
            }
        }
        posts
    }

    fn site_search(
        topic: &str,
        depth: &str,
        subreddits: Option<&Vec<String>>,
        _from_date: Option<&str>,
        _to_date: Option<&str>,
    ) -> Vec<Value> {
        let mut targets: Vec<String> = subreddits
            .map(|list| list.clone())
            .unwrap_or_else(|| vec!["all".to_string()]);
        if targets.is_empty() {
            targets.push("all".to_string());
        }
        super::reddit_listing::fetch_listings(
            &targets,
            depth,
            topic,
            Some(&vec!["top".to_string(), "relevance".to_string()]),
            "month",
        )
    }

    fn discover(
        topic: &str,
        depth: &str,
        subreddits: Option<&Vec<String>>,
        dedicated_subreddits: Option<&Vec<String>>,
        from_date: Option<&str>,
        to_date: Option<&str>,
    ) -> Vec<Value> {
        let mut dedicated_posts: Vec<Value> = Vec::new();
        if let Some(dedicated) = dedicated_subreddits.filter(|list| !list.is_empty()) {
            let sorts: Vec<String> = DEDICATED_SORTS.iter().map(|s| (*s).to_string()).collect();
            dedicated_posts = scored_listings(dedicated, depth, topic, Some(&sorts));
            for post in &mut dedicated_posts {
                if let Some(map) = post.as_object_mut() {
                    map.insert("dedicated".to_string(), json!(true));
                }
            }
        }
        let search_posts = site_search(topic, depth, subreddits, from_date, to_date);
        let listing_posts = match subreddits.filter(|list| !list.is_empty()) {
            Some(list) => scored_listings(list, depth, topic, None),
            None => Vec::new(),
        };
        let mut score_map: BTreeMap<String, JsonObject> = BTreeMap::new();
        for post in &listing_posts {
            let pid = post
                .get("metadata")
                .map(|m| get_str(m, "post_id"))
                .unwrap_or_default();
            if !pid.is_empty() {
                let mut entry = JsonObject::new();
                entry.insert("score".to_string(), json!(get_i64(post, "score")));
                entry.insert("num_comments".to_string(), json!(get_i64(post, "num_comments")));
                score_map.insert(pid, entry);
            }
        }
        let mut merged: Vec<Value> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for post in dedicated_posts.into_iter().chain(listing_posts.into_iter()) {
            let url = get_str(&post, "url");
            if seen.insert(url) {
                merged.push(post);
            }
        }
        for mut post in search_posts {
            let url = get_str(&post, "url");
            if seen.contains(&url) {
                continue;
            }
            let pid = super::reddit_listing::post_id(&url);
            if let Some(scored) = score_map.get(&pid) {
                apply_scores(&mut post, scored);
            }
            seen.insert(url);
            merged.push(post);
        }
        let need: Vec<String> = merged
            .iter()
            .filter(|post| {
                let engagement = post.get("engagement").cloned().unwrap_or_else(|| json!({}));
                get_f64(&engagement, "score") == 0.0
            })
            .map(|post| super::reddit_listing::post_id(&get_str(post, "url")))
            .filter(|pid| !pid.is_empty())
            .collect();
        if !need.is_empty() {
            let scores = super::reddit_arctic::fetch_scores(&need);
            for post in &mut merged {
                let engagement = post.get("engagement").cloned().unwrap_or_else(|| json!({}));
                if get_f64(&engagement, "score") != 0.0 {
                    continue;
                }
                let pid = super::reddit_listing::post_id(&get_str(post, "url"));
                if let Some(scored) = scores.get(&pid) {
                    apply_scores(post, scored);
                }
            }
        }
        merged
    }

    fn enrich_one(post: &mut Value) {
        let url = get_str(post, "url");
        if url.is_empty() {
            return;
        }
        let parsed = match super::reddit_enrich::fetch_thread_data(&url, None, 12, 1) {
            Ok(Some(data)) => super::reddit_enrich::parse_thread_data(&data),
            _ => return,
        };
        let comments = array_from(parsed.get("comments"));
        let top = super::reddit_enrich::get_top_comments(&comments, 10);
        if top.is_empty() {
            return;
        }
        let top_values: Vec<Value> = top
            .iter()
            .map(|c| {
                let permalink = get_str(c, "permalink");
                let comment_url = if permalink.is_empty() {
                    String::new()
                } else {
                    format!("https://reddit.com{permalink}")
                };
                json!({
                    "score": get_i64(c, "score"),
                    "date": timestamp_to_date(c.get("created_utc")),
                    "author": get_str(c, "author"),
                    "excerpt": utf8_slice(&get_str(c, "body"), 200),
                    "url": comment_url
                })
            })
            .collect();
        let insights = super::reddit_enrich::extract_comment_insights(&top, 7);
        if let Some(map) = post.as_object_mut() {
            map.insert("top_comments".to_string(), Value::Array(top_values));
            map.insert("comment_insights".to_string(), json!(insights));
            if let Some(sub) = parsed.get("submission").and_then(|s| s.get("num_comments")) {
                let num = value_to_i64(Some(sub), 0);
                map.insert("num_comments".to_string(), json!(num));
                let engagement = map.entry("engagement".to_string()).or_insert_with(|| json!({}));
                if let Some(eng_map) = engagement.as_object_mut() {
                    eng_map.insert("num_comments".to_string(), json!(num));
                }
            }
        }
    }

    fn enrich(mut posts: Vec<Value>, depth: &str) -> Vec<Value> {
        let limit = enrich_limit(depth);
        if posts.len() <= limit {
            for post in &mut posts {
                enrich_one(post);
            }
            return posts;
        }
        for post in posts.iter_mut().take(limit) {
            enrich_one(post);
        }
        posts
    }

    pub fn by_comments(posts: &[Value]) -> Vec<Value> {
        let mut sorted = posts.to_vec();
        sorted.sort_by(|a, b| {
            let count = |post: &Value| -> i64 {
                let eng = post.get("engagement").cloned().unwrap_or_else(|| json!({}));
                let eng_count = get_i64(&eng, "num_comments");
                if eng_count != 0 { eng_count } else { get_i64(post, "num_comments") }
            };
            count(b).cmp(&count(a))
        });
        sorted
    }

    pub fn slot_priority(topic: &str, posts: &[Value]) -> Vec<Value> {
        let prepared = PreparedQuery::new(topic);
        let mut matches = Vec::new();
        let mut misses = Vec::new();
        for post in posts {
            let text = format!("{} {}", get_str(post, "title"), get_str(post, "selftext"));
            let score = token_overlap_relevance_prepared(&prepared, &text, &[]);
            if score > 0.24 {
                matches.push(post.clone());
            } else {
                misses.push(post.clone());
            }
        }
        let mut out = by_comments(&matches);
        out.extend(by_comments(&misses));
        out
    }

    pub fn search_and_enrich(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        subreddits: Option<&Vec<String>>,
        dedicated_subreddits: Option<&Vec<String>>,
    ) -> Vec<Value> {
        let mut posts = discover(
            topic,
            depth,
            subreddits,
            dedicated_subreddits,
            Some(from_date),
            Some(to_date),
        );
        if posts.is_empty() {
            return Vec::new();
        }
        posts.retain(|post| match post.get("date").and_then(Value::as_str) {
            None => true,
            Some(date) if date.is_empty() => true,
            Some(date) => date >= from_date && date <= to_date,
        });
        let before = posts.len();
        let on_topic: Vec<Value> = posts
            .iter()
            .filter(|post| get_bool(post, "dedicated") || get_f64(post, "relevance") >= RELEVANCE_FLOOR)
            .cloned()
            .collect();
        if on_topic.len() >= MIN_ON_TOPIC {
            posts = on_topic;
        } else {
            let nonzero: Vec<Value> = posts
                .iter()
                .filter(|post| get_bool(post, "dedicated") || get_f64(post, "relevance") > 0.0)
                .cloned()
                .collect();
            if !nonzero.is_empty() {
                posts = nonzero;
            }
        }
        if posts.len() < before {
            log_stderr("RedditKeyless", &format!("Relevance floor dropped {} off-topic posts", before - posts.len()));
        }
        posts.sort_by(|a, b| {
            let key = |post: &Value| {
                let eng = post.get("engagement").cloned().unwrap_or_else(|| json!({}));
                (
                    get_f64(&eng, "score"),
                    get_f64(post, "relevance"),
                    get_str(post, "date"),
                )
            };
            let ka = key(a);
            let kb = key(b);
            kb.0.partial_cmp(&ka.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| kb.1.partial_cmp(&ka.1).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| kb.2.cmp(&ka.2))
        });
        posts = slot_priority(topic, &posts);
        posts = enrich(posts, depth);
        posts.sort_by(|a, b| {
            relevance_rank_key(b)
                .partial_cmp(&relevance_rank_key(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (index, post) in posts.iter_mut().enumerate() {
            if let Some(map) = post.as_object_mut() {
                map.insert("id".to_string(), json!(format!("R{}", index + 1)));
            }
        }
        posts
    }
}

pub mod reddit {
    use super::schema::SourceItem;
    use super::support::*;
    use super::*;
    use std::sync::{Mutex, OnceLock};

    pub const SCRAPECREATORS_BASE: &str = "https://api.scrapecreators.com/v1/reddit";
    pub const RELEVANCE_FLOOR: f64 = 0.1;
    pub const MIN_ON_TOPIC: usize = 5;

    pub fn depth_config(depth: &str) -> (usize, usize, usize) {
        match depth {
            "quick" => (1, 2, 3),
            "deep" => (3, 5, 8),
            _ => (2, 3, 5),
        }
    }

    fn noise_words() -> HashSet<String> {
        [
            "best", "top", "good", "great", "awesome", "killer", "latest", "new", "news",
            "update", "updates", "trending", "hottest", "popular", "practices", "features",
            "tips", "recommendations", "advice", "prompt", "prompts", "prompting", "methods",
            "strategies", "approaches", "how", "to", "the", "a", "an", "for", "with", "of",
            "in", "on", "is", "are", "what", "which", "guide", "tutorial", "using",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn scrapecreators_headers(token: &str) -> Vec<(String, String)> {
        vec![
            ("x-api-key".to_string(), token.to_string()),
            ("User-Agent".to_string(), USER_AGENT.to_string()),
        ]
    }

    pub fn classify_run_failure(detail: &str) -> String {
        let text = detail.to_ascii_lowercase();
        for marker in ["interstitial", "blocked by reddit", "too many requests"] {
            if text.contains(marker) {
                return "rate-limited".to_string();
            }
        }
        for marker in ["login required", "invalid token", "expired token"] {
            if text.contains(marker) {
                return "auth-failed".to_string();
            }
        }
        classify_failure(None, detail)
    }

    pub fn extract_core_subject(topic: &str) -> String {
        let noise = noise_words();
        super::query::extract_core_subject_with(topic, Some(&noise), None, false)
    }

    pub fn expand_reddit_queries(topic: &str, depth: &str) -> Vec<String> {
        let core = extract_core_subject(topic);
        let mut queries = vec![core.clone()];
        let original_clean = topic.trim().trim_end_matches(|c: char| c == '?' || c == '!' || c == '.');
        if core.to_ascii_lowercase() != original_clean.to_ascii_lowercase()
            && original_clean.split_whitespace().count() <= 8
        {
            queries.push(original_clean.to_string());
        }
        let qtype = super::query::infer_query_intent(topic);
        if qtype == "product" {
            queries.push(format!("{core} review OR recommendation OR best"));
        }
        if qtype == "comparison" {
            queries.push(format!("{core} worth it OR vs OR compared"));
        }
        if (depth == "default" || depth == "deep") && (qtype == "product" || qtype == "opinion") {
            queries.push(format!("{core} worth it OR thoughts OR review"));
        }
        if depth == "deep" && (qtype == "product" || qtype == "opinion" || qtype == "how_to") {
            queries.push(format!("{core} issues OR problems OR bug OR broken"));
        }
        queries
    }

    fn utility_subs() -> HashSet<&'static str> {
        [
            "namethatsong", "findthatsong", "tipofmytongue", "whatisthissong",
            "helpmefind", "whatisthisthing", "whatsthissong", "findareddit",
            "subredditdrama",
        ]
        .into_iter()
        .collect()
    }

    pub fn discover_subreddits(results: &[Value], topic: &str, max_subs: usize) -> Vec<String> {
        let core = if topic.is_empty() {
            String::new()
        } else {
            extract_core_subject(topic)
        };
        let core_words: HashSet<String> = if core.is_empty() {
            HashSet::new()
        } else {
            core.to_ascii_lowercase().split_whitespace().map(str::to_string).collect()
        };
        let utility = utility_subs();
        let mut scores: BTreeMap<String, f64> = BTreeMap::new();
        for post in results {
            let sub = extract_subreddit_name(post.get("subreddit"));
            if sub.is_empty() {
                continue;
            }
            let mut base = 1.0;
            let sub_lower = sub.to_ascii_lowercase();
            if core_words.iter().any(|w| {
                w.chars().count() > 2 && sub_lower.contains(w.as_str())
            }) {
                base += 2.0;
            }
            if utility.contains(sub_lower.as_str()) {
                base *= 0.3;
            }
            let ups = {
                let first = post
                    .get("ups")
                    .filter(|v| !v.is_null())
                    .or_else(|| post.get("score").filter(|v| !v.is_null()))
                    .or_else(|| post.get("votes").filter(|v| !v.is_null()));
                value_to_i64(first, 0)
            };
            if ups > 100 {
                base += 0.5;
            }
            *scores.entry(sub).or_insert(0.0) += base;
        }
        let mut list: Vec<(String, f64)> = scores.into_iter().collect();
        list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        list.into_iter().take(max_subs).map(|(sub, _)| sub).collect()
    }

    pub fn parse_date(value: Option<&Value>) -> Option<String> {
        let raw = value?;
        if raw.is_null() || raw == &json!("") || raw == &json!(0) {
            return None;
        }
        match raw {
            Value::String(s) => normalize_date_string(s),
            Value::Number(n) => n
                .as_f64()
                .filter(|v| *v > 0.0)
                .and_then(|ts| timestamp_to_date(Some(&json!(ts)))),
            _ => None,
        }
    }

    pub fn extract_subreddit_name(value: Option<&Value>) -> String {
        match value {
            Some(value) if value.is_object() => {
                let name = get_str(value, "name");
                if !name.is_empty() {
                    name.trim().to_string()
                } else {
                    get_str(value, "display_name").trim().to_string()
                }
            }
            Some(v) => value_str(Some(v)).trim().to_string(),
            None => String::new(),
        }
    }

    pub fn extract_score(post: &Value) -> i64 {
        for key in ["ups", "score", "votes"] {
            if let Some(value) = post.get(key).filter(|v| !v.is_null()) {
                return value_to_i64(Some(value), 0);
            }
        }
        0
    }

    pub fn extract_date(post: &Value) -> Option<String> {
        let first = post
            .get("created_utc")
            .filter(|v| truthy_config(Some(v)))
            .or_else(|| post.get("created_at").filter(|v| truthy_config(Some(v))))
            .or_else(|| post.get("created_at_iso").filter(|v| truthy_config(Some(v))));
        parse_date(first)
    }

    pub fn normalize_reddit_id(raw_id: &str) -> String {
        raw_id.trim_start_matches("t3_").to_string()
    }

    pub fn total_engagement(item: &Value) -> i64 {
        let eng = item.get("engagement").cloned().unwrap_or_else(|| json!({}));
        get_i64(&eng, "score") + get_i64(&eng, "num_comments")
    }

    pub fn relevance_rank_key(item: &Value) -> f64 {
        let rel = get_f64(item, "relevance");
        let total = total_engagement(item).max(0) as f64;
        let bonus = ((total + 1.0).log10() / 20.0).min(0.25);
        rel + bonus
    }

    pub fn compute_post_relevance(query: &str, title: &str, selftext: &str) -> f64 {
        let title_score = token_overlap_relevance(query, title);
        if selftext.trim().is_empty() {
            return title_score;
        }
        let body_score = token_overlap_relevance(query, selftext);
        let support = title_score.max(body_score);
        ((0.75 * title_score + 0.25 * support) * 100.0).round() / 100.0
    }

    pub fn normalize_post(post: &Value, idx: usize, source_label: &str, query: &str) -> Value {
        let permalink = get_str(post, "permalink");
        let mut url = if !permalink.is_empty() {
            format!("https://www.reddit.com{permalink}")
        } else {
            get_str(post, "url")
        };
        if !url.is_empty() && !url.contains("reddit.com") {
            url = String::new();
        }
        let title = get_str(post, "title").trim().to_string();
        let selftext = get_str(post, "selftext");
        let relevance = if query.is_empty() {
            0.7
        } else {
            compute_post_relevance(query, &title, &selftext)
        };
        let subreddit = extract_subreddit_name(post.get("subreddit"));
        let engagement = json!({
            "score": extract_score(post),
            "num_comments": post.get("num_comments").map(|v| value_to_i64(Some(v), 0)).unwrap_or(0),
            "upvote_ratio": post.get("upvote_ratio").cloned().unwrap_or(Value::Null)
        });
        json!({
            "id": format!("R{idx}"),
            "reddit_id": normalize_reddit_id(&get_str(post, "id")),
            "title": title,
            "url": url,
            "subreddit": subreddit,
            "date": extract_date(post),
            "engagement": engagement,
            "relevance": relevance,
            "why_relevant": format!("Reddit {source_label} search"),
            "selftext": utf8_slice(&selftext, 500)
        })
    }

    pub fn global_search(query: &str, token: &str, sort: &str, timeframe: &str) -> Vec<Value> {
        let url = format!(
            "{SCRAPECREATORS_BASE}/search?{}",
            query_string(&[("query", query), ("sort", sort), ("timeframe", timeframe)])
        );
        match http_get_json(&url, &scrapecreators_headers(token), 30, 2) {
            Ok(data) => {
                let posts = data
                    .get("posts")
                    .filter(|v| !v.is_null())
                    .or_else(|| data.get("data"))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                array_from(Some(&posts))
            }
            Err(err) => {
                if matches!(err.status_code, Some(401) | Some(402) | Some(403)) {
                    return Vec::new();
                }
                log_stderr("Reddit", &format!("Global search error: {}", err.message));
                Vec::new()
            }
        }
    }

    pub fn subreddit_search(
        subreddit: &str,
        query: &str,
        token: &str,
        sort: &str,
        timeframe: &str,
    ) -> Vec<Value> {
        let url = format!(
            "{SCRAPECREATORS_BASE}/subreddit/search?{}",
            query_string(&[
                ("subreddit", subreddit),
                ("query", query),
                ("sort", sort),
                ("timeframe", timeframe),
            ])
        );
        match http_get_json(&url, &scrapecreators_headers(token), 30, 2) {
            Ok(data) => {
                let posts = data
                    .get("posts")
                    .filter(|v| !v.is_null())
                    .or_else(|| data.get("data"))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                array_from(Some(&posts))
            }
            Err(err) => {
                if matches!(err.status_code, Some(401) | Some(402) | Some(403)) {
                    return Vec::new();
                }
                log_stderr("Reddit", &format!("Subreddit search error for r/{subreddit}: {}", err.message));
                Vec::new()
            }
        }
    }

    pub fn fetch_post_comments(
        url: &str,
        token: &str,
        deadline_monotonic: Option<f64>,
        cancel: bool,
    ) -> Vec<Value> {
        if cancel {
            return Vec::new();
        }
        if let Some(deadline) = deadline_monotonic {
            let now = current_unix_millis() as f64 / 1000.0;
            if now >= deadline {
                return Vec::new();
            }
        }
        let endpoint = format!(
            "{SCRAPECREATORS_BASE}/post/comments?{}",
            query_string(&[("url", url)])
        );
        match http_get_json(&endpoint, &scrapecreators_headers(token), 30, 2) {
            Ok(data) => {
                let comments = data
                    .get("comments")
                    .filter(|v| !v.is_null())
                    .or_else(|| data.get("data"))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                array_from(Some(&comments))
            }
            Err(err) => {
                if matches!(err.status_code, Some(401) | Some(402) | Some(403)) {
                    return Vec::new();
                }
                log_stderr("Reddit", &format!("Comment fetch error: {}", err.message));
                Vec::new()
            }
        }
    }

    pub fn dedupe_posts(posts: &[Value]) -> Vec<Value> {
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut seen_urls: HashSet<String> = HashSet::new();
        let mut unique = Vec::new();
        for post in posts {
            let rid = get_str(post, "reddit_id");
            let url = get_str(post, "url");
            if !rid.is_empty() && seen_ids.contains(&rid) {
                continue;
            }
            if !url.is_empty() && seen_urls.contains(&url) {
                continue;
            }
            if !rid.is_empty() {
                seen_ids.insert(rid);
            }
            if !url.is_empty() {
                seen_urls.insert(url);
            }
            unique.push(post.clone());
        }
        unique
    }

    pub fn days_to_reddit_bucket(days: f64) -> String {
        let covered = days + 1.0;
        if covered <= 1.0 {
            "day"
        } else if covered <= 7.0 {
            "week"
        } else if covered <= 31.0 {
            "month"
        } else if covered <= 366.0 {
            "year"
        } else {
            "all"
        }
        .to_string()
    }

    pub fn window_to_time_filter(from_date: &str, to_date: &str) -> String {
        let (Some(start), Some(end)) = (parse_ymd_days(from_date), parse_ymd_days(to_date)) else {
            return "month".to_string();
        };
        let span_days = ((end - start).max(0)) as f64;
        let today = today_days();
        let age_days = ((today - start).max(0)) as f64;
        days_to_reddit_bucket(span_days.max(age_days))
    }

    fn merge_items(all_items: &mut Vec<Value>, items: Vec<Value>, label: &str, query: &str) {
        for (j, post) in items.iter().enumerate() {
            let idx = all_items.len() + j + 1;
            all_items.push(normalize_post(post, idx, label, query));
        }
    }

    pub fn search_reddit(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
        subreddits: Option<&Vec<String>>,
    ) -> Value {
        let Some(token) = token.filter(|t| !t.trim().is_empty()) else {
            return json!({"items": [], "error": "No SCRAPECREATORS_API_KEY configured"});
        };
        let (max_global, max_sub, _) = depth_config(depth);
        let timeframe = window_to_time_filter(from_date, to_date);
        let intent = super::query::infer_query_intent(topic);
        let queries = expand_reddit_queries(topic, depth);
        let core = extract_core_subject(topic);
        let mut all_items: Vec<Value> = Vec::new();
        let mut all_raw_posts: Vec<Value> = Vec::new();
        if let Some(subs) = subreddits.filter(|list| !list.is_empty()) {
            for sub in subs {
                let posts = subreddit_search(sub, &core, token, "relevance", &timeframe);
                merge_items(&mut all_items, posts, &format!("r/{sub}"), &core);
            }
        }
        for (i, query) in queries.iter().take(max_global).enumerate() {
            let sort = if intent == "product" || intent == "comparison" {
                "top"
            } else if i == 0 {
                "relevance"
            } else {
                "top"
            };
            let posts = global_search(query, token, sort, &timeframe);
            all_raw_posts.extend(posts);
        }
        for (i, post) in all_raw_posts.iter().enumerate() {
            all_items.push(normalize_post(post, i + 1, "global", &core));
        }
        let subreddit_budget = if intent == "how_to" { 0 } else { max_sub };
        let discovered = discover_subreddits(&all_raw_posts, topic, subreddit_budget);
        for sub in discovered.iter().take(subreddit_budget) {
            let posts = subreddit_search(sub, &core, token, "relevance", &timeframe);
            merge_items(&mut all_items, posts, &format!("r/{sub}"), &core);
        }
        let mut all_items = dedupe_posts(&all_items);
        let mut in_range: Vec<Value> = Vec::new();
        for item in &all_items {
            match item.get("date").and_then(Value::as_str) {
                Some(date) if !date.is_empty() => {
                    if date >= from_date && date <= to_date {
                        in_range.push(item.clone());
                    }
                }
                _ => in_range.push(item.clone()),
            }
        }
        if !in_range.is_empty() {
            all_items = in_range;
        }
        let before = all_items.len();
        let on_topic: Vec<Value> = all_items
            .iter()
            .filter(|item| get_f64(item, "relevance") >= RELEVANCE_FLOOR)
            .cloned()
            .collect();
        if on_topic.len() >= MIN_ON_TOPIC {
            all_items = on_topic;
        } else {
            let nonzero: Vec<Value> = all_items
                .iter()
                .filter(|item| get_f64(item, "relevance") > 0.0)
                .cloned()
                .collect();
            if !nonzero.is_empty() {
                all_items = nonzero;
            }
        }
        if all_items.len() < before {
            log_stderr("Reddit", &format!("Relevance floor dropped {} off-topic posts", before - all_items.len()));
        }
        all_items.sort_by(|a, b| {
            relevance_rank_key(b)
                .partial_cmp(&relevance_rank_key(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (index, item) in all_items.iter_mut().enumerate() {
            if let Some(map) = item.as_object_mut() {
                map.insert("id".to_string(), json!(format!("R{}", index + 1)));
            }
        }
        json!({"items": all_items})
    }

    pub fn enrich_with_comments(
        mut items: Vec<Value>,
        token: &str,
        depth: &str,
        budget_seconds: i64,
    ) -> Vec<Value> {
        let (_, _, max_comments) = depth_config(depth);
        if items.is_empty() || token.is_empty() || max_comments == 0 || budget_seconds <= 0 {
            return items;
        }
        let mut ranked_indices: Vec<usize> = (0..items.len()).collect();
        ranked_indices.sort_by(|a, b| total_engagement(&items[*b]).cmp(&total_engagement(&items[*a])));
        let top_indices: Vec<usize> = ranked_indices.into_iter().take(max_comments).collect();
        let deadline = current_unix_millis() as f64 / 1000.0 + budget_seconds as f64;
        for index in top_indices {
            let url = get_str(&items[index], "url");
            if url.is_empty() {
                continue;
            }
            let raw_comments = fetch_post_comments(&url, token, Some(deadline), false);
            if raw_comments.is_empty() {
                continue;
            }
            let mut top_comments: Vec<(i64, String, Option<String>, String, String)> = Vec::new();
            let mut insights: Vec<String> = Vec::new();
            for (ci, c) in raw_comments.iter().take(10).enumerate() {
                let body = get_str(c, "body");
                if body.is_empty() || body == "[deleted]" || body == "[removed]" {
                    continue;
                }
                let mut score = get_i64(c, "ups");
                if score == 0 {
                    score = get_i64(c, "score");
                }
                let author = {
                    let value = get_str(c, "author");
                    if value.is_empty() { "[deleted]".to_string() } else { value }
                };
                let permalink = get_str(c, "permalink");
                let comment_url = if permalink.is_empty() {
                    String::new()
                } else {
                    format!("https://reddit.com{permalink}")
                };
                let max_excerpt = if ci == 0 { 400 } else { 300 };
                let date = parse_date(c.get("created_utc"));
                top_comments.push((score, author.clone(), date, utf8_slice(&body, max_excerpt), comment_url));
                if body.chars().count() >= 30 && author != "[deleted]" && author != "[removed]" && author != "AutoModerator" {
                    let mut insight = utf8_slice(&body, 150);
                    if body.chars().count() > 150 {
                        let mut found = false;
                        for (i, ch) in insight.chars().enumerate() {
                            if (ch == '.' || ch == '!' || ch == '?') && i > 50 {
                                insight = insight.chars().take(i + 1).collect();
                                found = true;
                                break;
                            }
                        }
                        if !found {
                            insight = format!("{}...", insight.trim_end());
                        }
                    }
                    insights.push(insight);
                }
            }
            top_comments.sort_by(|a, b| b.0.cmp(&a.0));
            let values: Vec<Value> = top_comments
                .iter()
                .take(10)
                .map(|(score, author, date, excerpt, url)| {
                    json!({"score": score, "date": date, "author": author, "excerpt": excerpt, "url": url})
                })
                .collect();
            if let Some(map) = items[index].as_object_mut() {
                map.insert("top_comments".to_string(), Value::Array(values));
                map.insert("comment_insights".to_string(), json!(insights.iter().take(10).cloned().collect::<Vec<_>>()));
            }
        }
        items
    }

    pub fn search_and_enrich(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
        subreddits: Option<&Vec<String>>,
    ) -> Value {
        let mut result = search_reddit(topic, from_date, to_date, depth, token, subreddits);
        let items = array_from(result.get("items"));
        if !items.is_empty() {
            if let Some(token) = token.filter(|t| !t.trim().is_empty()) {
                let enriched = enrich_with_comments(items, token, depth, 60);
                if let Some(map) = result.as_object_mut() {
                    map.insert("items".to_string(), Value::Array(enriched));
                }
            }
        }
        result
    }

    fn memo() -> &'static Mutex<BTreeMap<String, (bool, Value)>> {
        static MEMO: OnceLock<Mutex<BTreeMap<String, (bool, Value)>>> = OnceLock::new();
        MEMO.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    pub fn reset_scrapecreators_memo() {
        if let Ok(mut guard) = memo().lock() {
            guard.clear();
        }
    }

    pub fn search_and_enrich_memo(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
        subreddits: Option<&Vec<String>>,
    ) -> Value {
        let mut sorted_subs = subreddits.cloned().unwrap_or_default();
        sorted_subs.sort();
        let key = format!("{topic}\u{1f}{from_date}\u{1f}{to_date}\u{1f}{depth}\u{1f}{}", sorted_subs.join(","));
        if let Ok(guard) = memo().lock() {
            if let Some((_, value)) = guard.get(&key) {
                return value.clone();
            }
        }
        let result = search_and_enrich(topic, from_date, to_date, depth, token, subreddits);
        if let Ok(mut guard) = memo().lock() {
            guard.insert(key, (true, result.clone()));
        }
        result
    }

    pub fn parse_reddit_response(response: &Value) -> Vec<Value> {
        array_from(response.get("items"))
    }

    pub fn _first_of(values: &[Option<&Value>], default: Option<&Value>) -> Value {
        for value in values {
            if let Some(v) = value {
                if !v.is_null() {
                    return (*v).clone();
                }
            }
        }
        default.cloned().unwrap_or(Value::Null)
    }

    pub fn _log(msg: &str) {
        log_stderr("Reddit", msg);
    }

    pub fn _parse_date(value: Option<&Value>) -> Option<String> {
        parse_date(value)
    }

    pub fn _extract_subreddit_name(value: Option<&Value>) -> String {
        extract_subreddit_name(value)
    }

    pub fn _extract_score(post: &Value) -> i64 {
        extract_score(post)
    }

    pub fn _extract_date(post: &Value) -> Option<String> {
        extract_date(post)
    }

    pub fn _normalize_reddit_id(raw_id: &str) -> String {
        normalize_reddit_id(raw_id)
    }

    pub fn _total_engagement(item: &Value) -> i64 {
        total_engagement(item)
    }

    pub fn _relevance_rank_key(item: &Value) -> f64 {
        relevance_rank_key(item)
    }

    pub fn _normalize_post(post: &Value, idx: usize, source_label: &str, query: &str) -> Value {
        normalize_post(post, idx, source_label, query)
    }

    pub fn _compute_post_relevance(query: &str, title: &str, selftext: &str) -> f64 {
        compute_post_relevance(query, title, selftext)
    }

    pub fn _global_search(query: &str, token: &str, sort: &str, timeframe: &str) -> Vec<Value> {
        global_search(query, token, sort, timeframe)
    }

    pub fn _subreddit_search(subreddit: &str, query: &str, token: &str, sort: &str, timeframe: &str) -> Vec<Value> {
        subreddit_search(subreddit, query, token, sort, timeframe)
    }

    pub fn _dedupe_posts(posts: &[Value]) -> Vec<Value> {
        dedupe_posts(posts)
    }

    pub fn _days_to_reddit_bucket(days: f64) -> String {
        days_to_reddit_bucket(days)
    }

    pub fn _window_to_time_filter(from_date: &str, to_date: &str) -> String {
        window_to_time_filter(from_date, to_date)
    }

    pub fn _extract_core_subject(topic: &str) -> String {
        extract_core_subject(topic)
    }

    pub fn _sc_memo_outcome(entry: (bool, Value), _replay_failures: bool) -> Result<Value, String> {
        if entry.0 {
            Ok(entry.1)
        } else {
            Err("memoized failure".to_string())
        }
    }

    pub fn _placeholder_source_item(_item: &SourceItem) {}
}

pub mod perplexity {
    use super::providers;
    use super::support::*;
    use super::*;

    pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
    pub const PERPLEXITY_AGENT_URL: &str = "https://api.perplexity.ai/v1/agent";
    pub const PERPLEXITY_SEARCH_URL: &str = "https://api.perplexity.ai/search";
    pub const PERPLEXITY_MODE_AGENT: &str = "agent";
    pub const PERPLEXITY_MODE_SONAR: &str = "sonar";
    pub const PERPLEXITY_MODE_SEARCH: &str = "search";
    pub const PERPLEXITY_MODE_BOTH: &str = "both";
    pub const PERPLEXITY_DEFAULT_AGENT_TIMEOUT_SECONDS: i64 = 120;
    pub const PERPLEXITY_DEFAULT_DEEP_TIMEOUT_SECONDS: i64 = 600;
    pub const PERPLEXITY_DEEP_INITIAL_POLL_DELAY_SECONDS: f64 = 5.0;
    pub const PERPLEXITY_DEEP_MAX_POLL_DELAY_SECONDS: f64 = 60.0;
    pub const PERPLEXITY_DEFAULT_AGENT_MODEL: &str = "perplexity/sonar";
    pub const OPENROUTER_MODEL_SONAR_PRO: &str = "perplexity/sonar-pro";
    pub const OPENROUTER_MODEL_DEEP_RESEARCH: &str = "perplexity/sonar-deep-research";
    pub const PERPLEXITY_DEFAULT_ANTHROPIC_MAX_OUTPUT_TOKENS: i64 = 4096;
    pub const PERPLEXITY_CONTROLLED_PROFILE: &str = "last30days-controlled-web-search/v1";
    pub const PERPLEXITY_PRESET_PROFILE: &str = "perplexity-agent-preset";
    pub const CONTROLLED_AGENT_INSTRUCTIONS: &str = "Use the supplied web search tool for current, source-grounded research. Keep the answer concise. Cite source-backed claims in the answer. Do not use tools other than those supplied in this request.";

    #[derive(Debug, Clone)]
    pub struct AgentBackgroundTimeout {
        pub metadata: Value,
    }

    impl AgentBackgroundTimeout {
        pub fn new(metadata: Value) -> Self {
            Self { metadata }
        }
        pub fn message(&self) -> String {
            let timeout = self
                .metadata
                .get("backgroundTimeoutSeconds")
                .filter(|v| !v.is_null())
                .map(|v| value_str(Some(v)))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "unknown".to_string());
            format!("Agent background run exceeded {timeout}s wall timeout")
        }
    }

    #[derive(Debug, Clone)]
    pub struct AgentBackgroundFailed {
        pub metadata: Value,
    }

    impl AgentBackgroundFailed {
        pub fn new(metadata: Value) -> Self {
            Self { metadata }
        }
        pub fn message(&self) -> String {
            let detail = self
                .metadata
                .get("backgroundErrorMessage")
                .map(|v| value_str(Some(v)))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "Agent background run failed".to_string());
            detail
        }
    }

    #[derive(Debug, Clone)]
    pub struct AgentBackgroundPollError {
        pub metadata: Value,
    }

    impl AgentBackgroundPollError {
        pub fn new(metadata: Value) -> Self {
            Self { metadata }
        }
        pub fn message(&self) -> String {
            let detail = self
                .metadata
                .get("backgroundPollError")
                .map(|v| value_str(Some(v)))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "Agent background poll failed".to_string());
            detail
        }
    }

    pub fn log(message: &str) {
        log_stderr("Perplexity", message);
    }

    pub fn domain(url: &str) -> String {
        domain_from_url(url).unwrap_or_default()
    }

    fn config_text(config: &Value, key: &str) -> String {
        config_str(config, key).trim().to_string()
    }

    fn csv_values(raw: &str, limit: Option<usize>) -> Vec<String> {
        let mut values: Vec<String> = raw
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        if let Some(limit) = limit {
            values.truncate(limit);
        }
        values
    }

    pub fn positive_int_local(
        raw: Option<&Value>,
        default: i64,
        min_value: i64,
        max_value: Option<i64>,
    ) -> i64 {
        positive_int(raw, default, min_value, max_value)
    }

    pub fn mmddyyyy(date: Option<&str>) -> Option<String> {
        let date = date?;
        let (y, m, d) = parse_ymd(date)?;
        Some(format!("{m:02}/{d:02}/{y:04}"))
    }

    pub fn usage(data: &Value) -> Value {
        match data.get("usage") {
            Some(Value::Object(map)) => Value::Object(map.clone()),
            _ => json!({}),
        }
    }

    fn error_artifact_from_http(err: &HttpError) -> Value {
        let mut artifact = serde_json::Map::new();
        artifact.insert("error".to_string(), json!("HTTPError"));
        artifact.insert("message".to_string(), json!(utf8_slice(&err.message, 200)));
        if let Some(code) = err.status_code {
            artifact.insert("statusCode".to_string(), json!(code));
        }
        Value::Object(artifact)
    }

    pub fn error_artifact(exc: &str, status_code: Option<u16>) -> Value {
        let mut artifact = serde_json::Map::new();
        artifact.insert("error".to_string(), json!(exc));
        artifact.insert("message".to_string(), json!(utf8_slice(exc, 200)));
        if let Some(code) = status_code {
            artifact.insert("statusCode".to_string(), json!(code));
        }
        Value::Object(artifact)
    }

    pub fn provider(config: &Value) -> Option<(String, String)> {
        let api_key = config_text(config, "PERPLEXITY_API_KEY");
        if !api_key.is_empty() {
            return Some(("perplexity".to_string(), api_key));
        }
        let openrouter_key = config_text(config, "OPENROUTER_API_KEY");
        if !openrouter_key.is_empty() {
            return Some(("openrouter".to_string(), openrouter_key));
        }
        None
    }

    pub fn mode(config: &Value, deep: bool, provider_name: &str) -> String {
        if deep {
            return if provider_name == "perplexity" {
                PERPLEXITY_MODE_AGENT.to_string()
            } else {
                PERPLEXITY_MODE_SONAR.to_string()
            };
        }
        let configured = config_text(config, "LAST30DAYS_PERPLEXITY_MODE");
        let mode = if configured.is_empty() {
            PERPLEXITY_MODE_AGENT.to_string()
        } else {
            configured.to_ascii_lowercase()
        };
        if provider_name == "openrouter" {
            if mode == PERPLEXITY_MODE_SEARCH || mode == PERPLEXITY_MODE_BOTH {
                log(&format!(
                    "LAST30DAYS_PERPLEXITY_MODE={mode} requires PERPLEXITY_API_KEY; using the OpenRouter Sonar fallback"
                ));
            }
            return PERPLEXITY_MODE_SONAR.to_string();
        }
        if mode == PERPLEXITY_MODE_SONAR {
            log("LAST30DAYS_PERPLEXITY_MODE=sonar is deprecated; using the Agent API controlled profile");
            return PERPLEXITY_MODE_AGENT.to_string();
        }
        if !matches!(mode.as_str(), "agent" | "search" | "both") {
            log(&format!("Unsupported LAST30DAYS_PERPLEXITY_MODE={mode:?}; using agent"));
            return PERPLEXITY_MODE_AGENT.to_string();
        }
        mode
    }

    pub fn agent_preset(config: &Value, deep: bool) -> Option<String> {
        if deep {
            return Some("high".to_string());
        }
        let preset = config_text(config, "LAST30DAYS_PERPLEXITY_AGENT_PRESET").to_ascii_lowercase();
        if preset.is_empty() {
            return None;
        }
        if matches!(preset.as_str(), "fast" | "low" | "medium" | "high") {
            return Some(preset);
        }
        log(&format!(
            "Unsupported LAST30DAYS_PERPLEXITY_AGENT_PRESET={preset:?}; using the controlled profile"
        ));
        None
    }

    pub fn agent_model(config: &Value) -> String {
        let legacy = config_text(config, "LAST30DAYS_PERPLEXITY_MODEL");
        if !legacy.is_empty() {
            log("LAST30DAYS_PERPLEXITY_MODEL is a legacy Sonar setting and is ignored by the Agent API; set LAST30DAYS_PERPLEXITY_AGENT_MODEL for an explicit Agent model");
        }
        let model = config_text(config, "LAST30DAYS_PERPLEXITY_AGENT_MODEL");
        if model.is_empty() {
            PERPLEXITY_DEFAULT_AGENT_MODEL.to_string()
        } else {
            model
        }
    }

    pub fn agent_timeout(config: &Value) -> i64 {
        positive_int(
            config.get("LAST30DAYS_PERPLEXITY_AGENT_TIMEOUT_SECONDS"),
            PERPLEXITY_DEFAULT_AGENT_TIMEOUT_SECONDS,
            1,
            Some(600),
        )
    }

    pub fn safe_error_message(data: &Value) -> Option<String> {
        match data.get("error") {
            Some(Value::String(s)) => Some(utf8_slice(s, 200)),
            Some(Value::Object(map)) => {
                for key in ["message", "detail", "code"] {
                    if let Some(Value::String(s)) = map.get(key) {
                        if !s.is_empty() {
                            return Some(utf8_slice(s, 200));
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn safe_incomplete_reason(data: &Value) -> Option<String> {
        let details = data.get("incomplete_details")?.as_object()?;
        let reason = details.get("reason")?.as_str()?;
        if reason.is_empty() {
            None
        } else {
            Some(utf8_slice(reason, 100))
        }
    }

    pub fn search_type(config: &Value) -> Result<Option<String>, String> {
        let value = config_text(config, "LAST30DAYS_PERPLEXITY_SEARCH_TYPE").to_ascii_lowercase();
        if value.is_empty() {
            return Ok(None);
        }
        if value == "web" || value == "fast" {
            Ok(Some(value))
        } else {
            Err("LAST30DAYS_PERPLEXITY_SEARCH_TYPE must be web or fast".to_string())
        }
    }

    pub fn build_search_payload(
        query: &str,
        date_range: (&str, &str),
        config: &Value,
    ) -> Result<Value, String> {
        let (from_date, to_date) = date_range;
        let mut payload = serde_json::Map::new();
        payload.insert("query".to_string(), json!(query));
        payload.insert(
            "max_results".to_string(),
            json!(positive_int(
                config.get("LAST30DAYS_PERPLEXITY_MAX_RESULTS"),
                10,
                1,
                Some(20)
            )),
        );
        let context_size = config_text(config, "LAST30DAYS_PERPLEXITY_SEARCH_CONTEXT_SIZE").to_ascii_lowercase();
        if let Some(st) = search_type(config)? {
            payload.insert("search_type".to_string(), json!(st));
        }
        if matches!(context_size.as_str(), "low" | "medium" | "high") {
            payload.insert("search_context_size".to_string(), json!(context_size));
        }
        let country = config_text(config, "LAST30DAYS_PERPLEXITY_COUNTRY").to_ascii_uppercase();
        if country.len() == 2 {
            payload.insert("country".to_string(), json!(country));
        }
        let domains = csv_values(
            &config_text(config, "LAST30DAYS_PERPLEXITY_DOMAIN_FILTER"),
            Some(20),
        );
        if !domains.is_empty() {
            payload.insert("search_domain_filter".to_string(), json!(domains));
        }
        let languages = csv_values(
            &config_text(config, "LAST30DAYS_PERPLEXITY_LANGUAGE_FILTER"),
            Some(20),
        );
        if !languages.is_empty() {
            payload.insert("search_language_filter".to_string(), json!(languages));
        }
        let after = mmddyyyy(Some(from_date));
        let before = mmddyyyy(Some(to_date));
        if let Some(after) = after.clone() {
            payload.insert("search_after_date_filter".to_string(), json!(after));
        }
        if let Some(before) = before.clone() {
            payload.insert("search_before_date_filter".to_string(), json!(before));
        }
        let recency = config_text(config, "LAST30DAYS_PERPLEXITY_RECENCY_FILTER").to_ascii_lowercase();
        if matches!(recency.as_str(), "hour" | "day" | "week" | "month" | "year")
            && after.is_none()
            && before.is_none()
        {
            payload.insert("search_recency_filter".to_string(), json!(recency));
        }
        Ok(Value::Object(payload))
    }

    pub fn build_web_search_tool(
        date_range: (&str, &str),
        config: &Value,
    ) -> Result<Value, String> {
        let (from_date, to_date) = date_range;
        let mut tool = serde_json::Map::new();
        tool.insert("type".to_string(), json!("web_search"));
        tool.insert(
            "max_results".to_string(),
            json!(positive_int(
                config.get("LAST30DAYS_PERPLEXITY_MAX_RESULTS"),
                10,
                1,
                Some(20)
            )),
        );
        let context_size = config_text(config, "LAST30DAYS_PERPLEXITY_SEARCH_CONTEXT_SIZE").to_ascii_lowercase();
        if let Some(st) = search_type(config)? {
            tool.insert("search_type".to_string(), json!(st));
        }
        if matches!(context_size.as_str(), "low" | "medium" | "high") {
            tool.insert("search_context_size".to_string(), json!(context_size));
        }
        let country = config_text(config, "LAST30DAYS_PERPLEXITY_COUNTRY").to_ascii_uppercase();
        if country.len() == 2 {
            tool.insert("user_location".to_string(), json!({"country": country}));
        }
        let mut filters = serde_json::Map::new();
        let domains = csv_values(
            &config_text(config, "LAST30DAYS_PERPLEXITY_DOMAIN_FILTER"),
            Some(20),
        );
        if !domains.is_empty() {
            filters.insert("search_domain_filter".to_string(), json!(domains));
        }
        let after = mmddyyyy(Some(from_date));
        let before = mmddyyyy(Some(to_date));
        if let Some(after) = after.clone() {
            filters.insert("search_after_date_filter".to_string(), json!(after));
        }
        if let Some(before) = before.clone() {
            filters.insert("search_before_date_filter".to_string(), json!(before));
        }
        let recency = config_text(config, "LAST30DAYS_PERPLEXITY_RECENCY_FILTER").to_ascii_lowercase();
        if matches!(recency.as_str(), "hour" | "day" | "week" | "month" | "year")
            && after.is_none()
            && before.is_none()
        {
            filters.insert("search_recency_filter".to_string(), json!(recency));
        }
        if !filters.is_empty() {
            tool.insert("filters".to_string(), Value::Object(filters));
        }
        if !config_text(config, "LAST30DAYS_PERPLEXITY_LANGUAGE_FILTER").is_empty() {
            log("LAST30DAYS_PERPLEXITY_LANGUAGE_FILTER has no Agent API equivalent and applies only to Search API mode");
        }
        let search_mode = config_text(config, "LAST30DAYS_PERPLEXITY_SEARCH_MODE").to_ascii_lowercase();
        if !search_mode.is_empty() && search_mode != "web" {
            log("LAST30DAYS_PERPLEXITY_SEARCH_MODE has no Agent API equivalent; using web search");
        }
        Ok(Value::Object(tool))
    }

    pub fn safe_request(payload: &Value) -> Value {
        let mut request = serde_json::Map::new();
        for key in ["model", "preset", "max_steps", "max_output_tokens", "background"] {
            if let Some(value) = payload.get(key) {
                request.insert(key.to_string(), value.clone());
            }
        }
        if let Some(reasoning) = payload.get("reasoning") {
            if let Some(effort) = reasoning.get("effort").and_then(Value::as_str) {
                request.insert("reasoning".to_string(), json!({"effort": effort}));
            }
        }
        if let Some(tool_choice) = payload.get("tool_choice") {
            if get_str(tool_choice, "type") == "web_search"
                && tool_choice.as_object().map(|m| m.len() == 1).unwrap_or(false)
            {
                request.insert("tool_choice".to_string(), json!({"type": "web_search"}));
            }
        }
        if let Some(tools) = payload.get("tools").and_then(Value::as_array) {
            let filtered: Vec<Value> = tools
                .iter()
                .filter(|tool| tool.is_object() && get_str(tool, "type") == "web_search")
                .map(|tool| {
                    let mut out = serde_json::Map::new();
                    for key in [
                        "type",
                        "max_results",
                        "search_context_size",
                        "search_type",
                        "user_location",
                        "filters",
                    ] {
                        if let Some(value) = tool.get(key) {
                            out.insert(key.to_string(), value.clone());
                        }
                    }
                    Value::Object(out)
                })
                .collect();
            request.insert("tools".to_string(), Value::Array(filtered));
        }
        Value::Object(request)
    }

    pub fn build_agent_payload(
        prompt: &str,
        date_range: (&str, &str),
        config: &Value,
        deep: bool,
    ) -> Result<(Value, Value), String> {
        let preset = agent_preset(config, deep);
        if let Some(preset) = preset {
            let mut payload = serde_json::Map::new();
            payload.insert("preset".to_string(), json!(preset));
            payload.insert("input".to_string(), json!(prompt));
            payload.insert(
                "tools".to_string(),
                json!([build_web_search_tool(date_range, config)?]),
            );
            if deep {
                payload.insert("background".to_string(), json!(true));
            }
            let payload_value = Value::Object(payload);
            let selection = json!({
                "profile": PERPLEXITY_PRESET_PROFILE,
                "preset": preset,
                "dynamicPreset": true,
                "request": safe_request(&payload_value)
            });
            return Ok((payload_value, selection));
        }
        let mut payload = serde_json::Map::new();
        let model = agent_model(config);
        payload.insert("model".to_string(), json!(model));
        payload.insert("instructions".to_string(), json!(CONTROLLED_AGENT_INSTRUCTIONS));
        payload.insert("input".to_string(), json!(prompt));
        payload.insert(
            "tools".to_string(),
            json!([build_web_search_tool(date_range, config)?]),
        );
        payload.insert("tool_choice".to_string(), json!({"type": "web_search"}));
        payload.insert(
            "max_steps".to_string(),
            json!(positive_int(
                config.get("LAST30DAYS_PERPLEXITY_AGENT_MAX_STEPS"),
                5,
                1,
                Some(15)
            )),
        );
        if model.to_ascii_lowercase().starts_with("anthropic/") {
            payload.insert(
                "max_output_tokens".to_string(),
                json!(positive_int(
                    config.get("LAST30DAYS_PERPLEXITY_AGENT_MAX_OUTPUT_TOKENS"),
                    PERPLEXITY_DEFAULT_ANTHROPIC_MAX_OUTPUT_TOKENS,
                    1,
                    Some(32768)
                )),
            );
        }
        let effort = config_text(config, "LAST30DAYS_PERPLEXITY_REASONING_EFFORT").to_ascii_lowercase();
        if matches!(effort.as_str(), "minimal" | "low" | "medium" | "high") {
            payload.insert("reasoning".to_string(), json!({"effort": effort}));
        }
        let payload_value = Value::Object(payload);
        let selection = json!({
            "profile": PERPLEXITY_CONTROLLED_PROFILE,
            "model": model,
            "dynamicPreset": false,
            "request": safe_request(&payload_value)
        });
        Ok((payload_value, selection))
    }

    pub fn append_citation(citations: &mut Vec<Value>, seen_urls: &mut HashSet<String>, citation: &Value) {
        let url = get_str(citation, "url").trim().to_string();
        if url.is_empty() {
            return;
        }
        if seen_urls.contains(&url) {
            for existing in citations.iter_mut() {
                if get_str(existing, "url") != url {
                    continue;
                }
                if let Some(map) = existing.as_object_mut() {
                    for key in ["title", "snippet", "date"] {
                        let current_empty = map
                            .get(key)
                            .map(|v| v.is_null() || v == &json!("") || v == &json!(false))
                            .unwrap_or(true);
                        if current_empty {
                            if let Some(value) = citation.get(key) {
                                if !value.is_null() && value != &json!("") {
                                    map.insert(key.to_string(), value.clone());
                                }
                            }
                        }
                    }
                }
                return;
            }
        }
        seen_urls.insert(url.clone());
        citations.push(json!({
            "url": url,
            "title": get_str(citation, "title"),
            "snippet": get_str(citation, "snippet"),
            "date": citation.get("date").cloned().unwrap_or(Value::Null)
        }));
    }

    pub fn append_annotations(citations: &mut Vec<Value>, seen_urls: &mut HashSet<String>, annotations: &Value) {
        let Some(list) = annotations.as_array() else {
            return;
        };
        for annotation in list {
            if !annotation.is_object() {
                continue;
            }
            let citation = match annotation.get("url_citation") {
                Some(value) if value.is_object() => value.clone(),
                _ => annotation.clone(),
            };
            append_citation(citations, seen_urls, &citation);
        }
    }

    pub fn extract_agent_citations(data: &Value) -> Vec<Value> {
        let mut citations = Vec::new();
        let mut seen_urls = HashSet::new();
        for result in array_from(data.get("results")) {
            if result.is_object() {
                append_citation(&mut citations, &mut seen_urls, &result);
            }
        }
        let Some(output) = data.get("output").and_then(Value::as_array) else {
            return citations;
        };
        for item in output {
            if !item.is_object() {
                continue;
            }
            let item_type = get_str(item, "type");
            if item_type == "search_results" {
                for result in array_from(item.get("results")) {
                    if result.is_object() {
                        append_citation(&mut citations, &mut seen_urls, &result);
                    }
                }
                continue;
            }
            if item_type != "message" {
                continue;
            }
            if let Some(annotations) = item.get("annotations") {
                append_annotations(&mut citations, &mut seen_urls, annotations);
            }
            if let Some(content) = item.get("content").and_then(Value::as_array) {
                for part in content {
                    if part.is_object() {
                        if let Some(annotations) = part.get("annotations") {
                            append_annotations(&mut citations, &mut seen_urls, annotations);
                        }
                    }
                }
            }
        }
        citations
    }

    pub fn extract_openrouter_citations(data: &Value, choice: &Value) -> Vec<Value> {
        let mut citations = Vec::new();
        let mut seen_urls = HashSet::new();
        let mut search_results: HashMap<String, Value> = HashMap::new();
        for result in array_from(data.get("search_results")) {
            if !result.is_object() {
                continue;
            }
            let url = get_str(&result, "url").trim().to_string();
            if url.is_empty() {
                continue;
            }
            search_results.insert(url, result.clone());
            append_citation(&mut citations, &mut seen_urls, &result);
        }
        for url_value in array_from(data.get("citations")) {
            let Some(url) = url_value.as_str() else {
                continue;
            };
            let result = search_results.get(url).cloned().unwrap_or_else(|| json!({}));
            let title = {
                let existing = get_str(&result, "title");
                if existing.is_empty() { domain(url) } else { existing }
            };
            append_citation(
                &mut citations,
                &mut seen_urls,
                &json!({
                    "url": url,
                    "title": title,
                    "snippet": get_str(&result, "snippet"),
                    "date": result.get("date").cloned().unwrap_or(Value::Null)
                }),
            );
        }
        if let Some(message) = choice.get("message") {
            if message.is_object() {
                if let Some(annotations) = message.get("annotations") {
                    append_annotations(&mut citations, &mut seen_urls, annotations);
                }
            }
        }
        citations
    }

    pub fn output_types(data: &Value) -> Vec<String> {
        let Some(output) = data.get("output").and_then(Value::as_array) else {
            return Vec::new();
        };
        output
            .iter()
            .filter(|item| item.is_object() && item.get("type").and_then(Value::as_str).is_some())
            .map(|item| get_str(item, "type"))
            .collect()
    }

    pub fn output_text(data: &Value) -> String {
        if let Some(Value::String(direct)) = data.get("output_text") {
            if !direct.trim().is_empty() {
                return direct.clone();
            }
        }
        let Some(output) = data.get("output").and_then(Value::as_array) else {
            return String::new();
        };
        let mut parts = String::new();
        for item in output {
            if !item.is_object() || get_str(item, "type") != "message" {
                continue;
            }
            match item.get("content") {
                Some(Value::String(s)) => parts.push_str(s),
                Some(Value::Array(content)) => {
                    for part in content {
                        if !part.is_object() {
                            continue;
                        }
                        let ptype = get_str(part, "type");
                        if ptype != "output_text" && ptype != "text" {
                            continue;
                        }
                        if let Some(Value::String(text)) = part.get("text") {
                            parts.push_str(text);
                        }
                    }
                }
                _ => {}
            }
        }
        parts.trim().to_string()
    }

    pub fn background_metadata(
        data: &Value,
        response_id: &str,
        timeout_seconds: i64,
        poll_count: i64,
        local_status: &str,
    ) -> Value {
        let mut metadata = serde_json::Map::new();
        metadata.insert("background".to_string(), json!(true));
        metadata.insert("responseId".to_string(), json!(response_id));
        metadata.insert("backgroundStatus".to_string(), data.get("status").cloned().unwrap_or(Value::Null));
        metadata.insert("servedModel".to_string(), data.get("model").cloned().unwrap_or(Value::Null));
        metadata.insert("usage".to_string(), usage(data));
        metadata.insert("outputTypes".to_string(), json!(output_types(data)));
        metadata.insert("backgroundTimeoutSeconds".to_string(), json!(timeout_seconds));
        metadata.insert("backgroundPollCount".to_string(), json!(poll_count));
        metadata.insert("backgroundLocalStatus".to_string(), json!(local_status));
        if let Some(message) = safe_error_message(data) {
            metadata.insert("backgroundErrorMessage".to_string(), json!(message));
        }
        if let Some(reason) = safe_incomplete_reason(data) {
            metadata.insert("incompleteReason".to_string(), json!(reason));
        }
        Value::Object(metadata)
    }

    pub fn log_deep_receipt(artifact: &Value) {
        let fields = [
            ("model", artifact.get("servedModel")),
            ("response_id", artifact.get("responseId")),
            (
                "provider_status",
                artifact
                    .get("backgroundStatus")
                    .filter(|v| !v.is_null())
                    .or_else(|| artifact.get("status")),
            ),
            ("local_status", artifact.get("backgroundLocalStatus")),
            ("incomplete_reason", artifact.get("incompleteReason")),
            ("polls", artifact.get("backgroundPollCount")),
            ("timeout_seconds", artifact.get("backgroundTimeoutSeconds")),
        ];
        let rendered = fields
            .iter()
            .filter_map(|(key, value)| {
                let value = (*value)?;
                if value.is_null() {
                    None
                } else {
                    Some(format!("{key}={}", value_str(Some(value))))
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        log(&format!(
            "Deep Research receipt: {}",
            if rendered.is_empty() { "unavailable".to_string() } else { rendered }
        ));
    }

    pub enum BackgroundPollFailure {
        Timeout(AgentBackgroundTimeout),
        Failed(AgentBackgroundFailed),
        Poll(AgentBackgroundPollError),
    }

    pub fn poll_agent_background(
        payload: &Value,
        headers: &[(String, String)],
        config: &Value,
    ) -> Result<(Value, Value), BackgroundPollFailure> {
        let timeout_seconds = positive_int(
            config.get("LAST30DAYS_PERPLEXITY_DEEP_TIMEOUT_SECONDS"),
            PERPLEXITY_DEFAULT_DEEP_TIMEOUT_SECONDS,
            1,
            None,
        );
        let created = match http_post_json(PERPLEXITY_AGENT_URL, payload, headers, 30, 1) {
            Ok(value) => value,
            Err(err) => {
                let mut metadata = background_metadata(&json!({}), "", timeout_seconds, 0, "POLL_ERROR");
                if let Some(map) = metadata.as_object_mut() {
                    map.insert("backgroundPollError".to_string(), json!(utf8_slice(&err.message, 200)));
                    if let Some(code) = err.status_code {
                        map.insert("backgroundPollStatusCode".to_string(), json!(code));
                    }
                }
                return Err(BackgroundPollFailure::Poll(AgentBackgroundPollError::new(metadata)));
            }
        };
        let response_id = get_str(&created, "id");
        if response_id.is_empty() {
            return Err(BackgroundPollFailure::Poll(AgentBackgroundPollError::new(
                json!({"error": "Agent background response missing id", "statusCode": created.get("statusCode").cloned().unwrap_or(Value::Null)}),
            )));
        }
        let terminal = ["completed", "failed", "cancelled", "incomplete"];
        let mut status = get_str(&created, "status").to_ascii_lowercase();
        let mut data = created;
        let mut poll_count = 0i64;
        let start = std::time::Instant::now();
        let mut delay = PERPLEXITY_DEEP_INITIAL_POLL_DELAY_SECONDS;
        while !terminal.contains(&status.as_str()) {
            if start.elapsed().as_secs_f64() >= timeout_seconds as f64 {
                return Err(BackgroundPollFailure::Timeout(AgentBackgroundTimeout::new(
                    background_metadata(&data, &response_id, timeout_seconds, poll_count, "PENDING_REMOTE"),
                )));
            }
            let url = format!("{PERPLEXITY_AGENT_URL}/{response_id}");
            match http_get_json(&url, headers, 30, 2) {
                Ok(value) => data = value,
                Err(err) => {
                    if start.elapsed().as_secs_f64() >= timeout_seconds as f64 {
                        return Err(BackgroundPollFailure::Timeout(AgentBackgroundTimeout::new(
                            background_metadata(&data, &response_id, timeout_seconds, poll_count + 1, "PENDING_REMOTE"),
                        )));
                    }
                    let mut metadata = background_metadata(
                        &data,
                        &response_id,
                        timeout_seconds,
                        poll_count + 1,
                        "POLL_ERROR",
                    );
                    if let Some(map) = metadata.as_object_mut() {
                        map.insert("backgroundPollError".to_string(), json!(utf8_slice(&err.message, 200)));
                        if let Some(code) = err.status_code {
                            map.insert("backgroundPollStatusCode".to_string(), json!(code));
                        }
                    }
                    return Err(BackgroundPollFailure::Poll(AgentBackgroundPollError::new(metadata)));
                }
            }
            poll_count += 1;
            status = get_str(&data, "status").to_ascii_lowercase();
            let remaining = timeout_seconds as f64 - start.elapsed().as_secs_f64();
            if remaining <= 0.0 {
                return Err(BackgroundPollFailure::Timeout(AgentBackgroundTimeout::new(
                    background_metadata(&data, &response_id, timeout_seconds, poll_count, "PENDING_REMOTE"),
                )));
            }
            if terminal.contains(&status.as_str()) {
                break;
            }
            let sleep_for = delay.min(remaining).max(0.0);
            std::thread::sleep(Duration::from_secs_f64(sleep_for));
            delay = (delay * 1.5).min(PERPLEXITY_DEEP_MAX_POLL_DELAY_SECONDS);
        }
        let local_status = if status == "completed" { "COMPLETED_REMOTE" } else { "TERMINAL_REMOTE" };
        let mut metadata = background_metadata(&data, &response_id, timeout_seconds, poll_count, local_status);
        if status == "completed" {
            return Ok((data, metadata));
        }
        if status.is_empty() {
            if let Some(map) = metadata.as_object_mut() {
                map.insert("backgroundErrorMessage".to_string(), json!("Agent background response has no status"));
            }
        }
        Err(BackgroundPollFailure::Failed(AgentBackgroundFailed::new(metadata)))
    }

    pub fn search_api(
        query: &str,
        date_range: (&str, &str),
        config: &Value,
        api_key: &str,
    ) -> Result<(Vec<Value>, Value), HttpError> {
        let (from_date, to_date) = date_range;
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let payload = match build_search_payload(query, date_range, config) {
            Ok(value) => value,
            Err(err) => return Err(HttpError::new(err)),
        };
        log(&format!(
            "Querying Perplexity Search API for '{query}' ({from_date} to {to_date})"
        ));
        let data = http_post_json(PERPLEXITY_SEARCH_URL, &payload, &headers, 30, 1)?;
        let results = array_from(data.get("results"));
        let mut items = Vec::new();
        for (index, result) in results.iter().enumerate() {
            if !result.is_object() {
                continue;
            }
            let url = get_str(result, "url").trim().to_string();
            if url.is_empty() {
                continue;
            }
            let title = {
                let existing = get_str(result, "title");
                if existing.is_empty() { domain(&url) } else { existing }
            };
            let relevance = (0.85 - index as f64 * 0.03).max(0.55);
            items.push(json!({
                "id": format!("PXS{}", index + 1),
                "title": title,
                "url": url,
                "source_domain": domain(&url),
                "snippet": get_str(result, "snippet"),
                "date": result.get("date").cloned().unwrap_or(Value::Null),
                "relevance": relevance,
                "why_relevant": format!("Ranked by Perplexity Search API for '{query}'"),
                "engagement": {},
                "metadata": {
                    "last_updated": result.get("last_updated").cloned().unwrap_or(Value::Null),
                    "perplexity_search_id": data.get("id").cloned().unwrap_or(Value::Null)
                }
            }));
        }
        let mut request_map = serde_json::Map::new();
        if let Some(map) = payload.as_object() {
            for (key, value) in map {
                if key != "query" {
                    request_map.insert(key.clone(), value.clone());
                }
            }
        }
        let artifact = json!({
            "label": "perplexity",
            "provider": "perplexity",
            "mode": PERPLEXITY_MODE_SEARCH,
            "endpoint": "search",
            "query": query,
            "resultCount": items.len(),
            "request": Value::Object(request_map),
            "responseId": data.get("id").cloned().unwrap_or(Value::Null),
            "serverTime": data.get("server_time").cloned().unwrap_or(Value::Null)
        });
        log(&format!("Got {} Search API results", items.len()));
        Ok((items, artifact))
    }

    pub fn agent_failure_artifact(
        query: &str,
        deep: bool,
        selection: &Value,
        error: &str,
        metadata: Option<&Value>,
    ) -> Value {
        let mut artifact = serde_json::Map::new();
        artifact.insert("label".to_string(), json!("perplexity"));
        artifact.insert("provider".to_string(), json!("perplexity"));
        artifact.insert("mode".to_string(), json!(PERPLEXITY_MODE_AGENT));
        artifact.insert("endpoint".to_string(), json!(if deep { "agent-background" } else { "agent" }));
        artifact.insert("deep".to_string(), json!(deep));
        artifact.insert("query".to_string(), json!(query));
        artifact.insert("error".to_string(), json!(error));
        artifact.insert("synthesisLength".to_string(), json!(0));
        artifact.insert("citationCount".to_string(), json!(0));
        if let Some(sel) = selection.as_object() {
            for (key, value) in sel {
                artifact.insert(key.clone(), value.clone());
            }
        }
        if let Some(meta) = metadata.and_then(Value::as_object) {
            for (key, value) in meta {
                if !value.is_null() {
                    artifact.insert(key.clone(), value.clone());
                }
            }
        }
        Value::Object(artifact)
    }

    pub fn agent_result(
        query: &str,
        date_range: (&str, &str),
        deep: bool,
        data: &Value,
        selection: &Value,
        background_metadata_value: Option<&Value>,
    ) -> (Vec<Value>, Value) {
        let (_, to_date) = date_range;
        let status = get_str(data, "status").to_ascii_lowercase();
        if !status.is_empty() && status != "completed" {
            let mut metadata = serde_json::Map::new();
            metadata.insert("responseId".to_string(), data.get("id").cloned().unwrap_or(Value::Null));
            metadata.insert("status".to_string(), data.get("status").cloned().unwrap_or(Value::Null));
            metadata.insert("servedModel".to_string(), data.get("model").cloned().unwrap_or(Value::Null));
            metadata.insert("usage".to_string(), usage(data));
            metadata.insert("outputTypes".to_string(), json!(output_types(data)));
            if let Some(message) = safe_error_message(data) {
                metadata.insert("agentErrorMessage".to_string(), json!(message));
            }
            if let Some(reason) = safe_incomplete_reason(data) {
                metadata.insert("incompleteReason".to_string(), json!(reason));
            }
            if let Some(bg) = background_metadata_value.and_then(Value::as_object) {
                for (key, value) in bg {
                    metadata.insert(key.clone(), value.clone());
                }
            }
            let metadata_value = Value::Object(metadata);
            return (
                Vec::new(),
                agent_failure_artifact(query, deep, selection, &status, Some(&metadata_value)),
            );
        }
        let synthesis = output_text(data);
        let citations = extract_agent_citations(data);
        if synthesis.is_empty() {
            let mut metadata = serde_json::Map::new();
            metadata.insert("responseId".to_string(), data.get("id").cloned().unwrap_or(Value::Null));
            metadata.insert("status".to_string(), data.get("status").cloned().unwrap_or(Value::Null));
            metadata.insert("servedModel".to_string(), data.get("model").cloned().unwrap_or(Value::Null));
            metadata.insert("usage".to_string(), usage(data));
            metadata.insert("outputTypes".to_string(), json!(output_types(data)));
            if let Some(bg) = background_metadata_value.and_then(Value::as_object) {
                for (key, value) in bg {
                    metadata.insert(key.clone(), value.clone());
                }
            }
            let metadata_value = Value::Object(metadata);
            return (
                Vec::new(),
                agent_failure_artifact(query, deep, selection, "empty_synthesis", Some(&metadata_value)),
            );
        }
        let mut items = Vec::new();
        let title_mode = if deep { "Deep Research" } else { "Agent" };
        items.push(json!({
            "id": "PX1",
            "title": format!("Perplexity {title_mode}: {query}"),
            "url": "",
            "source_domain": "perplexity.ai",
            "snippet": utf8_slice(&synthesis, 2000),
            "date": to_date,
            "relevance": 0.9,
            "why_relevant": format!("AI synthesis of recent activity for '{query}'"),
            "engagement": {"citations": citations.len()},
            "metadata": {
                "citations": citations.clone(),
                "usage": usage(data),
                "perplexity_response_id": data.get("id").cloned().unwrap_or(Value::Null)
            }
        }));
        for (index, citation) in citations.iter().enumerate() {
            let url = get_str(citation, "url");
            let title = {
                let existing = get_str(citation, "title");
                if existing.is_empty() { domain(&url) } else { existing }
            };
            items.push(json!({
                "id": format!("PX{}", index + 2),
                "title": title,
                "url": url,
                "source_domain": domain(&url),
                "snippet": get_str(citation, "snippet"),
                "date": citation.get("date").cloned().unwrap_or(Value::Null),
                "relevance": 0.7,
                "why_relevant": format!("Cited in Perplexity synthesis for '{query}'"),
                "engagement": {"citations": 1},
                "metadata": {"citations": [citation]}
            }));
        }
        let mut artifact = serde_json::Map::new();
        artifact.insert("label".to_string(), json!("perplexity"));
        artifact.insert("provider".to_string(), json!("perplexity"));
        artifact.insert("mode".to_string(), json!(PERPLEXITY_MODE_AGENT));
        artifact.insert("endpoint".to_string(), json!(if deep { "agent-background" } else { "agent" }));
        artifact.insert("deep".to_string(), json!(deep));
        artifact.insert("query".to_string(), json!(query));
        artifact.insert("synthesisLength".to_string(), json!(synthesis.chars().count()));
        artifact.insert("citationCount".to_string(), json!(citations.len()));
        artifact.insert("responseId".to_string(), data.get("id").cloned().unwrap_or(Value::Null));
        artifact.insert("status".to_string(), data.get("status").cloned().unwrap_or(Value::Null));
        artifact.insert("servedModel".to_string(), data.get("model").cloned().unwrap_or(Value::Null));
        artifact.insert("usage".to_string(), usage(data));
        artifact.insert("outputTypes".to_string(), json!(output_types(data)));
        if let Some(sel) = selection.as_object() {
            for (key, value) in sel {
                artifact.insert(key.clone(), value.clone());
            }
        }
        if let Some(bg) = background_metadata_value.and_then(Value::as_object) {
            for (key, value) in bg {
                artifact.insert(key.clone(), value.clone());
            }
        }
        (items, Value::Object(artifact))
    }

    pub fn agent_search(
        query: &str,
        date_range: (&str, &str),
        config: &Value,
        api_key: &str,
        deep: bool,
    ) -> Result<(Vec<Value>, Value), HttpError> {
        let (from_date, to_date) = date_range;
        let prompt = format!(
            "What has been happening with {query} between {from_date} and {to_date}? Include specific dates, names, numbers, and sources."
        );
        let (payload, selection) = match build_agent_payload(&prompt, date_range, config, deep) {
            Ok(value) => value,
            Err(err) => return Err(HttpError::new(err)),
        };
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        log(&format!(
            "Querying Perplexity Agent API for '{query}' ({from_date} to {to_date})"
        ));
        let (data, background_metadata_value) = if deep {
            match poll_agent_background(&payload, &headers, config) {
                Ok(value) => (value.0, Some(value.1)),
                Err(BackgroundPollFailure::Timeout(exc)) => {
                    log(&format!("Agent background request timed out: {}", exc.message()));
                    return Ok((
                        Vec::new(),
                        agent_failure_artifact(query, deep, &selection, "timeout", Some(&exc.metadata)),
                    ));
                }
                Err(BackgroundPollFailure::Failed(exc)) => {
                    log(&format!("Agent background request failed: {}", exc.message()));
                    return Ok((
                        Vec::new(),
                        agent_failure_artifact(query, deep, &selection, "failed", Some(&exc.metadata)),
                    ));
                }
                Err(BackgroundPollFailure::Poll(exc)) => {
                    log(&format!("Agent background poll failed: {}", exc.message()));
                    return Ok((
                        Vec::new(),
                        agent_failure_artifact(query, deep, &selection, "poll_error", Some(&exc.metadata)),
                    ));
                }
            }
        } else {
            let data = http_post_json(
                PERPLEXITY_AGENT_URL,
                &payload,
                &headers,
                agent_timeout(config) as u64,
                1,
            )?;
            (data, None)
        };
        Ok(agent_result(
            query,
            date_range,
            deep,
            &data,
            &selection,
            background_metadata_value.as_ref(),
        ))
    }

    pub fn openrouter_sonar_search(
        query: &str,
        date_range: (&str, &str),
        api_key: &str,
        deep: bool,
    ) -> Result<(Vec<Value>, Value), HttpError> {
        let (from_date, to_date) = date_range;
        let model = if deep {
            OPENROUTER_MODEL_DEEP_RESEARCH
        } else {
            OPENROUTER_MODEL_SONAR_PRO
        };
        let prompt = format!(
            "What has been happening with {query} between {from_date} and {to_date}? Include specific dates, names, numbers, and sources."
        );
        let payload = json!({
            "model": model,
            "messages": [{"role": "user", "content": prompt}]
        });
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        log(&format!(
            "Querying OpenRouter {model} for '{query}' ({from_date} to {to_date})"
        ));
        let data = http_post_json(
            &providers::resolve_endpoint("OPENROUTER_BASE_URL", OPENROUTER_URL),
            &payload,
            &headers,
            if deep { 120 } else { 30 },
            1,
        )?;
        let choices = array_from(data.get("choices"));
        if choices.is_empty() {
            return Ok((
                Vec::new(),
                json!({
                    "label": "perplexity",
                    "provider": "openrouter",
                    "mode": PERPLEXITY_MODE_SONAR,
                    "endpoint": "openrouter-chat-completions",
                    "model": model,
                    "deep": deep,
                    "query": query,
                    "error": "empty_choices",
                    "responseId": data.get("id").cloned().unwrap_or(Value::Null),
                    "servedModel": data.get("model").cloned().unwrap_or(json!(model)),
                    "usage": usage(&data)
                }),
            ));
        }
        let choice = if choices[0].is_object() { choices[0].clone() } else { json!({}) };
        let message = choice.get("message").cloned().unwrap_or_else(|| json!({}));
        let synthesis = {
            let value = get_str(&message, "content");
            if value.is_empty() && !message.get("content").map(|v| v.is_null()).unwrap_or(true) {
                String::new()
            } else {
                value
            }
        };
        if synthesis.is_empty() {
            return Ok((
                Vec::new(),
                json!({
                    "label": "perplexity",
                    "provider": "openrouter",
                    "mode": PERPLEXITY_MODE_SONAR,
                    "endpoint": "openrouter-chat-completions",
                    "model": model,
                    "deep": deep,
                    "query": query,
                    "error": "empty_synthesis",
                    "responseId": data.get("id").cloned().unwrap_or(Value::Null),
                    "servedModel": data.get("model").cloned().unwrap_or(json!(model)),
                    "usage": usage(&data)
                }),
            ));
        }
        let citations = extract_openrouter_citations(&data, &choice);
        let title_mode = if deep { "Deep Research" } else { "Sonar" };
        let mut items = vec![json!({
            "id": "PX1",
            "title": format!("Perplexity {title_mode}: {query}"),
            "url": "",
            "source_domain": "perplexity.ai",
            "snippet": utf8_slice(&synthesis, 2000),
            "date": to_date,
            "relevance": 0.9,
            "why_relevant": format!("AI synthesis of recent activity for '{query}'"),
            "engagement": {"citations": citations.len()},
            "metadata": {
                "citations": citations.clone(),
                "usage": usage(&data),
                "openrouter_response_id": data.get("id").cloned().unwrap_or(Value::Null)
            }
        })];
        for (index, citation) in citations.iter().enumerate() {
            let url = get_str(citation, "url");
            let title = {
                let existing = get_str(citation, "title");
                if existing.is_empty() { domain(&url) } else { existing }
            };
            items.push(json!({
                "id": format!("PX{}", index + 2),
                "title": title,
                "url": url,
                "source_domain": domain(&url),
                "snippet": get_str(citation, "snippet"),
                "date": citation.get("date").cloned().unwrap_or(Value::Null),
                "relevance": 0.7,
                "why_relevant": format!("Cited in Perplexity synthesis for '{query}'"),
                "engagement": {"citations": 1},
                "metadata": {"citations": [citation]}
            }));
        }
        Ok((
            items,
            json!({
                "label": "perplexity",
                "provider": "openrouter",
                "mode": PERPLEXITY_MODE_SONAR,
                "endpoint": "openrouter-chat-completions",
                "model": model,
                "deep": deep,
                "query": query,
                "synthesisLength": synthesis.chars().count(),
                "citationCount": citations.len(),
                "responseId": data.get("id").cloned().unwrap_or(Value::Null),
                "servedModel": data.get("model").cloned().unwrap_or(json!(model)),
                "usage": usage(&data)
            }),
        ))
    }

    pub fn merge_agent_and_search(agent_items: &[Value], search_items: &[Value]) -> Vec<Value> {
        if agent_items.is_empty() {
            return search_items.to_vec();
        }
        let mut merged: Vec<Value> = agent_items.iter().take(1).cloned().collect();
        let mut seen_urls: HashSet<String> = merged
            .iter()
            .map(|item| get_str(item, "url"))
            .filter(|url| !url.is_empty())
            .collect();
        for item in search_items.iter().chain(agent_items.iter().skip(1)) {
            let url = get_str(item, "url");
            if !url.is_empty() && seen_urls.contains(&url) {
                continue;
            }
            if !url.is_empty() {
                seen_urls.insert(url);
            }
            merged.push(item.clone());
        }
        merged
    }

    pub fn top_level_failure(
        query: &str,
        mode: &str,
        deep: bool,
        exc_message: &str,
        status_code: Option<u16>,
        provider_name: &str,
        requested_search_type: Option<&str>,
    ) -> Value {
        let mut artifact = match error_artifact_from_http(&HttpError {
            status_code,
            message: exc_message.to_string(),
            outcome_state: "error".to_string(),
            deadline_exceeded: false,
        })
        .as_object()
        .cloned()
        {
            Some(map) => map,
            None => serde_json::Map::new(),
        };
        if provider_name == "perplexity" {
            if let Some(st) = requested_search_type {
                artifact.insert("requested_search_type".to_string(), json!(st));
            }
        }
        let endpoint = if provider_name == "openrouter" {
            "openrouter-chat-completions"
        } else if deep {
            "agent-background"
        } else if mode == PERPLEXITY_MODE_SEARCH {
            "search"
        } else {
            "agent"
        };
        artifact.insert("label".to_string(), json!("perplexity"));
        artifact.insert("provider".to_string(), json!(provider_name));
        artifact.insert("mode".to_string(), json!(mode));
        artifact.insert("endpoint".to_string(), json!(endpoint));
        artifact.insert("deep".to_string(), json!(deep));
        artifact.insert("query".to_string(), json!(query));
        Value::Object(artifact)
    }

    pub fn search(
        query: &str,
        date_range: (&str, &str),
        config: &Value,
        deep: bool,
    ) -> (Vec<Value>, Value) {
        let Some((provider_name, api_key)) = provider(config) else {
            log("No PERPLEXITY_API_KEY or OPENROUTER_API_KEY configured, skipping");
            return (Vec::new(), json!({}));
        };
        let mode = mode(config, deep, &provider_name);
        if provider_name == "openrouter" {
            if !config_text(config, "LAST30DAYS_PERPLEXITY_SEARCH_TYPE").is_empty() {
                log("LAST30DAYS_PERPLEXITY_SEARCH_TYPE requires PERPLEXITY_API_KEY; it does not change OpenRouter Sonar search");
            }
            let result = match openrouter_sonar_search(query, date_range, &api_key, deep) {
                Ok(value) => value,
                Err(err) => {
                    log(&format!("HTTP error: {}", err.message));
                    let artifact = top_level_failure(
                        query,
                        &mode,
                        deep,
                        &err.message,
                        err.status_code,
                        &provider_name,
                        None,
                    );
                    if deep {
                        log_deep_receipt(&artifact);
                    }
                    return (Vec::new(), artifact);
                }
            };
            if deep {
                log_deep_receipt(&result.1);
            }
            return result;
        }
        let search_type_value = match search_type(config) {
            Ok(value) => value,
            Err(err) => {
                log(&format!("Request failed: {err}"));
                let artifact = top_level_failure(
                    query,
                    &mode,
                    deep,
                    &err,
                    None,
                    &provider_name,
                    None,
                );
                if deep {
                    log_deep_receipt(&artifact);
                }
                return (Vec::new(), artifact);
            }
        };
        if mode.as_str() == PERPLEXITY_MODE_SEARCH {
            return match search_api(query, date_range, config, &api_key) {
                Ok(value) => value,
                Err(err) => {
                    log(&format!("HTTP error: {}", err.message));
                    let artifact = top_level_failure(
                        query,
                        &mode,
                        deep,
                        &err.message,
                        err.status_code,
                        &provider_name,
                        search_type_value.as_deref(),
                    );
                    if deep {
                        log_deep_receipt(&artifact);
                    }
                    (Vec::new(), artifact)
                }
            };
        }
        if mode.as_str() == PERPLEXITY_MODE_BOTH {
            let (search_items, search_artifact) = match search_api(query, date_range, config, &api_key) {
                Ok(value) => value,
                Err(err) => {
                    log(&format!("Search API leg failed in both mode: {}", err.message));
                    let mut artifact = error_artifact_from_http(&err);
                    if let Some(st) = search_type_value.as_ref() {
                        if let Some(map) = artifact.as_object_mut() {
                            map.insert("requested_search_type".to_string(), json!(st));
                        }
                    }
                    (Vec::new(), artifact)
                }
            };
            let (agent_items, agent_artifact) = match agent_search(query, date_range, config, &api_key, false) {
                Ok(value) => value,
                Err(err) => {
                    log(&format!("Agent API leg failed in both mode: {}", err.message));
                    let mut artifact = error_artifact_from_http(&err);
                    if let Some(st) = search_type_value.as_ref() {
                        if let Some(map) = artifact.as_object_mut() {
                            map.insert("requested_search_type".to_string(), json!(st));
                        }
                    }
                    (Vec::new(), artifact)
                }
            };
            let items = merge_agent_and_search(&agent_items, &search_items);
            return (
                items.clone(),
                json!({
                    "label": "perplexity",
                    "provider": "perplexity",
                    "mode": PERPLEXITY_MODE_BOTH,
                    "query": query,
                    "search": search_artifact,
                    "agent": agent_artifact,
                    "itemCount": items.len()
                }),
            );
        }
        match agent_search(query, date_range, config, &api_key, deep) {
            Ok(value) => {
                if deep {
                    log_deep_receipt(&value.1);
                }
                value
            }
            Err(err) => {
                if err.status_code == Some(401) {
                    log(&format!("Invalid {provider_name} API key (401)"));
                } else if err.status_code == Some(429) {
                    log(&format!("Rate limited by {provider_name} (429)"));
                } else {
                    log(&format!("HTTP error: {}", err.message));
                }
                let artifact = top_level_failure(
                    query,
                    &mode,
                    deep,
                    &err.message,
                    err.status_code,
                    &provider_name,
                    search_type_value.as_deref(),
                );
                if deep {
                    log_deep_receipt(&artifact);
                }
                (Vec::new(), artifact)
            }
        }
    }

    pub fn _log(message: &str) {
        log(message);
    }

    pub fn _domain(url: &str) -> String {
        domain(url)
    }

    pub fn _config_text(config: &Value, key: &str) -> String {
        config_text(config, key)
    }

    pub fn _csv_values(raw: &str, limit: Option<usize>) -> Vec<String> {
        csv_values(raw, limit)
    }

    pub fn _positive_int(raw: Option<&Value>, default: i64, min_value: i64, max_value: Option<i64>) -> i64 {
        positive_int(raw, default, min_value, max_value)
    }

    pub fn _mmddyyyy(date: Option<&str>) -> Option<String> {
        mmddyyyy(date)
    }

    pub fn _usage(data: &Value) -> Value {
        usage(data)
    }

    pub fn _provider(config: &Value) -> Option<(String, String)> {
        provider(config)
    }

    pub fn _mode(config: &Value, deep: bool, provider_name: &str) -> String {
        mode(config, deep, provider_name)
    }

    pub fn _agent_preset(config: &Value, deep: bool) -> Option<String> {
        agent_preset(config, deep)
    }

    pub fn _agent_model(config: &Value) -> String {
        agent_model(config)
    }

    pub fn _agent_timeout(config: &Value) -> i64 {
        agent_timeout(config)
    }

    pub fn _safe_error_message(data: &Value) -> Option<String> {
        safe_error_message(data)
    }

    pub fn _safe_incomplete_reason(data: &Value) -> Option<String> {
        safe_incomplete_reason(data)
    }

    pub fn _search_type(config: &Value) -> Result<Option<String>, String> {
        search_type(config)
    }

    pub fn _build_search_payload(query: &str, date_range: (&str, &str), config: &Value) -> Result<Value, String> {
        build_search_payload(query, date_range, config)
    }

    pub fn _build_web_search_tool(date_range: (&str, &str), config: &Value) -> Result<Value, String> {
        build_web_search_tool(date_range, config)
    }

    pub fn _safe_request(payload: &Value) -> Value {
        safe_request(payload)
    }

    pub fn _build_agent_payload(prompt: &str, date_range: (&str, &str), config: &Value, deep: bool) -> Result<(Value, Value), String> {
        build_agent_payload(prompt, date_range, config, deep)
    }

    pub fn _append_citation(citations: &mut Vec<Value>, seen_urls: &mut HashSet<String>, citation: &Value) {
        append_citation(citations, seen_urls, citation)
    }

    pub fn _append_annotations(citations: &mut Vec<Value>, seen_urls: &mut HashSet<String>, annotations: &Value) {
        append_annotations(citations, seen_urls, annotations)
    }

    pub fn _extract_agent_citations(data: &Value) -> Vec<Value> {
        extract_agent_citations(data)
    }

    pub fn _extract_openrouter_citations(data: &Value, choice: &Value) -> Vec<Value> {
        extract_openrouter_citations(data, choice)
    }

    pub fn _output_types(data: &Value) -> Vec<String> {
        output_types(data)
    }

    pub fn _output_text(data: &Value) -> String {
        output_text(data)
    }

    pub fn _background_metadata(data: &Value, response_id: &str, timeout_seconds: i64, poll_count: i64, local_status: &str) -> Value {
        background_metadata(data, response_id, timeout_seconds, poll_count, local_status)
    }

    pub fn _log_deep_receipt(artifact: &Value) {
        log_deep_receipt(artifact)
    }

    pub fn _search_api(query: &str, date_range: (&str, &str), config: &Value, api_key: &str) -> Result<(Vec<Value>, Value), HttpError> {
        search_api(query, date_range, config, api_key)
    }

    pub fn _agent_failure_artifact(query: &str, deep: bool, selection: &Value, error: &str, metadata: Option<&Value>) -> Value {
        agent_failure_artifact(query, deep, selection, error, metadata)
    }

    pub fn _agent_result(query: &str, date_range: (&str, &str), deep: bool, data: &Value, selection: &Value, background_metadata_value: Option<&Value>) -> (Vec<Value>, Value) {
        agent_result(query, date_range, deep, data, selection, background_metadata_value)
    }

    pub fn _agent_search(query: &str, date_range: (&str, &str), config: &Value, api_key: &str, deep: bool) -> Result<(Vec<Value>, Value), HttpError> {
        agent_search(query, date_range, config, api_key, deep)
    }

    pub fn _openrouter_sonar_search(query: &str, date_range: (&str, &str), api_key: &str, deep: bool) -> Result<(Vec<Value>, Value), HttpError> {
        openrouter_sonar_search(query, date_range, api_key, deep)
    }

    pub fn _merge_agent_and_search(agent_items: &[Value], search_items: &[Value]) -> Vec<Value> {
        merge_agent_and_search(agent_items, search_items)
    }

    pub fn _top_level_failure(query: &str, mode: &str, deep: bool, exc_message: &str, status_code: Option<u16>, provider_name: &str, requested_search_type: Option<&str>) -> Value {
        top_level_failure(query, mode, deep, exc_message, status_code, provider_name, requested_search_type)
    }
}

pub mod pipeline {
    use super::permission_preflight;
    use super::planner;
    use super::polymarket;
    use super::providers;
    use super::schema::*;
    use super::support::*;
    use super::*;
    use std::collections::{BTreeMap, HashMap, HashSet};

    pub const DISCOVERY_SOURCES: &[&str] = &["reddit", "hackernews", "digg", "x"];
    pub const STREAM_FUTURE_TIMEOUT_SECONDS: f64 = 180.0;
    pub const DISCOVERY_FUTURE_TIMEOUT_SECONDS: f64 = 60.0;
    pub const THIN_RETRY_FUTURE_TIMEOUT_SECONDS: f64 = 120.0;
    pub const X_CHAIN_DEADLINE_SECONDS: f64 = 90.0;
    pub const FROM_LANE_COUNT_PER: usize = 8;
    pub const MENTION_LANE_COUNT_PER: usize = 5;
    pub const RELATED_HANDLE_COUNT_PER: usize = 3;
    pub const ENRICH_LIMIT: usize = 6;
    pub const ENRICH_DEPTH: &str = "quick";
    pub const ENRICH_MAX_WORKERS: usize = 3;
    pub const ENRICH_BUDGET_SECONDS: f64 = 240.0;
    pub const RESUME_DEEP_ENRICH_DEPTH: &str = "default";
    pub const RESUME_DEEP_ENRICH_MAX_WORKERS: usize = 4;
    pub const RESUME_DEEP_ENRICH_BUDGET_SECONDS: f64 = 450.0;
    pub const REDDIT_STREAM_KEEPERS: usize = 3;
    pub const JUDGE_POOL_LIMIT: usize = 15;
    pub const FLOOR_MIN_ENGAGEMENT: f64 = 25.0;
    pub const FLOOR_MIN_SOURCES: usize = 2;
    pub const FLOOR_SINGLE_SOURCE_ENGAGEMENT: f64 = 200.0;

    pub const MOCK_AVAILABLE_SOURCES: &[&str] = &[
        "reddit", "x", "youtube", "tiktok", "instagram", "hackernews", "bluesky",
        "truthsocial", "polymarket", "grounding", "xiaohongshu", "github", "perplexity",
        "threads", "pinterest", "digg", "arxiv", "techmeme", "trustpilot", "amazon",
        "meta_ads", "jobs", "linkedin", "corpus", "dripstack", "telegram",
    ];

    pub fn depth_settings(depth: &str) -> BTreeMap<String, i64> {
        let values = match depth {
            "quick" => (6, 15, 12),
            "deep" => (20, 60, 60),
            _ => (12, 40, 40),
        };
        let mut map = BTreeMap::new();
        map.insert("per_stream_limit".to_string(), values.0);
        map.insert("pool_limit".to_string(), values.1);
        map.insert("rerank_limit".to_string(), values.2);
        map
    }

    pub fn search_alias(source: &str) -> String {
        match source {
            "hn" => "hackernews",
            "bsky" => "bluesky",
            "truth" => "truthsocial",
            "web" => "grounding",
            "xhs" => "xiaohongshu",
            "meta" | "meta-ads" => "meta_ads",
            "xquik" => "x",
            other => other,
        }
        .to_string()
    }

    pub fn max_source_fetches(source: &str) -> Option<i64> {
        match source {
            "x" => Some(2),
            "jobs" | "linkedin" | "stocktwits" | "trustpilot" | "amazon" | "telegram"
            | "meta_ads" => Some(1),
            _ => None,
        }
    }

    pub fn thin_retry_exempt(source: &str) -> bool {
        matches!(source, "trustpilot" | "perplexity" | "meta_ads")
    }

    pub fn stream_artifact_lift_keys() -> &'static [&'static str] {
        &["meta_ads_page", "meta_ads_tally"]
    }

    pub fn normalize_requested_sources(sources: Option<&Vec<String>>) -> Option<Vec<String>> {
        let list = sources?;
        if list.is_empty() {
            return None;
        }
        let mut normalized = Vec::new();
        for source in list {
            let key = search_alias(&source.to_ascii_lowercase());
            if !normalized.contains(&key) {
                normalized.push(key);
            }
        }
        Some(normalized)
    }

    pub fn available_sources(
        config: &Value,
        requested_sources: Option<&Vec<String>>,
        x_pending: Option<bool>,
        local_only: bool,
        x_envelope: bool,
        suppress_x_host_lane: bool,
    ) -> Vec<String> {
        let mut available: Vec<String> = vec!["reddit".to_string()];
        let include_sources: HashSet<String> = config_str(config, "INCLUDE_SOURCES")
            .to_ascii_lowercase()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let requested_has = |source: &str| {
            requested_sources
                .map(|list| list.iter().any(|s| s == source))
                .unwrap_or(false)
        };
        let include_or_requested = |source: &str| {
            include_sources.contains(source) || requested_has(source)
        };
        let corpus_dirs = config_str(config, "_CORPUS_DIRS");
        let env_corpus = config_str(config, "LAST30DAYS_CORPUS_DIRS");
        if !corpus_dirs.trim().is_empty() || !env_corpus.trim().is_empty() {
            available.push("corpus".to_string());
        }
        let has_sc = !config_str(config, "SCRAPECREATORS_API_KEY").is_empty();
        if has_sc {
            available.push("tiktok".to_string());
            available.push("instagram".to_string());
        }
        if get_x_source(config, local_only).is_some()
            || x_envelope
            || (!suppress_x_host_lane && x_host_lane_declared(config))
        {
            available.push("x".to_string());
        } else {
            let pending = x_pending.unwrap_or_else(|| x_pending_browser_auth(config, local_only));
            if pending {
                available.push("x".to_string());
            }
        }
        let youtube_sc = !config_str(config, "SCRAPECREATORS_API_KEY").is_empty();
        if which("yt-dlp") || youtube_sc {
            available.push("youtube".to_string());
        }
        available.push("hackernews".to_string());
        available.push("polymarket".to_string());
        if truthy_config(config.get("_financial_topic")) {
            available.push("stocktwits".to_string());
        }
        available.push("github".to_string());
        if include_or_requested("dripstack") {
            available.push("dripstack".to_string());
        }
        if which("digg-pp-cli") {
            available.push("digg".to_string());
        }
        if which("arxiv-pp-cli") {
            available.push("arxiv".to_string());
        }
        if which("techmeme-pp-cli") {
            available.push("techmeme".to_string());
        }
        if !config_str(config, "BSKY_HANDLE").is_empty()
            && !config_str(config, "BSKY_APP_PASSWORD").is_empty()
        {
            available.push("bluesky".to_string());
        }
        if !config_str(config, "TRUTHSOCIAL_TOKEN").is_empty() {
            available.push("truthsocial".to_string());
        }
        if ["BRAVE_API_KEY", "EXA_API_KEY", "SERPER_API_KEY", "PARALLEL_API_KEY"]
            .iter()
            .any(|key| !config_str(config, key).is_empty())
            || keyless_web_allowed(config)
        {
            available.push("grounding".to_string());
        }
        if requested_has("jobs") {
            available.push("jobs".to_string());
        }
        if (!config_str(config, "PERPLEXITY_API_KEY").is_empty()
            || !config_str(config, "OPENROUTER_API_KEY").is_empty())
            && include_or_requested("perplexity")
        {
            available.push("perplexity".to_string());
        }
        if has_sc && include_or_requested("linkedin") {
            available.push("linkedin".to_string());
        }
        if which("trustpilot-pp-cli") && include_or_requested("trustpilot") {
            available.push("trustpilot".to_string());
        }
        if !config_str(config, "BRIGHTDATA_API_KEY").is_empty() && include_or_requested("amazon") {
            available.push("amazon".to_string());
        }
        if has_sc && include_or_requested("meta_ads") {
            available.push("meta_ads".to_string());
        }
        if include_or_requested("xiaohongshu")
            && !config_str(config, "XIAOHONGSHU_API_BASE").is_empty()
        {
            available.push("xiaohongshu".to_string());
        }
        if has_sc && include_or_requested("threads") {
            available.push("threads".to_string());
        }
        if has_sc && include_or_requested("pinterest") {
            available.push("pinterest".to_string());
        }
        if has_sc && include_or_requested("telegram") {
            available.push("telegram".to_string());
        }
        let exclude: HashSet<String> = config_str(config, "EXCLUDE_SOURCES")
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !exclude.is_empty() {
            available.retain(|s| !exclude.contains(s));
        }
        available
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct PaidSourceBudget {
        pub used: i64,
        pub owner: Option<String>,
    }

    impl PaidSourceBudget {
        pub fn try_consume(&mut self, limit: i64, claimant: Option<&str>) -> bool {
            if let Some(owner) = &self.owner {
                if claimant != Some(owner.as_str()) {
                    return false;
                }
            }
            if self.used >= limit {
                return false;
            }
            self.used += 1;
            true
        }
    }

    pub fn source_fetch_cap(source: &str, config: &Value) -> Option<i64> {
        let override_value = config.get("_max_source_fetches").map(|v| value_to_i64(Some(v), 0));
        if source == "perplexity" {
            return Some(override_value.map(|v| v.min(1)).unwrap_or(1));
        }
        let cap = max_source_fetches(source);
        if cap.is_some() && override_value.is_some() {
            return override_value;
        }
        cap
    }

    pub fn resolve_depth_settings(depth: &str, config: &Value) -> BTreeMap<String, i64> {
        let mut settings = depth_settings(depth);
        if let Some(max_per_source) = config.get("_max_per_source") {
            settings.insert("per_stream_limit".to_string(), value_to_i64(Some(max_per_source), 0));
        }
        if let Some(max_results) = config.get("_max_results") {
            let value = value_to_i64(Some(max_results), 0);
            settings.insert("pool_limit".to_string(), value);
            settings.insert("rerank_limit".to_string(), value);
        }
        settings
    }

    pub fn has_perplexity_provider(config: &Value) -> bool {
        !config_str(config, "PERPLEXITY_API_KEY").is_empty()
            || !config_str(config, "OPENROUTER_API_KEY").is_empty()
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct Nomination {
        pub name: String,
        pub seed_score: f64,
        pub items: Vec<SourceItem>,
        pub summary: String,
        pub junk_shape: bool,
        pub worthiness: Option<f64>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct EnrichedTopic {
        pub nomination: Nomination,
        pub report: Option<Report>,
        pub error: Option<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct DiscoverNominateResult {
        pub plan: DiscoveryPlan,
        pub from_date: String,
        pub to_date: String,
        pub source_status: BTreeMap<String, SourceOutcome>,
        pub pool: Vec<(Nomination, String)>,
        pub warnings: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
    pub struct DiscoverResumeResult {
        pub report: DiscoveryReport,
        pub angle_inputs: BTreeMap<String, Value>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SourceRunError {
        pub message: String,
        pub outcome_state: Option<String>,
    }

    impl SourceRunError {
        pub fn new(message: impl Into<String>, state: Option<&str>) -> Self {
            let message = message.into();
            let outcome_state = Some(match state {
                Some(s) => s.to_string(),
                None => classify_failure(None, &message),
            });
            Self { message, outcome_state }
        }
    }

    impl std::fmt::Display for SourceRunError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.message)
        }
    }

    pub fn research_deadline(config: &Value, seconds: f64) -> f64 {
        let now = current_unix_millis() as f64 / 1000.0;
        let deadline = now + seconds;
        match config.get("_research_deadline").and_then(Value::as_f64) {
            Some(inherited) => deadline.min(inherited),
            None => deadline,
        }
    }

    pub fn research_stopped(config: &Value) -> bool {
        let cancel = truthy_config(config.get("_enrich_cancel"));
        let deadline = config.get("_research_deadline").and_then(Value::as_f64);
        let now = current_unix_millis() as f64 / 1000.0;
        cancel || deadline.map(|d| now >= d).unwrap_or(false)
    }

    fn check_research(config: &Value) -> Result<(), String> {
        if research_stopped(config) {
            Err("research budget exhausted or cancelled".to_string())
        } else {
            Ok(())
        }
    }

    pub fn lift_stream_artifacts(bundle: &mut RetrievalBundle) {
        let grounding_artifacts = bundle.artifacts.get("grounding").cloned().unwrap_or_else(|| json!([]));
        for value in array_from(Some(&grounding_artifacts)) {
            if !value.is_object() {
                continue;
            }
            for key in stream_artifact_lift_keys() {
                if let Some(item_value) = value.get(*key) {
                    if truthy_config(Some(item_value)) {
                        bundle.artifacts.insert((*key).to_string(), item_value.clone());
                    }
                }
            }
        }
    }

    pub fn discovery_mock_items(source: &str, _domain: &str, to_date: &str) -> Vec<Value> {
        let labels = [
            "Agent memory protocols",
            "Browser-using agents",
            "Local agent runtimes",
            "Multi-agent orchestration",
            "Agent security sandboxes",
            "Voice agent latency",
        ];
        let end_days = parse_ymd_days(to_date).unwrap_or_else(today_days);
        let mut items = Vec::new();
        for (index, label) in labels.iter().enumerate() {
            let idx = index + 1;
            let published = format_ymd(end_days - idx as i64);
            let slug = {
                let re = Regex::new(r"[^a-z0-9]+").ok();
                match re {
                    Some(re) => re.replace_all(&label.to_ascii_lowercase(), "-").trim_matches('-').to_string(),
                    None => label.to_ascii_lowercase().replace(' ', "-"),
                }
            };
            match source {
                "reddit" => items.push(json!({
                    "id": format!("discovery-r-{idx}"),
                    "title": label,
                    "url": format!("https://reddit.com/r/example/comments/{slug}"),
                    "subreddit": "example",
                    "date": published,
                    "engagement": {"score": 180 - idx * 10, "num_comments": 30 + idx},
                    "selftext": label,
                    "relevance": 0.9,
                    "why_relevant": "Mock discovery listing"
                })),
                "hackernews" => items.push(json!({
                    "id": format!("discovery-hn-{idx}"),
                    "title": label,
                    "url": format!("https://example.com/{slug}"),
                    "hn_url": format!("https://news.ycombinator.com/item?id={idx}"),
                    "author": format!("example{idx}"),
                    "date": published,
                    "engagement": {"points": 120 - idx * 8, "comments": 20 + idx},
                    "relevance": 0.88,
                    "why_relevant": "Mock HN discovery listing"
                })),
                "digg" => items.push(json!({
                    "id": format!("discovery-d-{idx}"),
                    "title": label,
                    "url": format!("https://di.gg/ai/{slug}"),
                    "tldr": label,
                    "date": published,
                    "engagement": {"postCount": 30 - idx, "uniqueAuthors": 12 - idx},
                    "relevance": 0.9,
                    "why_relevant": "Mock Digg discovery cluster"
                })),
                "x" => items.push(json!({
                    "id": format!("discovery-x-{idx}"),
                    "text": label,
                    "url": format!("https://x.com/example{idx}/status/{idx}"),
                    "author_handle": format!("example{idx}"),
                    "date": published,
                    "engagement": {"likes": 140 - idx * 9, "reposts": 18 + idx},
                    "relevance": 0.9,
                    "why_relevant": "Mock X discovery activity"
                })),
                _ => {}
            }
        }
        items
    }

    pub fn matches_discovery_domain(domain: &str, text: &str) -> bool {
        super::reddit_listing::matches_discovery_domain(domain, text)
    }

    pub fn fetch_discovery_source(
        source: &str,
        plan: &DiscoveryPlan,
        _from_date: &str,
        to_date: &str,
        depth: &str,
        mock: bool,
        config: &Value,
        keyword_gate: bool,
        _warnings: Option<&mut Vec<String>>,
    ) -> (Vec<Value>, Option<String>) {
        if research_stopped(config) {
            return (Vec::new(), Some("discovery research cancelled or timed out".to_string()));
        }
        if mock {
            return (discovery_mock_items(source, &plan.domain, to_date), None);
        }
        match source {
            "reddit" => {
                let result = super::reddit_listing::fetch_discovery_listings(
                    &plan.subreddits,
                    &plan.domain,
                    depth,
                );
                let mut items = array_from(result.get("items"));
                if keyword_gate {
                    items.retain(|item| {
                        matches_discovery_domain(
                            &plan.domain,
                            &format!("{} {}", get_str(item, "title"), get_str(item, "selftext")),
                        )
                    });
                }
                let errors = string_list(result.get("errors"));
                let error = if errors.is_empty() { None } else { Some(errors.join("; ")) };
                (items, error)
            }
            "hackernews" | "digg" | "x" => (Vec::new(), Some(format!("{source} discovery adapter not ported in group20"))),
            other => (Vec::new(), Some(format!("Unsupported discovery source: {other}"))),
        }
    }

    pub fn discovery_engagement(items: &[SourceItem]) -> BTreeMap<String, Value> {
        let mut totals: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
        for item in items {
            let bucket = totals.entry(item.source.clone()).or_default();
            for (field, value) in &item.engagement {
                let numeric = match value {
                    Value::Number(n) => n.as_f64().unwrap_or(0.0),
                    _ => continue,
                };
                let lower = field.to_ascii_lowercase();
                if ["rank", "rank_score", "upvote_ratio", "rating"].contains(&lower.as_str()) {
                    continue;
                }
                *bucket.entry(field.clone()).or_insert(0.0) += numeric;
            }
        }
        totals
            .into_iter()
            .map(|(source, metrics)| {
                let object: JsonObject = metrics.into_iter().map(|(k, v)| (k, json!(v))).collect();
                (source, Value::Object(object))
            })
            .collect()
    }

    pub fn discovery_momentum(items: &[SourceItem], to_date: &str) -> String {
        let as_of = parse_ymd_days(to_date).unwrap_or_else(today_days);
        let mut ages = Vec::new();
        for item in items {
            if let Some(date) = item.published_at.as_deref().and_then(parse_ymd_days) {
                ages.push((as_of - date).max(0));
            }
        }
        if !ages.is_empty() && ages.iter().max().copied().unwrap_or(0) < 7 {
            "new-this-week".to_string()
        } else {
            "building".to_string()
        }
    }

    pub fn discovery_engagement_total(item: &SourceItem) -> f64 {
        item.engagement
            .iter()
            .filter(|(key, _)| !["rank", "rank_score", "upvote_ratio", "rating"].contains(&key.to_ascii_lowercase().as_str()))
            .filter_map(|(_, value)| value.as_f64())
            .sum()
    }

    pub fn engagement_velocity_score(item: &SourceItem, as_of_date: &str) -> f64 {
        let engagement = discovery_engagement_total(item);
        if engagement <= 0.0 {
            return 0.0;
        }
        let as_of = parse_ymd_days(as_of_date).unwrap_or_else(today_days);
        let age_days = item
            .published_at
            .as_deref()
            .and_then(parse_ymd_days)
            .map(|days| (as_of - days).max(0))
            .unwrap_or(30);
        let mut recency_weight = 1.0 / ((age_days as f64) + 1.0).sqrt();
        if age_days < 7 {
            recency_weight *= 1.5;
        }
        round_to(engagement * recency_weight, 4)
    }

    pub fn discovery_velocity_score(items: &[SourceItem], as_of_date: &str) -> f64 {
        let raw: f64 = items
            .iter()
            .map(|item| engagement_velocity_score(item, as_of_date))
            .sum();
        let sources: HashSet<&str> = items.iter().map(|item| item.source.as_str()).collect();
        let corroboration = 1.0 + 0.15 * (sources.len().saturating_sub(1) as f64);
        round_to(raw * corroboration, 4)
    }

    pub fn passes_discovery_floor(
        source_count: usize,
        engagement_total: f64,
        item_count: usize,
        junk_shape: bool,
        seed_source_count: Option<usize>,
    ) -> bool {
        if item_count == 0 || engagement_total < FLOOR_MIN_ENGAGEMENT {
            return false;
        }
        if junk_shape {
            let corroboration = seed_source_count.unwrap_or(source_count);
            return corroboration >= FLOOR_MIN_SOURCES;
        }
        if source_count >= FLOOR_MIN_SOURCES {
            return true;
        }
        engagement_total >= FLOOR_SINGLE_SOURCE_ENGAGEMENT
    }

    pub fn judge_blended_score(velocity: f64, worthiness: Option<f64>) -> f64 {
        let effective = worthiness
            .map(|value| value.clamp(0.0, 100.0))
            .unwrap_or(50.0);
        velocity * (0.5 + effective / 100.0)
    }

    fn distill_topic_name(title: &str, snippet: &str) -> String {
        let source = if title.trim().is_empty() { snippet } else { title };
        let cleaned: String = source
            .chars()
            .map(|c| if "\"'`“”‘’".contains(c) { ' ' } else { c })
            .collect();
        let words: Vec<&str> = cleaned.split_whitespace().collect();
        if words.is_empty() {
            return String::new();
        }
        let stopwords = ["the", "a", "an", "of", "for", "in", "on", "to", "and", "or", "is", "are", "what", "how", "why"];
        let mut out: Vec<&str> = Vec::new();
        for word in words {
            let trimmed = word.trim_matches(|c: char| ",.:;!?()[]{}".contains(c));
            if trimmed.is_empty() {
                continue;
            }
            if out.is_empty() && stopwords.contains(&trimmed.to_ascii_lowercase().as_str()) {
                continue;
            }
            out.push(trimmed);
            if out.len() >= 6 {
                break;
            }
        }
        out.join(" ").trim().to_string()
    }

    fn is_junk_shape(title: &str, snippet: &str) -> bool {
        let text = if title.trim().is_empty() { snippet } else { title };
        if text.trim().is_empty() {
            return true;
        }
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("show hn:") {
            return false;
        }
        let junk_starts = ["how do i", "how to", "what should", "help me", "looking for", "anyone know", "can someone", "i just", "i'm ", "i am ", "why does", "is there"];
        if junk_starts.iter().any(|p| lower.starts_with(p)) {
            return true;
        }
        lower.ends_with('?') && !text.split_whitespace().any(|w| w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false))
    }

    pub fn nominate_candidates(
        plan: &DiscoveryPlan,
        from_date: &str,
        to_date: &str,
        depth: &str,
        mock: bool,
        config: &Value,
        lookback_days: i64,
        keyword_gate: bool,
    ) -> RetrievalBundle {
        let mut bundle = RetrievalBundle::new();
        let mut work_config = config.clone();
        if let Some(map) = work_config.as_object_mut() {
            map.insert("_research_deadline".to_string(), json!(research_deadline(config, DISCOVERY_FUTURE_TIMEOUT_SECONDS)));
        }
        for source in &plan.sources {
            bundle.mark_attempted(source);
            let mut x_warnings = Vec::new();
            let (raw_items, partial_error) = fetch_discovery_source(
                source,
                plan,
                from_date,
                to_date,
                depth,
                mock,
                &work_config,
                keyword_gate,
                Some(&mut x_warnings),
            );
            if let Some(error) = partial_error.as_ref() {
                bundle.record_failure(source, &classify_failure(None, error), error, true);
            }
            match super::normalize::normalize_source_items(source, &raw_items, from_date, to_date, "breaking") {
                Ok(mut normalized) => {
                    let prepared = PreparedQuery::new(if plan.domain.is_empty() { "trending now" } else { &plan.domain });
                    let reference = parse_ymd_days(to_date).unwrap_or_else(today_days);
                    for item in &mut normalized {
                        item.local_relevance = Some(token_overlap_relevance_prepared(&prepared, &format!("{} {}", item.title, item.body), &[]));
                        item.published_at = item
                            .published_at
                            .as_deref()
                            .and_then(|d| normalize_date_string(d));
                        if let Some(pub_date) = item.published_at.as_deref().and_then(parse_ymd_days) {
                            item.freshness = Some((reference - pub_date).clamp(0, lookback_days));
                        }
                        item.local_rank_score = Some(item.local_relevance.unwrap_or(0.0));
                    }
                    let mut seen = HashSet::new();
                    normalized.retain(|item| seen.insert(if item.url.is_empty() { item.item_id.clone() } else { item.url.clone() }));
                    for item in &mut normalized {
                        if item.snippet.trim().is_empty() {
                            item.snippet = utf8_slice(&item.body, 300);
                        }
                    }
                    bundle.add_items("discovery-listings", source, normalized);
                }
                Err(err) => {
                    let state = classify_failure(None, &err);
                    bundle.record_failure(source, &state, &err, false);
                }
            }
            if !x_warnings.is_empty() {
                let entry = bundle.artifacts.entry("x_partial_coverage".to_string()).or_insert_with(|| json!([]));
                if let Some(list) = entry.as_array_mut() {
                    for warning in x_warnings {
                        list.push(json!(warning));
                    }
                }
            }
        }
        bundle
    }

    fn cluster_entity_counts(cluster: &Cluster, candidates: &HashMap<String, Candidate>) -> BTreeMap<String, i64> {
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for candidate_id in &cluster.candidate_ids {
            if let Some(candidate) = candidates.get(candidate_id) {
                let text = format!("{} {}", candidate.title, candidate.snippet);
                if let Ok(re) = Regex::new(r"\b[A-Z][A-Za-z0-9.+#-]{1,}\b") {
                    for m in re.find_iter(&text) {
                        *counts.entry(m.as_str().to_ascii_lowercase()).or_insert(0) += 1;
                    }
                }
            }
        }
        counts
    }

    fn disambiguated_topic_name(
        name: &str,
        cluster: &Cluster,
        earlier_cluster: &Cluster,
        candidates: &HashMap<String, Candidate>,
        entity_cache: &mut HashMap<String, BTreeMap<String, i64>>,
        taken_names: &HashSet<String>,
    ) -> Option<String> {
        let later_counts = entity_cache
            .entry(cluster.cluster_id.clone())
            .or_insert_with(|| cluster_entity_counts(cluster, candidates))
            .clone();
        let earlier_counts = entity_cache
            .entry(earlier_cluster.cluster_id.clone())
            .or_insert_with(|| cluster_entity_counts(earlier_cluster, candidates));
        let name_tokens: HashSet<String> = name
            .split_whitespace()
            .map(|token| token.to_ascii_lowercase())
            .collect();
        let mut choices: Vec<(String, i64)> = later_counts
            .iter()
            .filter(|(token, _)| !earlier_counts.contains_key(*token) && !name_tokens.contains(*token))
            .map(|(token, count)| (token.to_string(), *count))
            .collect();
        choices.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (token, _) in choices.into_iter().take(5) {
            let mut display = token.clone();
            for candidate_id in &cluster.candidate_ids {
                if let Some(candidate) = candidates.get(candidate_id) {
                    let candidate_text = format!("{} {}", candidate.title, candidate.snippet);
                    if let Some(word) = candidate_text.split_whitespace().find(|w| {
                        w.trim_matches(|c: char| "\"'`()[]{}.,:;!?".contains(c)).to_ascii_lowercase() == token
                    }) {
                        display = word
                            .trim_matches(|c: char| "\"'`()[]{}.,:;!?".contains(c))
                            .to_string();
                        break;
                    }
                }
            }
            let resolved = format!("{name} {display}");
            if !taken_names.contains(&resolved.to_ascii_lowercase()) {
                return Some(resolved);
            }
        }
        None
    }

    pub fn nominate_topic_pool(
        bundle: &RetrievalBundle,
        query_plan: &QueryPlan,
        plan: &DiscoveryPlan,
        from_date: &str,
        to_date: &str,
        limit: usize,
    ) -> Vec<(Nomination, String)> {
        let mut candidates: Vec<Candidate> = Vec::new();
        for (index, item) in bundle
            .items_by_source
            .values()
            .flat_map(|items| items.iter())
            .enumerate()
        {
            let mut candidate = Candidate {
                candidate_id: format!("c{}", index + 1),
                item_id: item.item_id.clone(),
                source: item.source.clone(),
                title: item.title.clone(),
                url: item.url.clone(),
                snippet: item.snippet.clone(),
                subquery_labels: vec!["discovery-listings".to_string()],
                native_ranks: BTreeMap::from([("discovery-listings".to_string(), index as i64 + 1)]),
                local_relevance: item.local_relevance.unwrap_or(item.relevance_hint),
                freshness: item.freshness.unwrap_or(0),
                engagement: Some(discovery_engagement_total(item)),
                source_quality: 0.8,
                rrf_score: 1.0,
                sources: vec![item.source.clone()],
                source_items: vec![item.clone()],
                rerank_score: None,
                final_score: 0.0,
                explanation: None,
                fun_score: None,
                fun_explanation: None,
                cluster_id: None,
                metadata: JsonObject::new(),
            };
            let velocity = discovery_velocity_score(&candidate.source_items, to_date);
            candidate.final_score = if velocity > 0.0 {
                (12.0 * velocity.ln_1p()).min(100.0)
            } else {
                0.0
            };
            candidates.push(candidate);
        }
        let _ = query_plan;
        candidates.sort_by(|a, b| {
            b.final_score
                .partial_cmp(&a.final_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
        });
        let mut clusters: Vec<Cluster> = Vec::new();
        for candidate in &candidates {
            let title_key = candidate
                .title
                .to_ascii_lowercase()
                .split_whitespace()
                .filter(|w| w.len() > 3)
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            let placed = clusters.iter_mut().find(|cluster| {
                let cluster_key = cluster.title.to_ascii_lowercase().split_whitespace().filter(|w| w.len() > 3).take(2).collect::<Vec<_>>().join(" ");
                !title_key.is_empty() && cluster_key == title_key
            });
            match placed {
                Some(cluster) => {
                    cluster.candidate_ids.push(candidate.candidate_id.clone());
                    for source in &candidate.sources {
                        if !cluster.sources.contains(source) {
                            cluster.sources.push(source.clone());
                        }
                    }
                }
                None => {
                    let cluster_id = format!("cluster-{}", clusters.len() + 1);
                    let mut candidate_clone = candidate.clone();
                    candidate_clone.cluster_id = Some(cluster_id.clone());
                    clusters.push(Cluster {
                        cluster_id,
                        title: candidate.title.clone(),
                        candidate_ids: vec![candidate.candidate_id.clone()],
                        representative_ids: vec![candidate.candidate_id.clone()],
                        sources: candidate.sources.clone(),
                        score: candidate.final_score,
                        uncertainty: None,
                    });
                }
            }
        }
        let candidate_map: HashMap<String, Candidate> = candidates
            .iter()
            .map(|c| (c.candidate_id.clone(), c.clone()))
            .collect();
        let mut ranked_clusters: Vec<(f64, Cluster, Vec<SourceItem>)> = clusters
            .into_iter()
            .filter_map(|cluster| {
                let mut cluster_items = Vec::new();
                for candidate_id in &cluster.candidate_ids {
                    if let Some(candidate) = candidate_map.get(candidate_id) {
                        cluster_items.extend(candidate.source_items.clone());
                    }
                }
                let score = discovery_velocity_score(&cluster_items, to_date);
                if score <= 0.0 {
                    None
                } else {
                    Some((score, cluster, cluster_items))
                }
            })
            .collect();
        ranked_clusters.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.title.to_ascii_lowercase().cmp(&b.1.title.to_ascii_lowercase()))
        });
        let mut named: Vec<(f64, Cluster, Vec<SourceItem>, String, bool)> = Vec::new();
        for (score, cluster, cluster_items) in ranked_clusters {
            let leader = cluster
                .representative_ids
                .first()
                .and_then(|id| candidate_map.get(id))
                .or_else(|| cluster.candidate_ids.first().and_then(|id| candidate_map.get(id)));
            let title = leader.map(|c| c.title.clone()).unwrap_or_else(|| cluster.title.clone());
            let snip = leader.map(|c| c.snippet.clone()).unwrap_or_default();
            let name = {
                let distilled = distill_topic_name(&title, &snip);
                if distilled.is_empty() {
                    if !plan.domain.is_empty() { plan.domain.clone() } else { title.clone() }
                } else {
                    distilled
                }
            };
            let junk_shape = is_junk_shape(&title, &snip);
            named.push((score, cluster, cluster_items, name, junk_shape));
        }
        named.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.3.to_ascii_lowercase().cmp(&b.3.to_ascii_lowercase()))
        });
        let mut pool = Vec::new();
        let mut taken_names: HashSet<String> = HashSet::new();
        let mut taken_clusters: HashMap<String, Cluster> = HashMap::new();
        let mut entity_cache: HashMap<String, BTreeMap<String, i64>> = HashMap::new();
        for (score, cluster, cluster_items, mut name, junk_shape) in named {
            let mut name_key = name.to_ascii_lowercase();
            if taken_names.contains(&name_key) {
                let earlier = taken_clusters.get(&name_key).cloned();
                if let Some(earlier_cluster) = earlier {
                    if cluster
                        .representative_ids
                        .iter()
                        .any(|id| earlier_cluster.representative_ids.contains(id))
                    {
                        continue;
                    }
                    let resolved = disambiguated_topic_name(
                        &name,
                        &cluster,
                        &earlier_cluster,
                        &candidate_map,
                        &mut entity_cache,
                        &taken_names,
                    );
                    match resolved {
                        Some(value) => {
                            name = value;
                            name_key = name.to_ascii_lowercase();
                        }
                        None => continue,
                    }
                }
            }
            taken_names.insert(name_key.clone());
            taken_clusters.insert(name_key, cluster.clone());
            let leader = cluster
                .representative_ids
                .first()
                .and_then(|id| candidate_map.get(id))
                .or_else(|| cluster.candidate_ids.first().and_then(|id| candidate_map.get(id)));
            let summary = leader
                .map(|c| {
                    if !c.snippet.is_empty() {
                        c.snippet.clone()
                    } else if !c.title.is_empty() {
                        c.title.clone()
                    } else {
                        name.clone()
                    }
                })
                .unwrap_or_else(|| name.clone());
            let _ = from_date;
            pool.push((
                Nomination {
                    name,
                    seed_score: score,
                    items: cluster_items,
                    summary,
                    junk_shape,
                    worthiness: None,
                },
                cluster.cluster_id,
            ));
            if pool.len() >= limit {
                break;
            }
        }
        pool
    }

    pub fn nominate_topics(
        bundle: &RetrievalBundle,
        query_plan: &QueryPlan,
        plan: &DiscoveryPlan,
        from_date: &str,
        to_date: &str,
        limit: usize,
    ) -> Vec<Nomination> {
        nominate_topic_pool(bundle, query_plan, plan, from_date, to_date, limit)
            .into_iter()
            .map(|(nomination, _)| nomination)
            .collect()
    }

    fn enriched_evidence_items(entry: &EnrichedTopic) -> Vec<SourceItem> {
        if let Some(report) = &entry.report {
            let flattened: Vec<SourceItem> = report
                .items_by_source
                .values()
                .flat_map(|items| items.iter().cloned())
                .collect();
            if !flattened.is_empty() {
                return flattened;
            }
        }
        entry.nomination.items.clone()
    }

    fn best_community_comment(items: &[SourceItem]) -> Option<String> {
        let mut best: Option<(f64, String, Option<String>, Option<i64>)> = None;
        for item in items {
            let comments = item.metadata.get("top_comments").cloned().unwrap_or_else(|| json!([]));
            for comment in array_from(Some(&comments)) {
                if !comment.is_object() {
                    continue;
                }
                let body = {
                    let excerpt = get_str(&comment, "excerpt");
                    if !excerpt.is_empty() { excerpt } else {
                        let text = get_str(&comment, "text");
                        if !text.is_empty() { text } else { get_str(&comment, "body") }
                    }
                }
                .trim()
                .to_string();
                if body.chars().count() < 12 {
                    continue;
                }
                let score = get_i64(&comment, "score");
                let strength = (score.max(0) as f64).ln_1p();
                if best.as_ref().map(|b| strength > b.0).unwrap_or(true) {
                    best = Some((
                        strength,
                        body,
                        get_opt_str(&comment, "author"),
                        Some(score),
                    ));
                }
            }
        }
        let (_, body, author, score) = best?;
        let mut body = body.trim_matches(|c: char| "\"“”‘’'".contains(c)).trim().to_string();
        if body.chars().count() > 200 {
            let mut shortened: Vec<String> = body.split_whitespace().map(str::to_string).collect();
            shortened.pop();
            body = format!("{}...", shortened.join(" "));
        }
        let attribution = match author.filter(|a| !a.is_empty()) {
            Some(author) => format!(" - {author}"),
            None => String::new(),
        };
        let votes = match score.filter(|s| *s > 0) {
            Some(score) => format!(" ({score} votes)"),
            None => String::new(),
        };
        Some(format!("\"{body}\"{attribution}{votes}"))
    }

    pub struct DiscoverySweep {
        pub plan: DiscoveryPlan,
        pub query_plan: QueryPlan,
        pub from_date: String,
        pub to_date: String,
        pub bundle: RetrievalBundle,
        pub source_status: BTreeMap<String, SourceOutcome>,
    }

    pub fn discovery_sweep(
        domain: &str,
        config: &Value,
        depth: &str,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        subreddits: Option<&Vec<String>>,
        lookback_days: i64,
        as_of_date: Option<&str>,
    ) -> Result<DiscoverySweep, String> {
        let (from_date, to_date) = get_date_range(lookback_days, as_of_date);
        let requested = normalize_requested_sources(requested_sources);
        let unsupported: Vec<String> = requested
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|s| !DISCOVERY_SOURCES.contains(&s.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if !unsupported.is_empty() {
            return Err(format!(
                "Discovery supports listing sources only: reddit, hackernews, digg (unsupported: {})",
                unsupported.join(", ")
            ));
        }
        let mut available: Vec<String> = if mock {
            DISCOVERY_SOURCES.iter().map(|s| (*s).to_string()).collect()
        } else {
            self::available_sources(config, requested.as_ref(), Some(false), false, false, false)
                .into_iter()
                .filter(|s| DISCOVERY_SOURCES.contains(&s.as_str()))
                .collect()
        };
        if let Some(req) = requested.as_ref() {
            available.retain(|s| req.contains(s));
        }
        let plan = planner::build_discovery_plan(
            domain,
            Some(available.as_slice()),
            subreddits.map(|v| v.as_slice()),
        )?;
        let global_mode = plan.domain.is_empty();
        let domain_label = if plan.domain.is_empty() { "everything".to_string() } else { plan.domain.clone() };
        let query_plan = QueryPlan {
            intent: "breaking_news".to_string(),
            freshness_mode: "breaking".to_string(),
            cluster_mode: "story".to_string(),
            raw_topic: plan.domain.clone(),
            subqueries: vec![SubQuery {
                label: "discovery-listings".to_string(),
                search_query: plan.domain.clone(),
                ranking_query: format!("What is accelerating in {domain_label}?"),
                sources: plan.sources.clone(),
                weight: 1.0,
            }],
            source_weights: plan.sources.iter().map(|s| (s.clone(), 1.0)).collect(),
            notes: vec!["discover-mode".to_string(), "listing-sweep".to_string()],
        };
        let bundle = nominate_candidates(
            &plan,
            &from_date,
            &to_date,
            depth,
            mock,
            config,
            lookback_days,
            !global_mode,
        );
        let mut source_status: BTreeMap<String, SourceOutcome> = BTreeMap::new();
        for source in DISCOVERY_SOURCES {
            if bundle.source_status.contains_key(*source) {
                continue;
            }
            source_status.insert(
                (*source).to_string(),
                SourceOutcome {
                    source: (*source).to_string(),
                    state: "skipped-unconfigured".to_string(),
                    items_returned: 0,
                    attempted: false,
                    detail: Some("Source is not configured for discovery.".to_string()),
                    at: now_iso(),
                    lane_failure_state: None,
                    fix_hint: Some("doctor".to_string()),
                },
            );
        }
        for (source, outcome) in finalize_source_status(&bundle.source_status, &bundle.items_by_source) {
            source_status.insert(source, outcome);
        }
        Ok(DiscoverySweep {
            plan,
            query_plan,
            from_date,
            to_date,
            bundle,
            source_status,
        })
    }

    fn degraded_discovery_sources(source_status: &BTreeMap<String, SourceOutcome>) -> Vec<String> {
        source_status
            .iter()
            .filter(|(_, outcome)| !matches!(outcome.state.as_str(), "ok" | "no-results" | "skipped-unconfigured"))
            .map(|(source, _)| source.clone())
            .collect()
    }

    pub fn enrich_nominations(
        nominations: &[Nomination],
        config: &Value,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        depth: &str,
        lookback_days: i64,
        as_of_date: Option<&str>,
        max_workers: usize,
        budget_seconds: f64,
    ) -> Vec<EnrichedTopic> {
        let _ = max_workers;
        if nominations.is_empty() {
            return Vec::new();
        }
        let deadline = research_deadline(config, budget_seconds.max(1.0));
        let mut results = Vec::new();
        for nomination in nominations {
            let now = current_unix_millis() as f64 / 1000.0;
            if now >= deadline {
                results.push(EnrichedTopic {
                    nomination: nomination.clone(),
                    report: None,
                    error: Some("enrichment budget exhausted".to_string()),
                });
                continue;
            }
            let mut worker_config = config.clone();
            if let Some(map) = worker_config.as_object_mut() {
                map.insert("_research_deadline".to_string(), json!(deadline));
            }
            match run(
                &nomination.name,
                &worker_config,
                depth,
                requested_sources,
                mock,
                None,
                None,
                "auto",
                None,
                None,
                None,
                None,
                None,
                lookback_days,
                as_of_date,
                None,
                None,
                None,
                false,
                false,
                true,
                true,
                None,
                None,
                false,
            ) {
                Ok(report) => results.push(EnrichedTopic {
                    nomination: nomination.clone(),
                    report: Some(report),
                    error: None,
                }),
                Err(err) => results.push(EnrichedTopic {
                    nomination: nomination.clone(),
                    report: None,
                    error: Some(err),
                }),
            }
        }
        results
    }

    pub fn run_discover_nominate(
        domain: &str,
        config: &Value,
        depth: &str,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        subreddits: Option<&Vec<String>>,
        lookback_days: i64,
        as_of_date: Option<&str>,
    ) -> Result<DiscoverNominateResult, String> {
        let sweep = discovery_sweep(
            domain,
            config,
            depth,
            requested_sources,
            mock,
            subreddits,
            lookback_days,
            as_of_date,
        )?;
        let pool = nominate_topic_pool(
            &sweep.bundle,
            &sweep.query_plan,
            &sweep.plan,
            &sweep.from_date,
            &sweep.to_date,
            JUDGE_POOL_LIMIT,
        );
        let warnings = string_list(sweep.bundle.artifacts.get("x_partial_coverage"));
        Ok(DiscoverNominateResult {
            plan: sweep.plan,
            from_date: sweep.from_date,
            to_date: sweep.to_date,
            source_status: sweep.source_status,
            pool,
            warnings,
        })
    }

    pub fn nominate_nothing_solid_report(result: &DiscoverNominateResult) -> DiscoveryReport {
        let mut warnings = vec![
            "The listing sweep nominated no topics this window; reporting nothing solid instead of ranked noise.".to_string(),
        ];
        let failed = degraded_discovery_sources(&result.source_status);
        if !failed.is_empty() {
            let mut sorted = failed;
            sorted.sort();
            warnings.push(format!("Some discovery sources degraded: {}.", sorted.join(", ")));
        }
        warnings.extend(result.warnings.clone());
        DiscoveryReport {
            domain: result.plan.domain.clone(),
            range_from: result.from_date.clone(),
            range_to: result.to_date.clone(),
            generated_at: now_iso(),
            plan: result.plan.clone(),
            topics: Vec::new(),
            source_status: result.source_status.clone(),
            warnings,
            outcome: "nothing-solid".to_string(),
            weak_signal: None,
        }
    }

    fn floor_survivor_records(
        enriched_entries: &[EnrichedTopic],
        to_date: &str,
        topic_limit: usize,
    ) -> (Vec<Value>, Option<(f64, String)>, Option<(f64, String)>) {
        let mut survivors: Vec<Value> = Vec::new();
        let mut weak_signal: Option<(f64, String)> = None;
        let mut junk_weak_signal: Option<(f64, String)> = None;
        for entry in enriched_entries {
            let nomination = &entry.nomination;
            let evidence_items = enriched_evidence_items(entry);
            let mut sources: Vec<String> = evidence_items
                .iter()
                .map(|item| item.source.clone())
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            sources.sort();
            let native_total: f64 = evidence_items.iter().map(discovery_engagement_total).sum();
            let score = discovery_velocity_score(&evidence_items, to_date);
            let seed_source_count = nomination
                .items
                .iter()
                .map(|item| item.source.clone())
                .collect::<HashSet<_>>()
                .len();
            if !passes_discovery_floor(
                sources.len(),
                native_total,
                evidence_items.len(),
                nomination.junk_shape,
                Some(seed_source_count),
            ) {
                if nomination.junk_shape {
                    if junk_weak_signal.as_ref().map(|s| score > s.0).unwrap_or(true) {
                        junk_weak_signal = Some((score, nomination.name.clone()));
                    }
                } else if weak_signal.as_ref().map(|s| score > s.0).unwrap_or(true) {
                    weak_signal = Some((score, nomination.name.clone()));
                }
                continue;
            }
            if survivors.len() >= topic_limit {
                break;
            }
            let source_phrase = if sources.len() > 1 {
                let last = sources.last().cloned().unwrap_or_default();
                format!("{} and {last}", sources[..sources.len() - 1].join(", "))
            } else {
                sources.first().cloned().unwrap_or_else(|| "the listings".to_string())
            };
            let noun = if entry.report.is_some() { "evidence item" } else { "listing item" };
            let plural = if evidence_items.len() != 1 { "s" } else { "" };
            let why = format!(
                "{} {noun}{plural} on {source_phrase} generated {native_total:.0} native interactions. {}",
                evidence_items.len(),
                utf8_slice(&nomination.summary, 220)
            );
            let top_comment = if entry.report.is_some() {
                best_community_comment(&evidence_items)
            } else {
                None
            };
            let mut sorted_items = evidence_items.clone();
            sorted_items.sort_by(|a, b| {
                discovery_engagement_total(b)
                    .partial_cmp(&discovery_engagement_total(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let top_titles: Vec<String> = sorted_items
                .iter()
                .filter(|item| !item.title.trim().is_empty())
                .take(3)
                .map(|item| item.title.trim().to_string())
                .collect();
            let mut seen_urls: Vec<String> = Vec::new();
            for item in &evidence_items {
                if !item.url.is_empty() && !seen_urls.contains(&item.url) {
                    seen_urls.push(item.url.clone());
                    if seen_urls.len() >= 5 {
                        break;
                    }
                }
            }
            let engagement_by_source = discovery_engagement(&evidence_items);
            survivors.push(json!({
                "name": nomination.name,
                "why": why,
                "momentum": discovery_momentum(&evidence_items, to_date),
                "velocity_score": round_to(score, 2),
                "sources": sources,
                "engagement_by_source": engagement_by_source,
                "evidence_urls": seen_urls,
                "top_comment": top_comment,
                "titles": top_titles.join("; "),
                "engagement_phrase": format!("{native_total:.0} native interactions across {source_phrase}")
            }));
        }
        (survivors, weak_signal, junk_weak_signal)
    }

    fn fold_same_story_records(survivors: Vec<Value>) -> Vec<Value> {
        let same_story = |a: &Value, b: &Value| -> bool {
            let top_a = a.get("top_comment").filter(|v| !v.is_null()).map(|v| value_str(Some(v)));
            let top_b = b.get("top_comment").filter(|v| !v.is_null()).map(|v| value_str(Some(v)));
            if top_a.is_some() && top_a == top_b {
                return true;
            }
            let urls_a: HashSet<String> = string_list(a.get("evidence_urls")).into_iter().collect();
            let urls_b: HashSet<String> = string_list(b.get("evidence_urls")).into_iter().collect();
            urls_a.intersection(&urls_b).count() >= 2
        };
        let mut folded: Vec<Value> = Vec::new();
        for record in survivors {
            let mut incoming = Some(record);
            while let Some(current) = incoming.clone() {
                let dup_index = folded.iter().position(|kept| same_story(&current, kept));
                match dup_index {
                    None => {
                        folded.push(current);
                        incoming = None;
                    }
                    Some(index) => {
                        let kept = folded[index].clone();
                        let incoming_score = get_f64(&current, "velocity_score");
                        let kept_score = get_f64(&kept, "velocity_score");
                        if incoming_score > kept_score {
                            folded.remove(index);
                            let dropped_name = get_str(&kept, "name");
                            let kept_name = get_str(&current, "name");
                            log_stderr("Discover", &format!("folded duplicate story {dropped_name:?} into {kept_name:?} (shared evidence)"));
                            incoming = Some(current);
                        } else {
                            let dropped_name = get_str(&current, "name");
                            let kept_name = get_str(&kept, "name");
                            log_stderr("Discover", &format!("folded duplicate story {dropped_name:?} into {kept_name:?} (shared evidence)"));
                            incoming = None;
                        }
                    }
                }
            }
        }
        folded.sort_by(|a, b| {
            get_f64(b, "velocity_score")
                .partial_cmp(&get_f64(a, "velocity_score"))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        folded
    }

    fn records_to_discovery_topics(folded: &[Value]) -> Vec<DiscoveryTopic> {
        folded
            .iter()
            .enumerate()
            .map(|(index, record)| {
                let name = get_str(record, "name");
                let sources = string_list(record.get("sources"));
                let engagement_value = record.get("engagement_by_source").cloned().unwrap_or_else(|| json!({}));
                let engagement_by_source: BTreeMap<String, Value> = engagement_value
                    .as_object()
                    .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default();
                DiscoveryTopic {
                    rank: index as i64 + 1,
                    command: format!("/last30days \"{}\"", name.replace('"', "'")),
                    name,
                    why_spiking: get_str(record, "why"),
                    momentum: get_str(record, "momentum"),
                    velocity_score: get_f64(record, "velocity_score"),
                    corroboration_count: sources.len(),
                    sources,
                    engagement_by_source,
                    evidence_urls: string_list(record.get("evidence_urls")),
                    top_comment: record
                        .get("top_comment")
                        .filter(|v| !v.is_null())
                        .map(|v| value_str(Some(v))),
                }
            })
            .collect()
    }

    fn discovery_report_warnings(
        topics: &[DiscoveryTopic],
        outcome: &str,
        source_status: &BTreeMap<String, SourceOutcome>,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        if outcome == "nothing-solid" {
            warnings.push("No topic cleared the discovery confidence floor this window; reporting nothing solid instead of ranked noise.".to_string());
        } else if topics.len() < 5 {
            warnings.push("Fewer than five topic clusters cleared the confidence floor this window.".to_string());
        }
        if !topics.is_empty() && topics.iter().all(|topic| topic.sources.len() == 1) {
            warnings.push("Discovery evidence is single-source; configure Digg for broader confirmation.".to_string());
        }
        let failed = degraded_discovery_sources(source_status);
        if !failed.is_empty() {
            let mut sorted = failed;
            sorted.sort();
            warnings.push(format!("Some discovery sources degraded: {}.", sorted.join(", ")));
        }
        warnings
    }

    pub fn run_discover(
        domain: &str,
        config: &Value,
        depth: &str,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        subreddits: Option<&Vec<String>>,
        lookback_days: i64,
        as_of_date: Option<&str>,
        limit: usize,
        enrich: bool,
        enrich_requested_sources: Option<&Vec<String>>,
    ) -> Result<DiscoveryReport, String> {
        let sweep = discovery_sweep(
            domain,
            config,
            depth,
            requested_sources,
            mock,
            subreddits,
            lookback_days,
            as_of_date,
        )?;
        let topic_limit = limit.clamp(5, 10);
        let nominations = nominate_topics(
            &sweep.bundle,
            &sweep.query_plan,
            &sweep.plan,
            &sweep.from_date,
            &sweep.to_date,
            if enrich { ENRICH_LIMIT } else { topic_limit },
        );
        let enriched_entries = if enrich && !nominations.is_empty() {
            enrich_nominations(
                &nominations,
                config,
                enrich_requested_sources,
                mock,
                ENRICH_DEPTH,
                lookback_days,
                as_of_date,
                ENRICH_MAX_WORKERS,
                ENRICH_BUDGET_SECONDS,
            )
        } else {
            nominations
                .into_iter()
                .map(|nomination| EnrichedTopic {
                    nomination,
                    report: None,
                    error: None,
                })
                .collect()
        };
        let (survivors, mut weak_signal, junk_weak_signal) =
            floor_survivor_records(&enriched_entries, &sweep.to_date, topic_limit);
        let folded = fold_same_story_records(survivors);
        let topics = records_to_discovery_topics(&folded);
        if weak_signal.is_none() {
            weak_signal = junk_weak_signal;
        }
        let outcome = if topics.is_empty() { "nothing-solid" } else { "ok" };
        let mut warnings =
            discovery_report_warnings(&topics, outcome, &sweep.source_status);
        warnings.extend(string_list(sweep.bundle.artifacts.get("x_partial_coverage")));
        let weak_signal = if topics.is_empty() {
            weak_signal.map(|s| s.1)
        } else {
            None
        };
        Ok(DiscoveryReport {
            domain: sweep.plan.domain.clone(),
            range_from: sweep.from_date.clone(),
            range_to: sweep.to_date.clone(),
            generated_at: now_iso(),
            plan: sweep.plan.clone(),
            topics,
            source_status: sweep.source_status.clone(),
            warnings,
            outcome: outcome.to_string(),
            weak_signal,
        })
    }

    pub fn resume_enrich_budget_seconds(config: &Value) -> f64 {
        match config.get("LAST30DAYS_ENRICH_BUDGET_SECONDS") {
            Some(Value::String(s)) => match s.trim().parse::<f64>() {
                Ok(value) if value > 0.0 => value,
                _ => RESUME_DEEP_ENRICH_BUDGET_SECONDS,
            },
            Some(Value::Number(n)) => n
                .as_f64()
                .filter(|v| *v > 0.0)
                .unwrap_or(RESUME_DEEP_ENRICH_BUDGET_SECONDS),
            _ => RESUME_DEEP_ENRICH_BUDGET_SECONDS,
        }
    }

    pub fn run_discover_resume(
        bundle: &Value,
        judgments: &Value,
        config: &Value,
        mock: bool,
    ) -> DiscoverResumeResult {
        let to_date = get_str(bundle, "to_date");
        let nominations_raw = array_from(bundle.get("nominations"));
        let mut ranked: Vec<(f64, String, String, Nomination)> = Vec::new();
        let mut junk_weak_signal: Option<(f64, String)> = None;
        for entry in &nominations_raw {
            let nomination_value = entry.get("nomination").cloned().unwrap_or_else(|| entry.clone());
            let mut nomination: Nomination = match serde_json::from_value(nomination_value) {
                Ok(value) => value,
                Err(_) => Nomination::default(),
            };
            let nomination_id = get_str(&entry, "nomination_id");
            let verdict = judgments
                .get(&nomination_id)
                .cloned()
                .unwrap_or_else(|| json!({}));
            let host_name = get_str(&verdict, "name");
            let name = if !host_name.is_empty() {
                host_name
            } else {
                let heuristic = get_str(&entry, "heuristic_name");
                if !heuristic.is_empty() { heuristic } else { nomination.name.clone() }
            };
            let items = nomination.items.clone();
            let velocity = discovery_velocity_score(&items, &to_date);
            let seed_source_count = items.iter().map(|i| i.source.clone()).collect::<HashSet<_>>().len();
            let host_junk = verdict.get("junk").and_then(Value::as_bool);
            let heuristic_junk = get_bool(&entry, "heuristic_junk");
            let fallback_junk = host_junk.is_none() && heuristic_junk;
            if host_junk == Some(true) || (fallback_junk && seed_source_count < FLOOR_MIN_SOURCES) {
                if junk_weak_signal.as_ref().map(|s| velocity > s.0).unwrap_or(true) {
                    junk_weak_signal = Some((velocity, name));
                }
                continue;
            }
            let worthiness = verdict.get("worthiness").and_then(Value::as_f64);
            let blended = judge_blended_score(velocity, worthiness);
            nomination.name = name.clone();
            nomination.seed_score = blended;
            nomination.junk_shape = if host_junk.is_some() { false } else { heuristic_junk };
            nomination.worthiness = worthiness;
            ranked.push((blended, nomination_id, name, nomination));
        }
        ranked.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.2.to_ascii_lowercase().cmp(&b.2.to_ascii_lowercase()))
        });
        let selected: Vec<(f64, String, String, Nomination)> =
            ranked.into_iter().take(ENRICH_LIMIT).collect();
        let nominations: Vec<Nomination> = selected.iter().map(|entry| entry.3.clone()).collect();
        let tier = get_str(bundle, "tier");
        let (depth, max_workers, budget) = if tier == "shallow" {
            (ENRICH_DEPTH.to_string(), ENRICH_MAX_WORKERS, ENRICH_BUDGET_SECONDS)
        } else {
            (
                RESUME_DEEP_ENRICH_DEPTH.to_string(),
                RESUME_DEEP_ENRICH_MAX_WORKERS,
                resume_enrich_budget_seconds(config),
            )
        };
        let enrichment_boundary = bundle
            .get("enrichment_source_boundary")
            .map(|v| string_list(Some(v)));
        let lookback_days = bundle.get("lookback_days").and_then(Value::as_i64).unwrap_or(30);
        let enriched_entries = if nominations.is_empty() {
            Vec::new()
        } else {
            let as_of = if to_date.is_empty() { None } else { Some(to_date.as_str()) };
            enrich_nominations(
                &nominations,
                config,
                enrichment_boundary.as_ref(),
                mock,
                &depth,
                lookback_days,
                as_of,
                max_workers,
                budget,
            )
        };
        let (survivors, mut weak_signal, floor_junk_weak_signal) =
            floor_survivor_records(&enriched_entries, &to_date, 10);
        if let Some(floor_junk) = floor_junk_weak_signal {
            if junk_weak_signal.as_ref().map(|s| floor_junk.0 > s.0).unwrap_or(true) {
                junk_weak_signal = Some(floor_junk);
            }
        }
        let folded = fold_same_story_records(survivors);
        let topics = records_to_discovery_topics(&folded);
        let mut nomination_id_by_name: HashMap<String, String> = HashMap::new();
        for (_, nomination_id, name, _) in &selected {
            nomination_id_by_name.insert(name.clone(), nomination_id.clone());
        }
        let mut angle_inputs: BTreeMap<String, Value> = BTreeMap::new();
        for record in &folded {
            let name = get_str(record, "name");
            if let Some(nomination_id) = nomination_id_by_name.get(&name) {
                angle_inputs.insert(
                    nomination_id.clone(),
                    json!({
                        "name": name,
                        "titles": get_str(record, "titles"),
                        "top_comment": get_str(record, "top_comment"),
                        "engagement": get_str(record, "engagement_phrase")
                    }),
                );
            }
        }
        if weak_signal.is_none() {
            weak_signal = junk_weak_signal;
        }
        let has_topics = !topics.is_empty();
        let outcome = if has_topics { "ok" } else { "nothing-solid" };
        let domain = get_str(bundle, "domain");
        let from_date = get_str(bundle, "from_date");
        let requested_sources = string_list(bundle.get("requested_sources"));
        let sources: Vec<String> = if !requested_sources.is_empty() {
            requested_sources
        } else {
            let mut set: HashSet<String> = HashSet::new();
            for entry in &nominations_raw {
                let nomination_value = entry.get("nomination").cloned().unwrap_or_else(|| json!({}));
                for item in array_from(nomination_value.get("items")) {
                    let source = get_str(&item, "source");
                    if !source.is_empty() {
                        set.insert(source);
                    }
                }
            }
            let mut list: Vec<String> = set.into_iter().collect();
            list.sort();
            list
        };
        let plan = DiscoveryPlan {
            domain: domain.clone(),
            category: None,
            subreddits: Vec::new(),
            sources,
        };
        let source_status_value = bundle.get("source_status").cloned().unwrap_or_else(|| json!({}));
        let source_status: BTreeMap<String, SourceOutcome> = match serde_json::from_value(source_status_value) {
            Ok(value) => value,
            Err(_) => BTreeMap::new(),
        };
        let mut warnings = discovery_report_warnings(&topics, outcome, &source_status);
        warnings.extend(string_list(bundle.get("warnings")));
        let report = DiscoveryReport {
            domain,
            range_from: from_date,
            range_to: to_date,
            generated_at: now_iso(),
            plan,
            topics,
            source_status,
            warnings,
            outcome: outcome.to_string(),
            weak_signal: if has_topics {
                None
            } else {
                weak_signal.map(|s| s.1)
            },
        };
        DiscoverResumeResult { report, angle_inputs }
    }


    pub fn _google_key(config: &Value) -> Option<String> {
        for key in ["GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_GENAI_API_KEY"] {
            let value = config_str(config, key);
            if !value.is_empty() {
                return Some(value);
            }
        }
        None
    }

    pub fn diagnose(
        config: &Value,
        requested_sources: Option<&Vec<String>>,
        safe: bool,
        x_envelope: bool,
    ) -> Value {
        let requested = normalize_requested_sources(requested_sources);
        let google_key = _google_key(config);
        let x_status = super::support::get_x_source_status(config, !safe);
        let x_pending = x_pending_browser_auth(config, safe);
        let native_web_backend = if !config_str(config, "BRAVE_API_KEY").is_empty() {
            Some("brave")
        } else if !config_str(config, "EXA_API_KEY").is_empty() {
            Some("exa")
        } else if !config_str(config, "SERPER_API_KEY").is_empty() {
            Some("serper")
        } else if !config_str(config, "PARALLEL_API_KEY").is_empty() {
            Some("parallel")
        } else {
            None
        };
        let providers_status = json!({
            "google": google_key.is_some(),
            "openai": !config_str(config, "OPENAI_API_KEY").is_empty() && config_str(config, "OPENAI_AUTH_STATUS") == "ok",
            "xai": !config_str(config, "XAI_API_KEY").is_empty(),
            "openrouter": !config_str(config, "OPENROUTER_API_KEY").is_empty(),
            "perplexity": !config_str(config, "PERPLEXITY_API_KEY").is_empty()
        });
        let external_commands = json!({
            "yt-dlp": which("yt-dlp"),
            "digg-pp-cli": which("digg-pp-cli"),
            "arxiv-pp-cli": which("arxiv-pp-cli"),
            "techmeme-pp-cli": which("techmeme-pp-cli"),
            "trustpilot-pp-cli": which("trustpilot-pp-cli"),
            "brightdata": which("brightdata"),
            "gh": which("gh")
        });
        let ignored_project_keys = string_list(config.get("_IGNORED_PROJECT_CONFIG_KEYS"));
        let ignored_endpoint_overrides: Vec<String> = ignored_project_keys
            .iter()
            .filter(|key| permission_preflight::ENDPOINT_OVERRIDE_KEYS.contains(&key.as_str()))
            .cloned()
            .collect();
        let mut local_writes: Vec<Value> = Vec::new();
        if !config_str(config, "LAST30DAYS_MEMORY_DIR").is_empty() {
            local_writes.push(json!({"kind": "report", "path": config_str(config, "LAST30DAYS_MEMORY_DIR")}));
        }
        let browser_mode = {
            let value = config_str(config, "_BROWSER_COOKIE_MODE");
            if value.is_empty() { "off".to_string() } else { value }
        };
        let browser_browsers = string_list(config.get("_BROWSER_COOKIE_BROWSERS"));
        let brightdata_installed = which("brightdata");
        let brightdata_authenticated = !config_str(config, "BRIGHTDATA_API_KEY").is_empty();
        let mut diag = serde_json::Map::new();
        diag.insert("providers".to_string(), providers_status);
        let reasoning_provider_available = [
            "GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_GENAI_API_KEY", "OPENAI_API_KEY",
            "XAI_API_KEY", "OPENROUTER_API_KEY",
        ]
        .iter()
        .any(|key| {
            if *key == "OPENAI_API_KEY" {
                !config_str(config, key).is_empty() && config_str(config, "OPENAI_AUTH_STATUS") == "ok"
            } else {
                !config_str(config, key).is_empty()
            }
        });
        diag.insert("local_mode".to_string(), json!(!reasoning_provider_available));
        let reasoning_provider = {
            let value = config_str(config, "LAST30DAYS_REASONING_PROVIDER").to_ascii_lowercase();
            if value.is_empty() { "auto".to_string() } else { value }
        };
        diag.insert("reasoning_provider".to_string(), json!(reasoning_provider));
        let x_backend = if let Some(source) = x_status.get("source").filter(|v| !v.is_null()) {
            value_str(Some(source))
        } else if x_host_lane_declared(config) {
            "connector".to_string()
        } else {
            String::new()
        };
        diag.insert("x_backend".to_string(), if x_backend.is_empty() { Value::Null } else { json!(x_backend) });
        diag.insert("bird_installed".to_string(), json!(get_bool(&x_status, "bird_installed")));
        diag.insert("bird_authenticated".to_string(), json!(get_bool(&x_status, "bird_authenticated")));
        diag.insert("bird_username".to_string(), x_status.get("bird_username").cloned().unwrap_or(Value::Null));
        diag.insert("x_pending_browser_auth".to_string(), json!(x_pending));
        diag.insert("xquik_available".to_string(), json!(get_bool(&x_status, "xquik_available")));
        diag.insert("xquik_working".to_string(), x_status.get("xquik_working").cloned().unwrap_or(Value::Null));
        diag.insert("xquik_status".to_string(), json!(get_str(&x_status, "xquik_status")));
        diag.insert("native_web_backend".to_string(), native_web_backend.map(|v| json!(v)).unwrap_or(Value::Null));
        diag.insert("native_search".to_string(), json!(is_native_search(config)));
        diag.insert("has_scrapecreators".to_string(), json!(!config_str(config, "SCRAPECREATORS_API_KEY").is_empty()));
        diag.insert("has_github".to_string(), json!(!config_str(config, "GITHUB_TOKEN").is_empty() || which("gh")));
        diag.insert("brightdata_installed".to_string(), json!(brightdata_installed));
        diag.insert("brightdata_authenticated".to_string(), json!(brightdata_authenticated));
        let available = self::available_sources(config, requested.as_ref(), Some(x_pending), safe, x_envelope, false);
        diag.insert("available_sources".to_string(), json!(available));
        diag.insert("safe".to_string(), json!(safe));
        diag.insert("config_source".to_string(), json!(config.get("_CONFIG_SOURCE").cloned().unwrap_or(Value::Null)));
        diag.insert("ignored_project_config".to_string(), config.get("_IGNORED_PROJECT_CONFIG").cloned().unwrap_or(Value::Null));
        diag.insert("ignored_project_config_keys".to_string(), json!(ignored_project_keys));
        diag.insert("ignored_endpoint_overrides".to_string(), json!(ignored_endpoint_overrides));
        diag.insert("browser_cookies".to_string(), json!({
            "mode": browser_mode,
            "browsers": browser_browsers,
            "reads_values": if safe { false } else { browser_mode == "read" }
        }));
        diag.insert("external_commands".to_string(), external_commands);
        diag.insert("credential_destinations".to_string(), json!({"global_env": std::env::var("HOME").ok().map(|h| format!("{h}/.config/last30days/.env"))}));
        diag.insert("local_writes".to_string(), Value::Array(local_writes));
        let diag_value = Value::Object(diag);
        let mut result = diag_value.clone();
        if let Some(map) = result.as_object_mut() {
            map.insert(
                "permission_preflight".to_string(),
                permission_preflight::build(config, &diag_value, None, None),
            );
        }
        result
    }

    fn compact_similarity(a: &str, b: &str) -> f64 {
        if a.trim().is_empty() || b.trim().is_empty() {
            return 0.0;
        }
        let ta = tokenize(a);
        let tb = tokenize(b);
        if ta.is_empty() || tb.is_empty() {
            return if a.eq_ignore_ascii_case(b) { 1.0 } else { 0.0 };
        }
        let overlap = ta.intersection(&tb).count() as f64;
        (2.0 * overlap) / ((ta.len() + tb.len()) as f64)
    }

    fn candidate_is_duplicate(candidate: &Candidate, kept: &[Candidate]) -> bool {
        if kept.iter().any(|existing| existing.candidate_id == candidate.candidate_id) {
            return true;
        }
        if !candidate.url.is_empty()
            && kept.iter().any(|existing| !existing.url.is_empty() && existing.url == candidate.url)
        {
            return true;
        }
        let text = format!("{} {}", candidate.title, candidate.snippet).trim().to_string();
        !text.is_empty()
            && kept.iter().any(|existing| {
                let existing_text = format!("{} {}", existing.title, existing.snippet).trim().to_string();
                compact_similarity(&text, &existing_text) >= 0.7
            })
    }

    pub fn merge_drill_report(
        report: &Report,
        drill_report: &Report,
        matched_clusters: &[Cluster],
        target: &str,
    ) -> Report {
        let mut merged = report.clone();
        let selected_cluster_ids: HashSet<String> = matched_clusters
            .iter()
            .map(|cluster| cluster.cluster_id.clone())
            .collect();
        let selected_candidate_ids: HashSet<String> = matched_clusters
            .iter()
            .flat_map(|cluster| cluster.candidate_ids.iter().cloned())
            .collect();
        let original_candidates: HashMap<String, Candidate> = merged
            .ranked_candidates
            .iter()
            .map(|c| (c.candidate_id.clone(), c.clone()))
            .collect();
        let mut unrelated_candidates: Vec<Candidate> = merged
            .ranked_candidates
            .iter()
            .filter(|c| !selected_candidate_ids.contains(&c.candidate_id))
            .cloned()
            .collect();
        let mut original_summary = String::new();
        for cluster in matched_clusters {
            for candidate_id in &cluster.representative_ids {
                if let Some(candidate) = original_candidates.get(candidate_id) {
                    let summary = if !candidate.snippet.is_empty() {
                        candidate.snippet.clone()
                    } else if let Some(explanation) = &candidate.explanation {
                        explanation.clone()
                    } else {
                        candidate.title.clone()
                    };
                    if !summary.is_empty() {
                        original_summary = summary;
                        break;
                    }
                }
            }
            if !original_summary.is_empty() {
                break;
            }
        }
        let unrelated_indexes: HashMap<String, usize> = unrelated_candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (candidate.candidate_id.clone(), index))
            .collect();
        let mut focused_candidates: Vec<Candidate> = Vec::new();
        let mut candidates_to_add: Vec<Candidate> = drill_report.ranked_candidates.clone();
        for candidate in &merged.ranked_candidates {
            if selected_candidate_ids.contains(&candidate.candidate_id) {
                candidates_to_add.push(candidate.clone());
            }
        }
        for mut candidate in candidates_to_add {
            if let Some(index) = unrelated_indexes.get(&candidate.candidate_id).copied() {
                candidate.cluster_id = unrelated_candidates[index].cluster_id.clone();
                if index < unrelated_candidates.len() {
                    unrelated_candidates[index] = candidate;
                }
                continue;
            }
            if !candidate_is_duplicate(&candidate, &focused_candidates) {
                focused_candidates.push(candidate);
            }
        }
        let Some(primary_cluster) = matched_clusters.first() else {
            return merged;
        };
        for candidate in &mut focused_candidates {
            candidate.cluster_id = Some(primary_cluster.cluster_id.clone());
        }
        let focused_ids: Vec<String> = focused_candidates.iter().map(|c| c.candidate_id.clone()).collect();
        let mut focused_sources: Vec<String> = focused_candidates
            .iter()
            .flat_map(candidate_sources)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        focused_sources.sort();
        let replacement_cluster = Cluster {
            cluster_id: primary_cluster.cluster_id.clone(),
            title: primary_cluster.title.clone(),
            candidate_ids: focused_ids.clone(),
            representative_ids: focused_ids.iter().take(3).cloned().collect(),
            sources: focused_sources.clone(),
            score: focused_candidates
                .iter()
                .map(|c| c.final_score)
                .fold(0.0_f64, f64::max),
            uncertainty: if focused_sources.len() == 1 {
                Some("single-source".to_string())
            } else {
                None
            },
        };
        let first_selected_index = merged
            .clusters
            .iter()
            .position(|cluster| selected_cluster_ids.contains(&cluster.cluster_id))
            .unwrap_or(0);
        let mut remaining_clusters: Vec<Cluster> = merged
            .clusters
            .iter()
            .filter(|cluster| !selected_cluster_ids.contains(&cluster.cluster_id))
            .cloned()
            .collect();
        let insert_at = first_selected_index.min(remaining_clusters.len());
        remaining_clusters.insert(insert_at, replacement_cluster);
        merged.clusters = remaining_clusters;
        let mut all_ranked = focused_candidates.clone();
        all_ranked.extend(unrelated_candidates.clone());
        merged.ranked_candidates = all_ranked;
        let mut all_sources: HashSet<String> = merged.items_by_source.keys().cloned().collect();
        all_sources.extend(drill_report.items_by_source.keys().cloned());
        let mut sorted_sources: Vec<String> = all_sources.into_iter().collect();
        sorted_sources.sort();
        let mut merged_items: BTreeMap<String, Vec<SourceItem>> = BTreeMap::new();
        let mut new_item_count = 0usize;
        for source in sorted_sources {
            let old_items = merged.items_by_source.get(&source).cloned().unwrap_or_default();
            let new_items = drill_report.items_by_source.get(&source).cloned().unwrap_or_default();
            let new_urls: HashSet<String> = new_items
                .iter()
                .filter(|item| !item.url.is_empty())
                .map(|item| item.url.clone())
                .collect();
            let kept_old: Vec<SourceItem> = old_items
                .iter()
                .filter(|item| item.url.is_empty() || !new_urls.contains(&item.url))
                .cloned()
                .collect();
            let mut combined: Vec<SourceItem> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            for item in new_items.iter().chain(kept_old.iter()) {
                let key = if item.url.is_empty() { item.item_id.clone() } else { item.url.clone() };
                if seen.insert(key) {
                    combined.push(item.clone());
                }
            }
            let old_unique_count = {
                let mut seen_old = HashSet::new();
                old_items
                    .iter()
                    .filter(|item| {
                        let key = if item.url.is_empty() { item.item_id.clone() } else { item.url.clone() };
                        seen_old.insert(key)
                    })
                    .count()
            };
            new_item_count += combined.len().saturating_sub(old_unique_count);
            merged_items.insert(source, combined);
        }
        merged.items_by_source = merged_items;
        merged.generated_at = drill_report.generated_at.clone();
        merged.query_plan = drill_report.query_plan.clone();
        merged.range_from = drill_report.range_from.clone();
        merged.range_to = drill_report.range_to.clone();
        let attempted_sources: HashSet<String> = drill_report
            .source_status
            .iter()
            .filter(|(_, outcome)| outcome.attempted || outcome.state == "skipped-unconfigured")
            .map(|(source, _)| source.clone())
            .collect();
        for source in attempted_sources {
            if let Some(error) = drill_report.errors_by_source.get(&source) {
                merged.errors_by_source.insert(source.clone(), error.clone());
            } else {
                merged.errors_by_source.remove(&source);
            }
            if let Some(outcome) = drill_report.source_status.get(&source) {
                merged.source_status.insert(source.clone(), outcome.clone());
            }
        }
        merged.source_status = finalize_source_status(&merged.source_status, &merged.items_by_source);
        let degraded_by_source: BTreeMap<String, String> = merged
            .source_status
            .iter()
            .filter(|(_, outcome)| outcome.state == "partial")
            .map(|(source, outcome)| {
                (
                    source.clone(),
                    outcome.detail.clone().unwrap_or_else(|| "partial results".to_string()),
                )
            })
            .collect();
        merged.warnings = warnings(
            &merged.items_by_source,
            &merged.ranked_candidates,
            &merged.errors_by_source,
            Some(&degraded_by_source),
        );
        for (key, value) in &drill_report.artifacts {
            merged.artifacts.insert(key.clone(), value.clone());
        }
        let mut history = array_from(merged.artifacts.get("drill_history"));
        history.push(json!({
            "target": target,
            "clusters": matched_clusters.iter().map(|c| c.title.clone()).collect::<Vec<_>>(),
            "new_items": new_item_count,
            "generated_at": drill_report.generated_at
        }));
        merged.artifacts.insert("drill_history".to_string(), Value::Array(history));
        merged.artifacts.insert(
            "drill_context".to_string(),
            json!({
                "target": target,
                "cluster_titles": matched_clusters.iter().map(|c| c.title.clone()).collect::<Vec<_>>(),
                "original_summary": original_summary,
                "new_items": new_item_count,
                "sources": focused_sources
            }),
        );
        merged.drill_of = Some(primary_cluster.title.clone());
        merged
    }

    pub fn warnings(
        items_by_source: &BTreeMap<String, Vec<SourceItem>>,
        candidates: &[Candidate],
        errors_by_source: &BTreeMap<String, String>,
        degraded_by_source: Option<&BTreeMap<String, String>>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        if candidates.is_empty() {
            out.push("No candidates survived retrieval and ranking.".to_string());
        }
        if candidates.len() < 5 {
            out.push("Evidence is thin for this topic.".to_string());
        }
        let top_sources: HashSet<String> = candidates
            .iter()
            .take(5)
            .flat_map(candidate_sources)
            .collect();
        if top_sources.len() <= 1 && candidates.len() >= 3 {
            out.push("Top evidence is highly concentrated in one source.".to_string());
        }
        if !errors_by_source.is_empty() {
            let mut names: Vec<String> = errors_by_source.keys().cloned().collect();
            names.sort();
            out.push(format!("Some sources failed: {}", names.join(", ")));
        }
        if let Some(degraded) = degraded_by_source {
            if !degraded.is_empty() {
                let mut names: Vec<String> = degraded.keys().cloned().collect();
                names.sort();
                out.push(format!(
                    "Some sources returned partial results (degraded): {}",
                    names.join(", ")
                ));
            }
        }
        if items_by_source.is_empty() {
            out.push("No source returned usable items.".to_string());
        }
        out
    }

    fn mentions_status(msg: &str, code_pattern: &str, phrases: &[&str]) -> bool {
        if msg.is_empty() {
            return false;
        }
        let prefix = r"\b(?:https?(?:/\d(?:\.\d)?)?(?:\s+error)?|status(?:[\s_]*code)?|code)\s*[:=#]?\s*";
        let code = format!("(?:{code_pattern})(?!\\d)");
        if let Ok(re) = Regex::new(&format!("(?i){prefix}{code}")) {
            if re.is_match(msg) {
                return true;
            }
        }
        let lowered = msg.to_ascii_lowercase();
        if phrases.iter().any(|phrase| lowered.contains(phrase)) {
            if let Ok(re) = Regex::new(&format!("(?<!\\d){code}")) {
                return re.is_match(msg);
            }
        }
        false
    }

    pub fn is_rate_limit_error_status(status_code: Option<u16>, message: &str) -> bool {
        status_code == Some(429)
            || mentions_status(
                message,
                "429",
                &["rate limit", "rate-limit", "ratelimit", "too many requests"],
            )
    }

    pub fn classify_source_failure(message: &str, status_code: Option<u16>, outcome_state: Option<&str>) -> (String, bool) {
        let lowered = message.to_ascii_lowercase();
        if ["not configured", "no api key", "not installed"]
            .iter()
            .any(|marker| lowered.contains(marker))
        {
            return ("skipped-unconfigured".to_string(), false);
        }
        if [
            "cookie expired", "expired cookie", "login required", "not logged in",
            "grok session expired", "session expired or was revoked", "invalid_grant",
            "not signed in",
        ]
        .iter()
        .any(|marker| lowered.contains(marker))
        {
            return ("auth-failed".to_string(), true);
        }
        let state = outcome_state
            .map(str::to_string)
            .unwrap_or_else(|| classify_failure(status_code, message));
        (state, true)
    }

    pub fn outcome_artifact(state: &str, detail: &str, attempted: bool) -> Value {
        json!({"_source_outcome": {"state": state, "detail": detail, "attempted": attempted}})
    }

    pub fn result_outcome_artifact(source: &str, result: &Value) -> Value {
        let error = get_str(result, "error");
        if error.is_empty() {
            return json!({});
        }
        let (state, attempted) = match source {
            "reddit" => (super::reddit::classify_run_failure(&error), true),
            "youtube" => {
                let state = classify_failure(None, &error);
                let attempted = state != "skipped-unconfigured";
                (state, attempted)
            }
            "truthsocial" if error == "Truth Social token expired" => ("auth-failed".to_string(), true),
            "bluesky" if error.to_ascii_lowercase().contains("network-level block") => ("unreachable".to_string(), true),
            _ => classify_source_failure(&error, None, None),
        };
        outcome_artifact(&state, &error, attempted)
    }

    pub fn legacy_artifact_outcome(source: &str, artifact: &Value) -> Option<Value> {
        if !artifact.is_object() {
            return None;
        }
        if let Some(explicit) = artifact.get("_source_outcome") {
            if explicit.is_object() {
                return Some(explicit.clone());
            }
        }
        if source == "perplexity" {
            let mut candidates: Vec<(Option<&str>, &Value)> = vec![(None, artifact)];
            if get_str(artifact, "mode") == "both" {
                for leg in ["search", "agent"] {
                    if let Some(value) = artifact.get(leg) {
                        if value.is_object() {
                            candidates.push((Some(leg), value));
                        }
                    }
                }
            }
            let mut outcomes: Vec<Value> = Vec::new();
            for (leg, candidate) in candidates {
                let error = get_str(candidate, "error");
                if error.is_empty() {
                    continue;
                }
                let mut detail = {
                    let mut d = get_str(candidate, "backgroundErrorMessage");
                    if d.is_empty() { d = get_str(candidate, "backgroundPollError"); }
                    if d.is_empty() { d = get_str(candidate, "agentErrorMessage"); }
                    if d.is_empty() { d = get_str(candidate, "asyncErrorMessage"); }
                    if d.is_empty() { d = get_str(candidate, "message"); }
                    if d.is_empty() { d = error.clone(); }
                    d
                };
                if let Some(leg) = leg {
                    detail = format!("{leg} leg: {detail}");
                }
                let status_code = candidate
                    .get("statusCode")
                    .and_then(Value::as_u64)
                    .map(|v| v as u16)
                    .or_else(|| candidate.get("backgroundPollStatusCode").and_then(Value::as_u64).map(|v| v as u16));
                let state = if error.eq_ignore_ascii_case("timeout") {
                    "timeout".to_string()
                } else {
                    classify_failure(status_code, &format!("{error}: {detail}"))
                };
                if let Some(map) = outcome_artifact(&state, &detail, true).get("_source_outcome").cloned() {
                    outcomes.push(map);
                }
            }
            if !outcomes.is_empty() {
                let specificity = |state: &str| match state {
                    "auth-failed" => 0,
                    "payment-required" => 1,
                    "rate-limited" => 2,
                    "schema-drift" => 3,
                    "timeout" => 4,
                    "unreachable" => 5,
                    "error" => 6,
                    _ => 9,
                };
                outcomes.sort_by_key(|outcome| specificity(&get_str(outcome, "state")));
                return outcomes.into_iter().next();
            }
        }
        if source == "grounding" && get_str(artifact, "reason") == "keyless-search-unavailable" {
            return Some(outcome_artifact("unreachable", "Keyless web search unavailable", true).get("_source_outcome").cloned().unwrap_or(Value::Null));
        }
        None
    }

    pub fn summarize_lane_failures(failures: &[Value], _source: &str) -> String {
        let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
        for failure in failures {
            let state = get_str(failure, "outcome_state");
            let code = failure
                .get("status_code")
                .and_then(Value::as_u64)
                .map(|v| v.to_string())
                .unwrap_or_default();
            *counts.entry((if state.is_empty() { "error".to_string() } else { state }, code)).or_insert(0) += 1;
        }
        let mut entries: Vec<((String, String), usize)> = counts.into_iter().collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1));
        entries
            .into_iter()
            .map(|((state, code), n)| {
                let noun = if n == 1 { "sub-request" } else { "sub-requests" };
                let label = match state.as_str() {
                    "rate-limited" => "rate-limited",
                    "auth-failed" => "blocked",
                    "payment-required" => "out of credits",
                    "timeout" => "timed out",
                    "unreachable" => "unreachable",
                    "schema-drift" => "returned an unexpected shape",
                    _ => "failed",
                };
                let suffix = if code.is_empty() { String::new() } else { format!(" (HTTP {code})") };
                format!("{n} {noun} {label}{suffix}")
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn resolve_stream_outcome(source: &str, artifact: &Value, failures: &[Value]) -> Option<Value> {
        let artifact_outcome = legacy_artifact_outcome(source, artifact);
        if failures.is_empty() {
            return artifact_outcome;
        }
        let specificity = |state: &str| match state {
            "auth-failed" => 0,
            "payment-required" => 1,
            "rate-limited" => 2,
            "schema-drift" => 3,
            "timeout" => 4,
            "unreachable" => 5,
            "error" => 6,
            _ => 9,
        };
        let failure = failures
            .iter()
            .min_by_key(|f| specificity(&get_str(f, "outcome_state")))?;
        let failure_state = get_str(failure, "outcome_state");
        let captured = outcome_artifact(
            if failure_state.is_empty() { "error" } else { &failure_state },
            &get_str(failure, "message"),
            true,
        )
        .get("_source_outcome")
        .cloned();
        match artifact_outcome {
            None => captured,
            Some(outcome) => {
                if get_str(&outcome, "state") == "error" && failure_state != "error" {
                    captured
                } else {
                    Some(outcome)
                }
            }
        }
    }

    pub fn finalize_source_status(
        outcomes: &BTreeMap<String, SourceOutcome>,
        items_by_source: &BTreeMap<String, Vec<SourceItem>>,
    ) -> BTreeMap<String, SourceOutcome> {
        let mut finalized = BTreeMap::new();
        for (source, outcome) in outcomes {
            let count = items_by_source.get(source).map(|items| items.len()).unwrap_or(0) as i64;
            let mut state = outcome.state.clone();
            let mut detail = outcome.detail.clone();
            let mut fix_hint = outcome.fix_hint.clone();
            if state == "no-results" && count > 0 {
                state = "ok".to_string();
                detail = None;
                fix_hint = None;
            } else if state == "ok" && count == 0 {
                state = outcome
                    .lane_failure_state
                    .clone()
                    .unwrap_or_else(|| "no-results".to_string());
            } else if state == "partial" && count == 0 {
                state = classify_failure(None, detail.as_deref().unwrap_or(""));
            }
            finalized.insert(
                source.clone(),
                SourceOutcome {
                    source: source.clone(),
                    state,
                    items_returned: count,
                    attempted: outcome.attempted,
                    detail,
                    at: outcome.at.clone(),
                    lane_failure_state: outcome.lane_failure_state.clone(),
                    fix_hint,
                },
            );
        }
        finalized
    }

    fn is_transient_error_status(status_code: Option<u16>, message: &str) -> bool {
        if let Some(code) = status_code {
            if (500..600).contains(&code) {
                return true;
            }
        }
        mentions_status(
            message,
            r"5\d\d",
            &["internal server error", "bad gateway", "service unavailable", "gateway timeout", "server error"],
        )
    }

    pub fn topic_handle_mentions(topic: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        if let Ok(re) = Regex::new(r"@([A-Za-z0-9_]{1,15})") {
            for caps in re.captures_iter(topic) {
                if let Some(m) = caps.get(1) {
                    out.insert(m.as_str().to_ascii_lowercase());
                }
            }
        }
        out
    }

    pub fn topic_first_party_candidates(topic: &str) -> HashSet<String> {
        let mut tokens = topic_handle_mentions(topic);
        if let Ok(re) = Regex::new(r"[A-Za-z0-9_]{3,15}") {
            for m in re.find_iter(topic) {
                let lowered = m.as_str().to_ascii_lowercase();
                if !stopwords().contains(lowered.as_str()) {
                    tokens.insert(lowered);
                }
            }
        }
        tokens
    }

    pub fn name_lane_subject(topic: &str) -> String {
        let compounds = super::query::extract_compound_terms(topic);
        let title_re = Regex::new(r"^(?:[A-Z][a-z]+\s+){1,}[A-Z][a-z]+$").ok();
        if let Some(term) = compounds
            .iter()
            .find(|term| title_re.as_ref().map(|re| re.is_match(term)).unwrap_or(false))
        {
            return term.clone();
        }
        if let Some(term) = compounds.first() {
            return term.clone();
        }
        topic.trim().to_string()
    }

    pub fn normalize_score_dedupe(
        source: &str,
        raw_items: &[Value],
        from_date: &str,
        to_date: &str,
        freshness_mode: &str,
        ranking_query: &str,
        _first_party_handles: Option<&HashSet<String>>,
        _defer_relevance_prune: bool,
    ) -> Vec<SourceItem> {
        let mut normalized = match super::normalize::normalize_source_items(
            source,
            raw_items,
            from_date,
            to_date,
            freshness_mode,
        ) {
            Ok(items) => items,
            Err(_) => Vec::new(),
        };
        let prepared = PreparedQuery::new(ranking_query);
        let to_days = parse_ymd_days(to_date).unwrap_or_else(today_days);
        for item in &mut normalized {
            let text = format!("{} {}", item.title, item.body);
            item.local_relevance = Some(token_overlap_relevance_prepared(&prepared, &text, &[]));
            item.freshness = item
                .published_at
                .as_deref()
                .and_then(parse_ymd_days)
                .map(|d| (to_days - d).max(0));
            item.local_rank_score = Some(item.local_relevance.unwrap_or(0.0));
        }
        let mut seen = HashSet::new();
        normalized.retain(|item| {
            let key = if item.url.is_empty() { item.item_id.clone() } else { item.url.clone() };
            seen.insert(key)
        });
        for item in &mut normalized {
            if item.snippet.trim().is_empty() {
                item.snippet = utf8_slice(&item.body, 300);
            }
        }
        normalized
    }

    pub fn finalize_items_by_source(
        items_by_source_raw: &BTreeMap<String, Vec<SourceItem>>,
        topic: &str,
        _config: Option<&Value>,
        _depth: &str,
        _mock: bool,
        _elapsed: f64,
    ) -> BTreeMap<String, Vec<SourceItem>> {
        let mut finalized = BTreeMap::new();
        for (source, items) in items_by_source_raw {
            let mut items = items.clone();
            items.sort_by(|a, b| {
                b.local_rank_score
                    .unwrap_or(0.0)
                    .partial_cmp(&a.local_rank_score.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut seen = HashSet::new();
            items.retain(|item| {
                let key = if item.url.is_empty() { item.item_id.clone() } else { item.url.clone() };
                seen.insert(key)
            });
            if source == "polymarket" && !topic.is_empty() {
                items = polymarket::filter_source_items_against_topic(topic, &items);
            }
            finalized.insert(source.clone(), items);
        }
        finalized
    }

    pub fn apply_hiring_signal_gate(
        bundle: &mut RetrievalBundle,
        explicit: bool,
        _topic: &str,
    ) -> Option<Value> {
        let jobs_items = bundle.items_by_source.get("jobs").cloned().unwrap_or_default();
        if jobs_items.is_empty() {
            if explicit {
                return Some(json!({"include": true, "signals": []}));
            }
            return None;
        }
        let summary = json!({"include": explicit || jobs_items.len() >= 2, "job_count": jobs_items.len(), "signals": []});
        if !explicit && !get_bool(&summary, "include") {
            bundle.items_by_source.remove("jobs");
            bundle.items_by_source_and_query.retain(|(_, source), _| source != "jobs");
        }
        Some(summary)
    }

    pub fn ensure_jobs_in_plan(plan: &mut QueryPlan, available: &[String], explicit: bool, topic: &str) {
        if !available.iter().any(|s| s == "jobs") {
            return;
        }
        if !(explicit || company_topic_likely(topic)) {
            return;
        }
        plan.source_weights.entry("jobs".to_string()).or_insert(1.0);
        for sq in &mut plan.subqueries {
            if !sq.sources.contains(&"jobs".to_string()) {
                sq.sources.push("jobs".to_string());
            }
        }
    }

    pub fn ensure_perplexity_in_plan(plan: &mut QueryPlan, topic: &str, available: &[String], force: bool) {
        if !available.iter().any(|s| s == "perplexity") {
            return;
        }
        let planned = plan.subqueries.iter().any(|sq| sq.sources.contains(&"perplexity".to_string()));
        if !force && !planned {
            return;
        }
        let mut retained = Vec::new();
        for sq in &plan.subqueries {
            let mut sq = sq.clone();
            sq.sources.retain(|s| s != "perplexity");
            if !sq.sources.is_empty() {
                retained.push(sq);
            }
        }
        retained.push(SubQuery {
            label: if force { "deep-research" } else { "perplexity-whole-topic" }.to_string(),
            search_query: topic.to_string(),
            ranking_query: format!("What current source-grounded evidence matters for {topic}?"),
            sources: vec!["perplexity".to_string()],
            weight: 1.0,
        });
        plan.subqueries = planner::_normalize_subquery_weights(retained);
        plan.source_weights.entry("perplexity".to_string()).or_insert(1.0);
        plan.source_weights = planner::_normalize_weights(plan.source_weights.clone());
    }

    pub fn company_topic_likely(topic: &str) -> bool {
        let text = topic.trim();
        if text.is_empty() {
            return false;
        }
        let lower = text.to_ascii_lowercase();
        if text.contains('?') || text.split_whitespace().count() > 4 {
            return false;
        }
        let generic = ["how", "what", "why", "best", "top", "tutorial", "guide", "prompts", "news", "latest", "ideas", "examples"];
        if lower.split_whitespace().any(|word| generic.contains(&word)) {
            return false;
        }
        let known = [
            "apple", "uber", "google", "microsoft", "amazon", "meta", "netflix", "openai",
            "anthropic", "qualtrics", "stripe", "brex",
        ];
        if lower.contains(" vs ") || lower.contains(" versus ") {
            let parts = if let Ok(re) = Regex::new(r"(?i)\s+(?:vs|versus)\s+") {
                re.splitn(text, 2).map(str::to_string).collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            if parts.len() != 2 {
                return false;
            }
            let known_set: HashSet<&str> = known.into_iter().collect();
            return comparison_side_company_like(&parts[0], &known_set)
                || comparison_side_company_like(&parts[1], &known_set);
        }
        text.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
            || known.contains(&lower.as_str())
    }

    fn comparison_side_company_like(side: &str, known: &HashSet<&str>) -> bool {
        let token_raw = side
            .trim()
            .split_whitespace()
            .next()
            .unwrap_or("");
        let token: String = token_raw
            .chars()
            .filter(|c| c.is_alphanumeric() || ".+#-".contains(*c))
            .collect();
        if token.is_empty() {
            return false;
        }
        let lower = token.to_ascii_lowercase();
        let common = [
            "python", "ruby", "javascript", "typescript", "java", "go", "golang", "rust",
            "php", "swift", "kotlin", "scala", "clojure", "elixir", "react", "vue", "angular",
            "svelte", "node", "django", "rails", "postgres", "mysql", "redis", "kubernetes",
            "docker",
        ];
        if common.contains(&lower.as_str()) {
            return false;
        }
        token.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
            || known.contains(lower.as_str())
    }

    pub fn mock_stream_results(source: &str, subquery: &SubQuery) -> (Vec<Value>, Value) {
        let slug = {
            let re = Regex::new(r"[^a-z0-9]+").ok();
            let value = match re {
                Some(re) => re.replace_all(&subquery.search_query.to_ascii_lowercase(), "-").trim_matches('-').to_string(),
                None => subquery.search_query.to_ascii_lowercase().replace(' ', "-"),
            };
            if value.is_empty() { "topic".to_string() } else { value }
        };
        let d5 = get_date_range(5, None).0;
        let d2 = get_date_range(2, None).0;
        let d7 = get_date_range(7, None).0;
        let d3 = get_date_range(8, None).0;
        let d20 = get_date_range(20, None).0;
        let d1 = get_date_range(1, None).0;
        let query = &subquery.search_query;
        let payload: Vec<Value> = match source {
            "reddit" => vec![json!({
                "id": "R1",
                "title": format!("{query} discussion thread"),
                "url": format!("https://reddit.com/r/example/comments/{slug}-1"),
                "subreddit": "example",
                "date": d5,
                "engagement": {"score": 120, "num_comments": 48, "upvote_ratio": 0.91},
                "selftext": format!("Community discussion about {query}."),
                "top_comments": [{"excerpt": format!("Strong firsthand feedback from {query} users.")}],
                "relevance": 0.82,
                "why_relevant": "Mock Reddit result"
            })],
            "x" => vec![json!({
                "id": "X1",
                "text": format!("People on X are discussing {query} right now."),
                "url": format!("https://x.com/example/status/{slug}-1"),
                "author_handle": "example",
                "date": d2,
                "engagement": {"likes": 200, "reposts": 35, "replies": 18, "quotes": 4},
                "relevance": 0.79,
                "why_relevant": "Mock X result"
            })],
            "grounding" => vec![json!({
                "id": "WB1",
                "title": format!("{query} article"),
                "url": format!("https://example.com/article/{slug}"),
                "source_domain": "example.com",
                "snippet": format!("Recent web reporting about {query}."),
                "date": d7,
                "relevance": 0.88,
                "why_relevant": "Brave web search"
            })],
            "digg" => vec![
                json!({
                    "id": "mock1abc",
                    "title": format!("Digg cluster about {query}"),
                    "url": format!("https://di.gg/ai/mock1abc-{slug}"),
                    "tldr": format!("Curated cluster summarizing recent {query} discussion across the AI 1000."),
                    "author": "",
                    "date": d3,
                    "engagement": {"postCount": 8, "uniqueAuthors": 5, "rank": 2, "rank_score": 49.0},
                    "first_post_age": "3d",
                    "posts": [{"username": "exampledev", "display_name": "Example Dev", "category": "Engineer", "rank": 142, "body": format!("Quote from the AI 1000 about {query}."), "post_type": "tweet", "x_url": "https://x.com/exampledev/status/1", "posted_at": d5}],
                    "relevance": 0.84,
                    "why_relevant": "Mock Digg cluster"
                }),
                json!({
                    "id": "mock2def",
                    "title": format!("Second Digg cluster on {query}"),
                    "url": format!("https://di.gg/ai/mock2def-{slug}"),
                    "tldr": format!("Another angle on {query}."),
                    "author": "",
                    "date": d3,
                    "engagement": {"postCount": 3, "uniqueAuthors": 2, "rank": 18, "rank_score": 33.0},
                    "first_post_age": "8d",
                    "posts": [],
                    "relevance": 0.71,
                    "why_relevant": "Mock Digg cluster"
                })
            ],
            "arxiv" => vec![json!({
                "id": format!("http://arxiv.org/abs/2606.00001v1-{slug}"),
                "title": format!("A Survey of {query}"),
                "url": format!("https://arxiv.org/abs/2606.00001v1-{slug}"),
                "summary": format!("We present a comprehensive study of {query} and its recent advances."),
                "author": "Ada Lovelace et al.",
                "authors": ["Ada Lovelace", "Alan Turing"],
                "date": d20,
                "engagement": {},
                "relevance": 0.86,
                "why_relevant": "Mock arXiv paper"
            })],
            "techmeme" => vec![json!({
                "id": format!("https://www.techmeme.com/260627/p1-{slug}"),
                "title": format!("Major development in {query} reshapes the industry"),
                "url": format!("https://www.techmeme.com/260627/p1-{slug}"),
                "source_name": "techcrunch.com",
                "date": d1,
                "engagement": {},
                "relevance": 0.83,
                "why_relevant": "Mock Techmeme headline"
            })],
            "dripstack" => vec![json!({
                "id": "DS1",
                "title": format!("Deep dive: {query} from a paid newsletter"),
                "url": format!("https://newsletter.example.com/deep-dive-{slug}"),
                "author": "newsletter.example.com",
                "date": d3,
                "engagement": {},
                "relevance": 0.85,
                "why_relevant": "Mock DripStack newsletter result",
                "snippet": format!("Professional analyst coverage of {query}."),
                "metadata": {"publication_slug": "newsletter.example.com", "post_slug": "deep-dive", "relevance_score": 85, "match_confidence": "strong"}
            })],
            "trustpilot" => vec![json!({
                "id": "example.com",
                "title": format!("{query}: TrustScore 3.4"),
                "url": format!("https://www.trustpilot.com/review/{slug}.example.com"),
                "summary": format!("Across recent reviews, customers were split on {query}: some praised support, others cited delays."),
                "name": query,
                "trustScore": 3.4,
                "reviewCount": 128,
                "date": d1,
                "engagement": {"reviews": 128, "trustScore": 3.4},
                "relevance": 0.8,
                "why_relevant": "Mock Trustpilot sentiment"
            })],
            "jobs" => vec![
                json!({
                    "id": "J1",
                    "title": "Founding Enterprise Solutions Engineer",
                    "url": format!("https://boards.greenhouse.io/example/jobs/{slug}-1"),
                    "description": format!("Work with enterprise customers on SSO, SOC 2, security, and procurement workflows for {query}."),
                    "department": "Sales",
                    "location": "San Francisco, CA",
                    "date": d5,
                    "provider": "mock",
                    "relevance": 0.8,
                    "why_relevant": "Mock public job posting"
                }),
                json!({
                    "id": "J2",
                    "title": "Security Platform Engineer",
                    "url": format!("https://boards.greenhouse.io/example/jobs/{slug}-2"),
                    "description": "Build enterprise security, audit, and admin workflows.",
                    "department": "Engineering",
                    "location": "Remote",
                    "date": d3,
                    "provider": "mock",
                    "relevance": 0.78,
                    "why_relevant": "Mock public job posting"
                })
            ],
            _ => Vec::new(),
        };
        let artifact = if source == "grounding" {
            json!({
                "label": subquery.label,
                "mock": true,
                "webSearchQueries": [subquery.search_query],
                "resultCount": 1
            })
        } else {
            json!({})
        };
        (payload, artifact)
    }

    pub fn retrieve_stream_impl(
        topic: &str,
        subquery: &SubQuery,
        source: &str,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        raw_topic: &str,
        subreddits: Option<&Vec<String>>,
        _tiktok_hashtags: Option<&Vec<String>>,
        _tiktok_creators: Option<&Vec<String>>,
        _ig_creators: Option<&Vec<String>>,
    ) -> Result<(Vec<Value>, Value), SourceRunError> {
        if research_stopped(config) {
            return Ok((
                Vec::new(),
                outcome_artifact("timeout", "research cancelled or timed out", false),
            ));
        }
        let (from_date, to_date) = date_range;
        if mock {
            return Ok(mock_stream_results(source, subquery));
        }
        match source {
            "grounding" => Ok((Vec::new(), json!({"label": subquery.label, "error": "grounding adapter not ported in group20"}))),
            "jobs" | "github" | "youtube" | "tiktok" | "instagram" | "linkedin"
            | "hackernews" | "stocktwits" | "dripstack" | "digg" | "arxiv" | "techmeme"
            | "trustpilot" | "amazon" | "meta_ads" | "bluesky" | "threads" | "telegram"
            | "truthsocial" | "xiaohongshu" | "corpus" => {
                let _ = topic;
                let _ = raw_topic;
                Ok((Vec::new(), json!({"_source_outcome": {"state": "skipped-unconfigured", "detail": format!("{source} adapter is outside group20"), "attempted": false}})))
            }
            "reddit" => {
                let reddit_query = if raw_topic.is_empty() { subquery.search_query.as_str() } else { raw_topic };
                let sc_token = config_str(config, "SCRAPECREATORS_API_KEY");
                if !sc_token.is_empty() {
                    let result = super::reddit::search_and_enrich_memo(
                        reddit_query,
                        from_date,
                        to_date,
                        depth,
                        Some(sc_token.as_str()),
                        subreddits,
                    );
                    let items = super::reddit::parse_reddit_response(&result);
                    if !items.is_empty() {
                        return Ok((items, result_outcome_artifact("reddit", &result)));
                    }
                }
                let dedicated = config.get("_dedicated_subreddits").and_then(|v| {
                    let list = string_list(Some(v));
                    if list.is_empty() { None } else { Some(list) }
                });
                let items = super::reddit_keyless::search_and_enrich(
                    reddit_query,
                    from_date,
                    to_date,
                    depth,
                    subreddits,
                    dedicated.as_ref(),
                );
                Ok((items, json!({})))
            }
            "x" => {
                if x_host_lane_declared(config) {
                    Ok((Vec::new(), outcome_artifact("error", "[X] Connector posts were not passed", false)))
                } else {
                    Ok((Vec::new(), json!({"_source_outcome": {"state": "skipped-unconfigured", "detail": "No X backend is available (not configured).", "attempted": false}})))
                }
            }
            "polymarket" => {
                let result = polymarket::search_polymarket(
                    &subquery.search_query,
                    from_date,
                    to_date,
                    depth,
                );
                let relevance_topic = if raw_topic.is_empty() { subquery.search_query.as_str() } else { raw_topic };
                let items = polymarket::parse_polymarket_response(&result, relevance_topic, false, false);
                Ok((items, result_outcome_artifact("polymarket", &result)))
            }
            "pinterest" => {
                let token = config_str(config, "SCRAPECREATORS_API_KEY");
                let result = super::pinterest::search_pinterest(
                    &subquery.search_query,
                    from_date,
                    to_date,
                    depth,
                    if token.is_empty() { None } else { Some(token.as_str()) },
                );
                let items = super::pinterest::parse_pinterest_response(&result);
                Ok((items, result_outcome_artifact("pinterest", &result)))
            }
            "perplexity" => {
                let (items, artifact) = super::perplexity::search(
                    &subquery.search_query,
                    (from_date, to_date),
                    config,
                    truthy_config(config.get("_deep_research")),
                );
                Ok((items, artifact))
            }
            other => Err(SourceRunError::new(format!("Unsupported source: {other}"), None)),
        }
    }

    pub fn retrieve_stream(
        topic: &str,
        subquery: &SubQuery,
        source: &str,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        raw_topic: &str,
        subreddits: Option<&Vec<String>>,
    ) -> Result<(Vec<Value>, Value), SourceRunError> {
        let result = retrieve_stream_impl(
            topic, subquery, source, config, depth, date_range, mock, raw_topic,
            subreddits, None, None, None,
        );
        match result {
            Ok((items, mut artifact)) => {
                if let Some(outcome) = resolve_stream_outcome(source, &artifact, &[]) {
                    if artifact.get("_source_outcome").is_some() || items.is_empty() {
                        if let Some(map) = artifact.as_object_mut() {
                            map.insert("_source_outcome".to_string(), outcome);
                        } else {
                            artifact = outcome_artifact(
                                &get_str(&outcome, "state"),
                                &get_str(&outcome, "detail"),
                                get_bool(&outcome, "attempted"),
                            );
                        }
                    } else if let Some(map) = artifact.as_object_mut() {
                        map.insert("_source_outcome_detail".to_string(), outcome.get("detail").cloned().unwrap_or(json!("")));
                        map.insert("_source_outcome_detail_state".to_string(), outcome.get("state").cloned().unwrap_or(json!("error")));
                    }
                }
                Ok((items, artifact))
            }
            Err(err) => Err(err),
        }
    }

    pub fn run_supplemental_searches(
        _topic: &str,
        _bundle: &mut RetrievalBundle,
        _plan: &mut QueryPlan,
        _config: &Value,
        _depth: &str,
        _date_range: (&str, &str),
        _mock: bool,
        _x_handle: Option<&str>,
        _x_related: Option<&Vec<String>>,
    ) {
    }

    pub fn retry_thin_sources(
        topic: &str,
        bundle: &mut RetrievalBundle,
        plan: &QueryPlan,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        settings: &BTreeMap<String, i64>,
        skip_sources: Option<&HashSet<String>>,
        subreddits: Option<&Vec<String>>,
    ) {
        if depth == "quick" || research_stopped(config) {
            return;
        }
        let mut planned_sources: Vec<String> = Vec::new();
        for sq in &plan.subqueries {
            for source in &sq.sources {
                if !planned_sources.contains(source) {
                    planned_sources.push(source.clone());
                }
            }
        }
        let skip = skip_sources.cloned().unwrap_or_default();
        let thin_sources: Vec<String> = planned_sources
            .into_iter()
            .filter(|source| {
                bundle.items_by_source.get(source).map(|v| v.len()).unwrap_or(0) < 3
                    && !bundle.errors_by_source.contains_key(source)
                    && !thin_retry_exempt(source)
                    && !skip.contains(source)
            })
            .collect();
        if thin_sources.is_empty() {
            return;
        }
        let core = super::query::extract_core_subject_with(topic, None, Some(3), false);
        if core.is_empty() {
            return;
        }
        let retry_subquery = SubQuery {
            label: "retry".to_string(),
            search_query: core.clone(),
            ranking_query: format!("What recent evidence from the last 30 days matters for {core}?"),
            sources: thin_sources.clone(),
            weight: 0.3,
        };
        for source in thin_sources {
            match retrieve_stream(
                topic,
                &retry_subquery,
                &source,
                config,
                depth,
                date_range,
                mock,
                topic,
                subreddits,
            ) {
                Ok((raw_items, _artifact)) => {
                    let normalized = normalize_score_dedupe(
                        &source,
                        &raw_items,
                        date_range.0,
                        date_range.1,
                        &plan.freshness_mode,
                        &retry_subquery.ranking_query,
                        None,
                        source == "x",
                    );
                    let existing_urls: HashSet<String> = bundle
                        .items_by_source
                        .get(&source)
                        .map(|items| items.iter().filter(|i| !i.url.is_empty()).map(|i| i.url.clone()).collect())
                        .unwrap_or_default();
                    let new_items: Vec<SourceItem> = normalized
                        .into_iter()
                        .filter(|item| item.url.is_empty() || !existing_urls.contains(&item.url))
                        .collect();
                    if !new_items.is_empty() {
                        let limit = settings.get("per_stream_limit").copied().unwrap_or(12) as usize;
                        let new_items: Vec<SourceItem> = new_items.into_iter().take(limit).collect();
                        let label = plan.subqueries.first().map(|s| s.label.clone()).unwrap_or_else(|| "primary".to_string());
                        bundle.add_items(&label, &source, new_items);
                    }
                }
                Err(err) => {
                    let state = err.outcome_state.clone().unwrap_or_else(|| classify_failure(None, &err.message));
                    bundle.record_failure(&source, &state, &format!("Simplified-query retry failed: {}", err.message), true);
                }
            }
        }
    }

    pub fn fetch_x_backend(
        backend: &str,
        _query: &str,
        _from_date: &str,
        _to_date: &str,
        _depth: &str,
        config: &Value,
        warnings: Option<&mut Vec<String>>,
        _deadline: Option<f64>,
    ) -> (Vec<Value>, String) {
        if research_stopped(config) {
            return (Vec::new(), "X research cancelled or timed out".to_string());
        }
        if let Some(list) = warnings {
            list.push(format!("X: {backend} backend unavailable in standalone port"));
        }
        (Vec::new(), format!("{backend}: backend not ported in group20"))
    }

    pub fn reddit_post_key(item: &Value) -> String {
        let url = {
            let u = get_str(item, "url");
            if !u.is_empty() { u } else { get_str(item, "permalink") }
        };
        match Regex::new(r"/comments/([A-Za-z0-9]+)") {
            Ok(re) => re
                .captures(&url)
                .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
                .unwrap_or(url),
            Err(_) => url,
        }
    }

    pub fn merge_reddit_items(free: &[Value], sc: &[Value]) -> Vec<Value> {
        let mut merged = free.to_vec();
        let mut seen: HashSet<String> = free.iter().map(reddit_post_key).collect();
        for item in sc {
            let key = reddit_post_key(item);
            if !key.is_empty() && seen.insert(key) {
                merged.push(item.clone());
            }
        }
        merged
    }

    pub fn serve_envelope_topic(_envelope: &Value) -> (Vec<Value>, Value) {
        (Vec::new(), json!({}))
    }

    pub fn serve_envelope_lanes(
        _envelope: &Value,
        _bundle: &mut RetrievalBundle,
        _plan: &mut QueryPlan,
        _x_handle: Option<&str>,
        _x_related: Option<&Vec<String>>,
        _from_date: &str,
        _to_date: &str,
    ) {
    }

    pub fn apply_reddit_stream_keepers(
        _source: &str,
        items: Vec<SourceItem>,
        limit: usize,
        _topic: &str,
    ) -> Vec<SourceItem> {
        items.into_iter().take(limit).collect()
    }

    fn candidate_key(item: &SourceItem) -> String {
        if !item.url.is_empty() {
            format!("url:{}", item.url)
        } else {
            format!("id:{}:{}", item.source, item.item_id)
        }
    }

    pub fn weighted_rrf(
        items_by_source_and_query: &BTreeMap<(String, String), Vec<SourceItem>>,
        plan: &QueryPlan,
        pool_limit: usize,
        from_date: &str,
        to_date: &str,
    ) -> Vec<Candidate> {
        let mut grouped: BTreeMap<String, Candidate> = BTreeMap::new();
        let mut next_candidate_id = 1usize;
        for ((label, source), items) in items_by_source_and_query {
            let sq_weight = plan
                .subqueries
                .iter()
                .find(|sq| sq.label == *label)
                .map(|sq| sq.weight)
                .unwrap_or(1.0);
            let source_weight = plan.source_weights.get(source).copied().unwrap_or(1.0);
            for (rank, item) in items.iter().enumerate() {
                let key = candidate_key(item);
                let rrf = sq_weight * source_weight / (60.0 + (rank + 1) as f64);
                if !grouped.contains_key(&key) {
                    let candidate_id = format!("cand-{}", next_candidate_id);
                    next_candidate_id += 1;
                    grouped.insert(
                        key.clone(),
                        Candidate {
                            candidate_id,
                            item_id: item.item_id.clone(),
                            source: item.source.clone(),
                            title: item.title.clone(),
                            url: item.url.clone(),
                            snippet: item.snippet.clone(),
                            subquery_labels: Vec::new(),
                            native_ranks: BTreeMap::new(),
                            local_relevance: 0.0,
                            freshness: 0,
                            engagement: Some(0.0),
                            source_quality: 0.8,
                            rrf_score: 0.0,
                            sources: Vec::new(),
                            source_items: Vec::new(),
                            rerank_score: None,
                            final_score: 0.0,
                            explanation: None,
                            fun_score: None,
                            fun_explanation: None,
                            cluster_id: None,
                            metadata: JsonObject::new(),
                        },
                    );
                }
                let Some(entry) = grouped.get_mut(&key) else {
                    continue;
                };
                if !entry.subquery_labels.contains(label) {
                    entry.subquery_labels.push(label.clone());
                }
                entry.native_ranks.entry(label.clone()).or_insert(rank as i64 + 1);
                entry.rrf_score += rrf;
                if !entry.sources.contains(&item.source) {
                    entry.sources.push(item.source.clone());
                }
                entry.source_items.push(item.clone());
                entry.local_relevance = entry
                    .local_relevance
                    .max(item.local_relevance.unwrap_or(item.relevance_hint));
                let freshness = item.freshness.unwrap_or_else(|| {
                    item.published_at
                        .as_deref()
                        .and_then(parse_ymd_days)
                        .and_then(|d| parse_ymd_days(to_date).map(|end| (end - d).max(0)))
                        .unwrap_or(30) as i64
                });
                entry.freshness = entry.freshness.max(freshness);
                let engagement = discovery_engagement_total(item);
                entry.engagement = Some(entry.engagement.unwrap_or(0.0) + engagement);
            }
        }
        let _ = from_date;
        for candidate in grouped.values_mut() {
            let relevance = candidate.local_relevance.clamp(0.0, 1.0);
            let engagement_bonus = ((candidate.engagement.unwrap_or(0.0).max(0.0) + 1.0).log10() / 20.0).min(0.25);
            let freshness_bonus = if candidate.freshness <= 7 { 0.05 } else { 0.0 };
            candidate.final_score = (0.55 * relevance + engagement_bonus + freshness_bonus + candidate.rrf_score * 4.0) * 100.0;
        }
        let mut candidates: Vec<Candidate> = grouped.into_values().collect();
        candidates.sort_by(|a, b| {
            b.final_score
                .partial_cmp(&a.final_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.rrf_score.partial_cmp(&a.rrf_score).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.title.cmp(&b.title))
        });
        candidates.truncate(pool_limit);
        candidates
    }

    fn cluster_candidates(candidates: &[Candidate], plan: &QueryPlan) -> Vec<Cluster> {
        let mut by_source: BTreeMap<String, Vec<&Candidate>> = BTreeMap::new();
        for candidate in candidates {
            by_source.entry(candidate.source.clone()).or_default().push(candidate);
        }
        let mut clusters = Vec::new();
        for (index, (source, items)) in by_source.into_iter().enumerate() {
            let Some(first) = items.first() else {
                continue;
            };
            let candidate_ids: Vec<String> = items.iter().map(|c| c.candidate_id.clone()).collect();
            let representative_ids: Vec<String> = candidate_ids.iter().take(3).cloned().collect();
            let sources: Vec<String> = items
                .iter()
                .flat_map(|c| candidate_sources(c))
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            let score = items.iter().map(|c| c.final_score).fold(0.0_f64, f64::max);
            clusters.push(Cluster {
                cluster_id: format!("cluster-{}", index + 1),
                title: if first.title.is_empty() {
                    format!("{} cluster", source)
                } else {
                    first.title.clone()
                },
                candidate_ids,
                representative_ids,
                uncertainty: if sources.len() <= 1 { Some("single-source".to_string()) } else { None },
                sources,
                score,
            });
        }
        if clusters.is_empty() {
            let _ = plan;
        }
        clusters
    }

    pub fn run(
        topic: &str,
        config: &Value,
        depth: &str,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        x_handle: Option<&str>,
        x_related: Option<&Vec<String>>,
        web_backend: &str,
        external_plan: Option<&Value>,
        subreddits: Option<&Vec<String>>,
        _tiktok_hashtags: Option<&Vec<String>>,
        _tiktok_creators: Option<&Vec<String>>,
        _ig_creators: Option<&Vec<String>>,
        lookback_days: i64,
        as_of_date: Option<&str>,
        _github_user: Option<&str>,
        _github_repos: Option<&Vec<String>>,
        _trustpilot_domain: Option<&str>,
        _trustpilot_domain_is_hint: bool,
        hiring_signals_mode: bool,
        internal_subrun: bool,
        suppress_x_host_lane: bool,
        _save_dir: Option<&str>,
        _corpus_dirs: Option<&Vec<String>>,
        _corpus_all_time: bool,
    ) -> Result<Report, String> {
        check_research(config)?;
        let mut config_owned = config.clone();
        if internal_subrun {
            if let Some(map) = config_owned.as_object_mut() {
                map.entry("_internal_subrun".to_string()).or_insert(json!(true));
            }
        }
        let settings = resolve_depth_settings(depth, &config_owned);
        let requested_norm = normalize_requested_sources(requested_sources);
        let (from_date, to_date) = get_date_range(lookback_days, as_of_date);
        let excluded_sources: HashSet<String> = config_str(&config_owned, "EXCLUDE_SOURCES")
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let mut requested_sources = requested_norm;
        let corpus_enabled = !config_str(&config_owned, "_CORPUS_DIRS").trim().is_empty()
            || !config_str(&config_owned, "LAST30DAYS_CORPUS_DIRS").trim().is_empty();
        let corpus_requested = requested_sources
            .as_ref()
            .map(|list| list.iter().any(|s| s == "corpus"))
            .unwrap_or(false);
        if corpus_enabled {
            if let Some(req) = requested_sources.as_mut() {
                if !req.iter().any(|s| s == "corpus") {
                    req.push("corpus".to_string());
                }
            }
        }
        if let Some(map) = config_owned.as_object_mut() {
            let financial_topic = {
                let lower = topic.to_ascii_lowercase();
                ["stock", "market", "earnings", "aapl", "tsla", "nvda", "bitcoin", "crypto", "fed", "inflation"]
                    .iter()
                    .any(|w| lower.contains(w))
            };
            map.insert("_financial_topic".to_string(), json!(financial_topic));
        }
        let (runtime, reasoning_provider) = if mock {
            (providers::mock_runtime(&config_owned, depth)?, None)
        } else {
            providers::resolve_runtime(&config_owned, depth)?
        };
        let mut available: Vec<String> = if mock {
            let mut list: Vec<String> = match requested_sources.as_ref() {
                Some(req) => req.clone(),
                None => MOCK_AVAILABLE_SOURCES.iter().map(|s| (*s).to_string()).collect(),
            };
            if corpus_enabled && !list.contains(&"corpus".to_string()) {
                list.push("corpus".to_string());
            }
            if !corpus_enabled && !corpus_requested {
                list.retain(|s| s != "corpus");
            }
            if requested_sources.is_none() && !hiring_signals_mode && !company_topic_likely(topic) {
                list.retain(|s| s != "jobs");
            }
            list
        } else {
            let mut list = self::available_sources(
                &config_owned,
                requested_sources.as_ref(),
                None,
                false,
                false,
                suppress_x_host_lane,
            );
            if let Some(req) = requested_sources.as_ref() {
                list.retain(|s| req.contains(s));
            }
            list
        };
        if corpus_requested && !excluded_sources.contains("corpus") && !available.contains(&"corpus".to_string()) {
            available.push("corpus".to_string());
        }
        if web_backend == "none" {
            available.retain(|s| s != "grounding");
        } else if matches!(web_backend, "brave" | "exa" | "serper" | "parallel" | "parallel-mcp" | "keyless")
            && !available.contains(&"grounding".to_string())
        {
            available.push("grounding".to_string());
        }
        if (hiring_signals_mode || (requested_sources.is_none() && company_topic_likely(topic)))
            && !available.contains(&"jobs".to_string())
        {
            available.push("jobs".to_string());
        }
        if hiring_signals_mode {
            if let Some(map) = config_owned.as_object_mut() {
                map.insert("_hiring_signals_mode".to_string(), json!(true));
            }
            if requested_sources.is_none() {
                available = vec!["jobs".to_string()];
            }
        }
        if available.is_empty() {
            return Err("No sources are available for this run.".to_string());
        }
        let planner_requested_sources = if hiring_signals_mode && requested_sources.is_none() {
            Some(vec!["jobs".to_string()])
        } else {
            requested_sources.clone()
        };
        let (mut plan, plan_source) = if let Some(raw_plan) = external_plan {
            planner::validate_external_plan(raw_plan)?;
            let plan = planner::sanitize_plan(
                raw_plan,
                topic,
                &available,
                planner_requested_sources.as_ref(),
                depth,
                true,
            )?;
            (plan, "external".to_string())
        } else {
            check_research(&config_owned)?;
            let provider_ref = if mock { None } else { reasoning_provider.as_deref() };
            let model = if mock { None } else { Some(runtime.planner_model.as_str()) };
            let context = config_str(&config_owned, "_auto_resolve_context");
            let plan = planner::plan_query(
                topic,
                &available,
                planner_requested_sources.as_ref(),
                depth,
                provider_ref,
                model,
                &context,
                internal_subrun,
            );
            let plan_source = if plan.notes.iter().any(|n| n.contains("fallback") || n.contains("deterministic")) {
                "deterministic".to_string()
            } else if !mock && reasoning_provider.is_some() && !runtime.planner_model.is_empty() {
                "llm".to_string()
            } else {
                "deterministic".to_string()
            };
            (plan, plan_source)
        };
        check_research(&config_owned)?;
        if web_backend != "none"
            && available.contains(&"grounding".to_string())
            && !plan.notes.iter().any(|n| n == "drill-mode")
        {
            for sq in &mut plan.subqueries {
                if !sq.sources.contains(&"grounding".to_string()) {
                    sq.sources.push("grounding".to_string());
                }
            }
        }
        if !plan.notes.iter().any(|n| n == "drill-mode") {
            ensure_jobs_in_plan(&mut plan, &available, hiring_signals_mode, topic);
        }
        if available.contains(&"corpus".to_string()) && !plan.subqueries.is_empty() {
            let first = &mut plan.subqueries[0];
            if !first.sources.contains(&"corpus".to_string()) {
                first.sources.push("corpus".to_string());
            }
            plan.source_weights.entry("corpus".to_string()).or_insert(1.0);
            plan.source_weights = planner::_normalize_weights(plan.source_weights.clone());
        }
        ensure_perplexity_in_plan(
            &mut plan,
            topic,
            &available,
            truthy_config(config_owned.get("_deep_research")),
        );
        let mut bundle = RetrievalBundle::new();
        bundle.artifacts.insert("grounding".to_string(), json!([]));
        bundle.artifacts.insert("plan_source".to_string(), json!(plan_source));
        bundle.artifacts.insert("hiring_signals_mode".to_string(), json!(hiring_signals_mode));
        let mut source_fetch_count: HashMap<String, i64> = HashMap::new();
        let mut unported_sources: HashSet<String> = HashSet::new();
        for subquery in &plan.subqueries {
            let mut sources: Vec<String> = subquery.sources.clone();
            sources.retain(|source| available.contains(source) && source != "corpus");
            for source in sources {
                if let Some(cap) = source_fetch_cap(&source, &config_owned) {
                    if cap <= 0 {
                        continue;
                    }
                    let current = source_fetch_count.get(&source).copied().unwrap_or(0);
                    if current >= cap {
                        continue;
                    }
                    source_fetch_count.insert(source.clone(), current + 1);
                }
                bundle.mark_attempted(&source);
                if unported_sources.contains(&source) {
                    continue;
                }
                match retrieve_stream_impl(
                    topic,
                    subquery,
                    &source,
                    &config_owned,
                    depth,
                    (&from_date, &to_date),
                    mock,
                    topic,
                    subreddits,
                    None,
                    None,
                    None,
                ) {
                    Ok((raw_items, mut artifact)) => {
                        if let Some(outcome) = artifact.get("_source_outcome").cloned() {
                            if outcome.is_object() {
                                let state = get_str(&outcome, "state");
                                let detail = get_str(&outcome, "detail");
                                let attempted = outcome.get("attempted").map(|v| truthy_config(Some(v))).unwrap_or(true);
                                if !detail.is_empty() {
                                    bundle.errors_by_source.insert(source.clone(), detail.clone());
                                }
                                bundle.record_failure(&source, &state, &detail, attempted);
                                if let Some(map) = artifact.as_object_mut() {
                                    map.remove("_source_outcome");
                                }
                                if state == "skipped-unconfigured" && !mock {
                                    unported_sources.insert(source.clone());
                                }
                            }
                        }
                        let normalized = normalize_score_dedupe(
                            &source,
                            &raw_items,
                            &from_date,
                            &to_date,
                            &plan.freshness_mode,
                            &subquery.ranking_query,
                            None,
                            source == "x",
                        );
                        let limit = settings.get("per_stream_limit").copied().unwrap_or(12) as usize;
                        let normalized = apply_reddit_stream_keepers(&source, normalized, limit, topic);
                        bundle.add_items(&subquery.label, &source, normalized);
                        if !artifact.is_null() && artifact != json!({}) {
                            let entry = bundle.artifacts.entry("grounding".to_string()).or_insert_with(|| json!([]));
                            if let Some(list) = entry.as_array_mut() {
                                list.push(artifact);
                            }
                        }
                    }
                    Err(err) => {
                        let state = err.outcome_state.clone().unwrap_or_else(|| classify_failure(None, &err.message));
                        bundle.errors_by_source.insert(source.clone(), err.message.clone());
                        bundle.record_failure(&source, &state, &err.message, true);
                    }
                }
            }
        }
        check_research(&config_owned)?;
        run_supplemental_searches(
            topic,
            &mut bundle,
            &mut plan,
            &config_owned,
            depth,
            (&from_date, &to_date),
            mock,
            x_handle,
            x_related,
        );
        let mut skip_sources: HashSet<String> = HashSet::new();
        skip_sources.insert("corpus".to_string());
        retry_thin_sources(
            topic,
            &mut bundle,
            &plan,
            &config_owned,
            depth,
            (&from_date, &to_date),
            mock,
            &settings,
            Some(&skip_sources),
            subreddits,
        );
        let degraded_by_source: BTreeMap<String, String> = bundle
            .errors_by_source
            .iter()
            .filter(|(source, _)| bundle.items_by_source.get(*source).map(|v| !v.is_empty()).unwrap_or(false))
            .map(|(source, error)| (source.clone(), error.clone()))
            .collect();
        for source in degraded_by_source.keys() {
            bundle.errors_by_source.remove(source);
        }
        let hiring_summary = apply_hiring_signal_gate(&mut bundle, hiring_signals_mode, topic);
        if let Some(summary) = hiring_summary.as_ref() {
            bundle.artifacts.insert("hiring_signals".to_string(), summary.clone());
        }
        let items_by_source = finalize_items_by_source(
            &bundle.items_by_source,
            topic,
            Some(&config_owned),
            depth,
            mock,
            0.0,
        );
        let source_status = finalize_source_status(&bundle.source_status, &items_by_source);
        let pool_limit = settings.get("pool_limit").copied().unwrap_or(40) as usize;
        let mut base_bundle = bundle.clone();
        base_bundle.items_by_source = items_by_source.clone();
        let mut candidates = weighted_rrf(
            &base_bundle.items_by_source_and_query,
            &plan,
            pool_limit,
            &from_date,
            &to_date,
        );
        let clusters = cluster_candidates(&candidates, &plan);
        for candidate in &mut candidates {
            if candidate.cluster_id.is_none() {
                if let Some(cluster) = clusters.iter().find(|cluster| cluster.candidate_ids.contains(&candidate.candidate_id)) {
                    candidate.cluster_id = Some(cluster.cluster_id.clone());
                }
            }
        }
        let mut report_warnings =
            warnings(&items_by_source, &candidates, &bundle.errors_by_source, Some(&degraded_by_source));
        report_warnings.extend(string_list(bundle.artifacts.get("x_partial_coverage")));
        lift_stream_artifacts(&mut bundle);
        let mut library_context = Vec::new();
        let library_setting = config_str(&config_owned, "LAST30DAYS_LIBRARY_CONTEXT").to_ascii_lowercase();
        if !mock
            && !internal_subrun
            && !matches!(library_setting.as_str(), "0" | "false" | "no" | "off")
            && _save_dir != Some("")
        {
            library_context = Vec::new();
        }
        Ok(Report {
            topic: topic.to_string(),
            range_from: from_date,
            range_to: to_date,
            generated_at: now_iso(),
            provider_runtime: runtime,
            query_plan: plan,
            clusters,
            ranked_candidates: candidates,
            items_by_source,
            errors_by_source: bundle.errors_by_source,
            source_status,
            warnings: report_warnings,
            artifacts: bundle.artifacts,
            library_context,
            drill_of: None,
        })
    }

    pub fn load_library_context(
        _topic: &str,
        _config: &Value,
        _mock: bool,
        _internal_subrun: bool,
        _x_handle: Option<&str>,
        _github_user: Option<&str>,
        _github_repos: Option<&Vec<String>>,
        _save_dir: Option<&str>,
    ) -> (Vec<LibraryContext>, Option<String>) {
        (Vec::new(), None)
    }

    pub fn inner_max_workers(stream_count: usize, internal_subrun: bool) -> usize {
        if internal_subrun {
            stream_count.max(1).clamp(2, 4)
        } else {
            stream_count.max(1).clamp(4, 16)
        }
    }

    pub fn _mock_discovery_items(source: &str, domain: &str, to_date: &str) -> Vec<Value> {
        discovery_mock_items(source, domain, to_date)
    }

    pub fn _matches_discovery_domain(domain: &str, text: &str) -> bool {
        matches_discovery_domain(domain, text)
    }

    pub fn _fetch_discovery_source(
        source: &str,
        plan: &DiscoveryPlan,
        from_date: &str,
        to_date: &str,
        depth: &str,
        mock: bool,
        config: &Value,
        keyword_gate: bool,
    ) -> (Vec<Value>, Option<String>) {
        fetch_discovery_source(source, plan, from_date, to_date, depth, mock, config, keyword_gate, None)
    }

    pub fn _discovery_engagement(items: &[SourceItem]) -> BTreeMap<String, Value> {
        discovery_engagement(items)
    }

    pub fn _discovery_momentum(items: &[SourceItem], to_date: &str) -> String {
        discovery_momentum(items, to_date)
    }

    pub fn _cluster_entity_counts(cluster: &Cluster, candidates: &HashMap<String, Candidate>) -> BTreeMap<String, i64> {
        cluster_entity_counts(cluster, candidates)
    }

    pub fn _nominate_topic_pool(
        bundle: &RetrievalBundle,
        query_plan: &QueryPlan,
        plan: &DiscoveryPlan,
        from_date: &str,
        to_date: &str,
        limit: usize,
    ) -> Vec<(Nomination, String)> {
        nominate_topic_pool(bundle, query_plan, plan, from_date, to_date, limit)
    }

    pub fn _enriched_evidence_items(entry: &EnrichedTopic) -> Vec<SourceItem> {
        enriched_evidence_items(entry)
    }

    pub fn _best_community_comment(items: &[SourceItem]) -> Option<String> {
        best_community_comment(items)
    }

    pub fn _degraded_discovery_sources(source_status: &BTreeMap<String, SourceOutcome>) -> Vec<String> {
        degraded_discovery_sources(source_status)
    }

    pub fn _floor_survivor_records(
        enriched_entries: &[EnrichedTopic],
        to_date: &str,
        topic_limit: usize,
    ) -> (Vec<Value>, Option<(f64, String)>, Option<(f64, String)>) {
        floor_survivor_records(enriched_entries, to_date, topic_limit)
    }

    pub fn _fold_same_story_records(survivors: Vec<Value>) -> Vec<Value> {
        fold_same_story_records(survivors)
    }

    pub fn _records_to_discovery_topics(folded: &[Value]) -> Vec<DiscoveryTopic> {
        records_to_discovery_topics(folded)
    }

    pub fn _discovery_report_warnings(
        topics: &[DiscoveryTopic],
        outcome: &str,
        source_status: &BTreeMap<String, SourceOutcome>,
    ) -> Vec<String> {
        discovery_report_warnings(topics, outcome, source_status)
    }

    pub fn _resume_enrich_budget_seconds(config: &Value) -> f64 {
        resume_enrich_budget_seconds(config)
    }

    pub fn _inner_max_workers(stream_count: usize, internal_subrun: bool) -> usize {
        inner_max_workers(stream_count, internal_subrun)
    }

    pub fn _candidate_is_duplicate(candidate: &Candidate, kept: &[Candidate]) -> bool {
        candidate_is_duplicate(candidate, kept)
    }

    pub fn _batch_subject_handles(raw_items: &[Value], top_n: usize) -> HashSet<String> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        if let Ok(re) = Regex::new(r"@([A-Za-z0-9_]{1,15})") {
            for item in raw_items {
                let text = get_str(item, "text");
                for caps in re.captures_iter(&text) {
                    if let Some(m) = caps.get(1) {
                        *counts.entry(m.as_str().to_ascii_lowercase()).or_insert(0) += 1;
                    }
                }
            }
        }
        let mut list: Vec<(String, usize)> = counts.into_iter().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1));
        list.into_iter().take(top_n).map(|(handle, _)| handle).collect()
    }

    pub fn _apply_reddit_stream_keepers(source: &str, items: Vec<SourceItem>, limit: usize, topic: &str) -> Vec<SourceItem> {
        apply_reddit_stream_keepers(source, items, limit, topic)
    }

    pub fn _creator_first_party_by_source(
        tiktok_creators: Option<&Vec<String>>,
        ig_creators: Option<&Vec<String>>,
    ) -> BTreeMap<String, HashSet<String>> {
        let normalize = |handles: Option<&Vec<String>>| -> HashSet<String> {
            handles
                .map(|list| {
                    list.iter()
                        .map(|h| h.trim_start_matches('@').trim().to_ascii_lowercase())
                        .filter(|h| !h.is_empty())
                        .collect()
                })
                .unwrap_or_default()
        };
        BTreeMap::from([
            ("instagram".to_string(), normalize(ig_creators)),
            ("tiktok".to_string(), normalize(tiktok_creators)),
        ])
    }

    pub fn _creator_only_handles(
        creator_first_party: &BTreeMap<String, HashSet<String>>,
        x_provenance_sets: &[HashSet<String>],
    ) -> HashSet<String> {
        let creator_flat: HashSet<String> = creator_first_party
            .values()
            .flat_map(|handles| handles.iter().cloned())
            .collect();
        let x_provenance: HashSet<String> = x_provenance_sets
            .iter()
            .flat_map(|handles| handles.iter().cloned())
            .collect();
        creator_flat.difference(&x_provenance).cloned().collect()
    }

    pub fn _normalize_score_dedupe(
        source: &str,
        raw_items: &[Value],
        from_date: &str,
        to_date: &str,
        freshness_mode: &str,
        ranking_query: &str,
        first_party_handles: Option<&HashSet<String>>,
        defer_relevance_prune: bool,
    ) -> Vec<SourceItem> {
        normalize_score_dedupe(
            source,
            raw_items,
            from_date,
            to_date,
            freshness_mode,
            ranking_query,
            first_party_handles,
            defer_relevance_prune,
        )
    }

    pub fn _finalize_items_by_source(
        items_by_source_raw: &BTreeMap<String, Vec<SourceItem>>,
        topic: &str,
        config: Option<&Value>,
        depth: &str,
        mock: bool,
        elapsed: f64,
    ) -> BTreeMap<String, Vec<SourceItem>> {
        finalize_items_by_source(items_by_source_raw, topic, config, depth, mock, elapsed)
    }

    pub fn _apply_hiring_signal_gate(bundle: &mut RetrievalBundle, explicit: bool, topic: &str) -> Option<Value> {
        apply_hiring_signal_gate(bundle, explicit, topic)
    }

    pub fn _ensure_jobs_in_plan(plan: &mut QueryPlan, available: &[String], explicit: bool, topic: &str) {
        ensure_jobs_in_plan(plan, available, explicit, topic)
    }

    pub fn _ensure_perplexity_in_plan(plan: &mut QueryPlan, topic: &str, available: &[String], force: bool) {
        ensure_perplexity_in_plan(plan, topic, available, force)
    }

    pub fn _company_topic_likely(topic: &str) -> bool {
        company_topic_likely(topic)
    }

    pub fn _comparison_side_company_like(side: &str, known_companies: &HashSet<&str>) -> bool {
        comparison_side_company_like(side, known_companies)
    }

    pub fn _warnings(
        items_by_source: &BTreeMap<String, Vec<SourceItem>>,
        candidates: &[Candidate],
        errors_by_source: &BTreeMap<String, String>,
        degraded_by_source: Option<&BTreeMap<String, String>>,
    ) -> Vec<String> {
        warnings(items_by_source, candidates, errors_by_source, degraded_by_source)
    }

    pub fn _mentions_status(msg: &str, code_pattern: &str, phrases: &[&str]) -> bool {
        mentions_status(msg, code_pattern, phrases)
    }

    pub fn _is_rate_limit_error(status_code: Option<u16>, message: &str) -> bool {
        is_rate_limit_error_status(status_code, message)
    }

    pub fn _classify_source_failure(message: &str, status_code: Option<u16>, outcome_state: Option<&str>) -> (String, bool) {
        classify_source_failure(message, status_code, outcome_state)
    }

    pub fn _outcome_artifact(state: &str, detail: &str, attempted: bool) -> Value {
        outcome_artifact(state, detail, attempted)
    }

    pub fn _result_outcome_artifact(source: &str, result: &Value) -> Value {
        result_outcome_artifact(source, result)
    }

    pub fn _legacy_artifact_outcome(source: &str, artifact: &Value) -> Option<Value> {
        legacy_artifact_outcome(source, artifact)
    }

    pub fn _summarize_lane_failures(failures: &[Value], source: &str) -> String {
        summarize_lane_failures(failures, source)
    }

    pub fn _resolve_stream_outcome(source: &str, artifact: &Value, failures: &[Value]) -> Option<Value> {
        resolve_stream_outcome(source, artifact, failures)
    }

    pub fn _finalize_source_status(
        outcomes: &BTreeMap<String, SourceOutcome>,
        items_by_source: &BTreeMap<String, Vec<SourceItem>>,
    ) -> BTreeMap<String, SourceOutcome> {
        finalize_source_status(outcomes, items_by_source)
    }

    pub fn _is_transient_error(status_code: Option<u16>, message: &str) -> bool {
        is_transient_error_status(status_code, message)
    }

    pub fn _topic_handle_mentions(topic: &str) -> HashSet<String> {
        topic_handle_mentions(topic)
    }

    pub fn _topic_first_party_candidates(topic: &str) -> HashSet<String> {
        topic_first_party_candidates(topic)
    }

    pub fn _name_lane_subject(topic: &str) -> String {
        name_lane_subject(topic)
    }

    pub fn _run_supplemental_searches(
        topic: &str,
        bundle: &mut RetrievalBundle,
        plan: &mut QueryPlan,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        x_handle: Option<&str>,
        x_related: Option<&Vec<String>>,
    ) {
        run_supplemental_searches(topic, bundle, plan, config, depth, date_range, mock, x_handle, x_related)
    }

    pub fn _retry_thin_sources(
        topic: &str,
        bundle: &mut RetrievalBundle,
        plan: &QueryPlan,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        settings: &BTreeMap<String, i64>,
        skip_sources: Option<&HashSet<String>>,
        subreddits: Option<&Vec<String>>,
    ) {
        retry_thin_sources(topic, bundle, plan, config, depth, date_range, mock, settings, skip_sources, subreddits)
    }

    pub fn _fetch_x_backend(
        backend: &str,
        query: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        config: &Value,
        warnings: Option<&mut Vec<String>>,
        deadline: Option<f64>,
    ) -> (Vec<Value>, String) {
        fetch_x_backend(backend, query, from_date, to_date, depth, config, warnings, deadline)
    }

    pub fn _reddit_post_key(item: &Value) -> String {
        reddit_post_key(item)
    }

    pub fn _merge_reddit_items(free: &[Value], sc: &[Value]) -> Vec<Value> {
        merge_reddit_items(free, sc)
    }

    pub fn _retrieve_stream(
        topic: &str,
        subquery: &SubQuery,
        source: &str,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        raw_topic: &str,
        subreddits: Option<&Vec<String>>,
    ) -> Result<(Vec<Value>, Value), SourceRunError> {
        retrieve_stream(topic, subquery, source, config, depth, date_range, mock, raw_topic, subreddits)
    }

    pub fn _serve_envelope_topic(envelope: &Value) -> (Vec<Value>, Value) {
        serve_envelope_topic(envelope)
    }

    pub fn _serve_envelope_lanes(
        envelope: &Value,
        bundle: &mut RetrievalBundle,
        plan: &mut QueryPlan,
        x_handle: Option<&str>,
        x_related: Option<&Vec<String>>,
        from_date: &str,
        to_date: &str,
    ) {
        serve_envelope_lanes(envelope, bundle, plan, x_handle, x_related, from_date, to_date)
    }

    pub fn _retrieve_stream_impl(
        topic: &str,
        subquery: &SubQuery,
        source: &str,
        config: &Value,
        depth: &str,
        date_range: (&str, &str),
        mock: bool,
        raw_topic: &str,
        subreddits: Option<&Vec<String>>,
    ) -> Result<(Vec<Value>, Value), SourceRunError> {
        retrieve_stream_impl(topic, subquery, source, config, depth, date_range, mock, raw_topic, subreddits, None, None, None)
    }

    pub fn _mock_stream_results(source: &str, subquery: &SubQuery) -> (Vec<Value>, Value) {
        mock_stream_results(source, subquery)
    }

    pub fn _resolve_depth_settings(depth: &str, config: &Value) -> BTreeMap<String, i64> {
        resolve_depth_settings(depth, config)
    }

    pub fn _has_perplexity_provider(config: &Value) -> bool {
        has_perplexity_provider(config)
    }

    pub fn _research_stopped(config: &Value) -> bool {
        research_stopped(config)
    }

    pub fn _research_deadline(config: &Value, seconds: f64) -> f64 {
        research_deadline(config, seconds)
    }

    pub fn _check_research(config: &Value) -> Result<(), String> {
        check_research(config)
    }

    pub fn _lift_stream_artifacts(bundle: &mut RetrievalBundle) {
        lift_stream_artifacts(bundle)
    }

    pub fn _source_fetch_cap(source: &str, config: &Value) -> Option<i64> {
        source_fetch_cap(source, config)
    }

    pub fn _discovery_sweep(
        domain: &str,
        config: &Value,
        depth: &str,
        requested_sources: Option<&Vec<String>>,
        mock: bool,
        subreddits: Option<&Vec<String>>,
        lookback_days: i64,
        as_of_date: Option<&str>,
    ) -> Result<DiscoverySweep, String> {
        discovery_sweep(
            domain,
            config,
            depth,
            requested_sources,
            mock,
            subreddits,
            lookback_days,
            as_of_date,
        )
    }
}
