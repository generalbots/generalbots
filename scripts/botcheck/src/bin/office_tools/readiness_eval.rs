//! Evaluation engine for the #3727 release-readiness report.

use super::codec::{iso_from_epoch, normalize_path, now_epoch};
use super::core::py_repr;
use super::readiness_manifest::{
    ALLOWED_DECISIONS, FAIL, GAP, PASS, PRESENT, UNRUN,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

static NULL_VALUE: Value = Value::Null;

pub fn sanitize(text: &str, root: &Path) -> String {
    let root_text = root.to_string_lossy();
    let root_ref: &str = &root_text;
    let with_slash = format!("{root_ref}/");
    text.replace(with_slash.as_str(), "")
        .replace(root_ref, ".")
        .trim()
        .to_string()
}

pub fn clip(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_string();
    }
    let mut out: String = chars.into_iter().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn meaningful_tail(output: &str, root: &Path) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    for marker in ["TOTAL:", "RESULT:", "GATE:", "assertions:", "SUMMARY:"] {
        for line in lines.iter().rev() {
            if line.contains(marker) {
                return clip(&sanitize(line, root), 160);
            }
        }
    }
    for line in lines.iter().rev() {
        if line.chars().all(|ch| ch == '=' || ch == '-') || line == "```" {
            continue;
        }
        return clip(&sanitize(line, root), 160);
    }
    "no output".to_string()
}

fn read_stream<R: Read + Send + 'static>(mut reader: R) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        match reader.read_to_end(&mut buffer) {
            Ok(_) => buffer,
            Err(_) => Vec::new(),
        }
    })
}

pub fn run_command(
    command: &[String],
    timeout_s: i64,
    root: &Path,
) -> (Option<i32>, String, String) {
    if command.is_empty() {
        return (None, String::new(), "cannot run: empty command".to_string());
    }
    let mut process = match Command::new(&command[0])
        .args(&command[1..])
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(process) => process,
        Err(error) => return (None, String::new(), format!("cannot run: {error}")),
    };
    let stdout_handle = process.stdout.take().map(|stream| read_stream(stream));
    let stderr_handle = process.stderr.take().map(|stream| read_stream(stream));
    let started = Instant::now();
    let timeout = Duration::from_secs(timeout_s.max(0) as u64);
    let mut timed_out = false;
    let mut exit_code: Option<i32> = None;
    loop {
        match process.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code();
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    let _ = process.kill();
                    let _ = process.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break,
        }
    }
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    if let Some(handle) = stdout_handle {
        if let Ok(bytes) = handle.join() {
            stdout = bytes;
        }
    }
    if let Some(handle) = stderr_handle {
        if let Ok(bytes) = handle.join() {
            stderr = bytes;
        }
    }
    if timed_out {
        return (None, String::new(), format!("timed out after {timeout_s}s"));
    }
    let code = exit_code.unwrap_or(-1);
    let mut output = String::from_utf8_lossy(&stdout).to_string();
    output.push_str(&String::from_utf8_lossy(&stderr));
    (Some(code), output, String::new())
}

pub fn failure_tail(output: &str, root: &Path) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    for line in lines.iter().rev() {
        if line.contains("TOTAL:") {
            return clip(&sanitize(line, root), 160);
        }
    }
    for line in lines.iter().rev() {
        if line.contains("passed,") && line.contains("failed") {
            return clip(&sanitize(line, root), 160);
        }
    }
    let failures: Vec<&String> = lines
        .iter()
        .filter(|line| line.starts_with("FAIL") || line.starts_with("BROKEN"))
        .collect();
    if !failures.is_empty() {
        let prefix = if failures.len() > 1 {
            format!("{} failing line(s); ", failures.len())
        } else {
            String::new()
        };
        return format!("{prefix}{}", clip(&sanitize(failures[0].as_str(), root), 160));
    }
    for line in lines.iter().rev() {
        if line.contains("RESULT:") {
            return clip(&sanitize(line, root), 160);
        }
    }
    meaningful_tail(output, root)
}

fn string_list(spec: &Value, key: &str) -> Vec<String> {
    match spec.get(key).and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    }
}

fn is_identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn contains_source_marker(text: &str, marker: &str) -> bool {
    if marker.is_empty() {
        return false;
    }
    let mut offset = 0usize;
    while let Some(found) = text[offset..].find(marker) {
        let start = offset + found;
        let end = start + marker.len();
        let before_ok = text[..start]
            .chars()
            .next_back()
            .map(|ch| !is_identifier_char(ch))
            .unwrap_or(true);
        let after_ok = text[end..]
            .chars()
            .next()
            .map(|ch| !is_identifier_char(ch))
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        offset = end;
    }
    false
}

pub fn classify_command(
    spec: &Value,
    result: &(Option<i32>, String, String),
    root: &Path,
) -> (String, String) {
    let (rc, output, error) = result;
    let rc = match rc {
        Some(value) => *value,
        None => return (GAP.to_string(), sanitize(error, root)),
    };
    if rc != 0 {
        return (
            FAIL.to_string(),
            format!("rc={rc}; {}", failure_tail(output, root)),
        );
    }
    for marker in string_list(spec, "gap_output") {
        if output.contains(marker.as_str()) {
            return (
                GAP.to_string(),
                format!("self-declared unproven: '{}'", marker),
            );
        }
    }
    for marker in string_list(spec, "forbid_output") {
        if output.contains(marker.as_str()) {
            return (
                FAIL.to_string(),
                format!("output contains '{}'; {}", marker, meaningful_tail(output, root)),
            );
        }
    }
    for marker in string_list(spec, "require_output") {
        if !output.contains(marker.as_str()) {
            return (
                FAIL.to_string(),
                format!("missing expected output '{}'", marker),
            );
        }
    }
    (
        PASS.to_string(),
        meaningful_tail(output, root),
    )
}

fn get<'a>(data: &'a Value, dotted: &str) -> Option<&'a Value> {
    let mut current = data;
    for part in dotted.split('.') {
        current = current.as_object()?.get(part)?;
    }
    Some(current)
}

fn is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        _ => false,
    }
}

fn is_number(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Number(_)))
}

fn as_f64(value: &Value) -> Option<f64> {
    value.as_f64()
}

fn py_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Null => "None".to_string(),
        other => other.to_string(),
    }
}

fn value_is_int(value: Option<&Value>, expected: i64) -> bool {
    match value {
        Some(Value::Number(number)) => number
            .as_i64()
            .map(|value| value == expected)
            .unwrap_or_else(|| number.as_f64().map(|value| value == expected as f64).unwrap_or(false)),
        _ => false,
    }
}

fn build_matches(data: &Value, build: &Value) -> Option<String> {
    let revision = get(data, "build.revision");
    let dirty = get(data, "build.dirty");
    let revision_text = match revision.and_then(Value::as_str) {
        Some(text) if !text.is_empty() => text,
        _ => return Some("record has no build.revision".to_string()),
    };
    let build_revision = build.get("revision").and_then(Value::as_str);
    match build_revision {
        None | Some("") | Some("unknown") => {
            return Some("this checkout has no usable git revision".to_string())
        }
        Some(value) => {
            if revision_text != value {
                return Some(format!(
                    "record build {revision_text} != evaluated build {value}"
                ));
            }
        }
    }
    if dirty != Some(&Value::Bool(false)) {
        return Some("record was produced from a dirty tree".to_string());
    }
    None
}

fn validate_decision(data: &Value, spec: &Value) -> (Vec<String>, Vec<String>) {
    let mut gaps = Vec::new();
    let mut fails = Vec::new();
    if !value_is_int(data.get("issue"), 3727) {
        gaps.push("issue must be 3727".to_string());
    }
    if data.get("slo_ref").and_then(Value::as_str) != Some("ops/office-slo.yaml") {
        gaps.push("slo_ref must be ops/office-slo.yaml".to_string());
    }
    let decision = data.get("decision").and_then(Value::as_str);
    let required_decision = spec
        .get("required_decision")
        .and_then(Value::as_str)
        .unwrap_or("supported");
    match decision {
        Some(value) if ALLOWED_DECISIONS.contains(&value) => {
            if value != required_decision {
                let decision_value = data.get("decision").cloned().unwrap_or(Value::Null);
                let required_value = spec
                    .get("required_decision")
                    .cloned()
                    .unwrap_or_else(|| Value::String(required_decision.to_string()));
                fails.push(format!(
                    "decision is {}, not {}",
                    py_repr(&decision_value),
                    py_repr(&required_value)
                ));
            }
        }
        _ => {
            gaps.push(format!(
                "decision must be one of {}",
                ALLOWED_DECISIONS.join(", ")
            ));
        }
    }
    let counts_ok = get(data, "fixture.counts")
        .and_then(Value::as_object)
        .map(|counts| !counts.is_empty())
        .unwrap_or(false);
    if !counts_ok {
        gaps.push("fixture.counts must be a non-empty object".to_string());
    }
    let user_mix_ok = get(data, "profile.user_mix")
        .and_then(Value::as_str)
        .map(|text| !text.is_empty())
        .unwrap_or(false);
    if !user_mix_ok {
        gaps.push("profile.user_mix must describe the synthetic user mix".to_string());
    }
    let p95 = get(data, "measurements.p95_ms");
    let p99 = get(data, "measurements.p99_ms");
    if is_number(p95) && is_number(p99) {
        if let (Some(a), Some(b)) = (p95.and_then(as_f64), p99.and_then(as_f64)) {
            if a > b {
                fails.push(format!(
                    "p95 {} exceeds p99 {}",
                    p95.map(py_str).unwrap_or_default(),
                    p99.map(py_str).unwrap_or_default()
                ));
            }
        }
    }
    let accepted = get(data, "edits.accepted");
    let durable = get(data, "edits.durable");
    if is_number(accepted) && is_number(durable) {
        if let (Some(a), Some(b)) = (accepted.and_then(as_f64), durable.and_then(as_f64)) {
            if b > a {
                fails.push(format!(
                    "durable edits {} exceed accepted edits {}",
                    durable.map(py_str).unwrap_or_default(),
                    accepted.map(py_str).unwrap_or_default()
                ));
            }
        }
    }
    let ref_ok = data
        .get("evidence_ref")
        .and_then(Value::as_str)
        .map(|value| {
            value.starts_with("private:")
                || value.starts_with("restricted:")
                || value.starts_with("repo:")
        })
        .unwrap_or(false);
    if !ref_ok {
        gaps.push("evidence_ref must start with private:, restricted: or repo:".to_string());
    }
    if data.get("measured") != Some(&Value::Bool(true)) {
        gaps.push("measured must be true".to_string());
    }
    (gaps, fails)
}

fn validate_control(data: &Value, spec: &Value) -> (Vec<String>, Vec<String>) {
    let mut gaps = Vec::new();
    let expected_issue = spec
        .get("equals")
        .and_then(Value::as_array)
        .and_then(|rules| {
            rules.iter().find(|rule| {
                rule.get("field").and_then(Value::as_str) == Some("issue")
            })
        })
        .and_then(|rule| rule.get("value"));
    if let Some(expected) = expected_issue {
        if !expected.is_null() && data.get("issue") != Some(expected) {
            gaps.push(format!("issue must be {}", py_str(expected)));
        }
    }
    if data.get("status").and_then(Value::as_str) != Some("pass") {
        gaps.push("status must be pass".to_string());
    }
    let ref_ok = data
        .get("evidence_ref")
        .and_then(Value::as_str)
        .map(|value| value.starts_with("private:") || value.starts_with("restricted:"))
        .unwrap_or(false);
    if !ref_ok {
        gaps.push("control evidence_ref must start with private: or restricted:".to_string());
    }
    (gaps, Vec::new())
}

fn validate_visual(data: &Value, _spec: &Value) -> (Vec<String>, Vec<String>) {
    let mut gaps = Vec::new();
    if !value_is_int(data.get("issue"), 3677) {
        gaps.push("issue must be 3677".to_string());
    }
    let viewports_ok = data
        .get("viewports")
        .and_then(Value::as_array)
        .map(|items| !items.is_empty())
        .unwrap_or(false);
    if !viewports_ok {
        gaps.push("viewports must be a non-empty list".to_string());
    }
    for key in ["dark_mode", "dynamic_loading"] {
        if !data.get(key).map(Value::is_boolean).unwrap_or(false) {
            gaps.push(format!("{key} must be a boolean"));
        }
    }
    if data.get("result").and_then(Value::as_str) != Some("pass") {
        gaps.push("result must be pass".to_string());
    }
    let ref_ok = data
        .get("evidence_ref")
        .and_then(Value::as_str)
        .map(|value| {
            value.starts_with("private:")
                || value.starts_with("restricted:")
                || value.starts_with("repo:")
        })
        .unwrap_or(false);
    if !ref_ok {
        gaps.push("evidence_ref must start with private:, restricted: or repo:".to_string());
    }
    (gaps, Vec::new())
}

fn evaluate_artifact(spec: &Value, root: &Path, build: &Value) -> (String, String, Option<bool>) {
    let path_text = spec.get("path").and_then(Value::as_str).unwrap_or("");
    let path = root.join(path_text);
    if !path.is_file() {
        return (
            GAP.to_string(),
            format!("missing evidence artifact {path_text}"),
            None,
        );
    }
    let data = match fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|error| error.to_string()))
    {
        Ok(data) => data,
        Err(error) => {
            return (
                GAP.to_string(),
                format!("artifact is unreadable: {error}"),
                None,
            )
        }
    };
    if !data.is_object() {
        return (
            GAP.to_string(),
            "artifact must be a JSON object".to_string(),
            None,
        );
    }
    let mut revision_match: Option<bool> = None;
    if let (Some(record_revision), Some(build_revision)) = (
        get(&data, "build.revision").and_then(Value::as_str),
        build.get("revision").and_then(Value::as_str),
    ) {
        if !build_revision.is_empty() && build_revision != "unknown" {
            revision_match = Some(record_revision == build_revision);
        }
    }
    let mut gaps = Vec::new();
    let mut fails = Vec::new();
    let declared = data.get("schema");
    let schema = spec.get("schema").and_then(Value::as_str);
    if matches!(
        schema,
        Some("decision-v1" | "control-evidence-v1" | "visual-comparison-v1")
    ) {
        if declared.and_then(Value::as_str) != schema {
            gaps.push(format!("schema must be '{}'", schema.unwrap_or("")));
        }
    } else {
        let allowed = declared.is_none()
            || declared == Some(&Value::Null)
            || declared.and_then(Value::as_str) == schema;
        if !allowed {
            gaps.push(format!("schema must be absent or '{}'", schema.unwrap_or("")));
        }
    }
    for field in string_list(spec, "required_fields") {
        if is_empty(get(&data, &field)) {
            gaps.push(format!("missing/empty {field}"));
        }
    }
    for field in string_list(spec, "require_true") {
        if get(&data, &field) != Some(&Value::Bool(true)) {
            gaps.push(format!("{field} must be true"));
        }
    }
    if let Some(rules) = spec.get("equals").and_then(Value::as_array) {
        for rule in rules {
            let field = rule.get("field").and_then(Value::as_str).unwrap_or("");
            let required = match rule.get("value") {
                Some(value) => value,
                None => &NULL_VALUE,
            };
            match get(&data, field) {
                None => gaps.push(format!("missing {field}")),
                Some(actual) if actual != required => fails.push(format!(
                    "{field} is {}, required {}",
                    py_repr(actual),
                    py_repr(required)
                )),
                _ => {}
            }
        }
    }
    if let Some(rules) = spec.get("thresholds").and_then(Value::as_array) {
        for rule in rules {
            let field = rule.get("field").and_then(Value::as_str).unwrap_or("");
            let value = get(&data, field);
            if !is_number(value) {
                gaps.push(format!("{field} must be numeric"));
                continue;
            }
            let number = value.and_then(as_f64).unwrap_or(0.0);
            if let Some(minimum) = rule.get("min").filter(|value| value.is_number()) {
                let min_value = minimum.as_f64().unwrap_or(0.0);
                if number < min_value {
                    fails.push(format!(
                        "{field} {} < minimum {}",
                        value.map(py_str).unwrap_or_default(),
                        py_str(minimum)
                    ));
                }
            }
            if let Some(maximum) = rule.get("max").filter(|value| value.is_number()) {
                let max_value = maximum.as_f64().unwrap_or(0.0);
                if number > max_value {
                    fails.push(format!(
                        "{field} {} > maximum {}",
                        value.map(py_str).unwrap_or_default(),
                        py_str(maximum)
                    ));
                }
            }
        }
    }
    if spec.get("build_match").and_then(Value::as_bool) == Some(true) {
        if let Some(mismatch) = build_matches(&data, build) {
            gaps.push(mismatch);
        }
    }
    let (extra_gaps, extra_fails) = match schema {
        Some("decision-v1") => validate_decision(&data, spec),
        Some("control-evidence-v1") => validate_control(&data, spec),
        Some("visual-comparison-v1") => validate_visual(&data, spec),
        _ => (Vec::new(), Vec::new()),
    };
    gaps.extend(extra_gaps);
    fails.extend(extra_fails);
    if !fails.is_empty() {
        return (FAIL.to_string(), fails.join("; "), revision_match);
    }
    if !gaps.is_empty() {
        return (GAP.to_string(), gaps.join("; "), revision_match);
    }
    (
        PASS.to_string(),
        "validated measured record".to_string(),
        revision_match,
    )
}

pub fn evaluate_evidence(
    spec: &Value,
    root: &Path,
    run: bool,
    cache: &mut HashMap<Vec<String>, (Option<i32>, String, String)>,
    build: &Value,
    ci_dir: Option<&Path>,
) -> Result<Value, String> {
    let id = spec.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let kind = spec.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
    let class = spec.get("class").and_then(Value::as_str).unwrap_or("").to_string();
    let command = string_list(spec, "command");
    let mut status = GAP.to_string();
    let mut detail = "unknown evidence kind".to_string();
    let mut evidence_state = "unverified".to_string();
    let mut revision_match: Option<bool> = None;
    match kind.as_str() {
        "command" => {
            if !run {
                status = UNRUN.to_string();
                detail = "not executed (pass --run to execute offline checks)".to_string();
                evidence_state = "unrun".to_string();
            } else {
                let key = command.clone();
                if !cache.contains_key(&key) {
                    let timeout = spec
                        .get("timeout_s")
                        .and_then(Value::as_i64)
                        .unwrap_or(300);
                    let result = run_command(&command, timeout, root);
                    cache.insert(key.clone(), result);
                }
                if let Some(result) = cache.get(&key) {
                    let (classified_status, classified_detail) = classify_command(spec, result, root);
                    status = classified_status;
                    detail = classified_detail;
                    evidence_state = match status.as_str() {
                        PASS => "verified".to_string(),
                        FAIL => "completed_negative".to_string(),
                        _ => "unverified".to_string(),
                    };
                }
            }
        }
        "file" => {
            let path_text = spec.get("path").and_then(Value::as_str).unwrap_or("");
            let path = root.join(path_text);
            if !path.is_file() {
                detail = format!("missing source file {path_text}");
                evidence_state = "missing_input".to_string();
            } else {
                let text = match fs::read(&path) {
                    Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                    Err(_) => String::new(),
                };
                let missing: Vec<String> = string_list(spec, "markers")
                    .into_iter()
                    .filter(|marker| !text.contains(marker.as_str()))
                    .collect();
                if !missing.is_empty() {
                    status = GAP.to_string();
                    detail = format!("missing marker(s): {}", missing.join(", "));
                    evidence_state = "incomplete_source".to_string();
                } else {
                    status = PRESENT.to_string();
                    detail = "file/markers present (source-only, not executed)".to_string();
                    evidence_state = "source_only".to_string();
                }
            }
        }
        "rust_test" => {
            let path_text = spec.get("path").and_then(Value::as_str).unwrap_or("");
            let path = root.join(path_text);
            if !path.is_file() {
                detail = format!("missing Rust regression test {path_text}");
                evidence_state = "missing_input".to_string();
            } else {
                let text = match fs::read(&path) {
                    Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                    Err(_) => String::new(),
                };
                let missing: Vec<String> = string_list(spec, "markers")
                    .into_iter()
                    .filter(|marker| !contains_source_marker(&text, marker.as_str()))
                    .collect();
                if !missing.is_empty() {
                    status = GAP.to_string();
                    detail = format!("missing test marker(s): {}", missing.join(", "));
                    evidence_state = "incomplete_source".to_string();
                } else if let Some(dir) = ci_dir {
                    let result = super::readiness_ci::evaluate_rust_test_ci(spec, dir, build);
                    status = result.status;
                    detail = result.detail;
                    evidence_state = result.state;
                    revision_match = result.revision_match;
                } else {
                    status = GAP.to_string();
                    detail =
                        "Rust regression present but not executed (cargo is out of scope)".to_string();
                    evidence_state = "source_only".to_string();
                }
            }
        }
        "artifact" => {
            let (classified_status, classified_detail, found_revision) =
                evaluate_artifact(spec, root, build);
            status = classified_status;
            detail = classified_detail;
            revision_match = found_revision;
            evidence_state = if status == PASS {
                "verified".to_string()
            } else if status == FAIL {
                "completed_negative".to_string()
            } else if detail.starts_with("missing evidence artifact") {
                "missing_input".to_string()
            } else if detail.starts_with("artifact is unreadable") {
                "unverified".to_string()
            } else {
                "unverified".to_string()
            };
        }
        "external" => {
            status = GAP.to_string();
            detail = "opaque external attestation; this offline report cannot verify it".to_string();
            evidence_state = "unverified".to_string();
        }
        _ => {}
    }
    Ok(json!({
        "id": id,
        "kind": kind,
        "class": class,
        "status": status,
        "detail": detail,
        "evidence_state": evidence_state,
        "revision_match": revision_match,
        "command": command,
    }))
}

fn claim_status(claim: &Value, required: &[Value]) -> (String, String) {
    if required.is_empty() {
        return (GAP.to_string(), "no required evidence".to_string());
    }
    let fails: Vec<&Value> = required
        .iter()
        .filter(|item| item.get("status").and_then(Value::as_str) == Some(FAIL))
        .collect();
    if !fails.is_empty() {
        let detail = fails
            .iter()
            .map(|item| {
                format!(
                    "{}: {}",
                    item.get("id").and_then(Value::as_str).unwrap_or(""),
                    item.get("detail").and_then(Value::as_str).unwrap_or("")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        return (FAIL.to_string(), detail);
    }
    let required_class = claim
        .get("required_class")
        .and_then(Value::as_str)
        .unwrap_or("");
    for item in required {
        if item.get("kind").and_then(Value::as_str) == Some("rust_test")
            && required_class != "runtime"
        {
            return (
                GAP.to_string(),
                format!(
                    "{}: CI rust_test result only satisfies a runtime claim",
                    item.get("id").and_then(Value::as_str).unwrap_or("")
                ),
            );
        }
    }
    let gaps: Vec<&Value> = required
        .iter()
        .filter(|item| item.get("status").and_then(Value::as_str) != Some(PASS))
        .collect();
    if !gaps.is_empty() {
        let detail = gaps
            .iter()
            .map(|item| {
                format!(
                    "{}: {}",
                    item.get("id").and_then(Value::as_str).unwrap_or(""),
                    item.get("detail").and_then(Value::as_str).unwrap_or("")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        return (GAP.to_string(), detail);
    }
    let rank_of = |item: &Value| -> i64 {
        item.get("class")
            .and_then(Value::as_str)
            .and_then(super::readiness_manifest::rank)
            .unwrap_or(-1)
    };
    let best = required.iter().map(|item| rank_of(item)).max().unwrap_or(-1);
    let required_rank = super::readiness_manifest::rank(required_class).unwrap_or(-1);
    if best < required_rank {
        let mut best_item = required
            .first()
            .and_then(|item| item.get("class"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let mut best_item_rank = required.first().map(|item| rank_of(item)).unwrap_or(-1);
        for item in required.iter().skip(1) {
            let rank = rank_of(item);
            if rank > best_item_rank {
                best_item_rank = rank;
                best_item = item.get("class").and_then(Value::as_str).unwrap_or("");
            }
        }
        return (
            GAP.to_string(),
            format!("only {best_item} evidence; requires {required_class}"),
        );
    }
    (
        PASS.to_string(),
        format!(
            "{} required check(s) executed at {required_class}",
            required.len()
        ),
    )
}

pub fn evaluate(
    manifest: &Value,
    root: &Path,
    run: bool,
    build: Option<&Value>,
) -> Result<Value, String> {
    evaluate_with_ci(manifest, root, run, build, None)
}

pub fn evaluate_with_ci(
    manifest: &Value,
    root: &Path,
    run: bool,
    build: Option<&Value>,
    ci_dir: Option<&Path>,
) -> Result<Value, String> {
    let root = normalize_path(root);
    let build_value = match build {
        Some(value) => value.clone(),
        None => super::readiness::build_info(&root),
    };
    let mut cache: HashMap<Vec<String>, (Option<i32>, String, String)> = HashMap::new();
    let mut evaluations: HashMap<String, Value> = HashMap::new();
    if let Some(evidence) = manifest.get("evidence").and_then(Value::as_array) {
        for spec in evidence {
            let item = evaluate_evidence(spec, &root, run, &mut cache, &build_value, ci_dir)?;
            let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            evaluations.insert(id, item);
        }
    }
    let inventory_item = |item: &Value| -> Value {
        json!({
            "id": item.get("id").cloned().unwrap_or(Value::Null),
            "kind": item.get("kind").cloned().unwrap_or(Value::Null),
            "class": item.get("class").cloned().unwrap_or(Value::Null),
            "status": item.get("status").cloned().unwrap_or(Value::Null),
            "evidence_state": item.get("evidence_state").cloned().unwrap_or(Value::Null),
            "revision_match": item.get("revision_match").cloned().unwrap_or(Value::Null),
            "reason": item.get("detail").cloned().unwrap_or(Value::Null),
        })
    };
    let mut claims: Vec<Value> = Vec::new();
    let mut inventory: Vec<Value> = Vec::new();
    if let Some(claim_list) = manifest.get("claims").and_then(Value::as_array) {
        let missing_reference = |reference: &str| -> Value {
            json!({
                "id": reference,
                "kind": "reference",
                "class": Value::Null,
                "status": GAP,
                "detail": format!("unknown evidence reference {reference}"),
                "evidence_state": "missing_input",
                "revision_match": Value::Null,
                "command": [],
            })
        };
        for claim in claim_list {
            let required: Vec<Value> = string_list(claim, "requires")
                .into_iter()
                .map(|reference| {
                    evaluations
                        .get(&reference)
                        .cloned()
                        .unwrap_or_else(|| missing_reference(&reference))
                })
                .collect();
            let support: Vec<Value> = string_list(claim, "support")
                .into_iter()
                .map(|reference| {
                    evaluations
                        .get(&reference)
                        .cloned()
                        .unwrap_or_else(|| missing_reference(&reference))
                })
                .collect();
            let (status, detail) = claim_status(claim, &required);
            let required_states: Vec<&str> = required
                .iter()
                .filter_map(|item| item.get("evidence_state").and_then(Value::as_str))
                .collect();
            let inventory_state = if status == PASS {
                "verified"
            } else if status == FAIL {
                "completed_negative"
            } else if required_states.contains(&"missing_input")
                || required_states.contains(&"incomplete_source")
            {
                "missing_input"
            } else if required_states.contains(&"source_only") {
                "source_only"
            } else if required_states.contains(&"unrun") {
                "unrun"
            } else {
                "unverified"
            };
            let revisions: Vec<Option<bool>> = required
                .iter()
                .map(|item| item.get("revision_match").and_then(Value::as_bool))
                .collect();
            let revision_match = if revisions.iter().any(|value| *value == Some(false)) {
                Some(false)
            } else if !revisions.is_empty() && revisions.iter().all(|value| *value == Some(true)) {
                Some(true)
            } else {
                None
            };
            let required_inventory: Vec<Value> =
                required.iter().map(|item| inventory_item(item)).collect();
            let support_inventory: Vec<Value> =
                support.iter().map(|item| inventory_item(item)).collect();
            inventory.push(json!({
                "id": claim.get("id").cloned().unwrap_or(Value::Null),
                "section": claim.get("section").cloned().unwrap_or(Value::Null),
                "required_class": claim.get("required_class").cloned().unwrap_or(Value::Null),
                "owners": claim.get("owners").cloned().unwrap_or(Value::Null),
                "revision_match": revision_match,
                "evidence_state": inventory_state,
                "reason": detail,
                "required": required_inventory,
                "support": support_inventory,
            }));
            claims.push(json!({
                "id": claim.get("id").cloned().unwrap_or(Value::Null),
                "section": claim.get("section").cloned().unwrap_or(Value::Null),
                "title": claim.get("title").cloned().unwrap_or(Value::Null),
                "owners": claim.get("owners").cloned().unwrap_or(Value::Null),
                "required_class": claim.get("required_class").cloned().unwrap_or(Value::Null),
                "acceptance": claim.get("acceptance").cloned().unwrap_or(Value::Null),
                "status": status,
                "detail": detail,
                "required": required,
                "support": support,
            }));
        }
    }
    let passed = claims
        .iter()
        .filter(|claim| claim.get("status").and_then(Value::as_str) == Some(PASS))
        .count();
    let failed = claims
        .iter()
        .filter(|claim| claim.get("status").and_then(Value::as_str) == Some(FAIL))
        .count();
    let gapped = claims
        .iter()
        .filter(|claim| claim.get("status").and_then(Value::as_str) == Some(GAP))
        .count();
    let baseline = manifest
        .get("baseline_revision")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let result = if failed == 0 && gapped == 0 {
        "RELEASE READY"
    } else {
        "NOT RELEASE READY"
    };
    let mut build_report = build_value.as_object().cloned().unwrap_or_default();
    let revision_matches = build_report
        .get("revision")
        .and_then(Value::as_str)
        .map(|revision| revision == baseline)
        .unwrap_or(false);
    build_report.insert(
        "baseline_revision".to_string(),
        Value::String(baseline),
    );
    build_report.insert(
        "baseline_drift".to_string(),
        Value::Bool(!revision_matches),
    );
    let gap_list: Vec<Value> = claims
        .iter()
        .filter(|claim| claim.get("status").and_then(Value::as_str) == Some(GAP))
        .map(|claim| {
            json!({
                "id": claim.get("id").cloned().unwrap_or(Value::Null),
                "title": claim.get("title").cloned().unwrap_or(Value::Null),
                "detail": claim.get("detail").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let fail_list: Vec<Value> = claims
        .iter()
        .filter(|claim| claim.get("status").and_then(Value::as_str) == Some(FAIL))
        .map(|claim| {
            json!({
                "id": claim.get("id").cloned().unwrap_or(Value::Null),
                "title": claim.get("title").cloned().unwrap_or(Value::Null),
                "detail": claim.get("detail").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let claim_count = claims.len();
    let generated = iso_from_epoch(now_epoch());
    let generated_at = if generated.ends_with('Z') {
        format!("{}+00:00", &generated[..generated.len() - 1])
    } else {
        generated
    };
    Ok(json!({
        "schema": "office-readiness-3727-v1",
        "issue": 3727,
        "generated_at": generated_at,
        "mode": if run { "executed" } else { "no-run" },
        "build": Value::Object(build_report),
        "counts": {
            "claims": claim_count,
            "PASS": passed,
            "FAIL": failed,
            "GAP": gapped,
        },
        "result": result,
        "claims": claims,
        "inventory": inventory,
        "gap_list": gap_list,
        "fail_list": fail_list,
    }))
}
