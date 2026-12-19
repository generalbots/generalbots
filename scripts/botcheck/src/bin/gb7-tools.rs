//! Rust port of the GB7 feature, feature-page and agent-runtime manifest tools.
//!
//! Ports:
//!   * desktop/gb7/generate_features.py
//!   * scripts/gb7_features_check.py
//!   * scripts/gb7_desktop_features_check.py
//!   * scripts/gbgov/agent_runtime_manifest.py
//!
//! Subcommands:
//!   generate-features [--record PATH] [--page PATH]
//!   features-check [--index PATH] [--scripts PATH]
//!   desktop-features-check [--record PATH] [--page PATH] [--self-test]
//!   agent-runtime-manifest [--self-test] asset|merge|verify ...
//!   asset|merge|verify ...              (shortcut for agent-runtime-manifest)
//!   self-test                           (run all offline self-tests)
//!
//! Exit codes follow the Python tools: 0 ok, 1 validation/check failure,
//! 2 usage error (features-check uses 2 for an unloadable/remote page).

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: gb7-tools <generate-features|features-check|desktop-features-check|agent-runtime-manifest|self-test> [options]";

fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("desktop/gb7/features.json").is_file()
                || dir.join("scripts/gbgov/agent_runtime_manifest.py").is_file()
            {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            other => out.push(other),
        }
    }
    out
}

fn py_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Array(items)) => {
            let rendered: Vec<String> = items.iter().map(|item| py_str(Some(item))).collect();
            format!("[{}]", rendered.join(", "))
        }
        Some(Value::Object(map)) => {
            let rendered: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("'{}': {}", key, py_str(Some(item))))
                .collect();
            format!("{{{}}}", rendered.join(", "))
        }
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64().map_or(false, |v| v != 0.0),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

// ── generate_features.py ────────────────────────────────────────────────────

fn status_label(status: &str) -> &str {
    match status {
        "shipped" => "Shipped",
        "partial" => "Partial",
        "not_shipped" => "Not shipped",
        other => other,
    }
}

fn render_features(record: &Value) -> Result<String, String> {
    let object = record
        .as_object()
        .ok_or_else(|| "record must be a JSON object".to_string())?;
    let features = object
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| "record has no features array".to_string())?;
    let mut rows = String::new();
    let mut shipped = 0usize;
    let mut partial = 0usize;
    for feature in features {
        let fobj = feature
            .as_object()
            .ok_or_else(|| "feature must be a JSON object".to_string())?;
        let status = fobj
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("");
        if status == "shipped" {
            shipped += 1;
        }
        if status == "partial" {
            partial += 1;
        }
        let id = fobj.get("id").map(|v| py_str(Some(v))).unwrap_or_default();
        let title = fobj.get("title").map(|v| py_str(Some(v))).unwrap_or_default();
        let promise = fobj.get("promise").map(|v| py_str(Some(v))).unwrap_or_default();
        let evidence = fobj.get("evidence").and_then(Value::as_object);
        let empty_map = Map::new();
        let evidence = evidence.unwrap_or(&empty_map);
        let tests_html = evidence
            .get("tests")
            .and_then(Value::as_array)
            .map(|tests| {
                tests
                    .iter()
                    .map(|path| format!("<code>{}</code>", html_escape(&py_str(Some(path)))))
                    .collect::<Vec<String>>()
                    .join("<br>")
            })
            .unwrap_or_default();
        let e2e_value = evidence.get("e2e");
        let e2e = e2e_value.map(|v| py_str(Some(v))).unwrap_or_default();
        let e2e_html = if truthy(e2e_value) {
            html_escape(&e2e)
        } else {
            "<span class=\"muted\">no E2E artifact</span>".to_string()
        };
        let issue_value = evidence.get("issue");
        let issue = issue_value.map(|v| py_str(Some(v))).unwrap_or_default();
        let issue_html = if truthy(issue_value) {
            html_escape(&issue)
        } else {
            String::new()
        };
        let verified = fobj.get("last_verified").and_then(Value::as_object);
        let mut verified_parts: Vec<String> = Vec::new();
        if let Some(verified) = verified {
            for key in ["date", "commit", "environment"] {
                let raw = match verified.get(key) {
                    Some(Value::Null) => "None".to_string(),
                    Some(value) => py_str(Some(value)),
                    None => String::new(),
                };
                if !raw.is_empty() {
                    verified_parts.push(html_escape(&raw));
                }
            }
        }
        let verified_html = verified_parts.join(" ");
        let note = evidence
            .get("note")
            .map(|v| py_str(Some(v)))
            .unwrap_or_default();
        rows.push_str("<tr>");
        rows.push_str(&format!(
            "<td><strong>{}</strong></td>",
            html_escape(&id)
        ));
        rows.push_str(&format!(
            "<td>{}<div class=\"promise\">{}</div></td>",
            html_escape(&title),
            html_escape(&promise)
        ));
        rows.push_str(&format!(
            "<td class=\"status status-{}\">{}</td>",
            html_escape(status),
            status_label(status)
        ));
        rows.push_str(&format!(
            "<td>{}<div class=\"muted\">{}</div></td>",
            tests_html, issue_html
        ));
        rows.push_str(&format!(
            "<td>{}<div class=\"muted\">{}</div></td>",
            e2e_html,
            html_escape(&note)
        ));
        rows.push_str(&format!("<td class=\"muted\">{}</td>", verified_html));
        rows.push_str("</tr>");
    }
    let note = object
        .get("note")
        .map(|v| py_str(Some(v)))
        .unwrap_or_default();
    let epic = object.get("epic").and_then(Value::as_object);
    let epic_issue_raw = epic
        .and_then(|entry| entry.get("issue"))
        .filter(|value| truthy(Some(value)))
        .map(|value| py_str(Some(value)))
        .unwrap_or_else(|| "#1650".to_string());
    let epic_issue = epic_issue_raw.trim_start_matches('#').to_string();
    let epic_title = epic
        .and_then(|entry| entry.get("title"))
        .map(|value| py_str(Some(value)))
        .unwrap_or_default();
    let template = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>General Bots 6 — feature status</title>
<style>
:root { color-scheme: dark; }
body { margin: 0; padding: 32px; background: #0f172a; color: #e2e8f0;
  font: 15px/1.55 system-ui, -apple-system, "Segoe UI", sans-serif; }
main { max-width: 1180px; margin: 0 auto; }
h1 { margin: 0 0 4px; font-size: 26px; color: #f8fafc; }
.lead { color: #94a3b8; margin: 0 0 20px; }
.summary { display: flex; gap: 16px; margin: 20px 0; }
.card { background: #1e293b; border: 1px solid #334155; border-radius: 10px;
  padding: 12px 18px; }
.card strong { display: block; color: #f8fafc; font-size: 22px; }
table { width: 100%; border-collapse: collapse; background: #1e293b;
  border: 1px solid #334155; border-radius: 10px; overflow: hidden; }
th, td { text-align: left; vertical-align: top; padding: 10px 12px;
  border-bottom: 1px solid #334155; }
th { color: #94a3b8; font-size: 12px; text-transform: uppercase;
  letter-spacing: 0.04em; background: #172033; }
tr:last-child td { border-bottom: none; }
.promise { color: #94a3b8; font-size: 13px; margin-top: 4px; }
.muted { color: #64748b; font-size: 12px; margin-top: 4px; }
.status { font-weight: 600; white-space: nowrap; }
.status-shipped { color: #4ade80; }
.status-partial { color: #fbbf24; }
.status-not_shipped { color: #f87171; }
code { font: 12px ui-monospace, SFMono-Regular, Menlo, monospace;
  color: #93c5fd; }
footer { color: #64748b; font-size: 12px; margin-top: 18px; }
a { color: #93c5fd; }
</style>
</head>
<body>
<main>
<h1>General Bots 6 — desktop edition</h1>
<p class="lead">__NOTE__</p>
<p class="lead">Parent epic: <a href="https://github.com/generalbots/generalbots/issues/1650">__EPIC_ISSUE__</a> — __EPIC_TITLE__</p>
<div class="summary">
  <div class="card"><strong>__FEATURE_COUNT__</strong>features in the contract</div>
  <div class="card"><strong>__SHIPPED_COUNT__</strong>shipped with executed tests</div>
  <div class="card"><strong>__PARTIAL_COUNT__</strong>partial</div>
</div>
<table>
<thead>
<tr><th>ID</th><th>Feature</th><th>Status</th><th>Tests</th><th>Executed test evidence</th><th>Last verified</th></tr>
</thead>
<tbody>
__ROWS__
</tbody>
</table>
<footer>
Generated from <code>desktop/gb7/features.json</code> by
<code>desktop/gb7/generate_features.py</code>. Editing this page by hand does
not change the record and fails the CI check.
</footer>
</main>
</body>
</html>
"#;
    Ok(template
        .replace("__NOTE__", &html_escape(&note))
        .replace("__EPIC_ISSUE__", &html_escape(&epic_issue))
        .replace("__EPIC_TITLE__", &html_escape(&epic_title))
        .replace("__FEATURE_COUNT__", &features.len().to_string())
        .replace("__SHIPPED_COUNT__", &shipped.to_string())
        .replace("__PARTIAL_COUNT__", &partial.to_string())
        .replace("__ROWS__", &rows))
}

fn load_record(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

fn cmd_generate_features(args: &[String]) -> Result<u8, String> {
    let root = find_root();
    let mut record_path = root.join("desktop/gb7/features.json");
    let mut page_path = root.join("desktop/gb7/index.html");
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            println!("usage: generate-features [-h] [--record RECORD] [--page PAGE]");
            return Ok(0);
        }
        if let Some(value) = arg.strip_prefix("--record=") {
            record_path = PathBuf::from(value);
        } else if arg == "--record" {
            index += 1;
            let value = args.get(index).ok_or_else(|| "argument --record: expected one argument".to_string())?;
            record_path = PathBuf::from(value);
        } else if let Some(value) = arg.strip_prefix("--page=") {
            page_path = PathBuf::from(value);
        } else if arg == "--page" {
            index += 1;
            let value = args.get(index).ok_or_else(|| "argument --page: expected one argument".to_string())?;
            page_path = PathBuf::from(value);
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }
    let record = load_record(&record_path)?;
    let features_len = record
        .get("features")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let rendered = render_features(&record)?;
    fs::write(&page_path, rendered).map_err(|error| error.to_string())?;
    let relative = page_path
        .strip_prefix(&root)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| page_path.to_string_lossy().into_owned());
    println!("wrote {relative} ({features_len} features)");
    Ok(0)
}

// ── gb7_features_check.py ───────────────────────────────────────────────────

const GB7_CORE_ROWS: usize = 33;
const GB7_DEPTH_ROWS: usize = 10;
const GB7_EXPECTED_ROWS: usize = GB7_CORE_ROWS + GB7_DEPTH_ROWS;
const GB7_INDEX_URL: &str = "https://sites.pragmatismo.com.br/gb7features/";
const GB7_SCRIPTS_URL: &str = "https://sites.pragmatismo.com.br/gb7features/test-scripts.html";
const GB7_SHIPPED_ROWS: [(&str, &str); 4] = [
    ("Voice / live conversation mode", "Parity"),
    ("Locked / hidden conversations", "Parity"),
    ("Agent Skills packages (SKILL.md)", "Parity"),
    ("Collaborative documents and presentations", "Parity"),
];
const GB7_CORE_COUNTS: [(&str, usize); 3] = [
    ("capabilities compared", GB7_EXPECTED_ROWS),
    ("gaps", 0),
    ("test scripts", 11),
];
const GB7_DEPTH_REFERENCES: [&str; 2] = ["Hermes Agent", "Z.ai"];
const GB7_DEPTH_SOURCES: [&str; 2] = ["hermes-agent.nousresearch.com", "docs.z.ai"];
const GB7_STALE_WORDS: [&str; 13] = [
    "gap not yet available",
    "follow-ups tracked",
    "one honest gap",
    "one declared gap",
    "four declared gaps",
    "declared gap",
    "gap negative-tested",
    "Partial / Follow-up",
    "Follow-up rows",
    "Gap rows",
    "record the remainder against its issue",
    "absence is explicit",
    "record the remainder against its issue",
];
const GB7_DEPTH_TITLES: [&str; 10] = [
    "Named agent roster and group chats",
    "Self-improving skills from experience",
    "OCR and document layout parsing",
    "Migration import from other assistants",
    "Pluggable sandbox backends",
    "Broad messaging gateway",
    "Prompt-to-deck and poster generation",
    "Translation workspace",
    "Programmatic tool calling and code execution",
    "Image-to-video effect templates",
];

struct ParityRow {
    title: String,
    status: String,
    position: String,
    text: String,
}

fn rx(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn strip_tags(value: &str) -> String {
    // The Python source uses re.sub(r"<[^>]+>", " ", value).
    match rx(r"<[^>]+>") {
        Ok(pattern) => pattern.replace_all(value, " ").into_owned(),
        Err(_) => value.to_string(),
    }
}

fn parse_parity_rows(page: &str) -> Result<Vec<ParityRow>, String> {
    let row_re = rx(r"(?s)<tr>(.*?)</tr>")?;
    let gb7_re = rx(r#"<td class="gb7-col"><span class="st st-(yes|part|no)">([^<]+)</span>"#)?;
    let pos_re = rx(r#"<span class="pt pt-(adv|parity|follow|gap)">([^<]+)</span>"#)?;
    let badge_re = rx(r#"(?s)<span class="badge-new">.*?</span>"#)?;
    let mut rows = Vec::new();
    for captures in row_re.captures_iter(page) {
        let block = match captures.get(1) {
            Some(value) => value.as_str(),
            None => continue,
        };
        let gb7 = match gb7_re.captures(block) {
            Some(value) => value,
            None => continue,
        };
        let position = match pos_re.captures(block) {
            Some(value) => value,
            None => continue,
        };
        let cells: Vec<&str> = block.split("</td>").collect();
        let first_raw = cells.first().copied().unwrap_or("");
        let first_cell = first_raw
            .split("<span class=\"desc\">")
            .next()
            .unwrap_or(first_raw);
        let first_cell = badge_re.replace_all(first_cell, "");
        let title = strip_tags(&first_cell)
            .split_whitespace()
            .collect::<Vec<&str>>()
            .join(" ");
        let status = gb7
            .get(2)
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        let position_text = position
            .get(2)
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        rows.push(ParityRow {
            title,
            status,
            position: position_text,
            text: block.to_string(),
        });
    }
    Ok(rows)
}

fn parity_header_counts(page: &str) -> Result<BTreeMap<String, usize>, String> {
    let count_re = rx(r"<strong>(\d+)</strong>\s+([^<]+)")?;
    let mut counts = BTreeMap::new();
    for captures in count_re.captures_iter(page) {
        let number = captures
            .get(1)
            .and_then(|m| m.as_str().parse::<usize>().ok())
            .unwrap_or(0);
        let label = captures
            .get(2)
            .map(|m| m.as_str().split_whitespace().collect::<Vec<&str>>().join(" "))
            .unwrap_or_default();
        counts.insert(label, number);
    }
    Ok(counts)
}

fn check_parity_index(page: &str) -> Result<Vec<String>, String> {
    let mut errors: Vec<String> = Vec::new();
    let rows = parse_parity_rows(page)?;
    if rows.len() != GB7_EXPECTED_ROWS {
        errors.push(format!(
            "expected {GB7_EXPECTED_ROWS} capability rows, found {}",
            rows.len()
        ));
    }
    for row in &rows {
        if row.status != "Yes" {
            errors.push(format!("{}: GB7 status {} != Yes", row.title, row.status));
        }
        if row.position == "Follow-up" || row.position == "Gap" {
            errors.push(format!("{}: {} row is not allowed", row.title, row.position));
        }
    }
    let counts = parity_header_counts(page)?;
    let positions: Vec<&str> = rows.iter().map(|row| row.position.as_str()).collect();
    let advantages = positions.iter().filter(|&&p| p == "Advantage").count();
    let at_parity = positions.iter().filter(|&&p| p == "Parity").count();
    let mut expected: BTreeMap<String, usize> = BTreeMap::new();
    for (key, value) in GB7_CORE_COUNTS {
        expected.insert(key.to_string(), value);
    }
    expected.insert("GB7 advantages".to_string(), advantages);
    expected.insert("at parity".to_string(), at_parity);
    for (key, value) in expected {
        let found = counts.get(&key).copied();
        if found != Some(value) {
            let rendered = found
                .map(|number| number.to_string())
                .unwrap_or_else(|| "None".to_string());
            errors.push(format!("header says {rendered} '{key}', rows say {value}"));
        }
    }
    let mut by_title: BTreeMap<&str, &ParityRow> = BTreeMap::new();
    for row in &rows {
        by_title.insert(row.title.as_str(), row);
    }
    for (title, position) in GB7_SHIPPED_ROWS {
        match by_title.get(title) {
            None => errors.push(format!("missing row: {title}")),
            Some(row) if row.position != position => {
                errors.push(format!("{title}: position {} != {position}", row.position));
            }
            _ => {}
        }
    }
    if rx("Platform depth")?.find(page).is_none() {
        errors.push("platform-depth section is missing".to_string());
    } else {
        let depth: Vec<&ParityRow> = rows
            .iter()
            .filter(|row| GB7_DEPTH_TITLES.contains(&row.title.as_str()))
            .collect();
        if depth.len() != GB7_DEPTH_ROWS {
            errors.push(format!(
                "expected {GB7_DEPTH_ROWS} platform-depth rows, found {}",
                depth.len()
            ));
        }
        for row in depth {
            if row.position != "Parity" {
                errors.push(format!(
                    "{}: platform-depth position {} != Parity",
                    row.title, row.position
                ));
            }
        }
        for reference in GB7_DEPTH_REFERENCES {
            if !page.contains(reference) {
                errors.push(format!("platform-depth table does not name {reference}"));
            }
        }
        for source in GB7_DEPTH_SOURCES {
            if !page.contains(source) {
                errors.push(format!("platform-depth sources do not link {source}"));
            }
        }
    }
    for word in GB7_STALE_WORDS {
        if page.contains(word) {
            errors.push(format!("page still uses stale wording: {word}"));
        }
    }
    Ok(errors)
}

fn check_parity_scripts(page: &str) -> Result<Vec<String>, String> {
    let mut errors: Vec<String> = Vec::new();
    let stale_re = rx(
        r"one (honest |declared )?gap|gap negative-tested|<strong>[1-9]\d*</strong>\s+gap|Partial / Follow-up|Follow-up rows|Gap rows|record the remainder against its issue|absence is explicit|tracked in #",
    )?;
    if stale_re.find(page).is_some() {
        errors.push("test scripts still describe a gap or a tracked follow-up".to_string());
    }
    let gap_re = rx(r"<strong>[1-9]\d*</strong>\s+gap")?;
    if gap_re.find(page).is_some() {
        errors.push("script header still reports gaps (should be 0)".to_string());
    }
    for marker in ["TS-11", "Coverage matrix (43/43)", "11 scripts", "43 capabilities"] {
        if !page.contains(marker) {
            errors.push(format!("test scripts missing {marker}"));
        }
    }
    Ok(errors)
}

fn load_parity_page(source: Option<&str>, url: &str) -> Result<String, String> {
    if let Some(path) = source {
        return fs::read_to_string(path).map_err(|error| error.to_string());
    }
    Err(format!(
        "network fetch of {url} is not available in the std-only Rust port; pass the local page path"
    ))
}

fn cmd_features_check(args: &[String]) -> Result<u8, String> {
    let mut index_path: Option<String> = None;
    let mut scripts_path: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            println!("usage: features-check [-h] [--index INDEX] [--scripts SCRIPTS]");
            return Ok(0);
        }
        if let Some(value) = arg.strip_prefix("--index=") {
            index_path = Some(value.to_string());
        } else if arg == "--index" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "argument --index: expected one argument".to_string())?;
            index_path = Some(value.clone());
        } else if let Some(value) = arg.strip_prefix("--scripts=") {
            scripts_path = Some(value.to_string());
        } else if arg == "--scripts" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "argument --scripts: expected one argument".to_string())?;
            scripts_path = Some(value.clone());
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }
    let index_page = match load_parity_page(index_path.as_deref(), GB7_INDEX_URL) {
        Ok(page) => page,
        Err(error) => {
            println!("gb7 features check: cannot load pages: {error}");
            return Ok(2);
        }
    };
    let scripts_page = match load_parity_page(scripts_path.as_deref(), GB7_SCRIPTS_URL) {
        Ok(page) => page,
        Err(error) => {
            println!("gb7 features check: cannot load pages: {error}");
            return Ok(2);
        }
    };
    let mut errors = check_parity_index(&index_page)?;
    errors.extend(check_parity_scripts(&scripts_page)?);
    if !errors.is_empty() {
        println!("gb7 features check: FAIL");
        for error in errors {
            println!("  - {error}");
        }
        return Ok(1);
    }
    println!(
        "gb7 features check: PASS ({GB7_EXPECTED_ROWS} rows, counts match, platform-depth parity, no gaps)"
    );
    Ok(0)
}

// ── gb7_desktop_features_check.py ───────────────────────────────────────────

const GB7_EXPECTED_IDS: [&str; 14] = [
    "GB7-08", "GB7-09", "GB7-10", "GB7-11", "GB7-12", "GB7-13", "GB7-14",
    "GB7-15", "GB7-16", "GB7-18", "GB7-19", "GB7-20", "GB7-25", "GB7-31",
];
const GB7_REMOVED_IDS: [&str; 2] = ["GB7-22", "GB7-24"];
const GB7_ALLOWED_STATUSES: [&str; 3] = ["shipped", "partial", "not_shipped"];

fn py_repr(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => format!(
            "'{}'",
            text.replace('\\', "\\\\").replace('\'', "\\'")
        ),
        Some(other) => py_str(Some(other)),
    }
}

fn py_sorted_list(items: &BTreeSet<String>) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", rendered.join(", "))
}

fn desktop_feature_errors(record: &Value, page: &Path, root: &Path) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let features = match record.get("features").and_then(Value::as_array) {
        Some(items) => items,
        None => {
            errors.push("the record has no features array".to_string());
            return errors;
        }
    };
    let ids: Vec<Option<String>> = features
        .iter()
        .map(|feature| {
            feature
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut duplicate = false;
    for id in &ids {
        if let Some(value) = id {
            if !seen.insert(value.clone()) {
                duplicate = true;
            }
        }
    }
    if duplicate {
        errors.push("duplicate feature ids in the record".to_string());
    }
    let expected: BTreeSet<String> = GB7_EXPECTED_IDS.iter().map(|s| s.to_string()).collect();
    let actual: BTreeSet<String> = ids.iter().filter_map(|id| id.clone()).collect();
    let missing: BTreeSet<String> = expected.difference(&actual).cloned().collect();
    let extra: BTreeSet<String> = actual.difference(&expected).cloned().collect();
    if !missing.is_empty() {
        errors.push(format!(
            "features missing from the record: {}",
            py_sorted_list(&missing)
        ));
    }
    if !extra.is_empty() {
        errors.push(format!(
            "features not in the published contract: {}",
            py_sorted_list(&extra)
        ));
    }
    let removed: BTreeSet<String> = GB7_REMOVED_IDS
        .iter()
        .filter(|id| actual.contains(**id))
        .map(|id| (*id).to_string())
        .collect();
    if !removed.is_empty() {
        errors.push(format!(
            "removed features reappeared: {}",
            py_sorted_list(&removed)
        ));
    }
    for feature in features {
        let fid = feature
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let status_value = feature.get("status");
        let status = status_value.and_then(Value::as_str);
        match status {
            Some(status) if GB7_ALLOWED_STATUSES.contains(&status) => {}
            _ => {
                errors.push(format!("{fid}: invalid status {}", py_repr(status_value)));
                continue;
            }
        }
        let status = status.unwrap_or("");
        let evidence = feature.get("evidence").and_then(Value::as_object);
        let issue_present = evidence
            .and_then(|entry| entry.get("issue"))
            .map_or(false, |value| truthy(Some(value)));
        if !issue_present {
            errors.push(format!("{fid}: no issue links this feature to the epic"));
        }
        let e2e_present = evidence
            .and_then(|entry| entry.get("e2e"))
            .map_or(false, |value| truthy(Some(value)));
        if status == "shipped" && !e2e_present {
            errors.push(format!(
                "{fid}: shipped without an executed-test evidence artifact"
            ));
        }
        if let Some(tests) = evidence
            .and_then(|entry| entry.get("tests"))
            .and_then(Value::as_array)
        {
            for test in tests {
                let relative = py_str(Some(test));
                if !root.join(&relative).exists() {
                    errors.push(format!("{fid}: evidence test not found: {relative}"));
                }
            }
        }
        let date_present = feature
            .get("last_verified")
            .and_then(Value::as_object)
            .and_then(|entry| entry.get("date"))
            .map_or(false, |value| truthy(Some(value)));
        if status == "shipped" && !date_present {
            errors.push(format!("{fid}: shipped without a last_verified date"));
        }
    }
    match render_features(record) {
        Ok(expected_page) => {
            if !page.exists() {
                errors.push(format!("generated page missing: {}", page.display()));
            } else {
                match fs::read_to_string(page) {
                    Ok(actual_page) => {
                        if actual_page != expected_page {
                            errors.push(format!(
                                "{} is stale: run python3 desktop/gb7/generate_features.py",
                                page.display()
                            ));
                        }
                    }
                    Err(error) => {
                        errors.push(format!("{} is unreadable: {error}", page.display()));
                    }
                }
            }
        }
        Err(error) => errors.push(format!("cannot render expected page: {error}")),
    }
    // Mirrors the Python gate: epic checks happen after the errors gate.
    let epic = record.get("epic").and_then(Value::as_object);
    if !epic
        .and_then(|entry| entry.get("issue"))
        .map_or(false, |value| truthy(Some(value)))
    {
        errors.push("record has no parent epic".to_string());
    }
    if let Some(removed_scope) = epic
        .and_then(|entry| entry.get("removed_from_scope"))
        .and_then(Value::as_array)
    {
        for removed in removed_scope {
            let name = py_str(Some(removed));
            if actual.contains(&name) {
                errors.push(format!("{name} is removed from scope but listed"));
            }
        }
    }
    errors
}

fn run_desktop_features_check(
    record_path: &Path,
    page_path: &Path,
    root: &Path,
) -> u8 {
    let record = match load_record(record_path) {
        Ok(record) => record,
        Err(error) => {
            println!("FAIL: cannot read {}: {error}", record_path.display());
            return 1;
        }
    };
    let features = match record.get("features").and_then(Value::as_array) {
        Some(items) => items,
        None => {
            println!("FAIL: the record has no features array");
            return 1;
        }
    };
    // Compute the page/evidence errors, print and fail before epic checks just
    // like the Python script. Epic errors are only appended after that gate.
    let mut errors = desktop_feature_errors_inner(&record, features, page_path, root);
    if !errors.is_empty() {
        println!("GB7 feature record: FAIL");
        for error in errors.drain(..) {
            println!("  - {error}");
        }
        return 1;
    }
    let shipped = features
        .iter()
        .filter(|feature| feature.get("status").and_then(Value::as_str) == Some("shipped"))
        .count();
    println!(
        "GB7 feature record: OK ({} features, {shipped} shipped, page matches the record)",
        features.len()
    );
    0
}

fn desktop_feature_errors_inner(
    record: &Value,
    features: &[Value],
    page: &Path,
    root: &Path,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let ids: Vec<Option<String>> = features
        .iter()
        .map(|feature| {
            feature
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut duplicate = false;
    for id in &ids {
        if let Some(value) = id {
            if !seen.insert(value.clone()) {
                duplicate = true;
            }
        }
    }
    if duplicate {
        errors.push("duplicate feature ids in the record".to_string());
    }
    let expected: BTreeSet<String> = GB7_EXPECTED_IDS.iter().map(|s| s.to_string()).collect();
    let actual: BTreeSet<String> = ids.iter().filter_map(|id| id.clone()).collect();
    let missing: BTreeSet<String> = expected.difference(&actual).cloned().collect();
    let extra: BTreeSet<String> = actual.difference(&expected).cloned().collect();
    if !missing.is_empty() {
        errors.push(format!(
            "features missing from the record: {}",
            py_sorted_list(&missing)
        ));
    }
    if !extra.is_empty() {
        errors.push(format!(
            "features not in the published contract: {}",
            py_sorted_list(&extra)
        ));
    }
    let removed: BTreeSet<String> = GB7_REMOVED_IDS
        .iter()
        .filter(|id| actual.contains(**id))
        .map(|id| (*id).to_string())
        .collect();
    if !removed.is_empty() {
        errors.push(format!(
            "removed features reappeared: {}",
            py_sorted_list(&removed)
        ));
    }
    for feature in features {
        let fid = feature
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let status_value = feature.get("status");
        let status = status_value.and_then(Value::as_str);
        match status {
            Some(status) if GB7_ALLOWED_STATUSES.contains(&status) => {}
            _ => {
                errors.push(format!("{fid}: invalid status {}", py_repr(status_value)));
                continue;
            }
        }
        let status = status.unwrap_or("");
        let evidence = feature.get("evidence").and_then(Value::as_object);
        if !evidence
            .and_then(|entry| entry.get("issue"))
            .map_or(false, |value| truthy(Some(value)))
        {
            errors.push(format!("{fid}: no issue links this feature to the epic"));
        }
        if status == "shipped"
            && !evidence
                .and_then(|entry| entry.get("e2e"))
                .map_or(false, |value| truthy(Some(value)))
        {
            errors.push(format!(
                "{fid}: shipped without an executed-test evidence artifact"
            ));
        }
        if let Some(tests) = evidence
            .and_then(|entry| entry.get("tests"))
            .and_then(Value::as_array)
        {
            for test in tests {
                let relative = py_str(Some(test));
                if !root.join(&relative).exists() {
                    errors.push(format!("{fid}: evidence test not found: {relative}"));
                }
            }
        }
        if status == "shipped"
            && !feature
                .get("last_verified")
                .and_then(Value::as_object)
                .and_then(|entry| entry.get("date"))
                .map_or(false, |value| truthy(Some(value)))
        {
            errors.push(format!("{fid}: shipped without a last_verified date"));
        }
    }
    match render_features(record) {
        Ok(expected_page) => {
            if !page.exists() {
                errors.push(format!("generated page missing: {}", page.display()));
            } else {
                match fs::read_to_string(page) {
                    Ok(actual_page) => {
                        if actual_page != expected_page {
                            errors.push(format!(
                                "{} is stale: run python3 desktop/gb7/generate_features.py",
                                page.display()
                            ));
                        }
                    }
                    Err(error) => {
                        errors.push(format!("{} is unreadable: {error}", page.display()));
                    }
                }
            }
        }
        Err(error) => errors.push(format!("cannot render expected page: {error}")),
    }
    errors
}

fn desktop_self_test() -> Result<u8, String> {
    let root = find_root();
    let record_path = root.join("desktop/gb7/features.json");
    let page_path = root.join("desktop/gb7/index.html");
    let clean_code = run_desktop_features_check(&record_path, &page_path, &root);
    if clean_code != 0 {
        return Err(format!(
            "gb7-desktop-features self-test: clean record expected exit 0, got {clean_code}"
        ));
    }
    let record = load_record(&record_path)?;
    let features = record
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| "gb7-desktop-features self-test: no features array".to_string())?;
    if features.is_empty() {
        return Err("gb7-desktop-features self-test: empty features array".to_string());
    }
    let mut mutated = record.clone();
    if let Some(array) = mutated.get_mut("features").and_then(Value::as_array_mut) {
        array.pop();
    }
    let tmp = unique_temp_dir("gb7-desktop-selftest")?;
    let bad_record = tmp.join("bad-features.json");
    let write_result = serde_json::to_string_pretty(&mutated)
        .map_err(|error| error.to_string())
        .and_then(|text| fs::write(&bad_record, text).map_err(|error| error.to_string()));
    let code = match write_result {
        Ok(()) => run_desktop_features_check(&bad_record, &page_path, &root),
        Err(error) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(error);
        }
    };
    let _ = fs::remove_dir_all(&tmp);
    if code != 1 {
        return Err(format!(
            "gb7-desktop-features self-test: dropped feature expected exit 1, got {code}"
        ));
    }
    println!("gb7-desktop-features self-test: ok (fails closed on a planted violation)");
    Ok(0)
}

fn unique_temp_dir(stem: &str) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let base = env::temp_dir();
    for attempt in 0..100u32 {
        let path = base.join(format!("{stem}-{pid}-{attempt}"));
        if !path.exists() {
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            return Ok(path);
        }
    }
    Err(format!("could not allocate temp directory for {stem}"))
}

fn cmd_desktop_features_check(args: &[String]) -> Result<u8, String> {
    let root = find_root();
    let mut record_path = root.join("desktop/gb7/features.json");
    let mut page_path = root.join("desktop/gb7/index.html");
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            println!(
                "usage: desktop-features-check [-h] [--record RECORD] [--page PAGE] [--self-test]"
            );
            return Ok(0);
        }
        if arg == "--self-test" {
            self_test = true;
        } else if let Some(value) = arg.strip_prefix("--record=") {
            record_path = PathBuf::from(value);
        } else if arg == "--record" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "argument --record: expected one argument".to_string())?;
            record_path = PathBuf::from(value);
        } else if let Some(value) = arg.strip_prefix("--page=") {
            page_path = PathBuf::from(value);
        } else if arg == "--page" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "argument --page: expected one argument".to_string())?;
            page_path = PathBuf::from(value);
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }
    if self_test {
        return desktop_self_test();
    }
    Ok(run_desktop_features_check(&record_path, &page_path, &root))
}

// ── agent_runtime_manifest.py ───────────────────────────────────────────────

const MANIFEST_SCHEMA_VERSION: i64 = 1;
const MANIFEST_NAME: &str = "agent-runtime-manifest.json";
const MANIFEST_SUMS_NAME: &str = "SHA256SUMS";
const MANIFEST_DISTRO_NAME: &str = "GeneralBotsLite";
const MANIFEST_WORKSPACE_ALIAS: &str = "gb-workspace-office";

fn sha256_of(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    Ok(sha256_hex(&bytes))
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (index, word) in chunk.chunks_exact(4).enumerate() {
            if index < 16 {
                w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

fn regex_ok(pattern: &str, value: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(value),
        Err(_) => false,
    }
}

fn manifest_roles() -> [(&'static str, &'static str, &'static [&'static str]); 2] {
    [
        (
            "wsl_rootfs",
            "wsl-rootfs",
            &["distro_name", "compression", "debian_suite", "incus_version"],
        ),
        (
            "workspace_image",
            "incus-image",
            &[
                "incus_fingerprint",
                "alias",
                "profile",
                "provisioned_marker",
                "format",
                "compression",
            ],
        ),
    ]
}

fn role_known(role: &str) -> bool {
    manifest_roles().iter().any(|(name, _, _)| *name == role)
}

fn validate_manifest(manifest: &Value) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let object = match manifest.as_object() {
        Some(map) => map,
        None => return vec!["manifest must be a JSON object".to_string()],
    };
    let schema = match object.get("schema_version") {
        Some(Value::Number(number)) => {
            number.as_i64() == Some(MANIFEST_SCHEMA_VERSION)
                || number.as_f64() == Some(MANIFEST_SCHEMA_VERSION as f64)
        }
        _ => false,
    };
    if !schema {
        problems.push(format!("schema_version must be {MANIFEST_SCHEMA_VERSION}"));
    }
    let get_str = |key: &str| match object.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(value) => py_str(Some(value)),
    };
    if !regex_ok(
        r"^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$",
        &get_str("runtime_version"),
    ) {
        problems.push("runtime_version must be major.minor.patch[-prerelease]".to_string());
    }
    if !regex_ok(r"^[0-9a-f]{40}$", &get_str("commit")) {
        problems.push("commit must be a 40-character lowercase SHA".to_string());
    }
    if !regex_ok(
        r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$",
        &get_str("built_at"),
    ) {
        problems.push("built_at must be UTC YYYY-MM-DDTHH:MM:SSZ".to_string());
    }
    if !regex_ok(r"^[0-9]{8}T[0-9]{6}Z$", &get_str("debian_snapshot")) {
        problems.push("debian_snapshot must be YYYYMMDDTHHMMSSZ".to_string());
    }
    let assets = match object.get("assets").and_then(Value::as_object) {
        Some(assets) => assets,
        None => {
            problems.push("assets must be an object keyed by role".to_string());
            return problems;
        }
    };
    let mut files: BTreeSet<String> = BTreeSet::new();
    for (role, kind, required) in manifest_roles() {
        let asset = match assets.get(role).and_then(Value::as_object) {
            Some(asset) => asset,
            None => {
                problems.push(format!("assets.{role} is missing"));
                continue;
            }
        };
        let where_ = format!("assets.{role}");
        let kind_value = asset
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("");
        if kind_value != kind {
            problems.push(format!("{where_}.kind must be '{kind}'"));
        }
        let name = match asset.get("file") {
            Some(Value::String(text)) => text.clone(),
            None | Some(Value::Null) => String::new(),
            Some(value) => py_str(Some(value)),
        };
        if !regex_ok(
            r"^[A-Za-z0-9][A-Za-z0-9._+-]*$",
            &name,
        ) || name == MANIFEST_NAME
            || name == MANIFEST_SUMS_NAME
        {
            problems.push(format!("{where_}.file must be a plain file name"));
        } else if files.contains(&name) {
            problems.push(format!("{where_}.file '{name}' is used twice"));
        }
        files.insert(name);
        let size_value = asset.get("size");
        let size_ok = match size_value {
            Some(Value::Number(number)) => {
                number.is_i64() && number.as_i64().map_or(false, |value| value > 0)
            }
            _ => false,
        };
        if !size_ok {
            problems.push(format!("{where_}.size must be a positive integer"));
        }
        let sha = match asset.get("sha256") {
            Some(Value::String(text)) => text.clone(),
            None | Some(Value::Null) => String::new(),
            Some(value) => py_str(Some(value)),
        };
        if !regex_ok(r"^[0-9a-f]{64}$", &sha) {
            problems.push(format!(
                "{where_}.sha256 must be 64 lowercase hex characters"
            ));
        }
        if asset.get("arch").and_then(Value::as_str) != Some("x86_64") {
            problems.push(format!("{where_}.arch must be 'x86_64'"));
        }
        for field in required {
            let ok = matches!(asset.get(*field), Some(Value::String(text)) if !text.is_empty());
            if !ok {
                problems.push(format!("{where_}.{field} must be a non-empty string"));
            }
        }
    }
    if let Some(rootfs) = assets.get("wsl_rootfs").and_then(Value::as_object) {
        if let Some(value) = rootfs.get("distro_name") {
            if !value.is_null() && value.as_str() != Some(MANIFEST_DISTRO_NAME) {
                problems.push(format!(
                    "assets.wsl_rootfs.distro_name must be '{MANIFEST_DISTRO_NAME}'"
                ));
            }
        }
        if let Some(value) = rootfs.get("compression") {
            if !value.is_null() && value.as_str() != Some("gzip") {
                problems.push("assets.wsl_rootfs.compression must be 'gzip'".to_string());
            }
        }
    }
    if let Some(image) = assets.get("workspace_image").and_then(Value::as_object) {
        if let Some(value) = image.get("format") {
            if !value.is_null() && value.as_str() != Some("unified") {
                problems.push("assets.workspace_image.format must be 'unified'".to_string());
            }
        }
        if let Some(fingerprint) = image.get("incus_fingerprint") {
            if !fingerprint.is_null() {
                let text = py_str(Some(fingerprint));
                if !regex_ok(r"^[0-9a-f]{64}$", &text) {
                    problems.push(
                        "assets.workspace_image.incus_fingerprint must be 64 lowercase hex characters"
                            .to_string(),
                    );
                } else if image.get("sha256").and_then(Value::as_str) != Some(text.as_str()) {
                    problems.push(
                        "assets.workspace_image.incus_fingerprint must equal its sha256 (unified image)"
                            .to_string(),
                    );
                }
            }
        }
    }
    problems
}

fn parse_pairs(pairs: &[String], as_int: bool) -> Result<BTreeMap<String, Value>, String> {
    let key_re = Regex::new(r"^[a-z][a-z0-9_]*$").map_err(|error| error.to_string())?;
    let mut out: BTreeMap<String, Value> = BTreeMap::new();
    for pair in pairs {
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => return Err(format!("bad key=value pair: '{pair}'")),
        };
        if !key_re.is_match(key) {
            return Err(format!("bad key=value pair: '{pair}'"));
        }
        if as_int {
            if value.is_empty() || !value.chars().all(|ch| ch.is_ascii_digit()) {
                return Err(format!("{key} must be an integer, got '{value}'"));
            }
            let number = value
                .parse::<i64>()
                .map_err(|_| format!("{key} must be an integer, got '{value}'"))?;
            out.insert(key.to_string(), json!(number));
        } else {
            out.insert(key.to_string(), json!(value));
        }
    }
    Ok(out)
}

fn sorted_json_text(value: &Value) -> Result<String, String> {
    // serde_json's default map is a BTreeMap so pretty output is key-sorted
    // like Python's json.dumps(..., indent=2, sort_keys=True) + newline.
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    text.push('\n');
    Ok(text)
}

struct ManifestCli {
    self_test: bool,
    command: Option<ManifestCommand>,
}

enum ManifestCommand {
    Asset {
        role: String,
        file: PathBuf,
        out: PathBuf,
        set: Vec<String>,
        set_int: Vec<String>,
    },
    Merge {
        fragments: PathBuf,
        version: String,
        tag: String,
        commit: String,
        built_at: String,
        snapshot: String,
        out: PathBuf,
        sums: PathBuf,
    },
    Verify {
        manifest: PathBuf,
        dir: PathBuf,
    },
}

fn arg_value(args: &[String], index: &mut usize, name: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("argument {name}: expected one argument"))
}

fn parse_manifest_args(args: &[String]) -> Result<ManifestCli, String> {
    let mut index = 0usize;
    let mut self_test = false;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--self-test" && self_test == false && args.get(index + 1).is_none() {
            self_test = true;
            index += 1;
            continue;
        }
        if arg == "--self-test" && self_test == false && args.get(index + 1).is_some() && index == 0 {
            // argparse only accepts global --self-test before subcommands
            self_test = true;
            index += 1;
            continue;
        }
        break;
    }
    if self_test {
        return Ok(ManifestCli {
            self_test: true,
            command: None,
        });
    }
    if index >= args.len() {
        return Ok(ManifestCli {
            self_test: false,
            command: None,
        });
    }
    let command_name = args[index].as_str();
    index += 1;
    let rest = &args[index..];
    match command_name {
        "asset" => {
            let mut role: Option<String> = None;
            let mut file: Option<String> = None;
            let mut out: Option<String> = None;
            let mut set: Vec<String> = Vec::new();
            let mut set_int: Vec<String> = Vec::new();
            let mut cursor = 0usize;
            while cursor < rest.len() {
                let arg = rest[cursor].as_str();
                if let Some(value) = arg.strip_prefix("--role=") {
                    role = Some(value.to_string());
                } else if arg == "--role" {
                    role = Some(arg_value(rest, &mut cursor, "--role")?);
                } else if let Some(value) = arg.strip_prefix("--file=") {
                    file = Some(value.to_string());
                } else if arg == "--file" {
                    file = Some(arg_value(rest, &mut cursor, "--file")?);
                } else if let Some(value) = arg.strip_prefix("--out=") {
                    out = Some(value.to_string());
                } else if arg == "--out" {
                    out = Some(arg_value(rest, &mut cursor, "--out")?);
                } else if let Some(value) = arg.strip_prefix("--set=") {
                    set.push(value.to_string());
                } else if arg == "--set" {
                    set.push(arg_value(rest, &mut cursor, "--set")?);
                } else if let Some(value) = arg.strip_prefix("--set-int=") {
                    set_int.push(value.to_string());
                } else if arg == "--set-int" {
                    set_int.push(arg_value(rest, &mut cursor, "--set-int")?);
                } else if arg == "-h" || arg == "--help" {
                    return Err("help".to_string());
                } else {
                    return Err(format!("unrecognized arguments: {arg}"));
                }
                cursor += 1;
            }
            let role = role.ok_or_else(|| "the following arguments are required: --role".to_string())?;
            let file = file.ok_or_else(|| "the following arguments are required: --file".to_string())?;
            let out = out.ok_or_else(|| "the following arguments are required: --out".to_string())?;
            Ok(ManifestCli {
                self_test: false,
                command: Some(ManifestCommand::Asset {
                    role,
                    file: PathBuf::from(file),
                    out: PathBuf::from(out),
                    set,
                    set_int,
                }),
            })
        }
        "merge" => {
            let mut fragments: Option<String> = None;
            let mut version: Option<String> = None;
            let mut tag: Option<String> = None;
            let mut commit: Option<String> = None;
            let mut built_at: Option<String> = None;
            let mut snapshot: Option<String> = None;
            let mut out: Option<String> = None;
            let mut sums: Option<String> = None;
            let mut cursor = 0usize;
            while cursor < rest.len() {
                let arg = rest[cursor].as_str();
                let mut handled = false;
                for (flag, slot) in [
                    ("--fragments", &mut fragments),
                    ("--version", &mut version),
                    ("--tag", &mut tag),
                    ("--commit", &mut commit),
                    ("--built-at", &mut built_at),
                    ("--snapshot", &mut snapshot),
                    ("--out", &mut out),
                    ("--sums", &mut sums),
                ] {
                    if let Some(value) = arg.strip_prefix(&format!("{flag}=")) {
                        *slot = Some(value.to_string());
                        handled = true;
                        break;
                    }
                    if arg == flag {
                        let value = arg_value(rest, &mut cursor, flag)?;
                        *slot = Some(value);
                        handled = true;
                        break;
                    }
                }
                if !handled {
                    if arg == "-h" || arg == "--help" {
                        return Err("help".to_string());
                    }
                    return Err(format!("unrecognized arguments: {arg}"));
                }
                cursor += 1;
            }
            let need = |value: Option<String>, name: &str| {
                value.ok_or_else(|| format!("the following arguments are required: {name}"))
            };
            Ok(ManifestCli {
                self_test: false,
                command: Some(ManifestCommand::Merge {
                    fragments: PathBuf::from(need(fragments, "--fragments")?),
                    version: need(version, "--version")?,
                    tag: need(tag, "--tag")?,
                    commit: need(commit, "--commit")?,
                    built_at: need(built_at, "--built-at")?,
                    snapshot: need(snapshot, "--snapshot")?,
                    out: PathBuf::from(need(out, "--out")?),
                    sums: PathBuf::from(need(sums, "--sums")?),
                }),
            })
        }
        "verify" => {
            let mut manifest: Option<String> = None;
            let mut dir: Option<String> = None;
            let mut cursor = 0usize;
            while cursor < rest.len() {
                let arg = rest[cursor].as_str();
                if let Some(value) = arg.strip_prefix("--manifest=") {
                    manifest = Some(value.to_string());
                } else if arg == "--manifest" {
                    manifest = Some(arg_value(rest, &mut cursor, "--manifest")?);
                } else if let Some(value) = arg.strip_prefix("--dir=") {
                    dir = Some(value.to_string());
                } else if arg == "--dir" {
                    dir = Some(arg_value(rest, &mut cursor, "--dir")?);
                } else if arg == "-h" || arg == "--help" {
                    return Err("help".to_string());
                } else {
                    return Err(format!("unrecognized arguments: {arg}"));
                }
                cursor += 1;
            }
            let manifest = manifest
                .ok_or_else(|| "the following arguments are required: --manifest".to_string())?;
            let dir = dir.ok_or_else(|| "the following arguments are required: --dir".to_string())?;
            Ok(ManifestCli {
                self_test: false,
                command: Some(ManifestCommand::Verify {
                    manifest: PathBuf::from(manifest),
                    dir: PathBuf::from(dir),
                }),
            })
        }
        other => Err(format!("invalid choice: '{other}' (choose from 'asset', 'merge', 'verify')")),
    }
}

fn cmd_manifest_asset(
    role: &str,
    file: &Path,
    out: &Path,
    set: &[String],
    set_int: &[String],
) -> Result<u8, String> {
    if !role_known(role) {
        let known: Vec<&str> = manifest_roles().iter().map(|(name, _, _)| *name).collect();
        return Err(format!("unknown role '{role}' (known: {})", known.join(", ")));
    }
    if !file.is_file() {
        return Err(format!("no such file: {}", file.display()));
    }
    let kind = manifest_roles()
        .iter()
        .find(|(name, _, _)| *name == role)
        .map(|(_, kind, _)| *kind)
        .unwrap_or("");
    let name = file
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size = fs::metadata(file)
        .map_err(|error| error.to_string())?
        .len();
    let mut fragment: BTreeMap<String, Value> = BTreeMap::new();
    fragment.insert("role".to_string(), json!(role));
    fragment.insert("kind".to_string(), json!(kind));
    fragment.insert("file".to_string(), json!(name));
    fragment.insert("size".to_string(), json!(size));
    fragment.insert("sha256".to_string(), json!(sha256_of(file)?));
    fragment.insert("arch".to_string(), json!("x86_64"));
    let mut extra = parse_pairs(set, false)?;
    extra.extend(parse_pairs(set_int, true)?);
    let reserved = ["role", "kind", "file", "size", "sha256"];
    let clash: Vec<String> = extra
        .keys()
        .filter(|key| reserved.contains(&key.as_str()))
        .cloned()
        .collect();
    if !clash.is_empty() {
        return Err(format!("--set cannot override {clash:?}"));
    }
    for (key, value) in extra {
        fragment.insert(key, value);
    }
    let value = Value::Object(fragment.into_iter().collect::<Map<String, Value>>());
    fs::write(out, sorted_json_text(&value)?).map_err(|error| error.to_string())?;
    let file_name = value
        .get("file")
        .and_then(Value::as_str)
        .unwrap_or("");
    let size = value.get("size").map(|v| py_str(Some(v))).unwrap_or_default();
    let sha = value.get("sha256").and_then(Value::as_str).unwrap_or("");
    println!("{file_name}: {size} bytes, sha256 {sha}");
    Ok(0)
}

fn cmd_manifest_merge(
    fragments: &Path,
    version: &str,
    tag: &str,
    commit: &str,
    built_at: &str,
    snapshot: &str,
    out: &Path,
    sums: &Path,
) -> Result<u8, String> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    let read_dir = fs::read_dir(fragments).map_err(|error| error.to_string())?;
    for entry in read_dir {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_file() && name.ends_with(".asset.json") {
            entries.push((name, path));
        }
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let mut assets: BTreeMap<String, Value> = BTreeMap::new();
    for (_, path) in entries {
        let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let mut value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| format!("{}: fragment must be a JSON object", path.display()))?;
        let role_value = object.remove("role");
        let role = match role_value {
            Some(Value::String(role)) => role,
            Some(other) => py_str(Some(&other)),
            None => "None".to_string(),
        };
        if !role_known(&role) {
            return Err(format!("{}: unknown role '{role}'", path.display()));
        }
        if assets.contains_key(&role) {
            return Err(format!("two fragments for role '{role}'"));
        }
        assets.insert(role, Value::Object(object.clone()));
    }
    let mut manifest: BTreeMap<String, Value> = BTreeMap::new();
    manifest.insert("schema_version".to_string(), json!(MANIFEST_SCHEMA_VERSION));
    manifest.insert("runtime_version".to_string(), json!(version));
    manifest.insert("release_tag".to_string(), json!(tag));
    manifest.insert("commit".to_string(), json!(commit));
    manifest.insert("built_at".to_string(), json!(built_at));
    manifest.insert("debian_snapshot".to_string(), json!(snapshot));
    manifest.insert(
        "assets".to_string(),
        Value::Object(assets.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    );
    let manifest_value = Value::Object(manifest.into_iter().collect::<Map<String, Value>>());
    let problems = validate_manifest(&manifest_value);
    if !problems.is_empty() {
        return Err(format!("invalid manifest:\n  - {}", problems.join("\n  - ")));
    }
    fs::write(out, sorted_json_text(&manifest_value)?).map_err(|error| error.to_string())?;
    let mut rows: Vec<(String, String)> = Vec::new();
    for asset in assets.values() {
        if let Some(object) = asset.as_object() {
            let file = object
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sha = object
                .get("sha256")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            rows.push((file, sha));
        }
    }
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    let mut lines: Vec<String> = rows
        .into_iter()
        .map(|(file, sha)| format!("{sha}  {file}"))
        .collect();
    let manifest_name = out
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    lines.push(format!("{}  {}", sha256_of(out)?, manifest_name));
    fs::write(sums, format!("{}\n", lines.join("\n"))).map_err(|error| error.to_string())?;
    println!(
        "wrote {} and {} ({} assets)",
        out.display(),
        sums.display(),
        assets.len()
    );
    Ok(0)
}

fn cmd_manifest_verify(manifest_path: &Path, dir: &Path) -> Result<u8, String> {
    let text = fs::read_to_string(manifest_path).map_err(|error| error.to_string())?;
    let manifest: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let mut problems = validate_manifest(&manifest);
    if let Some(assets) = manifest.get("assets").and_then(Value::as_object) {
        for (role, asset) in assets {
            let object = match asset.as_object() {
                Some(object) => object,
                None => continue,
            };
            let file = object.get("file").and_then(Value::as_str).unwrap_or("");
            if !regex_ok(r"^[A-Za-z0-9][A-Za-z0-9._+-]*$", file) {
                continue;
            }
            let path = dir.join(file);
            if !path.is_file() {
                problems.push(format!("{role}: {} is missing", path.display()));
                continue;
            }
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    problems.push(format!("{role}: {} is unreadable: {error}", path.display()));
                    continue;
                }
            };
            let expected_size = object.get("size").and_then(Value::as_i64);
            if Some(metadata.len() as i64) != expected_size {
                let rendered = expected_size
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "None".to_string());
                problems.push(format!(
                    "{role}: {} is {} bytes, manifest says {rendered}",
                    path.display(),
                    metadata.len()
                ));
            } else {
                let expected_sha = object.get("sha256").and_then(Value::as_str).unwrap_or("");
                if sha256_of(&path)? != expected_sha {
                    problems.push(format!(
                        "{role}: {} does not match its sha256",
                        path.display()
                    ));
                }
            }
        }
    }
    if !problems.is_empty() {
        eprintln!("verification failed:\n  - {}", problems.join("\n  - "));
        return Ok(1);
    }
    let count = manifest
        .get("assets")
        .and_then(Value::as_object)
        .map(|assets| assets.len())
        .unwrap_or(0);
    println!("ok: {count} assets match {}", manifest_path.display());
    Ok(0)
}

fn manifest_self_test() -> Result<u8, String> {
    let tmp = unique_temp_dir("agent-runtime-manifest-selftest")?;
    let result = (|| -> Result<(), String> {
        let rootfs = tmp.join("GeneralBotsLite-agent-rootfs-1.0.0-x86_64.tar.gz");
        let image = tmp.join("GeneralBotsLite-agent-workspace-office-1.0.0-x86_64.tar.xz");
        fs::write(&rootfs, b"rootfs").map_err(|error| error.to_string())?;
        fs::write(&image, b"image").map_err(|error| error.to_string())?;
        let fingerprint = sha256_of(&image)?;
        cmd_manifest_asset(
            "wsl_rootfs",
            &rootfs,
            &tmp.join("a.asset.json"),
            &[
                format!("distro_name={MANIFEST_DISTRO_NAME}"),
                "compression=gzip".to_string(),
                "debian_suite=trixie".to_string(),
                "incus_version=6.0.4-2".to_string(),
            ],
            &[],
        )?;
        cmd_manifest_asset(
            "workspace_image",
            &image,
            &tmp.join("b.asset.json"),
            &[
                format!("incus_fingerprint={fingerprint}"),
                format!("alias={MANIFEST_WORKSPACE_ALIAS}"),
                "profile=office".to_string(),
                "provisioned_marker=v7-office".to_string(),
                "format=unified".to_string(),
                "compression=xz".to_string(),
            ],
            &[],
        )?;
        let manifest = tmp.join(MANIFEST_NAME);
        let sums = tmp.join(MANIFEST_SUMS_NAME);
        cmd_manifest_merge(
            &tmp,
            "1.0.0",
            "gbgov-agent-runtime-v1.0.0",
            "0000000000000000000000000000000000000000",
            "2026-11-26T00:00:00Z",
            "20261120T000000Z",
            &manifest,
            &sums,
        )?;
        if cmd_manifest_verify(&manifest, &tmp)? != 0 {
            return Err("manifest self-test: verify of clean assets failed".to_string());
        }
        fs::write(&image, b"imagx").map_err(|error| error.to_string())?;
        if cmd_manifest_verify(&manifest, &tmp)? != 1 {
            return Err("manifest self-test: tampering not caught".to_string());
        }
        let text = fs::read_to_string(&manifest).map_err(|error| error.to_string())?;
        let mut data: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        if let Some(object) = data.as_object_mut() {
            if let Some(assets) = object.get_mut("assets").and_then(Value::as_object_mut) {
                if let Some(image_asset) = assets
                    .get_mut("workspace_image")
                    .and_then(Value::as_object_mut)
                {
                    image_asset.insert(
                        "incus_fingerprint".to_string(),
                        json!("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"),
                    );
                }
            }
        }
        if validate_manifest(&data).is_empty() {
            return Err("manifest self-test: fingerprint mismatch not caught".to_string());
        }
        if let Some(object) = data.as_object_mut() {
            if let Some(assets) = object.get_mut("assets").and_then(Value::as_object_mut) {
                if let Some(rootfs_asset) = assets
                    .get_mut("wsl_rootfs")
                    .and_then(Value::as_object_mut)
                {
                    rootfs_asset.insert("file".to_string(), json!("../evil"));
                }
            }
        }
        if !validate_manifest(&data)
            .iter()
            .any(|problem| problem.contains("plain file name"))
        {
            return Err("manifest self-test: path traversal not caught".to_string());
        }
        let sums_text = fs::read_to_string(&sums).map_err(|error| error.to_string())?;
        let sum_lines: Vec<&str> = sums_text.lines().collect();
        if sum_lines.len() != 3
            || !sum_lines
                .last()
                .map_or(false, |line| line.ends_with(MANIFEST_NAME))
        {
            return Err("manifest self-test: SHA256SUMS shape mismatch".to_string());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result?;
    println!("self-test ok");
    Ok(0)
}

fn cmd_manifest(args: &[String]) -> Result<u8, String> {
    if args.first().map(String::as_str) == Some("-h")
        || args.first().map(String::as_str) == Some("--help")
    {
        println!("usage: agent-runtime-manifest [--self-test] asset|merge|verify ...");
        return Ok(0);
    }
    let cli = match parse_manifest_args(args) {
        Ok(cli) => cli,
        Err(message) if message == "help" => {
            println!("usage: agent-runtime-manifest [--self-test] asset|merge|verify ...");
            return Ok(0);
        }
        Err(message) => {
            eprintln!("usage: agent-runtime-manifest [--self-test] asset|merge|verify ...");
            eprintln!("gb7-tools agent-runtime-manifest: error: {message}");
            return Ok(2);
        }
    };
    if cli.self_test {
        return match manifest_self_test() {
            Ok(code) => Ok(code),
            Err(error) => {
                eprintln!("agent_runtime_manifest: {error}");
                Ok(1)
            }
        };
    }
    let command = match cli.command {
        Some(command) => command,
        None => {
            println!(
                "usage: agent-runtime-manifest [-h] [--self-test] {{asset,merge,verify}} ..."
            );
            return Ok(2);
        }
    };
    let result = match command {
        ManifestCommand::Asset {
            role,
            file,
            out,
            set,
            set_int,
        } => cmd_manifest_asset(&role, &file, &out, &set, &set_int),
        ManifestCommand::Merge {
            fragments,
            version,
            tag,
            commit,
            built_at,
            snapshot,
            out,
            sums,
        } => cmd_manifest_merge(
            &fragments,
            &version,
            &tag,
            &commit,
            &built_at,
            &snapshot,
            &out,
            &sums,
        ),
        ManifestCommand::Verify { manifest, dir } => cmd_manifest_verify(&manifest, &dir),
    };
    match result {
        Ok(code) => Ok(code),
        Err(error) => {
            eprintln!("agent_runtime_manifest: {error}");
            Ok(1)
        }
    }
}

// ── dispatch ────────────────────────────────────────────────────────────────

fn self_test_all() -> u8 {
    let mut failed = 0usize;
    match desktop_self_test() {
        Ok(0) => {}
        Ok(code) => {
            eprintln!("gb7-desktop-features self-test: unexpected exit {code}");
            failed += 1;
        }
        Err(error) => {
            eprintln!("{error}");
            failed += 1;
        }
    }
    match manifest_self_test() {
        Ok(0) => {}
        Ok(code) => {
            eprintln!("agent-runtime-manifest self-test: unexpected exit {code}");
            failed += 1;
        }
        Err(error) => {
            eprintln!("agent-runtime-manifest self-test: {error}");
            failed += 1;
        }
    }
    // features-check self-test with synthetic minimal pages is intentionally
    // not included: the real pages live outside the repository.
    if failed == 0 {
        println!("gb7-tools self-test: ok");
        0
    } else {
        1
    }
}

fn run() -> Result<u8, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let first = args.first().map(String::as_str).unwrap_or("");
    let rest = &args[1..];
    let help = |text: &str| -> u8 {
        let _ = writeln!(io::stdout(), "{text}");
        0
    };
    match first {
        "-h" | "--help" => Ok(help(USAGE)),
        "self-test" | "--self-test" => Ok(self_test_all()),
        "generate-features" | "generate" => match cmd_generate_features(rest) {
            Ok(code) => Ok(code),
            Err(error) => {
                eprintln!("generate-features: {error}");
                Ok(2)
            }
        },
        "features-check" | "gb7-features-check" => match cmd_features_check(rest) {
            Ok(code) => Ok(code),
            Err(error) => {
                eprintln!("features-check: {error}");
                Ok(2)
            }
        },
        "desktop-features-check" | "gb7-desktop-features-check" => {
            match cmd_desktop_features_check(rest) {
                Ok(code) => Ok(code),
                Err(error) => {
                    eprintln!("desktop-features-check: {error}");
                    Ok(2)
                }
            }
        }
        "agent-runtime-manifest" => cmd_manifest(rest),
        "asset" | "merge" | "verify" => {
            let mut arguments = vec![first.to_string()];
            arguments.extend(rest.iter().cloned());
            cmd_manifest(&arguments)
        }
        other => {
            eprintln!("{USAGE}");
            eprintln!("gb7-tools: error: invalid choice: '{other}'");
            Ok(2)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("gb7-tools: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> PathBuf {
        find_root()
    }

    #[test]
    fn render_matches_checked_in_page() -> Result<(), String> {
        let root = repo_root();
        let record = load_record(&root.join("desktop/gb7/features.json"))?;
        let rendered = render_features(&record)?;
        let actual = fs::read_to_string(root.join("desktop/gb7/index.html"))
            .map_err(|error| error.to_string())?;
        if rendered != actual {
            return Err("rendered GB7 page differs from desktop/gb7/index.html".to_string());
        }
        Ok(())
    }

    #[test]
    fn desktop_features_contract_passes() -> Result<(), String> {
        let root = repo_root();
        let code = run_desktop_features_check(
            &root.join("desktop/gb7/features.json"),
            &root.join("desktop/gb7/index.html"),
            &root,
        );
        if code != 0 {
            return Err(format!("desktop features check returned {code}"));
        }
        Ok(())
    }

    #[test]
    fn parity_page_checks_reject_gap_language() -> Result<(), String> {
        let errors = check_parity_scripts("<strong>1</strong> gap")?;
        if errors.is_empty() {
            return Err("stale gap page was accepted".to_string());
        }
        let clean = "TS-11 Coverage matrix (43/43) 11 scripts 43 capabilities";
        let errors = check_parity_scripts(clean)?;
        if !errors.is_empty() {
            return Err(format!("clean scripts page rejected: {errors:?}"));
        }
        Ok(())
    }

    #[test]
    fn manifest_sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn manifest_validation_rejects_traversal_and_bad_fingerprint() -> Result<(), String> {
        let sha = "a".repeat(64);
        let manifest = json!({
            "schema_version": 1,
            "runtime_version": "1.0.0",
            "release_tag": "gbgov-agent-runtime-v1.0.0",
            "commit": "0".repeat(40),
            "built_at": "2026-11-26T00:00:00Z",
            "debian_snapshot": "20261120T000000Z",
            "assets": {
                "wsl_rootfs": {
                    "kind": "wsl-rootfs",
                    "file": "../evil",
                    "size": 1,
                    "sha256": sha.clone(),
                    "arch": "x86_64",
                    "distro_name": "GeneralBotsLite",
                    "compression": "gzip",
                    "debian_suite": "trixie",
                    "incus_version": "6.0.4-2"
                },
                "workspace_image": {
                    "kind": "incus-image",
                    "file": "workspace.tar.xz",
                    "size": 1,
                    "sha256": sha.clone(),
                    "arch": "x86_64",
                    "incus_fingerprint": "f".repeat(64),
                    "alias": "gb-workspace-office",
                    "profile": "office",
                    "provisioned_marker": "v7-office",
                    "format": "unified",
                    "compression": "xz"
                }
            }
        });
        let problems = validate_manifest(&manifest);
        if !problems.iter().any(|p| p.contains("plain file name")) {
            return Err("path traversal not rejected".to_string());
        }
        if !problems.iter().any(|p| p.contains("incus_fingerprint")) {
            return Err("fingerprint mismatch not rejected".to_string());
        }
        Ok(())
    }

    #[test]
    fn manifest_self_test_runs_clean() -> Result<(), String> {
        if manifest_self_test()? != 0 {
            return Err("manifest self-test failed".to_string());
        }
        Ok(())
    }

    #[test]
    fn desktop_self_test_runs_clean() -> Result<(), String> {
        if desktop_self_test()? != 0 {
            return Err("desktop self-test failed".to_string());
        }
        Ok(())
    }
}
