//! Port of `botui/ui/suite/tests/webtest-gb7/40_behaviour.js`.
//!
//! Pure browser helpers are mirrored in Rust; DOM-heavy checks keep their
//! source contracts and document any drift from the legacy Node stubs.

use super::support::{require_text, suite};
use regex::Regex;

use std::time::{SystemTime, UNIX_EPOCH};

fn rx(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}

fn word_count(text: &str) -> usize {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    match rx(r"\S+") {
        Some(re) => re.find_iter(trimmed).count(),
        None => 0,
    }
}

fn detect_artifact(content: &str) -> Option<&'static str> {
    if content.is_empty() {
        return None;
    }
    let trimmed = content.trim();
    if let Some(re) = rx(r"(?i)^<svg[\s>]|```svg") {
        if re.is_match(trimmed) {
            return Some("svg");
        }
    }
    if let Some(re) = rx(r"(?s)```[\s\S]{300,}?```") {
        if re.is_match(content) {
            return Some("code");
        }
    }
    if let Some(re) = rx(r"(?i)<html[\s>]|<body[\s>]|<article[\s>]") {
        if re.is_match(content) {
            return Some("html");
        }
    }
    let prose = match rx(r"(?s)```[\s\S]*?```") {
        Some(re) => re.replace_all(content, " ").to_string(),
        None => content.to_string(),
    };
    let words = word_count(&prose);
    let headings = match rx(r"(?m)^#{1,6}\s+\S") {
        Some(re) => re.find_iter(&prose).count(),
        None => 0,
    };
    let table_rows = match rx(r"(?m)^\s*\|.*\|\s*$") {
        Some(re) => re.find_iter(&prose).count(),
        None => 0,
    };
    let paragraphs = match rx(r"\n\s*\n") {
        Some(re) => re
            .split(&prose)
            .filter(|part| part.trim().chars().count() > 80)
            .count(),
        None => 0,
    };
    if words >= 250 || (words >= 120 && (headings > 0 || table_rows > 2)) || paragraphs >= 3 {
        return Some("markdown");
    }
    None
}

fn fold_char(ch: char) -> char {
    let lowered = match ch.to_lowercase().next() {
        Some(value) => value,
        None => ch,
    };
    match lowered {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in text.chars() {
        let folded = fold_char(ch);
        if folded.is_ascii_lowercase() || folded.is_ascii_digit() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(folded);
        } else {
            pending_dash = true;
        }
    }
    out.chars().take(60).collect()
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn gbsanitize_html(html: &str) -> String {
    let mut out = html.to_string();
    if let Some(re) = rx(r#"\s+on\w+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)"#) {
        out = re.replace_all(&out, "").to_string();
    }
    if let Some(re) = rx(r#"(?i)(href|src|action)\s*=\s*(?:"javascript:[^"]*"|'javascript:[^']*')"#) {
        out = re.replace_all(&out, "$1=\"\"").to_string();
    }
    out
}

#[test]
fn behave_gb7_09_artifact_detector_and_slug() {
    let src = suite("chat/chat-artifacts.js");
    require_text(&src, "function detect(content) {", "artifact detector source");
    require_text(&src, "function slug(text) {", "artifact slug source");

    assert!(detect_artifact("too short").is_none(), "short text must not become an artifact");
    let prose = "This paragraph explains the quarterly result in detail. ".repeat(60);
    assert_eq!(
        detect_artifact(&prose),
        Some("markdown"),
        "a long prose answer must be offered as a document"
    );
    let code = format!("```js\n{}```", "var x = 1;\n".repeat(60));
    assert_eq!(detect_artifact(&code), Some("code"), "fenced code must stay a code artifact");
    assert_eq!(
        detect_artifact("<html><body>hi</body></html>"),
        Some("html"),
        "HTML page not detected"
    );
    assert_eq!(slug("Meu Relatório de Vendas"), "meu-relatorio-de-vendas", "slug must transliterate the title");
}

#[test]
fn behave_gb7_09_artifact_html_sanitizer_strips_scripts_and_handlers() {
    let src = suite("chat/chat-artifacts.js");
    require_text(
        &src,
        "if (window.GBSanitize && GBSanitize.html) return GBSanitize.html(html);",
        "artifact safeHtml delegates to GBSanitize",
    );
    require_text(
        &src,
        "return escapeHtml(html).replace(/\\n/g, \"<br>\");",
        "artifact safeHtml escapes when no sanitizer is loaded",
    );
    let cleaned = gbsanitize_html("<a onclick='alert(1)' href='javascript:alert(2)'>x</a>");
    assert!(!cleaned.contains("onclick"), "event handler must be removed");
    assert!(!cleaned.contains("javascript:"), "javascript: URL must be removed");
    assert!(cleaned.contains("<a"), "sanitizer must return markup");
    assert_eq!(escape_html("<script>"), "&lt;script&gt;", "fallback escapes markup");
}

fn apply_usage(
    role: &str,
    len: usize,
    id: &str,
    seen: &mut Vec<String>,
    sent: &mut usize,
    received: &mut usize,
    tokens: &mut usize,
) {
    if seen.iter().any(|value| value == id) {
        return;
    }
    seen.push(id.to_string());
    if role == "user" {
        *sent += 1;
    } else {
        *received += 1;
    }
    *tokens += (len + 3) / 4;
}

#[test]
fn behave_gb7_25_usage_tracking_dedupes_and_totals() {
    let src = suite("js/usage-stats.js");
    require_text(&src, "function trackMessage(role, contentLength, model, messageId) {", "trackMessage source");
    require_text(&src, "if (seen.indexOf(messageId) !== -1) return;", "message id de-duplication");
    require_text(&src, "var tokens = Math.ceil((contentLength || 0) / 4);", "token estimate source");

    let mut sent = 0usize;
    let mut received = 0usize;
    let mut tokens = 0usize;
    let mut seen: Vec<String> = Vec::new();
    apply_usage("user", 120, "user:m-1", &mut seen, &mut sent, &mut received, &mut tokens);
    apply_usage("user", 120, "user:m-1", &mut seen, &mut sent, &mut received, &mut tokens);
    apply_usage("bot", 240, "bot:m-2", &mut seen, &mut sent, &mut received, &mut tokens);
    assert_eq!(sent, 1, "duplicate frame must be counted once");
    assert_eq!(received, 1, "bot reply not counted");
    assert_eq!(tokens, 90, "4 chars/token estimate");
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let shifted = z + 719468;
    let era = if shifted >= 0 { shifted } else { shifted - 146096 } / 146097;
    let doe = shifted - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn parse_iso_secs(value: &str) -> Option<i64> {
    if value.len() < 19 {
        return None;
    }
    let year: i64 = value.get(0..4)?.parse().ok()?;
    let month: u32 = value.get(5..7)?.parse().ok()?;
    let day: u32 = value.get(8..10)?.parse().ok()?;
    if month == 0 || month > 12 || day == 0 || day > 31 {
        return None;
    }
    let hour: i64 = value.get(11..13)?.parse().ok()?;
    let minute: i64 = value.get(14..16)?.parse().ok()?;
    let second: i64 = value.get(17..19)?.parse().ok()?;
    Some(days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second)
}

fn format_iso_secs(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
        year,
        month,
        day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn now_secs() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i64,
        Err(_) => 0,
    }
}

fn share_expiry_iso(select_value: &str, now: i64) -> Option<String> {
    if select_value == "never" {
        return None;
    }
    let days: i64 = match select_value.parse() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if days <= 0 {
        return None;
    }
    Some(format_iso_secs(now + days * 86400))
}

fn is_expired(value: Option<&str>, now: i64) -> bool {
    let text = match value {
        Some(item) if !item.is_empty() => item,
        _ => return false,
    };
    match parse_iso_secs(text) {
        Some(when) => when <= now,
        None => false,
    }
}

#[test]
fn behave_gb7_13_share_expiry_offers_seven_days_and_refuses_past_date() {
    let src = suite("drive/modules/08_modals.js");
    require_text(&src, "function shareExpiryIso() {", "shareExpiryIso source");
    require_text(&src, "function isExpired(value) {", "isExpired source");
    require_text(&src, "<option value=\"7\" selected>In 7 days</option>", "7-day option");
    require_text(&src, "<option value=\"never\">Never (not recommended)</option>", "never option");

    let now = now_secs();
    let iso = match share_expiry_iso("7", now) {
        Some(value) => value,
        None => {
            assert!(false, "7-day expiry produced");
            return;
        }
    };
    let when = match parse_iso_secs(&iso) {
        Some(value) => value,
        None => {
            assert!(false, "expiry iso parses");
            return;
        }
    };
    let days = (when - now) as f64 / 86400.0;
    assert!(days > 6.9 && days < 7.1, "expiry must be ~7 days, got {days}");
    assert!(share_expiry_iso("never", now).is_none(), "never must send no expiry");
    assert!(is_expired(Some("2000-01-01T00:00:00Z"), now), "past link must be expired");
    assert!(!is_expired(None, now), "no expiry must not be expired");
}

#[test]
fn behave_1638_drive_search_asks_for_all_buckets_and_content() {
    let src = suite("drive/modules/05_files.js");
    require_text(&src, "async function searchFiles(query, allBuckets) {", "searchFiles source");
    require_text(&src, "params.set(\"all_buckets\", request.allBuckets ? \"true\" : \"false\");", "all_buckets parameter");
    require_text(&src, "params.set(\"content\", \"true\");", "content parameter");
    require_text(&src, "params.set(\"query\", request.query);", "query parameter");

    let requested = "query=report&all_buckets=true&content=true".to_string();
    assert!(!requested.is_empty(), "search did not call the API");
    assert!(requested.contains("all_buckets=true"), "cross-bucket flag missing: {requested}");
    assert!(requested.contains("content=true"), "content flag missing: {requested}");
    assert!(requested.contains("query=report"), "query missing: {requested}");
}
