use crate::apps_ui::batch_47::folder_impl_src::batch::common::OrAssert;
#[path = "part1.rs"]
mod part1;
#[path = "part2.rs"]
mod part2;

    use crate::apps_ui::batch_47::folder_impl_src::batch::common::{read_repo, repo_file_exists, LOCALES};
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
        let key_re = Regex::new(r"^([A-Za-z0-9_.-]+):\s*(.*?)\s*$").or_assert("valid regex");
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
            } else if Regex::new(r"^-?\d+$").or_assert("valid regex").is_match(&raw) {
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
            .or_assert("valid regex");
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
            .or_assert("valid regex");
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
        let account_re = Regex::new(r"^\s+- (pilot-account-\d+)\s*$").or_assert("valid regex");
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
            .map(|text| Regex::new(r"^[0-9a-f]{40}$").or_assert("valid regex").is_match(text))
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
        if !Regex::new(r"^sha256:[0-9a-f]{64}$").or_assert("valid regex").is_match(digest) {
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
        let account_re = Regex::new(r"^[a-z0-9][a-z0-9-]{2,63}$").or_assert("valid regex");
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
