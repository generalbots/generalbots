//! Offline ISO/IEC 27001 assurance-evidence gate (#3583).
//!
//! Port of scripts/check_iso27001_assurance.py: keeps code references, CI
//! results, approved processes and operating records separate.

use regex::{Regex, RegexBuilder};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_INDEX: &str = "security/assurance/evidence-index.example.json";
const COMPLIANCE: &str = "botbook/src/09-security/compliance-requirements.md";
const PRODUCTION: &str = "botbook/src/09-security/production-verification.md";
const SOC2: &str = "botbook/src/09-security/soc2-compliance.md";
const EDITIONS: &str = "botbook/editions";

const CLAIM_AREAS: [&str; 4] = ["access_control", "release_signing", "backups", "monitoring"];
const STATES: [&str; 6] = [
    "documented",
    "implemented",
    "independently_tested",
    "operating_over_time",
    "expired",
    "unverified",
];
const REQUIRED_ENTRY: [&str; 13] = [
    "id",
    "scope",
    "claim_area",
    "control",
    "period",
    "owner_role",
    "test_method",
    "revision",
    "result",
    "next_review",
    "restricted_artifact_ref",
    "states",
    "claims",
];
const CLAIM_KINDS: [&str; 4] = [
    "code_reference",
    "ci_result",
    "approved_process",
    "operating_record",
];
const TEST_METHODS: [&str; 7] = [
    "automated_test",
    "code_review",
    "ci_run",
    "restore_drill",
    "penetration_test",
    "sample_review",
    "skipped",
];
const RESULTS: [&str; 6] = [
    "pass",
    "fail",
    "effective",
    "ineffective",
    "skipped",
    "unverified",
];

const FORBIDDEN: &str = r#"(?i)(?:ISO(?:/IEC)? 27001|SOC 2)\s+(?:certified|compliant|attested)|we\s+(?:are|hold)\s+(?:ISO(?:/IEC)? 27001|SOC 2)|certification\s+achieved|attestation\s+achieved|SOC 2 Type II report|production[- ]ready|"overall_status"\s*:\s*"compliant""#;
const EMAIL: &str = r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b";
const IPV4: &str = r"\b(?:\d{1,3}\.){3}\d{1,3}\b";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Date {
    year: i32,
    month: u32,
    day: u32,
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn parse_date_str(value: &str) -> Option<Date> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return None;
    }
    let year: i32 = value.get(0..4)?.parse().ok()?;
    let month: u32 = value.get(5..7)?.parse().ok()?;
    let day: u32 = value.get(8..10)?.parse().ok()?;
    if year < 1 || !(1..=12).contains(&month) {
        return None;
    }
    let limit = days_in_month(year, month);
    if day < 1 || day > limit {
        return None;
    }
    Some(Date { year, month, day })
}

fn parse_date(value: Option<&Value>) -> Option<Date> {
    value.and_then(Value::as_str).and_then(parse_date_str)
}

fn civil_from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if month <= 2 { year + 1 } else { year };
    Date {
        year: year as i32,
        month,
        day,
    }
}

fn current_date() -> Date {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    civil_from_days(days)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        absolute
    } else {
        normalized
    }
}

fn posix(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn py_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(other) => other.to_string(),
    }
}

fn py_repr(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::String(text)) => {
            format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
        }
        Some(other) => other.to_string(),
    }
}

fn check_period(
    period: Option<&Value>,
    where_label: &str,
    today: Date,
    current: bool,
) -> (Option<Date>, Option<Date>, Vec<String>) {
    let Some(Value::Object(period)) = period else {
        return (
            None,
            None,
            vec![format!("{where_label}: period must be an object")],
        );
    };
    let start = parse_date(period.get("start"));
    let end = parse_date(period.get("end"));
    let (Some(start_date), Some(end_date)) = (start, end) else {
        return (
            start,
            end,
            vec![format!("{where_label}: period start/end must be ISO dates")],
        );
    };
    if start_date > end_date {
        return (
            start,
            end,
            vec![format!(
                "{where_label}: invalid operating period is inverted (start {start_date} is after end {end_date})"
            )],
        );
    }
    if current && end_date < today {
        return (
            start,
            end,
            vec![format!(
                "{where_label}: invalid operating period is expired (ended {end_date}, today {today})"
            )],
        );
    }
    if current && start_date > today {
        return (
            start,
            end,
            vec![format!(
                "{where_label}: invalid operating period is in the future (starts {start_date}, today {today})"
            )],
        );
    }
    (start, end, Vec::new())
}

fn read(root: &Path, rel: &Path) -> String {
    fs::read_to_string(root.join(rel)).unwrap_or_default()
}

fn load_json(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn check_index(doc: &Map<String, Value>, label: &str, today: Date) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    if doc.get("schema").and_then(Value::as_str)
        != Some("generalbots.assurance.evidence-index/1.0")
    {
        errors.push(format!(
            "{label}: schema must be generalbots.assurance.evidence-index/1.0"
        ));
    }
    if doc.get("classification").and_then(Value::as_str) != Some("restricted") {
        errors.push(format!("{label}: classification must be restricted"));
    }
    if parse_date(doc.get("as_of")).is_none() {
        errors.push(format!("{label}: as_of must be an ISO date"));
    }
    let entries = match doc.get("entries") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => {
            errors.push(format!("{label}: entries must be a non-empty list"));
            return errors;
        }
    };

    let mut areas: BTreeSet<&str> = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        let number = index + 1;
        let where_label = format!("{label}: entry {number}");
        let Value::Object(entry) = entry else {
            errors.push(format!("{where_label}: must be an object"));
            continue;
        };
        let missing: Vec<&str> = REQUIRED_ENTRY
            .iter()
            .copied()
            .filter(|key| !entry.contains_key(*key))
            .collect();
        if !missing.is_empty() {
            errors.push(format!("{where_label}: missing {}", missing.join(", ")));
            continue;
        }
        let area = entry.get("claim_area");
        match area.and_then(Value::as_str) {
            Some(name) if CLAIM_AREAS.contains(&name) => {
                areas.insert(name);
            }
            _ => errors.push(format!(
                "{where_label}: claim_area {} is not sampled",
                py_repr(area)
            )),
        }
        for key in ["id", "scope", "control", "owner_role", "revision"] {
            let valid = entry
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty());
            if !valid {
                errors.push(format!(
                    "{where_label}: {key} must be a non-empty string"
                ));
            }
        }
        let test_method = entry.get("test_method");
        if !test_method
            .and_then(Value::as_str)
            .is_some_and(|name| TEST_METHODS.contains(&name))
        {
            errors.push(format!(
                "{where_label}: unknown test_method {}",
                py_repr(test_method)
            ));
        }
        let result = entry.get("result");
        if !result
            .and_then(Value::as_str)
            .is_some_and(|name| RESULTS.contains(&name))
        {
            errors.push(format!(
                "{where_label}: unknown result {}",
                py_repr(result)
            ));
        }
        let artifact_ref = py_str(entry.get("restricted_artifact_ref"));
        if !artifact_ref.starts_with("restricted://") {
            errors.push(format!(
                "{where_label}: restricted_artifact_ref must start restricted://"
            ));
        }

        let operating_claim = entry
            .get("states")
            .and_then(Value::as_object)
            .and_then(|states| states.get("operating_over_time"))
            == Some(&Value::Bool(true));
        let period = entry.get("period");
        let (_, end, period_problems) =
            check_period(period, &where_label, today, operating_claim);
        errors.extend(period_problems);
        let next_review = parse_date(entry.get("next_review"));
        match next_review {
            None => errors.push(format!(
                "{where_label}: next_review must be an ISO date"
            )),
            Some(next) => {
                if end.is_some_and(|end_date| next <= end_date) {
                    errors.push(format!(
                        "{where_label}: next_review must be after the review period"
                    ));
                }
            }
        }

        let states = match entry.get("states") {
            Some(Value::Object(states)) => states,
            _ => {
                errors.push(format!("{where_label}: states must be an object"));
                continue;
            }
        };
        let keys_ok = states.len() == STATES.len()
            && STATES.iter().all(|key| states.contains_key(*key));
        if !keys_ok {
            errors.push(format!(
                "{where_label}: states must contain exactly {}",
                STATES.join(", ")
            ));
        }
        if !STATES
            .iter()
            .all(|key| matches!(states.get(*key), Some(Value::Bool(_))))
        {
            errors.push(format!("{where_label}: every state must be a boolean"));
            continue;
        }

        let claims = match entry.get("claims") {
            Some(Value::Object(claims)) => claims,
            _ => {
                errors.push(format!("{where_label}: claims must be an object"));
                continue;
            }
        };
        for kind in CLAIM_KINDS {
            let present = match claims.get(kind) {
                Some(Value::String(text)) => !text.is_empty(),
                Some(Value::Object(map)) => !map.is_empty(),
                _ => false,
            };
            if !present {
                errors.push(format!("{where_label}: claims.{kind} is missing"));
            }
        }
        let record = claims.get("operating_record");
        if let Some(Value::Object(record)) = record {
            let state = record.get("state").and_then(Value::as_str);
            if !matches!(
                state,
                Some("operating_over_time" | "expired" | "unverified")
            ) {
                errors.push(format!(
                    "{where_label}: operating_record.state is invalid"
                ));
            }
            let reference = py_str(record.get("reference"));
            if !(reference.starts_with("restricted://") || reference.starts_with("none")) {
                errors.push(format!(
                    "{where_label}: operating_record.reference must be restricted:// or none"
                ));
            }
            let record_period = record.get("period");
            let record_current = operating_claim || state == Some("operating_over_time");
            let (_, _, record_problems) = check_period(
                record_period,
                &format!("{where_label}: operating_record"),
                today,
                record_current,
            );
            errors.extend(record_problems);
        }

        let operating = states.get("operating_over_time") == Some(&Value::Bool(true));
        let expired = states.get("expired") == Some(&Value::Bool(true));
        let unverified = states.get("unverified") == Some(&Value::Bool(true));
        let independently_tested =
            states.get("independently_tested") == Some(&Value::Bool(true));
        if expired && operating {
            errors.push(format!(
                "{where_label}: an expired artifact cannot be operating_over_time"
            ));
        }
        if unverified && operating {
            errors.push(format!(
                "{where_label}: an unverified entry cannot be operating_over_time"
            ));
        }
        if entry.get("test_method").and_then(Value::as_str) == Some("skipped")
            && (operating || independently_tested)
        {
            errors.push(format!(
                "{where_label}: a skipped test cannot be tested or operating"
            ));
        }
        if matches!(
            entry.get("result").and_then(Value::as_str),
            Some("skipped" | "unverified")
        ) && operating
        {
            errors.push(format!(
                "{where_label}: a skipped/unverified result cannot be operating_over_time"
            ));
        }
        if operating {
            if !independently_tested {
                errors.push(format!(
                    "{where_label}: operating_over_time requires independently_tested"
                ));
            }
            let record_ok = match record {
                Some(Value::Object(map)) => {
                    map.get("state").and_then(Value::as_str) == Some("operating_over_time")
                }
                _ => false,
            };
            if !record_ok {
                errors.push(format!(
                    "{where_label}: operating_over_time requires a current operating_record"
                ));
            }
            if let Some(Value::Object(map)) = record {
                let reference = py_str(map.get("reference"));
                if !reference.starts_with("restricted://") {
                    errors.push(format!(
                        "{where_label}: operating_over_time needs a restricted artifact"
                    ));
                }
            }
        }
    }

    let missing_areas: Vec<&str> = CLAIM_AREAS
        .iter()
        .copied()
        .filter(|area| !areas.contains(area))
        .collect();
    if !missing_areas.is_empty() {
        errors.push(format!(
            "{label}: no sampled entry for {}",
            missing_areas.join(", ")
        ));
    }
    errors
}

fn check_compliance(text: &str, today: Date) -> Vec<String> {
    let mut errors = Vec::new();
    let label = COMPLIANCE;
    let required = [
        "### Assurance states",
        "## Sampled claims (redacted)",
        "## Redacted assurance summary",
        "Documented",
        "Implemented",
        "Independently tested",
        "Operating over time",
        "Expired",
        "Unverified",
        "expired artifact",
        "skipped test",
        "operating evidence",
        "code reference",
        "CI result",
        "approved process",
        "operating record",
        "Access control",
        "Release signing",
        "Backups",
        "Monitoring",
        "Owner role:",
        "Review period:",
        "Next review:",
        "restricted://assurance/",
        "not an ISO 27001 certification",
        "not a SOC 2 examination result",
        "not production readiness",
    ];
    let lowered = text.to_lowercase();
    for marker in required {
        if !lowered.contains(&marker.to_lowercase()) {
            errors.push(format!("{label}: missing marker '{marker}'"));
        }
    }
    let updated_rx = Regex::new(r"\*\*Last Updated\*\*:\s*(\d{4}-\d{2}-\d{2})").ok();
    let review_rx = Regex::new(r"\*\*Next Review\*\*:\s*(\d{4}-\d{2}-\d{2})").ok();
    let updated = updated_rx.as_ref().and_then(|rx| rx.captures(text));
    let updated_date = updated
        .as_ref()
        .and_then(|cap| cap.get(1))
        .and_then(|m| parse_date_str(m.as_str()));
    let review = review_rx.as_ref().and_then(|rx| rx.captures(text));
    if updated.is_none() || updated_date.is_none() {
        errors.push(format!(
            "{label}: Document Control needs an ISO Last Updated date"
        ));
    }
    match review.as_ref().and_then(|cap| cap.get(1)) {
        None => errors.push(format!(
            "{label}: Document Control needs an ISO Next Review date"
        )),
        Some(raw) => match parse_date_str(raw.as_str()) {
            None => errors.push(format!(
                "{label}: Document Control needs an ISO Next Review date"
            )),
            Some(date) if date <= today => {
                errors.push(format!(
                    "{label}: Next Review is expired ({})",
                    raw.as_str()
                ));
            }
            _ => {}
        },
    }
    errors
}

fn check_production(text: &str, today: Date) -> Vec<String> {
    let label = PRODUCTION;
    let mut errors = Vec::new();
    let required = [
        "Evidence class:",
        "independently tested, point-in-time",
        "not an operating-over-time record",
        "Assessment date:",
        "Owner role:",
        "Review period:",
        "Next review:",
        "Restricted evidence reference:",
        "restricted://assurance/",
        "does not establish ISO 27001 certification",
        "does not establish a SOC 2 examination result",
        "does not establish production readiness",
    ];
    let lowered = text.to_lowercase();
    for marker in required {
        if !lowered.contains(&marker.to_lowercase()) {
            errors.push(format!("{label}: missing marker '{marker}'"));
        }
    }
    let assessment_rx = RegexBuilder::new(r"Assessment date:\s*(\d{4}-\d{2}-\d{2})")
        .case_insensitive(true)
        .build()
        .ok()
        .and_then(|rx| rx.captures(text));
    let assessment_raw = assessment_rx.as_ref().and_then(|cap| cap.get(1));
    let assessment_date = assessment_raw.and_then(|m| parse_date_str(m.as_str()));
    match (assessment_raw, assessment_date) {
        (None, _) => errors.push(format!("{label}: Assessment date is missing")),
        (Some(raw), None) => errors.push(format!(
            "{label}: Assessment date is not a real ISO date ({})",
            raw.as_str()
        )),
        (Some(raw), Some(date)) if date > today => errors.push(format!(
            "{label}: Assessment date {} is in the future (today {today})",
            raw.as_str()
        )),
        _ => {}
    }

    let review_rx = RegexBuilder::new(r"Next review:\s*\**\s*(\d{4}-\d{2}-\d{2})")
        .case_insensitive(true)
        .build()
        .ok()
        .and_then(|rx| rx.captures(text));
    let review_raw = review_rx.as_ref().and_then(|cap| cap.get(1));
    let review_date = review_raw.and_then(|m| parse_date_str(m.as_str()));
    match (review_raw, review_date) {
        (None, _) => errors.push(format!("{label}: Next review is missing")),
        (Some(raw), None) => errors.push(format!(
            "{label}: Next review is not a real ISO date ({})",
            raw.as_str()
        )),
        (Some(_), Some(date)) => {
            if let Some(assessment) =
                assessment_date.filter(|assessment| date <= *assessment)
            {
                errors.push(format!(
                    "{label}: Next review {date} must be after the assessment date {assessment}"
                ));
            }
            if date <= today {
                errors.push(format!("{label}: Next review is expired ({date})"));
            }
        }
    }
    errors
}

fn check_soc2(text: &str) -> Vec<String> {
    let label = SOC2;
    let mut errors = Vec::new();
    let required = [
        "Assessment state: no assessment",
        "illustrative response shape",
        "not an attestation",
        "does not establish ISO 27001 certification",
        "does not establish production readiness",
        "not a certification",
    ];
    let lowered = text.to_lowercase();
    for marker in required {
        if !lowered.contains(&marker.to_lowercase()) {
            errors.push(format!("{label}: missing marker '{marker}'"));
        }
    }
    errors
}

fn is_edition_content_json(name: &str) -> bool {
    name.starts_with("content.en.") && name.ends_with(".json")
}

fn check_editions(root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let editions = root.join(EDITIONS);
    let Ok(read_dir) = fs::read_dir(&editions) else {
        return errors;
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in read_dir.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(children) = fs::read_dir(&dir) else {
            continue;
        };
        for child in children.flatten() {
            let path = child.path();
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_edition_content_json)
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    for path in paths {
        let rel = path
            .strip_prefix(root)
            .map(posix)
            .unwrap_or_else(|_| posix(&path));
        let Some(doc) = load_json(&path) else {
            errors.push(format!("{rel}: cannot parse JSON"));
            continue;
        };
        for (key, value) in &doc {
            let Value::String(text) = value else {
                continue;
            };
            let lowered_key = key.to_lowercase();
            if !["security", "compliance", "audit", "assurance"]
                .iter()
                .any(|token| lowered_key.contains(token))
            {
                continue;
            }
            if !text.contains("ISO 27001") && !text.contains("SOC 2") {
                continue;
            }
            let lowered = text.to_lowercase();
            let disclaimer = [
                "not certifications",
                "not an attestation",
                "does not hold",
                "not an audit",
                "no assessment",
            ];
            if !disclaimer.iter().any(|phrase| lowered.contains(phrase)) {
                errors.push(format!(
                    "{rel}:{key}: compliance claim lacks a disclaimer (not certifications / not an attestation / does not hold / no assessment)"
                ));
            }
        }
    }
    errors
}

fn check_published(root: &Path, today: Date) -> Vec<String> {
    let mut errors = Vec::new();
    let compliance_rel = Path::new(COMPLIANCE);
    let production_rel = Path::new(PRODUCTION);
    let soc2_rel = Path::new(SOC2);
    let compliance = read(root, compliance_rel);
    let production = read(root, production_rel);
    let soc2 = read(root, soc2_rel);
    let texts: [(&Path, &String); 3] = [
        (compliance_rel, &compliance),
        (production_rel, &production),
        (soc2_rel, &soc2),
    ];
    let forbidden_rx = RegexBuilder::new(FORBIDDEN)
        .case_insensitive(true)
        .build()
        .ok();
    for (rel, text) in texts {
        if text.is_empty() {
            errors.push(format!("{}: missing or unreadable", posix(rel)));
            continue;
        }
        if forbidden_rx.as_ref().is_some_and(|rx| rx.is_match(text)) {
            errors.push(format!(
                "{}: unsupported certification or production claim",
                posix(rel)
            ));
        }
    }
    let compliance_summary = compliance
        .split_once("## Redacted assurance summary")
        .map(|(_, rest)| rest)
        .unwrap_or(&compliance);
    let compliance_summary = compliance_summary
        .split_once("\n## ")
        .map(|(head, _)| head)
        .unwrap_or(compliance_summary);
    let production_summary = production
        .split_once("## Scope")
        .map(|(head, _)| head)
        .unwrap_or(&production);
    let soc2_summary = soc2
        .split_once("## Overview")
        .map(|(head, _)| head)
        .unwrap_or(&soc2);
    let summaries: [(&Path, &str); 3] = [
        (compliance_rel, compliance_summary),
        (production_rel, production_summary),
        (soc2_rel, soc2_summary),
    ];
    let email_rx = Regex::new(EMAIL).ok();
    let ipv4_rx = Regex::new(IPV4).ok();
    for (rel, summary) in summaries {
        if email_rx.as_ref().is_some_and(|rx| rx.is_match(summary)) {
            errors.push(format!(
                "{}: personal email address in the assurance summary",
                posix(rel)
            ));
        }
        if ipv4_rx.as_ref().is_some_and(|rx| rx.is_match(summary)) {
            errors.push(format!(
                "{}: internal IP address in the assurance summary",
                posix(rel)
            ));
        }
    }
    errors.extend(check_compliance(&compliance, today));
    errors.extend(check_production(&production, today));
    errors.extend(check_soc2(&soc2));
    errors.extend(check_editions(root));
    errors
}

fn index_errors(index_path: &Path, today: Date) -> Vec<String> {
    let doc = load_json(index_path);
    let mut errors = Vec::new();
    match &doc {
        Some(map) => errors.extend(check_index(map, &posix(index_path), today)),
        None => errors.push(format!(
            "{}: missing or unreadable index",
            posix(index_path)
        )),
    }
    errors
}

// Fixtures exercise both parts. The real publication gate runs in BotBook CI.
fn run(root: &Path, index_path: &Path, today: Date) -> Vec<String> {
    let mut errors = index_errors(index_path, today);
    errors.extend(check_published(root, today));
    errors
}

fn fixture_entry(area: &str, operating: bool, period: Option<Value>) -> Value {
    let period = period.unwrap_or_else(|| {
        if operating {
            json!({"start": "2026-10-01", "end": "2026-12-31"})
        } else {
            json!({"start": "2026-07-01", "end": "2026-09-30"})
        }
    });
    json!({
        "id": format!("{area}-2026Q3"),
        "scope": "repository:test",
        "claim_area": area,
        "control": format!("{area} control"),
        "period": period.clone(),
        "owner_role": "Security lead",
        "test_method": "automated_test",
        "revision": "abcdef123",
        "result": "pass",
        "next_review": "2027-01-15",
        "restricted_artifact_ref": format!("restricted://assurance/{area}"),
        "states": {
            "documented": true,
            "implemented": true,
            "independently_tested": true,
            "operating_over_time": operating,
            "expired": false,
            "unverified": !operating,
        },
        "claims": {
            "code_reference": "botserver/src/lib.rs",
            "ci_result": "unit-tests pass",
            "approved_process": "policy",
            "operating_record": {
                "state": if operating { "operating_over_time" } else { "unverified" },
                "reference": format!("restricted://assurance/{area}"),
                "period": period,
            },
        },
    })
}

fn fixture_documents(compliance_extra: &str, production_extra: &str) -> Vec<(&'static str, String)> {
    let compliance = format!(
        "# Compliance\n### Assurance states\nDocumented Implemented Independently tested Operating over time Expired Unverified\nAn expired artifact or a skipped test never satisfies operating evidence.\n## Sampled claims (redacted)\n| Claim | code reference | CI result | approved process | operating record |\n| Access control | a | b | c | d |\n| Release signing | a | b | c | d |\n| Backups | a | b | c | d |\n| Monitoring | a | b | c | d |\n## Redacted assurance summary\nOwner role: Security lead. Review period: 2026-07-01..2026-09-30. Next review: 2027-01-15.\nrestricted://assurance/AC not an ISO 27001 certification, not a SOC 2 examination result, not production readiness.\n**Last Updated**: 2026-12-13\n**Next Review**: 2027-06-13\n{compliance_extra}"
    );
    let production = format!(
        "# Production\nEvidence class: independently tested, point-in-time\nnot an operating-over-time record\nAssessment date: 2026-11-06\nOwner role: Security lead. Review period: 2026-11-06. Next review: 2027-05-06.\nRestricted evidence reference: restricted://assurance/production\ndoes not establish ISO 27001 certification\ndoes not establish a SOC 2 examination result\ndoes not establish production readiness\n{production_extra}"
    );
    let soc2 = "# SOC 2\nAssessment state: no assessment\nThe JSON is an illustrative response shape, not an attestation.\nIt does not establish ISO 27001 certification. It does not establish production readiness either.\nThis is not a certification.\n".to_string();
    let edition = r#"{"09-security/compliance-audit": "ISO 27001 frameworks are not certifications."}"#.to_string();
    vec![
        (COMPLIANCE, compliance),
        (PRODUCTION, production),
        (SOC2, soc2),
        ("botbook/editions/ops/content.en.p09.json", edition),
    ]
}

fn write_tree(base: &Path, docs: &[(&str, String)], index: &Value) -> Result<PathBuf, String> {
    for (rel, text) in docs {
        let path = base.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&path, text).map_err(|error| error.to_string())?;
    }
    let index_path = base.join(DEFAULT_INDEX);
    if let Some(parent) = index_path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let serialized = serde_json::to_string(index).map_err(|error| error.to_string())?;
    fs::write(&index_path, serialized).map_err(|error| error.to_string())?;
    Ok(index_path)
}

fn write_doc_index(root: &Path, docs: &[(&str, String)], index: &Value) -> PathBuf {
    match write_tree(root, docs, index) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("self-test setup error: {error}");
            root.join(DEFAULT_INDEX)
        }
    }
}

fn self_test() -> u8 {
    let today = match parse_date_str("2026-12-13") {
        Some(date) => date,
        None => return 1,
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = env::temp_dir().join(format!(
        "check-iso27001-assurance-selftest-{}-{stamp}",
        std::process::id()
    ));
    if fs::create_dir_all(&root).is_err() {
        println!("check_iso27001_assurance self-test: FAIL (setup)");
        return 1;
    }
    let mut checks = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut expect = |name: &str, condition: bool, checks: &mut usize| {
        *checks += 1;
        if !condition {
            failures.push(name.to_string());
        }
    };

    let entries: Vec<Value> = CLAIM_AREAS
        .iter()
        .map(|area| fixture_entry(area, false, None))
        .collect();
    let good = json!({
        "schema": "generalbots.assurance.evidence-index/1.0",
        "classification": "restricted",
        "as_of": "2026-12-13",
        "entries": entries,
    });
    let index = write_doc_index(&root, &fixture_documents("", ""), &good);
    let good_errors = run(&root, &index, today);
    if !good_errors.is_empty() {
        println!(
            "self-test fixture errors: {}",
            good_errors.join("; ")
        );
    }
    expect("good tree passes", good_errors.is_empty(), &mut checks);

    let mut operating = good.clone();
    if let Some(entries) = operating.get_mut("entries").and_then(Value::as_array_mut) {
        if let Some(first) = entries.first_mut() {
            *first = fixture_entry("access_control", true, None);
        }
    }
    let operating_path = root.join("operating.json");
    if let Ok(serialized) = serde_json::to_string(&operating) {
        let _ = fs::write(&operating_path, serialized);
    }
    expect(
        "current operating evidence passes",
        run(&root, &operating_path, today).is_empty(),
        &mut checks,
    );

    let period_cases: [(&str, &str, &str, Option<&str>); 6] = [
        ("valid", "2026-10-01", "2026-12-31", None),
        ("starts today", "2026-12-13", "2026-12-31", None),
        ("ends today", "2026-11-01", "2026-12-13", None),
        ("expired", "2026-07-01", "2026-09-30", Some("expired")),
        ("future", "2027-01-01", "2027-01-10", Some("future")),
        ("inverted", "2026-12-31", "2026-10-01", Some("inverted")),
    ];
    for (name, start, end, reason) in period_cases {
        let mut case = operating.clone();
        let period = json!({"start": start, "end": end});
        if let Some(entries) = case.get_mut("entries").and_then(Value::as_array_mut) {
            if let Some(first) = entries.first_mut() {
                *first = fixture_entry("access_control", true, Some(period));
            }
        }
        let file_name = format!("period-{}.json", name.replace(' ', "-"));
        let case_path = root.join(file_name);
        if let Ok(serialized) = serde_json::to_string(&case) {
            let _ = fs::write(&case_path, serialized);
        }
        let case_errors = run(&root, &case_path, today);
        match reason {
            None => expect(
                &format!("{name} operating period passes"),
                case_errors.is_empty(),
                &mut checks,
            ),
            Some(needle) => expect(
                &format!("{name} operating period fails with explicit reason"),
                case_errors.iter().any(|error| error.contains(needle)),
                &mut checks,
            ),
        }
    }

    let mut expired = operating.clone();
    if let Some(state) = expired
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .and_then(|entries| entries.first_mut())
        .and_then(|entry| entry.get_mut("states"))
        .and_then(Value::as_object_mut)
    {
        state.insert("expired".to_string(), Value::Bool(true));
    }
    let expired_path = root.join("expired.json");
    if let Ok(serialized) = serde_json::to_string(&expired) {
        let _ = fs::write(&expired_path, serialized);
    }
    expect(
        "expired artifact cannot be operating",
        run(&root, &expired_path, today)
            .iter()
            .any(|error| error.contains("expired artifact")),
        &mut checks,
    );

    let mut skipped = operating.clone();
    if let Some(entry) = skipped
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .and_then(|entries| entries.first_mut())
        .and_then(Value::as_object_mut)
    {
        entry.insert("test_method".to_string(), Value::String("skipped".to_string()));
    }
    let skipped_path = root.join("skipped.json");
    if let Ok(serialized) = serde_json::to_string(&skipped) {
        let _ = fs::write(&skipped_path, serialized);
    }
    expect(
        "skipped test cannot be operating",
        run(&root, &skipped_path, today)
            .iter()
            .any(|error| error.contains("skipped test")),
        &mut checks,
    );

    let mut missing = good.clone();
    if let Some(entry) = missing
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .and_then(|entries| entries.first_mut())
        .and_then(Value::as_object_mut)
    {
        entry.remove("owner_role");
    }
    let missing_path = root.join("missing.json");
    if let Ok(serialized) = serde_json::to_string(&missing) {
        let _ = fs::write(&missing_path, serialized);
    }
    expect(
        "missing owner role fails",
        !run(&root, &missing_path, today).is_empty(),
        &mut checks,
    );

    let mut uncovered = good.clone();
    if let Some(entries) = uncovered.get_mut("entries").and_then(Value::as_array_mut) {
        entries.truncate(3);
    }
    let uncovered_path = root.join("uncovered.json");
    if let Ok(serialized) = serde_json::to_string(&uncovered) {
        let _ = fs::write(&uncovered_path, serialized);
    }
    expect(
        "missing sampled claim fails",
        !run(&root, &uncovered_path, today).is_empty(),
        &mut checks,
    );

    let bad_doc_root = root.join("bad-doc");
    let bad_index = write_doc_index(
        &bad_doc_root,
        &fixture_documents("ISO 27001 certified.", ""),
        &good,
    );
    expect(
        "positive certification claim fails",
        !run(&bad_doc_root, &bad_index, today).is_empty(),
        &mut checks,
    );

    let mut stale_docs = fixture_documents("", "");
    for (rel, text) in &mut stale_docs {
        if *rel == COMPLIANCE {
            *text = text.replace(
                "**Next Review**: 2027-06-13",
                "**Next Review**: 2026-01-01",
            );
        }
    }
    let stale_root = root.join("stale");
    let stale_index = write_doc_index(&stale_root, &stale_docs, &good);
    expect(
        "expired document review fails",
        !run(&stale_root, &stale_index, today).is_empty(),
        &mut checks,
    );

    let mut refreshed_docs = fixture_documents("", "");
    for (rel, text) in &mut refreshed_docs {
        if *rel == PRODUCTION {
            *text = text
                .replace("Assessment date: 2026-11-06", "Assessment date: 2026-12-01")
                .replace("Next review: 2027-05-06", "Next review: 2027-06-01");
        }
    }
    let refreshed_root = root.join("refreshed");
    let refreshed_index = write_doc_index(&refreshed_root, &refreshed_docs, &good);
    expect(
        "refreshed assessment date passes",
        run(&refreshed_root, &refreshed_index, today).is_empty(),
        &mut checks,
    );

    let mut invalid_docs = fixture_documents("", "");
    for (rel, text) in &mut invalid_docs {
        if *rel == PRODUCTION {
            *text = text.replace("Assessment date: 2026-11-06", "Assessment date: 2027-02-30");
        }
    }
    let invalid_root = root.join("invalid-date");
    let invalid_index = write_doc_index(&invalid_root, &invalid_docs, &good);
    expect(
        "invalid calendar date fails with explicit reason",
        run(&invalid_root, &invalid_index, today)
            .iter()
            .any(|error| error.contains("not a real ISO date")),
        &mut checks,
    );

    let overdue_cases: [(&str, &str); 2] = [
        ("exact production review due date", "2027-05-06"),
        ("production review day after due date", "2027-05-07"),
    ];
    for (name, check_day_text) in overdue_cases {
        let check_day = match parse_date_str(check_day_text) {
            Some(date) => date,
            None => continue,
        };
        let overdue_root = root.join(format!("overdue-{check_day_text}"));
        let overdue_index = write_doc_index(&overdue_root, &fixture_documents("", ""), &good);
        expect(
            &format!("{name} fails"),
            run(&overdue_root, &overdue_index, check_day)
                .iter()
                .any(|error| error.contains("Next review is expired")),
            &mut checks,
        );
    }

    let mut bad_edition = fixture_documents("", "");
    for (rel, text) in &mut bad_edition {
        if rel.contains("content.en.p09.json") {
            *text = r#"{"09-security/compliance-audit": "SOC 2 compliant."}"#.to_string();
        }
    }
    let edition_root = root.join("edition");
    let edition_index = write_doc_index(&edition_root, &bad_edition, &good);
    expect(
        "edition claim without disclaimer fails",
        !run(&edition_root, &edition_index, today).is_empty(),
        &mut checks,
    );

    drop(expect);
    let _ = fs::remove_dir_all(&root);
    if !failures.is_empty() {
        println!(
            "check_iso27001_assurance self-test: FAIL ({}/{})",
            failures.len(),
            checks
        );
        for failure in &failures {
            println!("  - {failure}");
        }
        1
    } else {
        println!("check_iso27001_assurance self-test: PASS ({checks}/{checks})");
        0
    }
}

fn parse_args(args: &[String]) -> Result<(PathBuf, PathBuf, Date, bool), u8> {
    let mut root_arg: Option<String> = None;
    let mut index_arg: Option<String> = None;
    let mut today_arg: Option<String> = None;
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let take_value = |name: &str, index: &mut usize| -> Result<String, u8> {
            *index += 1;
            args.get(*index).cloned().ok_or_else(|| {
                eprintln!("error: argument {name}: expected one argument");
                2u8
            })
        };
        match arg {
            "--self-test" => self_test_flag = true,
            "--root" => root_arg = Some(take_value("--root", &mut index)?),
            "--index" => index_arg = Some(take_value("--index", &mut index)?),
            "--today" => today_arg = Some(take_value("--today", &mut index)?),
            "-h" | "--help" => {
                println!("usage: check-iso27001-assurance [--root ROOT] [--index INDEX] [--today YYYY-MM-DD] [--self-test]");
                return Err(0);
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root_arg = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--index=") {
                    index_arg = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--today=") {
                    today_arg = Some(value.to_string());
                } else {
                    eprintln!("error: unrecognized arguments: {other}");
                    return Err(2);
                }
            }
        }
        index += 1;
    }
    let root_raw = root_arg.unwrap_or_else(|| repo_root().to_string_lossy().into_owned());
    let root = resolve_root(Path::new(&root_raw));
    let index_path = match index_arg {
        Some(value) => PathBuf::from(value),
        None => root.join(DEFAULT_INDEX),
    };
    let today = match today_arg {
        Some(value) => match parse_date_str(&value) {
            Some(date) => date,
            None => {
                eprintln!("error: --today must be an ISO date");
                return Err(2);
            }
        },
        None => current_date(),
    };
    Ok((root, index_path, today, self_test_flag))
}

pub(crate) fn run_cli(args: &[String]) -> i32 {
    let (_root, index, today, self_test_flag) = match parse_args(args) {
        Ok(values) => values,
        Err(code) => return i32::from(code),
    };
    if self_test_flag {
        return i32::from(self_test());
    }
    let errors = index_errors(&index, today);
    if !errors.is_empty() {
        println!("check_iso27001_assurance: FAIL ({} problem(s))", errors.len());
        for error in &errors {
            println!("  - {error}");
        }
        return 1;
    }
    println!("check_iso27001_assurance: OK - evidence states and assessment dates");
    0
}

pub(crate) fn run_self_test() -> i32 {
    i32::from(self_test())
}

pub(crate) fn run_index_rules(args: &[String]) -> i32 {
    let (_, index, today, _) = match parse_args(args) {
        Ok(values) => values,
        Err(0) => return 0,
        Err(code) => return i32::from(code),
    };
    let Some(doc) = load_json(&index) else {
        println!("{}: missing or unreadable index", posix(&index));
        return 1;
    };
    let errors = check_index(&doc, &posix(&index), today);
    if errors.is_empty() {
        println!("index_rules: OK");
        return 0;
    }
    for error in &errors {
        println!("{error}");
    }
    1
}

pub(crate) fn run_publication_rules(args: &[String]) -> i32 {
    let (root, _, today, _) = match parse_args(args) {
        Ok(values) => values,
        Err(0) => return 0,
        Err(code) => return i32::from(code),
    };
    let errors = check_published(&root, today);
    if errors.is_empty() {
        println!("publication_rules: OK");
        return 0;
    }
    for error in &errors {
        println!("{error}");
    }
    1
}
