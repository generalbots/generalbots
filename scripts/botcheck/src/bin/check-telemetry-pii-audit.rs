//! Static audit for #2459: browser/office perf telemetry must not leak PII.
//!
//! Port of scripts/check_telemetry_pii_audit.py. Pure filesystem scan, no
//! network, no child processes. TELEMETRY_AUDIT_ROOT may point the scan at a
//! scratch copy of the tree; every assertion still runs unchanged.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROOT_ENV: &str = "TELEMETRY_AUDIT_ROOT";
const PERF_REL: &str = "botui/ui/suite/js/office-perf-marks.js";
const TRANSLATE_REL: &str = "botui/ui/suite/docs/modules/17_translate.js";
const COLLECT_REL: &str = "botserver/crates/botcore/src/shared/analytics/collect.rs";
const SUB_ROUTES_REL: &str =
    "botserver/src/main_module/routes/feature_merge_office/sub_routes.rs";
const RBAC_REL: &str =
    "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs";
const FORBIDDEN_TOKENS: [&str; 18] = [
    "user", "userid", "user_id", "email", "filename", "file_name", "title", "url", "uri",
    "path", "file", "file_id", "doc_id", "document_id", "tenant_id", "branch_id",
    "workbook_id", "session_id",
];

fn line_of(text: &str, offset: usize) -> usize {
    match text.get(..offset) {
        Some(prefix) => prefix.bytes().filter(|&b| b == b'\n').count() + 1,
        None => 1,
    }
}

fn locate(text: &str, needle: &str) -> String {
    match text.find(needle) {
        Some(index) => format!(":{}", line_of(text, index)),
        None => String::new(),
    }
}

fn block_after<'a>(text: &'a str, pattern: &Regex) -> (Option<&'a str>, Option<usize>) {
    let matched = match pattern.find(text) {
        Some(found) => found,
        None => return (None, None),
    };
    let open_at = match text[matched.end()..].find('{') {
        Some(offset) => matched.end() + offset,
        None => return (None, None),
    };
    let mut depth = 0usize;
    for (offset, ch) in text[open_at..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let close_at = open_at + offset;
                    return (
                        text.get(open_at + 1..close_at),
                        Some(line_of(text, matched.start())),
                    );
                }
            }
            _ => {}
        }
    }
    (None, None)
}

fn split_list(text: &str, name: &str) -> Result<Option<Vec<String>>, regex::Error> {
    let pattern = Regex::new(&format!(
        r#"(?s)var\s+{}\s*=\s*\(([^;]*?)\)\.split\(" "\)"#,
        regex::escape(name)
    ))?;
    let matched = match pattern.captures(text) {
        Some(found) => found,
        None => return Ok(None),
    };
    let content = match matched.get(1) {
        Some(group) => group.as_str(),
        None => return Ok(Some(Vec::new())),
    };
    let quoted = Regex::new(r#""([^"]*)""#)?;
    let parts: Vec<&str> = quoted
        .captures_iter(content)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str()))
        .collect();
    let joined = parts.join(" ");
    Ok(Some(joined.split_whitespace().map(str::to_string).collect()))
}

fn read_file(root: &Path, rel: &str, errors: &mut Vec<String>) -> Option<String> {
    let path = root.join(rel);
    if !path.is_file() {
        errors.push(format!("[IO] MISSING file {rel}"));
        return None;
    }
    match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) => {
            errors.push(format!("[IO] UNREADABLE file {rel} ({error})"));
            None
        }
    }
}

fn require(ok: bool, code: &str, message: &str, where_: &str, errors: &mut Vec<String>, evidence: &mut Vec<String>) {
    let suffix = if where_.is_empty() { String::new() } else { format!(" {where_}") };
    let line = format!("[{code}] {message}{suffix}");
    if ok { evidence.push(line); } else { errors.push(line); }
}

fn py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", rendered.join(", "))
}

fn py_set(set: &BTreeSet<String>) -> String {
    let rendered: Vec<String> = set.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", rendered.join(", "))
}

fn at_rel(rel: &str, line: Option<usize>) -> String {
    match line {
        Some(number) if number > 0 => format!("{rel}:{number}"),
        _ => String::new(),
    }
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let root = match env::var(ROOT_ENV) {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    let mut errors: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    let perf = read_file(&root, PERF_REL, &mut errors);
    let translate = read_file(&root, TRANSLATE_REL, &mut errors);
    let collect = read_file(&root, COLLECT_REL, &mut errors);
    let sub_routes = read_file(&root, SUB_ROUTES_REL, &mut errors);
    let rbac = read_file(&root, RBAC_REL, &mut errors);

    // --- A. closed allowlist in the JS perf module -------------------------
    if let Some(perf) = &perf {
        let apps = split_list(perf, "KNOWN_APPS")?;
        let formats = split_list(perf, "KNOWN_FORMATS")?;
        require(apps.as_ref().map_or(false, |items| items.len() >= 20), "A1",
            "KNOWN_APPS is an explicit closed allowlist (>=20 keys)",
            &format!("{PERF_REL}{}", locate(perf, "KNOWN_APPS")), &mut errors, &mut evidence);
        require(formats.as_ref().map_or(false, |items| items.iter().any(|i| i == "pdf") && items.iter().any(|i| i == "docx")),
            "A1", "KNOWN_FORMATS is an explicit closed allowlist (pdf/docx)",
            &format!("{PERF_REL}{}", locate(perf, "KNOWN_FORMATS")), &mut errors, &mut evidence);

        let (label_body, label_line) = block_after(perf, &Regex::new(r"function\s+label\s*\(")?);
        let guarded = Regex::new(r"KNOWN_APPS\.indexOf\(lower\)\s*!==\s*-1\)\s*return lower\.slice\(0,\s*maxLength \|\| 32\);\s*return NO_LABEL;")?;
        require(label_body.map_or(false, |body| guarded.is_match(body)), "A2",
            "label(): only KNOWN_APPS keys pass; unknown -> NO_LABEL",
            &at_rel(PERF_REL, label_line), &mut errors, &mut evidence);
        let (fmt_body, fmt_line) = block_after(perf, &Regex::new(r"function\s+formatLabel\s*\(")?);
        let fmt_guarded = Regex::new(r"KNOWN_FORMATS\.indexOf\(lower\)\s*!==\s*-1\s*\?\s*lower\s*:\s*NO_LABEL")?;
        require(fmt_body.map_or(false, |body| fmt_guarded.is_match(body)), "A2",
            "formatLabel(): only KNOWN_FORMATS keys pass; unknown -> NO_LABEL",
            &at_rel(PERF_REL, fmt_line), &mut errors, &mut evidence);

        let cycle_key = Regex::new(r"var\s+key\s*=\s*label\(appId,\s*\d+\)\s*;")?;
        let mark_name = Regex::new(r#""gb\.office\."\s*\+\s*entry\.key\s*\+\s*"\."\s*\+\s*stage"#)?;
        require(cycle_key.is_match(perf) && mark_name.is_match(perf), "A3",
            "cycle keys and mark names derive from the labeled app only",
            &format!("{PERF_REL}{}", locate(perf, "var key = label(")), &mut errors, &mut evidence);
        let mut for_in_targets: BTreeSet<String> = BTreeSet::new();
        for caps in Regex::new(r"for \(var \w+ in (\w+)\)")?.captures_iter(perf) {
            if let Some(target) = caps.get(1) {
                for_in_targets.insert(target.as_str().to_string());
            }
        }
        let cycles_only = for_in_targets.len() == 1 && for_in_targets.contains("cycles");
        let dynamic_forwarding = perf.contains("Object.keys(") || perf.contains("Object.entries(")
            || Regex::new(r"perf\.mark\([^;]*appId")?.is_match(perf) || !cycles_only;
        require(!dynamic_forwarding, "A4",
            "no dynamic key forwarding from arbitrary objects into marks",
            &format!("{PERF_REL} (for-in targets: {})", py_set(&for_in_targets)), &mut errors, &mut evidence);
    }

    // --- B. no PII can reach a label ---------------------------------------
    if let Some(perf) = &perf {
        let apps = split_list(perf, "KNOWN_APPS")?.unwrap_or_default();
        let formats = split_list(perf, "KNOWN_FORMATS")?.unwrap_or_default();
        let token_pattern = Regex::new(r"^[a-z0-9][a-z0-9-]{0,31}$")?;
        let mut bad_tokens: Vec<String> = Vec::new();
        for token in apps.iter().chain(formats.iter()) {
            let lowered = token.to_lowercase();
            if !token_pattern.is_match(token) || FORBIDDEN_TOKENS.contains(&lowered.as_str()) {
                bad_tokens.push(token.clone());
            }
        }
        let bad_suffix = if bad_tokens.is_empty() { String::new() } else { format!(" (bad: {})", py_list(&bad_tokens)) };
        require(bad_tokens.is_empty(), "B1",
            &format!("allowlist holds only fixed [a-z0-9-] keys, no PII field names{bad_suffix}"),
            &format!("{PERF_REL}{}", locate(perf, "KNOWN_APPS")), &mut errors, &mut evidence);
        require(apps.iter().any(|i| i == "sheet") && apps.iter().any(|i| i == "docs"), "B1",
            "office app keys sheet/docs are present as fixed labels",
            &format!("{PERF_REL}{}", locate(perf, "KNOWN_APPS")), &mut errors, &mut evidence);
        require(Regex::new(r#"typeof value !== "string" && typeof value !== "number""#)?.is_match(perf)
            && perf.contains("maxLength || 32") && perf.contains("NO_LABEL = \"unknown\""),
            "B2", "label() rejects non-scalars and bounds length to 32",
            &format!("{PERF_REL}{}", locate(perf, "function label(")), &mut errors, &mut evidence);
    }

    if let Some(collect) = &collect {
        let (body, line) = block_after(collect, &Regex::new(r"fn\s+sanitize_label\s*\(")?);
        let needles = ["'a'..='z' | '0'..='9' => c", "'A'..='Z' => c.to_ascii_lowercase()",
            "_ => '_'", "trim_matches('_')", "take(32)", "\"unknown\".to_string()"];
        require(body.map_or(false, |body| needles.iter().all(|n| body.contains(n))), "B3",
            "sanitize_label maps to bounded [a-z0-9_], trims, caps at 32",
            &at_rel(COLLECT_REL, line), &mut errors, &mut evidence);

        let (body, line) = block_after(collect, &Regex::new(r"fn\s+opaque_token\s*\(")?);
        let needles = ["DefaultHasher", ".hash(&mut hasher)", "hasher.finish()", "format!(\"{prefix}{:016x}\""];
        require(body.map_or(false, |body| needles.iter().all(|n| body.contains(n))), "B4",
            "opaque_token one-way hashes ids (DefaultHasher -> hex prefix)",
            &at_rel(COLLECT_REL, line), &mut errors, &mut evidence);

        let (body, line) = block_after(collect, &Regex::new(r"pub async fn track_office_workbook_memory\s*\(")?);
        require(body.map_or(false, |body| body.contains("opaque_token(\"wb\", workbook_id)") && body.matches("workbook_id").count() == 1),
            "B5", "workbook id reaches its label only through opaque_token('wb')",
            &at_rel(COLLECT_REL, line), &mut errors, &mut evidence);

        let (body, line) = block_after(collect, &Regex::new(r"pub async fn track_office_recalc\s*\(")?);
        let branch = Regex::new(r#"(?s)scope\.insert\(\s*"branch"[^;]*?opaque_token\("br", branch\)"#)?;
        require(body.map_or(false, |body| body.contains("sanitize_label(app)") && branch.is_match(body)), "B5",
            "recalc app is sanitized and branch is opaque_token('br')",
            &at_rel(COLLECT_REL, line), &mut errors, &mut evidence);

        for (fn_name, needle) in [("track_office_export", "sanitize_label(format)"),
            ("track_route_latency", "sanitize_label(route)")] {
            let (body, at) = block_after(collect, &Regex::new(&format!(r"pub async fn {}\s*\(", regex::escape(fn_name)))?);
            require(body.map_or(false, |body| body.contains(needle)), "B5",
                &format!("{fn_name}() labels are sanitized via {needle}"),
                &at_rel(COLLECT_REL, at), &mut errors, &mut evidence);
        }
    }

    // B6: the legacy track_message used to insert a raw user_id label.
    let (msg_body, msg_at) = match collect.as_deref() {
        Some(collect) => block_after(collect, &Regex::new(r"pub async fn track_message\s*\(")?),
        None => (None, None),
    };
    require(msg_body.map_or(false, |body| body.contains("opaque_token(\"u\"")
        && !body.replace('"', "").contains("labels.insert(user_id")), "B6",
        "track_message() hashes the user id and never emits a raw user_id label",
        &at_rel(COLLECT_REL, msg_at), &mut errors, &mut evidence);

    // --- C. failures are logged or surfaced, never silently swallowed ------
    if let Some(perf) = &perf {
        require(Regex::new(r"perf\.mark\(name\);[\s\S]{0,60}?catch")?.is_match(perf)
            && Regex::new(r"perf\.measure\(measureName[\s\S]{0,400}?catch")?.is_match(perf),
            "C1", "perf.mark()/perf.measure() have explicit error branches",
            &format!("{PERF_REL}{}", locate(perf, "try {")), &mut errors, &mut evidence);
    }

    if let Some(translate) = &translate {
        let surfaced = ["throw new Error(\"http \" + res.status)", "result === \"unavailable\"",
            "j.error", "gbLogError"].iter().all(|n| translate.contains(n));
        require(surfaced, "C2", "unavailable HTTP result is detected and logged",
            &format!("{TRANSLATE_REL}{}", locate(translate, "result === \"unavailable\"")),
            &mut errors, &mut evidence);
        require(Regex::new(r#"setSaveStatus\(\s*"Translation unavailable"\s*,\s*true\s*\)"#)?.is_match(translate),
            "C2", "unavailable endpoint is surfaced to the user, not swallowed",
            &format!("{TRANSLATE_REL}{}", locate(translate, "Translation unavailable")),
            &mut errors, &mut evidence);
    }

    if let Some(collect) = &collect {
        require(collect.contains("log::error!"), "C3",
            "backend telemetry path logs failures via log::error!",
            &format!("{COLLECT_REL}{}", locate(collect, "log::error!")), &mut errors, &mut evidence);
    }

    // --- D. /metrics wiring (mirrors check_metrics_wiring) -----------------
    if let Some(sub_routes) = &sub_routes {
        require(Regex::new(r"(?s)\.merge\([^;]{0,400}?configure_canonical\s*\(\s*\)")?.is_match(sub_routes),
            "D1", "configure_canonical() merged into the scrape router",
            &format!("{SUB_ROUTES_REL}{}", locate(sub_routes, "configure_canonical")),
            &mut errors, &mut evidence);
    }

    if let Some(rbac) = &rbac {
        for route in ["/metrics", "/api/metrics"] {
            let pattern = Regex::new(&format!(r#"RoutePermission::new\(\s*"{}"\s*,\s*"GET""#, regex::escape(route)))?;
            require(pattern.is_match(rbac), "D2", &format!("RBAC GET permission for {route} present"),
                &format!("{RBAC_REL}{}", locate(rbac, &format!("\"{route}\""))), &mut errors, &mut evidence);
        }
    }

    if !errors.is_empty() {
        println!("check_telemetry_pii_audit: FAIL");
        for message in &errors {
            println!("  - {message}");
        }
        Ok(ExitCode::FAILURE)
    } else {
        for message in &evidence {
            println!("  OK {message}");
        }
        println!("check_telemetry_pii_audit: OK - {} assertions passed (closed label allowlist, no PII in labels, failures surfaced, /metrics + RBAC GET intact)", evidence.len());
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check_telemetry_pii_audit: {error}");
            ExitCode::FAILURE
        }
    }
}
