use super::*;

    #[derive(Clone, Copy)]
    pub(super) struct Signals {
        pub(super) build_sha: &'static str,
        pub(super) fresh: bool,
        pub(super) within_limits: bool,
        pub(super) unresolved_integrity_incident: bool,
        pub(super) admitted: i64,
        pub(super) concurrent_sessions: i64,
        pub(super) concurrent_editors: i64,
        pub(super) ai_turns: i64,
    }

    pub(super) fn admit(config: &PilotConfig, signals: Signals, now: &str) -> (bool, String) {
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

    pub(super) fn feature_decision(config: &PilotConfig, feature: &str, now: &str) -> (bool, String) {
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

    pub(super) fn rollback_plan(config: &PilotConfig, state: &Value) -> Value {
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

    pub(super) fn approved_rehearsal_config(base: &PilotConfig) -> PilotConfig {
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
