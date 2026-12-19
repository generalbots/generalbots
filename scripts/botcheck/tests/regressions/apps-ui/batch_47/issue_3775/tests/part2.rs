use crate::apps_ui::batch_47::folder_impl_src::batch::common::OrAssert;
use super::*;
use super::part1::*;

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
        let account_re = Regex::new(r"^pilot-account-\d{2}$").or_assert("valid regex");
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
        let build_sha = config.text("build.sha").or_assert("build.sha");
        for lane in PROOFS {
            assert_eq!(config.proof_str(lane, "state"), Some("missing"));
            assert_eq!(config.proof_str(lane, "build"), Some(build_sha));
        }
        let sessions = config.integer("cohort.max_concurrent_sessions").or_assert("sessions");
        let editors = config.integer("cohort.max_concurrent_editors").or_assert("editors");
        let turns = config.integer("cohort.max_ai_turns").or_assert("turns");
        assert!(sessions <= config.integer("cohort.max_accounts").or_assert("accounts"));
        assert!(editors < sessions);
        assert!(turns < editors);
        assert!(
            config.integer("approval_interval_hours").or_assert("interval")
                < config.integer("observation_window_hours").or_assert("window") * 24
        );

        let port = read_repo("scripts/botcheck/src/bin/pilot-tools.rs");
        let rust = read_repo("botserver/src/main_module/server/pilot_admission.rs");
        let port_cap = Regex::new(r"MAX_COHORT_ACCOUNTS: i64 = (\d+)")
            .or_assert("valid regex")
            .captures(&port)
            .and_then(|caps| caps[1].parse::<i64>().ok());
        let rust_cap = Regex::new(r"const MAX_ACCOUNTS: usize = (\d+);")
            .or_assert("valid regex")
            .captures(&rust)
            .and_then(|caps| caps[1].parse::<i64>().ok());
        assert_eq!(port_cap, Some(20));
        assert_eq!(rust_cap, port_cap);
        assert!(config.integer("cohort.max_accounts").or_assert("max") <= port_cap.or_assert("cap"));

        assert!(full_sha(Some(build_sha)));
        assert!(Regex::new(r"^sha256:[0-9a-f]{64}$")
            .or_assert("valid regex")
            .is_match(config.text("build.image_digest").unwrap_or("")));
        assert!(!config.text("build.config_revision").unwrap_or("").is_empty());
        let last_good = config.text("rollback.last_known_good_sha").or_assert("last good");
        assert!(full_sha(Some(last_good)));
        assert_ne!(last_good, build_sha);
        assert!(repo_file_exists(config.text("rollback.runbook").or_assert("runbook")));
        assert!(repo_file_exists(config.text("rollback.drain_runbook").or_assert("drain")));
        let command = config.text("rollback.rehearsal_command").or_assert("command");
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
        let build = approved.text("build.sha").or_assert("build");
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
            .or_assert("steps")
            .iter()
            .map(|step| step["action"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!Regex::new(r"delete|overwrite|drop|truncate").or_assert("regex").is_match(&actions.to_lowercase()));
        assert!(plan["steps"].as_array().or_assert("steps").iter().any(|step| {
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
            .or_assert("steps")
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
        let build = config.text("build.sha").or_assert("build");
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
        let state: Value = serde_json::from_str(&before).or_assert("valid state json");
        let plan = rollback_plan(&config, &state);
        assert_eq!(read_repo(STATE), before, "the dry run must never rewrite state");
        assert_eq!(plan["dry_run"], json!(true));
        assert_eq!(plan["ready"], json!(true));
        assert_eq!(plan["cutoff_sequence"], json!(42));
        assert_eq!(plan["reconcile_gaps"], json!([]));
        assert_eq!(plan["preserved_writes"], json!(["rehearsal-write-1", "rehearsal-write-2"]));
        let actions: Vec<&str> = plan["steps"]
            .as_array()
            .or_assert("steps")
            .iter()
            .filter_map(|step| step["action"].as_str())
            .collect();
        for action in ["close-admissions", "drain-session", "pause-feature", "rollback-build", "verify-write"] {
            assert!(actions.contains(&action), "plan contains {action}");
        }
        let joined = actions.join(" ").to_lowercase();
        assert!(!Regex::new(r"delete|overwrite|drop|truncate").or_assert("regex").is_match(&joined));
        let build_step = plan["steps"]
            .as_array()
            .or_assert("steps")
            .iter()
            .find(|step| step["action"] == "rollback-build")
            .or_assert("rollback-build step");
        assert_eq!(build_step["target_build"], json!(config.text("rollback.last_known_good_sha").unwrap_or("")));

        assert_eq!(state["admissions_open"], json!(true));
        assert!(!state["active_sessions"].as_array().or_assert("sessions").is_empty());
        assert!(!state["accepted_writes"].as_array().or_assert("writes").is_empty());
        assert_eq!(state["build_sha"], json!(config.text("build.sha").unwrap_or("")));
        for write in state["accepted_writes"].as_array().or_assert("writes") {
            let id = write["id"].as_str().unwrap_or("");
            assert!(Regex::new(r"^rehearsal-").or_assert("regex").is_match(id));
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
                    Regex::new(&pattern).or_assert("valid regex").is_match(&catalog),
                    "{locale} must localize {key}"
                );
            }
        }
        let config = parse_config(&read_repo(CONFIG));
        let runbook_path = config.text("rollback.runbook").or_assert("runbook");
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
