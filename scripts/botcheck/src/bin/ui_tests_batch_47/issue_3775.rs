//! Port of `botui/ui/suite/tests/issue_3775_pilot_gate_offline.js` (#3775).
//!
//! The JavaScript test shells out to `python3 scripts/pilot_cohort.py`. This
//! port parses the same flat decision record and reimplements the pure
//! validation, admission/gate decision and rollback-plan checks in Rust.

#[cfg(test)]
mod tests {
    use crate::batch::common::{read_repo, repo_file_exists, LOCALES};
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    const CONFIG: &str = "ops/pilot-cohort.yaml";
    const STATE: &str = "ops/pilot-state.example.json";
    const NOW: &str = "2026-12-14T23:00:00Z";
    const MAX_COHORT_ACCOUNTS: i64 = 20;
    const PROOFS: [&str; 6] = [
        "writes_recovery",
        "drive_desktop",
        "office",
        "mobile",
        "enterprise_ops",
        "security",
    ];
    const FEATURES: [(&str, &str); 10] = [
        ("docs", "office"),
        ("sheets", "office"),
        ("slides", "office"),
        ("project", "office"),
        ("mail", "office"),
        ("drive", "drive_desktop"),
        ("desktop", "drive_desktop"),
        ("mobile_android", "mobile"),
        ("mobile_ios", "mobile"),
        ("xrm", "enterprise_ops"),
    ];

    #[derive(Clone)]
    struct PilotConfig {
        dotted: BTreeMap<String, Value>,
        gates: BTreeMap<String, BTreeMap<String, Value>>,
        proofs: BTreeMap<String, BTreeMap<String, Value>>,
        accounts: Vec<String>,
    }

    fn parse_dotted(text: &str) -> BTreeMap<String, Value> {
        let key_re = Regex::new(r"^([A-Za-z0-9_.-]+):\s*(.*?)\s*$").expect("valid regex");
        let mut values = BTreeMap::new();
        for line in text.lines() {
            if line.is_empty()
                || line.chars().next().map(char::is_whitespace).unwrap_or(false)
                || line.trim_start().starts_with('#')
            {
                continue;
            }
            let Some(caps) = key_re.captures(line) else { continue };
            let key = caps[1].to_string();
            let raw = caps[2].to_string();
            let value = if raw == "true" || raw == "false" {
                Value::Bool(raw == "true")
            } else if Regex::new(r"^-?\d+$").expect("valid regex").is_match(&raw) {
                Value::Number(raw.parse::<i64>().unwrap_or_default().into())
            } else {
                let unquoted = raw
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    .unwrap_or(&raw);
                Value::String(unquoted.to_string())
            };
            values.insert(key, value);
        }
        values
    }

    fn parse_gates(text: &str) -> BTreeMap<String, BTreeMap<String, Value>> {
        let re = Regex::new(r"^feature\.([a-z_]+)\.(requested|enabled|lane):\s*(\S+)\s*$")
            .expect("valid regex");
        let mut map: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
        for line in text.lines() {
            let Some(caps) = re.captures(line) else { continue };
            let name = caps[1].to_string();
            let field = caps[2].to_string();
            let raw = &caps[3];
            let value = match raw {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                other => Value::String(other.to_string()),
            };
            map.entry(name).or_default().insert(field, value);
        }
        map
    }

    fn parse_proofs(text: &str) -> BTreeMap<String, BTreeMap<String, Value>> {
        let re = Regex::new(r"^proof\.([a-z_]+)\.(state|build):\s*(\S+)\s*$")
            .expect("valid regex");
        let mut map: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
        for line in text.lines() {
            let Some(caps) = re.captures(line) else { continue };
            map.entry(caps[1].to_string())
                .or_default()
                .insert(caps[2].to_string(), Value::String(caps[3].to_string()));
        }
        map
    }

    fn parse_config(text: &str) -> PilotConfig {
        let account_re = Regex::new(r"^\s+- (pilot-account-\d+)\s*$").expect("valid regex");
        let accounts = text
            .lines()
            .filter_map(|line| account_re.captures(line).map(|caps| caps[1].to_string()))
            .collect();
        PilotConfig {
            dotted: parse_dotted(text),
            gates: parse_gates(text),
            proofs: parse_proofs(text),
            accounts,
        }
    }

    impl PilotConfig {
        fn text(&self, key: &str) -> Option<&str> {
            self.dotted.get(key).and_then(Value::as_str)
        }

        fn boolean(&self, key: &str) -> Option<bool> {
            self.dotted.get(key).and_then(Value::as_bool)
        }

        fn integer(&self, key: &str) -> Option<i64> {
            self.dotted.get(key).and_then(Value::as_i64)
        }

        fn gate_bool(&self, name: &str, field: &str) -> Option<bool> {
            self.gates.get(name).and_then(|gate| gate.get(field)).and_then(Value::as_bool)
        }

        fn gate_str(&self, name: &str, field: &str) -> Option<&str> {
            self.gates.get(name).and_then(|gate| gate.get(field)).and_then(Value::as_str)
        }

        fn proof_str(&self, lane: &str, field: &str) -> Option<&str> {
            self.proofs
                .get(lane)
                .and_then(|proof| proof.get(field))
                .and_then(Value::as_str)
        }

        fn set(&mut self, key: &str, value: Value) {
            self.dotted.insert(key.to_string(), value);
        }

        fn set_gate(&mut self, name: &str, field: &str, value: Value) {
            self.gates.entry(name.to_string()).or_default().insert(field.to_string(), value);
        }

        fn set_proof(&mut self, lane: &str, field: &str, value: Value) {
            self.proofs.entry(lane.to_string()).or_default().insert(field.to_string(), value);
        }

        fn enabled_features(&self) -> Vec<String> {
            FEATURES
                .iter()
                .filter(|(name, _)| self.gate_bool(name, "enabled") == Some(true))
                .map(|(name, _)| name.to_string())
                .collect()
        }
    }

    fn lane_for(feature: &str) -> Option<&'static str> {
        FEATURES.iter().find(|(name, _)| *name == feature).map(|(_, lane)| *lane)
    }

    fn restricted(value: Option<&str>) -> bool {
        value
            .map(|text| {
                let trimmed = text.trim();
                trimmed.starts_with("private:") || trimmed.starts_with("restricted:")
            })
            .unwrap_or(false)
    }

    fn full_sha(value: Option<&str>) -> bool {
        value
            .map(|text| Regex::new(r"^[0-9a-f]{40}$").expect("valid regex").is_match(text))
            .unwrap_or(false)
    }

    fn date_days(value: &str) -> Option<i64> {
        let date = value.split('T').next()?;
        let mut parts = date.split('-');
        let mut y: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        let d: i64 = parts.next()?.parse().ok()?;
        if m <= 2 {
            y -= 1;
        }
        let era = (if y >= 0 { y } else { y - 399 }) / 400;
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146097 + doe - 719468)
    }

    const STATUSES: [&str; 5] = ["proposed", "approved", "active", "paused", "rolled-back"];

    fn validate(config: &PilotConfig, now: &str) -> Vec<String> {
        let mut problems = Vec::new();
        if config.integer("version") != Some(1) {
            problems.push("version must be 1".to_string());
        }
        if config.integer("issue") != Some(3775) {
            problems.push("issue must be 3775".to_string());
        }
        let status = config.text("status").unwrap_or("");
        if !STATUSES.contains(&status) {
            problems.push("status is invalid".to_string());
        }
        for key in ["pilot", "owner", "decision_maker", "technical_owner", "on_call_backup"] {
            if config.text(key).map(|v| v.trim().is_empty()).unwrap_or(true) {
                problems.push(format!("{key} is required"));
            }
        }
        let approved = config.text("approved_at");
        let expires = config.text("expires_at");
        if approved.is_none() {
            problems.push("approved_at must be an ISO-8601 timestamp".to_string());
        }
        if expires.is_none() {
            problems.push("expires_at must be an ISO-8601 timestamp".to_string());
        } else if let Some(expires) = expires {
            if expires <= now {
                problems.push(format!("pilot decision expired at {expires}"));
            }
        }
        if let (Some(approved), Some(expires)) = (approved, expires) {
            if approved >= expires {
                problems.push("approved_at must be before expires_at".to_string());
            }
            if let (Some(a), Some(n)) = (date_days(approved), date_days(now)) {
                if a > n + 1 {
                    problems.push("approved_at is in the future".to_string());
                }
            }
        }
        for key in ["observation_window_hours", "approval_interval_hours"] {
            if config.integer(key).map(|v| v < 1).unwrap_or(true) {
                problems.push(format!("{key} must be a positive integer"));
            }
        }
        let build_sha = config.text("build.sha");
        if !full_sha(build_sha) {
            problems.push("build.sha must be a full 40-character commit SHA".to_string());
        }
        let digest = config.text("build.image_digest").unwrap_or("");
        if !Regex::new(r"^sha256:[0-9a-f]{64}$").expect("valid regex").is_match(digest) {
            problems.push("build.image_digest must be sha256:<64 lowercase hex>".to_string());
        }
        if config.text("build.config_revision").map(|v| v.trim().is_empty()).unwrap_or(true) {
            problems.push("build.config_revision is required".to_string());
        }
        let max_accounts = config.integer("cohort.max_accounts");
        if max_accounts.map(|v| v < 1).unwrap_or(true) {
            problems.push("cohort.max_accounts must be a positive integer".to_string());
        } else if let Some(max_accounts) = max_accounts {
            if max_accounts > MAX_COHORT_ACCOUNTS {
                problems.push(format!(
                    "cohort.max_accounts {max_accounts} exceeds the hard cap of {MAX_COHORT_ACCOUNTS}"
                ));
            }
        }
        let sessions = config.integer("cohort.max_concurrent_sessions");
        let editors = config.integer("cohort.max_concurrent_editors");
        let turns = config.integer("cohort.max_ai_turns");
        for (key, value) in [
            ("cohort.max_concurrent_sessions", sessions),
            ("cohort.max_concurrent_editors", editors),
            ("cohort.max_ai_turns", turns),
        ] {
            if value.map(|v| v < 1).unwrap_or(true) {
                problems.push(format!("{key} must be a positive integer"));
            }
        }
        if let (Some(sessions), Some(editors)) = (sessions, editors) {
            if editors > sessions {
                problems.push(
                    "cohort.max_concurrent_editors cannot exceed cohort.max_concurrent_sessions"
                        .to_string(),
                );
            }
        }
        if let Some(max_accounts) = max_accounts {
            if config.accounts.len() as i64 > max_accounts {
                problems.push(format!(
                    "cohort.accounts has {} entries, above cohort.max_accounts {max_accounts}",
                    config.accounts.len()
                ));
            }
        }
        let account_re = Regex::new(r"^[a-z0-9][a-z0-9-]{2,63}$").expect("valid regex");
        let mut seen = std::collections::BTreeSet::new();
        for account in &config.accounts {
            if !account_re.is_match(account) {
                problems.push("cohort.accounts entries must be opaque account ids".to_string());
            }
            if !seen.insert(account.clone()) {
                problems.push(format!("cohort.accounts `{account}` is duplicated"));
            }
        }
        if config.boolean("cohort.admissions_open").is_none() {
            problems.push("cohort.admissions_open must be true or false".to_string());
        }
        if config.integer("cohort.admitted").is_none() {
            problems.push("cohort.admitted must be an integer".to_string());
        }
        for key in config.dotted.keys() {
            if let Some(rest) = key.strip_prefix("feature.") {
                if let Some(name) = rest.strip_suffix(".enabled") {
                    if lane_for(name).is_none() {
                        problems.push(format!("unknown feature gate `{name}`"));
                    }
                }
            }
        }
        for (name, lane) in FEATURES {
            let enabled = config.gate_bool(name, "enabled");
            let requested = config.gate_bool(name, "requested");
            if enabled.is_none() {
                problems.push(format!("feature.{name}.enabled must be true or false"));
            }
            if requested.is_none() {
                problems.push(format!("feature.{name}.requested must be true or false"));
            }
            if config.gate_str(name, "lane") != Some(lane) {
                problems.push(format!("feature.{name}.lane must be `{lane}`"));
            }
            if enabled != Some(true) {
                continue;
            }
            if requested != Some(true) {
                problems.push(format!("feature.{name} cannot be enabled without being requested"));
            }
            if status != "approved" && status != "active" {
                problems.push(format!("feature.{name} cannot be enabled while status is {status}"));
            }
            if config.proof_str(lane, "state") != Some("pass") {
                problems.push(format!("feature.{name} is enabled without a PASS proof for lane `{lane}`"));
            }
            if let Some(proof_build) = config.proof_str(lane, "build") {
                if Some(proof_build) != build_sha {
                    problems.push(format!("feature.{name} proof is pinned to {proof_build}, not build.sha"));
                }
            }
        }
        for lane in PROOFS {
            let state = config.proof_str(lane, "state").unwrap_or("");
            if !["pass", "fail", "missing"].contains(&state) {
                problems.push(format!("proof.{lane}.state is invalid"));
                continue;
            }
            let proof_build = config.proof_str(lane, "build");
            if state == "pass" && proof_build != build_sha {
                problems.push(format!("proof.{lane}.build must match build.sha for a PASS"));
            } else if let Some(proof_build) = proof_build {
                if Some(proof_build) != build_sha {
                    problems.push(format!("proof.{lane}.build does not match build.sha"));
                }
            }
            if state == "pass" {
                if !restricted(config.proof_str(lane, "evidence")) {
                    problems.push(format!(
                        "proof.{lane}.evidence must be a private: or restricted: reference"
                    ));
                }
                if config.proof_str(lane, "approved_by").map(|v| v.trim().is_empty()).unwrap_or(true) {
                    problems.push(format!("proof.{lane}.approved_by is required for a PASS"));
                }
                if config.proof_str(lane, "verified_at").is_none() {
                    problems.push(format!("proof.{lane}.verified_at must be an ISO-8601 timestamp"));
                }
            }
            if (status == "approved" || status == "active") && state != "pass" {
                problems.push(format!("proof.{lane}.state is {state}; an approved pilot requires PASS"));
            }
        }
        let admissions_open = config.boolean("cohort.admissions_open").unwrap_or(false);
        if ["proposed", "paused", "rolled-back"].contains(&status) && admissions_open {
            problems.push(format!("cohort.admissions_open must be false while status is {status}"));
        }
        if status == "proposed" && config.integer("cohort.admitted") != Some(0) {
            problems.push("cohort.admitted must be 0 while status is proposed".to_string());
        }
        if status == "rolled-back" && !config.enabled_features().is_empty() {
            problems.push("no feature gate may remain enabled after a rollback".to_string());
        }
        let last_good = config.text("rollback.last_known_good_sha");
        if !full_sha(last_good) {
            problems.push("rollback.last_known_good_sha must be a full 40-character SHA".to_string());
        } else if last_good == build_sha {
            problems.push("rollback.last_known_good_sha must differ from build.sha".to_string());
        }
        for key in ["rollback.runbook", "rollback.drain_runbook"] {
            match config.text(key) {
                Some(relative) if !relative.trim().is_empty() => {
                    if !repo_file_exists(relative) {
                        problems.push(format!("{key} `{relative}` does not exist"));
                    }
                }
                _ => problems.push(format!("{key} is required")),
            }
        }
        let rehearsed = config.text("rollback.rehearsed_at");
        let window = config.integer("rollback.rehearsal_window_days");
        if window.map(|v| v < 1).unwrap_or(true) {
            problems.push("rollback.rehearsal_window_days must be a positive integer".to_string());
        }
        match rehearsed {
            None => problems.push("rollback.rehearsed_at must be an ISO-8601 timestamp".to_string()),
            Some(rehearsed) => {
                if let (Some(r), Some(n)) = (date_days(rehearsed), date_days(now)) {
                    if r > n + 1 {
                        problems.push("rollback.rehearsed_at is in the future".to_string());
                    } else if let Some(window) = window {
                        if window >= 1 && n - r > window {
                            problems.push("rollback rehearsal is stale".to_string());
                        }
                    }
                }
            }
        }
        if config.text("rollback.rehearsal_state") != Some("pass") {
            problems.push("rollback.rehearsal_state must be pass".to_string());
        }
        if !restricted(config.text("rollback.rehearsal_evidence")) {
            problems.push("rollback.rehearsal_evidence must be a private: or restricted: reference".to_string());
        }
        match config.text("rollback.rehearsal_command") {
            Some(command) if !command.trim().is_empty() => {
                if !command.contains("rollback") || !command.contains("--dry-run") {
                    problems.push("rollback.rehearsal_command must invoke the rollback dry-run".to_string());
                }
            }
            _ => problems.push("rollback.rehearsal_command is required".to_string()),
        }
        problems
    }

    #[derive(Clone, Copy)]
    struct Signals {
        build_sha: &'static str,
        fresh: bool,
        within_limits: bool,
        unresolved_integrity_incident: bool,
        admitted: i64,
        concurrent_sessions: i64,
        concurrent_editors: i64,
        ai_turns: i64,
    }

    fn admit(config: &PilotConfig, signals: Signals, now: &str) -> (bool, String) {
        let problems = validate(config, now);
        if !problems.is_empty() {
            return (false, format!("configuration-invalid: {}", problems[0]));
        }
        let status = config.text("status").unwrap_or("");
        if status != "approved" && status != "active" {
            return (false, "decision-not-active".to_string());
        }
        if config.boolean("cohort.admissions_open") != Some(true) {
            return (false, "admissions-closed".to_string());
        }
        if Some(signals.build_sha) != config.text("build.sha") {
            return (false, "build-mismatch".to_string());
        }
        if signals.unresolved_integrity_incident {
            return (false, "integrity-incident".to_string());
        }
        if !signals.fresh {
            return (false, "signals-stale".to_string());
        }
        if !signals.within_limits {
            return (false, "outside-approved-limits".to_string());
        }
        if signals.admitted >= config.integer("cohort.max_accounts").unwrap_or(0) {
            return (false, "cohort-full".to_string());
        }
        if signals.concurrent_sessions >= config.integer("cohort.max_concurrent_sessions").unwrap_or(0) {
            return (false, "session-ceiling".to_string());
        }
        if signals.concurrent_editors >= config.integer("cohort.max_concurrent_editors").unwrap_or(0) {
            return (false, "editor-ceiling".to_string());
        }
        if signals.ai_turns >= config.integer("cohort.max_ai_turns").unwrap_or(0) {
            return (false, "ai-ceiling".to_string());
        }
        (true, "admitted".to_string())
    }

    fn feature_decision(config: &PilotConfig, feature: &str, now: &str) -> (bool, String) {
        let Some(lane) = lane_for(feature) else {
            return (false, "unknown-feature".to_string());
        };
        let problems = validate(config, now);
        if !problems.is_empty() {
            return (false, format!("configuration-invalid: {}", problems[0]));
        }
        let status = config.text("status").unwrap_or("");
        if status != "approved" && status != "active" {
            return (false, "decision-not-active".to_string());
        }
        if config.gate_bool(feature, "enabled") != Some(true) {
            return (false, "feature-disabled".to_string());
        }
        if config.proof_str(lane, "state") != Some("pass") {
            return (false, format!("proof-missing:{lane}"));
        }
        if let Some(proof_build) = config.proof_str(lane, "build") {
            if Some(proof_build) != config.text("build.sha") {
                return (false, "proof-build-mismatch".to_string());
            }
        }
        (true, "enabled".to_string())
    }

    fn rollback_plan(config: &PilotConfig, state: &Value) -> Value {
        let admissions_open = state.get("admissions_open").and_then(Value::as_bool).unwrap_or(false);
        let features = state
            .get("features")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let sessions = state
            .get("active_sessions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let writes = state
            .get("accepted_writes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let build_sha = state
            .get("build_sha")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| config.text("build.sha").unwrap_or("").to_string());
        let target = config.text("rollback.last_known_good_sha").unwrap_or("").to_string();

        let mut sequences: Vec<i64> = Vec::new();
        for entry in &sessions {
            if let Some(value) = entry.get("accepted_sequence").and_then(Value::as_i64) {
                if value >= 0 {
                    sequences.push(value);
                }
            }
        }
        for entry in &writes {
            if let Some(value) = entry.get("sequence").and_then(Value::as_i64) {
                if value >= 0 {
                    sequences.push(value);
                }
            }
        }
        let cutoff = sequences.into_iter().max().unwrap_or(0);
        let mut steps: Vec<Value> = Vec::new();
        steps.push(json!({
            "action": "close-admissions",
            "changed": admissions_open,
            "detail": "Set admissions_open=false before the drain so no new account or session enters the cohort."
        }));
        let mut enabled: Vec<String> = features
            .iter()
            .filter(|(_, value)| value.as_bool() == Some(true))
            .map(|(name, _)| name.clone())
            .collect();
        enabled.sort();
        if enabled.is_empty() {
            steps.push(json!({
                "action": "pause-features",
                "changed": false,
                "detail": "No feature gate is on; nothing to pause."
            }));
        } else {
            for feature in enabled {
                steps.push(json!({
                    "action": "pause-feature",
                    "changed": true,
                    "feature": feature,
                    "detail": "Switch the gate off; in-flight work is drained below."
                }));
            }
        }
        let mut sorted_sessions = sessions.clone();
        sorted_sessions.sort_by(|a, b| {
            let seq_a = a.get("accepted_sequence").and_then(Value::as_i64).unwrap_or(0);
            let seq_b = b.get("accepted_sequence").and_then(Value::as_i64).unwrap_or(0);
            let id_a = a.get("id").and_then(Value::as_str).unwrap_or("");
            let id_b = b.get("id").and_then(Value::as_str).unwrap_or("");
            (seq_a, id_a).cmp(&(seq_b, id_b))
        });
        if sorted_sessions.is_empty() {
            steps.push(json!({
                "action": "drain-sessions",
                "changed": false,
                "detail": "No active pilot session to drain."
            }));
        } else {
            for entry in sorted_sessions {
                steps.push(json!({
                    "action": "drain-session",
                    "changed": true,
                    "session": entry.get("id").cloned().unwrap_or(Value::Null),
                    "through_sequence": entry.get("accepted_sequence").cloned().unwrap_or(Value::Null),
                    "detail": "Stop accepting new work for this session, wait for its acknowledged work through the cutoff, then close it."
                }));
            }
        }
        let mut sorted_writes = writes.clone();
        sorted_writes.sort_by(|a, b| {
            let seq_a = a.get("sequence").and_then(Value::as_i64).unwrap_or(0);
            let seq_b = b.get("sequence").and_then(Value::as_i64).unwrap_or(0);
            let id_a = a.get("id").and_then(Value::as_str).unwrap_or("");
            let id_b = b.get("id").and_then(Value::as_str).unwrap_or("");
            (seq_a, id_a).cmp(&(seq_b, id_b))
        });
        let mut gaps: Vec<String> = Vec::new();
        if sorted_writes.is_empty() {
            steps.push(json!({
                "action": "reconcile-writes",
                "changed": false,
                "detail": "No acknowledged write to reconcile."
            }));
        }
        for entry in &sorted_writes {
            let identifier = entry.get("id").and_then(Value::as_str).unwrap_or("");
            let durable = entry.get("durable").and_then(Value::as_bool) == Some(true);
            if !durable {
                gaps.push(identifier.to_string());
            }
            let action = if durable { "verify-write" } else { "reconcile-gap" };
            let detail = if durable {
                "Read back the acknowledged write and keep it in place; never delete or overwrite accepted work."
            } else {
                "Acknowledged work is not proven durable; preserve it and escalate the gap before declaring the rollback complete."
            };
            steps.push(json!({
                "action": action,
                "changed": !durable,
                "write": identifier,
                "sequence": entry.get("sequence").cloned().unwrap_or(Value::Null),
                "document": entry.get("document").cloned().unwrap_or(Value::Null),
                "durable": durable,
                "detail": detail
            }));
        }
        steps.push(json!({
            "action": "rollback-build",
            "changed": build_sha != target,
            "source_build": build_sha.clone(),
            "target_build": target.clone(),
            "detail": "Return to the last known compatible application build. Database migrations are not rolled back; check the deploy runbook first."
        }));
        steps.push(json!({
            "action": "verify",
            "changed": false,
            "checks": [
                "admissions_open is false",
                "every feature gate is off",
                "no pilot session remains active",
                "every acknowledged write is still present",
                "no acknowledged write was recreated or overwritten",
                "the running build equals rollback.last_known_good_sha"
            ],
            "cutoff_sequence": cutoff
        }));
        let write_ids: Vec<Value> = writes
            .iter()
            .map(|entry| entry.get("id").cloned().unwrap_or(Value::Null))
            .collect();
        json!({
            "dry_run": true,
            "ready": gaps.is_empty(),
            "cutoff_sequence": cutoff,
            "source_build": build_sha,
            "target_build": target,
            "cohort_max_accounts": config.integer("cohort.max_accounts"),
            "accepted_writes": write_ids.clone(),
            "preserved_writes": write_ids,
            "reconcile_gaps": gaps,
            "steps": steps
        })
    }

    fn approved_rehearsal_config(base: &PilotConfig) -> PilotConfig {
        let mut config = base.clone();
        config.set("status", Value::String("approved".to_string()));
        config.set("cohort.admissions_open", Value::Bool(true));
        config.set("cohort.admitted", json!(5));
        let build_sha = base.text("build.sha").unwrap_or("").to_string();
        for lane in PROOFS {
            config.set_proof(lane, "state", Value::String("pass".to_string()));
            config.set_proof(
                lane,
                "evidence",
                Value::String(format!("private:pilot/proofs/{lane}")),
            );
            config.set_proof(lane, "approved_by", Value::String("security-lead".to_string()));
            config.set_proof(lane, "build", Value::String(build_sha.clone()));
            config.set_proof(
                lane,
                "verified_at",
                Value::String("2026-12-14T10:00:00Z".to_string()),
            );
        }
        config.set_gate("docs", "enabled", Value::Bool(true));
        config.set_gate("sheets", "enabled", Value::Bool(true));
        config
    }

    #[test]
    fn shipped_record_is_proposed_closed_and_capped() {
        let text = read_repo(CONFIG);
        let config = parse_config(&text);
        assert_eq!(config.integer("version"), Some(1));
        assert_eq!(config.integer("issue"), Some(3775));
        assert_eq!(config.text("status"), Some("proposed"));
        assert_eq!(config.boolean("cohort.admissions_open"), Some(false));
        assert_eq!(config.integer("cohort.admitted"), Some(0));
        assert_eq!(config.integer("cohort.max_accounts"), Some(20));
        assert_eq!(config.accounts.len(), 20);
        let unique: std::collections::BTreeSet<&String> = config.accounts.iter().collect();
        assert_eq!(unique.len(), config.accounts.len());
        let account_re = Regex::new(r"^pilot-account-\d{2}$").expect("valid regex");
        assert!(config.accounts.iter().all(|id| account_re.is_match(id)));
    }

    #[test]
    fn every_feature_gate_is_off_and_project_stays_excluded() {
        let text = read_repo(CONFIG);
        let config = parse_config(&text);
        let mut expected: Vec<&str> = FEATURES.iter().map(|(name, _)| *name).collect();
        expected.sort();
        let actual: Vec<&str> = config.gates.keys().map(String::as_str).collect();
        assert_eq!(actual, expected);
        for (name, lane) in FEATURES {
            assert_eq!(config.gate_bool(name, "enabled"), Some(false), "{name} disabled");
            assert!(matches!(
                config.gates.get(name).and_then(|gate| gate.get("requested")),
                Some(Value::Bool(_))
            ));
            assert_eq!(config.gate_str(name, "lane"), Some(lane), "{name} lane");
        }
        assert_eq!(config.gate_bool("project", "enabled"), Some(false));
    }

    #[test]
    fn proof_lanes_ceilings_caps_and_pins() {
        let text = read_repo(CONFIG);
        let config = parse_config(&text);
        let actual: Vec<&str> = config.proofs.keys().map(String::as_str).collect();
        let mut expected_proofs = PROOFS.to_vec();
        expected_proofs.sort();
        assert_eq!(actual, expected_proofs);
        let build_sha = config.text("build.sha").expect("build.sha");
        for lane in PROOFS {
            assert_eq!(config.proof_str(lane, "state"), Some("missing"));
            assert_eq!(config.proof_str(lane, "build"), Some(build_sha));
        }
        let sessions = config.integer("cohort.max_concurrent_sessions").expect("sessions");
        let editors = config.integer("cohort.max_concurrent_editors").expect("editors");
        let turns = config.integer("cohort.max_ai_turns").expect("turns");
        assert!(sessions <= config.integer("cohort.max_accounts").expect("accounts"));
        assert!(editors < sessions);
        assert!(turns < editors);
        assert!(
            config.integer("approval_interval_hours").expect("interval")
                < config.integer("observation_window_hours").expect("window") * 24
        );

        let port = read_repo("scripts/botcheck/src/bin/pilot-tools.rs");
        let rust = read_repo("botserver/src/main_module/server/pilot_admission.rs");
        let port_cap = Regex::new(r"MAX_COHORT_ACCOUNTS: i64 = (\d+)")
            .expect("valid regex")
            .captures(&port)
            .and_then(|caps| caps[1].parse::<i64>().ok());
        let rust_cap = Regex::new(r"const MAX_ACCOUNTS: usize = (\d+);")
            .expect("valid regex")
            .captures(&rust)
            .and_then(|caps| caps[1].parse::<i64>().ok());
        assert_eq!(port_cap, Some(20));
        assert_eq!(rust_cap, port_cap);
        assert!(config.integer("cohort.max_accounts").expect("max") <= port_cap.expect("cap"));

        assert!(full_sha(Some(build_sha)));
        assert!(Regex::new(r"^sha256:[0-9a-f]{64}$")
            .expect("valid regex")
            .is_match(config.text("build.image_digest").unwrap_or("")));
        assert!(!config.text("build.config_revision").unwrap_or("").is_empty());
        let last_good = config.text("rollback.last_known_good_sha").expect("last good");
        assert!(full_sha(Some(last_good)));
        assert_ne!(last_good, build_sha);
        assert!(repo_file_exists(config.text("rollback.runbook").expect("runbook")));
        assert!(repo_file_exists(config.text("rollback.drain_runbook").expect("drain")));
        let command = config.text("rollback.rehearsal_command").expect("command");
        assert!(command.contains("rollback") && command.contains("--dry-run"));
        assert_eq!(config.text("rollback.rehearsal_state"), Some("pass"));
        assert!(restricted(config.text("rollback.rehearsal_evidence")));
    }

    #[test]
    fn validate_and_self_test_fail_closed() {
        let text = read_repo(CONFIG);
        let base = parse_config(&text);
        assert!(validate(&base, NOW).is_empty(), "shipped record validates: {:?}", validate(&base, NOW));
        assert!(base.enabled_features().is_empty());
        assert_eq!(base.boolean("cohort.admissions_open"), Some(false));

        let approved = approved_rehearsal_config(&base);
        assert!(validate(&approved, NOW).is_empty(), "approved rehearsal config validates");
        let build = approved.text("build.sha").expect("build");
        let signals = Signals {
            build_sha: "x",
            fresh: true,
            within_limits: true,
            unresolved_integrity_incident: false,
            admitted: 5,
            concurrent_sessions: 7,
            concurrent_editors: 2,
            ai_turns: 1,
        };
        // Use the approved build by leaking a short-lived static copy for Signals.
        let leaked: &'static str = &*Box::leak(build.to_string().into_boxed_str());
        let signals = Signals { build_sha: leaked, ..signals };
        assert_eq!(admit(&approved, signals, NOW), (true, "admitted".to_string()));
        assert_eq!(feature_decision(&approved, "docs", NOW), (true, "enabled".to_string()));

        let mut over_cap = approved.clone();
        over_cap.set("cohort.max_accounts", json!(MAX_COHORT_ACCOUNTS + 1));
        assert!(validate(&over_cap, NOW).iter().any(|problem| problem.contains("hard cap")));

        let mut too_many = approved.clone();
        too_many.accounts = (0..21).map(|i| format!("pilot-account-{i:02}")).collect();
        assert!(validate(&too_many, NOW)
            .iter()
            .any(|problem| problem.contains("above cohort.max_accounts")));

        let mut gate_off = approved.clone();
        gate_off.set_proof("office", "state", Value::String("missing".to_string()));
        assert!(validate(&gate_off, NOW)
            .iter()
            .any(|problem| problem.contains("without a PASS proof")));

        assert!(!admit(&approved, Signals { fresh: false, ..signals }, NOW).0);
        assert!(!admit(&approved, Signals { build_sha: "0000000000000000000000000000000000000000", ..signals }, NOW).0);
        assert!(validate(&approved, "2027-03-01T00:00:00Z")
            .iter()
            .any(|problem| problem.contains("expired")));

        let mut stale = approved.clone();
        stale.set("rollback.rehearsed_at", Value::String("2026-01-01T00:00:00Z".to_string()));
        assert!(validate(&stale, NOW)
            .iter()
            .any(|problem| problem.contains("stale")));

        let state = json!({
            "admissions_open": true,
            "features": {"docs": true, "sheets": true},
            "active_sessions": [
                {"id": "session-1", "accepted_sequence": 41},
                {"id": "session-2", "accepted_sequence": 42}
            ],
            "accepted_writes": [
                {"id": "write-1", "sequence": 40, "durable": true, "document": "doc-a"},
                {"id": "write-2", "sequence": 42, "durable": false, "document": "doc-b"}
            ],
            "build_sha": build
        });
        let plan = rollback_plan(&approved, &state);
        assert_eq!(plan["cutoff_sequence"], json!(42));
        assert_eq!(plan["preserved_writes"], json!(["write-1", "write-2"]));
        assert_eq!(plan["reconcile_gaps"], json!(["write-2"]));
        assert_eq!(plan["ready"], json!(false));
        let actions = plan["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .map(|step| step["action"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!Regex::new(r"delete|overwrite|drop|truncate").expect("regex").is_match(&actions.to_lowercase()));
        assert!(plan["steps"].as_array().expect("steps").iter().any(|step| {
            step["action"] == "rollback-build"
                && step["target_build"] == approved.text("rollback.last_known_good_sha").unwrap_or("")
        }));
        let accepted_writes = state
            .get("accepted_writes")
            .cloned()
            .unwrap_or(Value::Null);
        let closed = json!({
            "admissions_open": false,
            "features": {},
            "active_sessions": [],
            "accepted_writes": accepted_writes,
            "build_sha": approved.text("rollback.last_known_good_sha").unwrap_or("")
        });
        let second = rollback_plan(&approved, &closed);
        let changed: Vec<&str> = second["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .filter(|step| step["changed"] == json!(true))
            .filter_map(|step| step["action"].as_str())
            .filter(|action| matches!(*action, "close-admissions" | "pause-feature" | "rollback-build"))
            .collect();
        assert!(changed.is_empty(), "closed rollback plan is idempotent");

        let script = read_repo("scripts/botcheck/src/bin/pilot-tools.rs");
        assert!(script.contains("pilot cohort self-test: cap, gates, expiry and dry-run rollback fail closed"));
        assert!(script.contains("return 2"));
        assert!(script.contains("rollback is dry-run only; pass --dry-run (no production mutation)"));
    }

    #[test]
    fn proposed_record_denies_admission_and_feature_gate() {
        let config = parse_config(&read_repo(CONFIG));
        let build = config.text("build.sha").expect("build");
        let leaked: &'static str = &*Box::leak(build.to_string().into_boxed_str());
        let signals = Signals {
            build_sha: leaked,
            fresh: true,
            within_limits: true,
            unresolved_integrity_incident: false,
            admitted: 0,
            concurrent_sessions: 0,
            concurrent_editors: 0,
            ai_turns: 0,
        };
        let (allowed, reason) = admit(&config, signals, NOW);
        assert_eq!(json!({"allowed": allowed, "reason": reason}), json!({"allowed": false, "reason": "decision-not-active"}));
        let (allowed, reason) = feature_decision(&config, "docs", NOW);
        assert_eq!(
            json!({"feature": "docs", "allowed": allowed, "reason": reason}),
            json!({"feature": "docs", "allowed": false, "reason": "decision-not-active"})
        );
    }

    #[test]
    fn documented_rollback_dry_run_preserves_writes() {
        let config = parse_config(&read_repo(CONFIG));
        let before = read_repo(STATE);
        let state: Value = serde_json::from_str(&before).expect("valid state json");
        let plan = rollback_plan(&config, &state);
        assert_eq!(read_repo(STATE), before, "the dry run must never rewrite state");
        assert_eq!(plan["dry_run"], json!(true));
        assert_eq!(plan["ready"], json!(true));
        assert_eq!(plan["cutoff_sequence"], json!(42));
        assert_eq!(plan["reconcile_gaps"], json!([]));
        assert_eq!(plan["preserved_writes"], json!(["rehearsal-write-1", "rehearsal-write-2"]));
        let actions: Vec<&str> = plan["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .filter_map(|step| step["action"].as_str())
            .collect();
        for action in ["close-admissions", "drain-session", "pause-feature", "rollback-build", "verify-write"] {
            assert!(actions.contains(&action), "plan contains {action}");
        }
        let joined = actions.join(" ").to_lowercase();
        assert!(!Regex::new(r"delete|overwrite|drop|truncate").expect("regex").is_match(&joined));
        let build_step = plan["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .find(|step| step["action"] == "rollback-build")
            .expect("rollback-build step");
        assert_eq!(build_step["target_build"], json!(config.text("rollback.last_known_good_sha").unwrap_or("")));

        assert_eq!(state["admissions_open"], json!(true));
        assert!(!state["active_sessions"].as_array().expect("sessions").is_empty());
        assert!(!state["accepted_writes"].as_array().expect("writes").is_empty());
        assert_eq!(state["build_sha"], json!(config.text("build.sha").unwrap_or("")));
        for write in state["accepted_writes"].as_array().expect("writes") {
            let id = write["id"].as_str().unwrap_or("");
            assert!(Regex::new(r"^rehearsal-").expect("regex").is_match(id));
            assert_eq!(write["durable"], json!(true));
        }
        assert!(!before.contains('@'), "no customer identifiers in the fixture");
    }

    #[test]
    fn server_slots_locales_and_runbook_contracts() {
        let admission = read_repo("botserver/src/main_module/server/pilot_admission.rs");
        for needle in [
            "const MAX_ACCOUNTS: usize = 20;",
            "const MAX_POLICY_LIFETIME_SECONDS: i64 = 60;",
            "deny_unknown_fields",
            "policy.build != self.build",
            "policy.accounts.contains(&user_id)",
            "policy.accounts.len() > policy.max_accounts",
            "request.headers().contains_key(axum::http::header::UPGRADE)",
            "path.is_absolute()",
            "self.load_policy(path).await.as_ref() != Some(&policy)",
            "max_inflight_handlers_per_replica > policy.max_inflight_handlers_deployment as usize",
            "StatusCode::FORBIDDEN",
            "StatusCode::SERVICE_UNAVAILABLE",
            "StatusCode::TOO_MANY_REQUESTS",
            "locale_from_headers",
            "\"error-permission-denied\"",
            "\"error-http-503\"",
            "\"error-http-429\"",
        ] {
            assert!(admission.contains(needle), "missing: {needle}");
        }
        let slots = read_repo("botserver/src/main_module/server/pilot_slots.rs");
        for needle in [
            "pg_try_advisory_xact_lock",
            "LOCK_NAMESPACE",
            "read_only()",
            "get_timeout(ACQUIRE_TIMEOUT)",
            "_release",
            "ClaimError::Full",
            "ClaimError::Unavailable",
        ] {
            assert!(slots.contains(needle), "missing: {needle}");
        }
        let refusals = ["error-http-429", "error-http-503", "error-permission-denied"];
        for locale in LOCALES {
            let catalog = read_repo(&format!("botlib/locales/{locale}/errors.ftl"));
            for key in refusals {
                let pattern = format!(r"(?m)^{key} = ");
                assert!(
                    Regex::new(&pattern).expect("valid regex").is_match(&catalog),
                    "{locale} must localize {key}"
                );
            }
        }
        let config = parse_config(&read_repo(CONFIG));
        let runbook_path = config.text("rollback.runbook").expect("runbook");
        let runbook = read_repo(runbook_path);
        for needle in [
            "GB_PILOT_POLICY",
            "To pause",
            "Drain",
            "WebSocket upgrades are refused",
            "pilot_cohort runtime-policy",
            "gb_pilot_handlers_in_flight",
            "pilot_cohort --self-test",
        ] {
            assert!(runbook.contains(needle), "runbook missing: {needle}");
        }
    }
}
