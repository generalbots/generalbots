//! The engine readiness contract, decided without an engine (#3165).

use super::*;

fn facts(health: HealthAnswer, model: &str, ctx: u32, slots: u32) -> EngineFacts {
    EngineFacts {
        health,
        model: Some(model.to_string()),
        per_slot_ctx: Some(ctx),
        slots: Some(slots),
    }
}

fn loaded() -> EngineFacts {
    facts(
        HealthAnswer::Ready,
        "/models/Qwen2.5-7B-Instruct-Q4_K_M.gguf",
        8_192,
        2,
    )
}

#[test]
fn a_loaded_model_with_a_usable_window_is_ready() {
    let expect = Expectation {
        model: Some("Qwen2.5-7B-Instruct-Q4_K_M.gguf".to_string()),
        min_per_slot_ctx: MIN_PER_SLOT_CTX,
        slots: Some(2),
    };
    let verdict = evaluate(&loaded(), &expect);
    assert_eq!(verdict.state, EngineState::Ready);
    assert!(verdict.refusal().is_none());
    assert_eq!(verdict.per_slot_ctx, Some(8_192));
    assert_eq!(verdict.slots, Some(2));
    assert_eq!(verdict.required_per_slot_ctx, MIN_PER_SLOT_CTX);
    assert_eq!(verdict.expected_slots, Some(2));
    assert_eq!(verdict.effective_per_slot_ctx, Some(8_192));
    assert_eq!(verdict.effective_slots, Some(2));
}

#[test]
fn an_engine_that_is_still_loading_refuses_instead_of_queueing() {
    let facts = EngineFacts {
        health: HealthAnswer::Loading,
        ..EngineFacts::default()
    };
    let verdict = evaluate(&facts, &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::Loading);
    assert_eq!(verdict.retry_after_ms, 5_000);
    let refusal = verdict.refusal().expect("loading is a refusal");
    assert_eq!(refusal.state, EngineState::Loading);
    assert!(refusal.retry_after_ms > 0, "the person may ask again later");
    assert!(refusal
        .english_message()
        .to_ascii_lowercase()
        .contains("loading"));
}

#[test]
fn an_engine_that_cannot_serve_is_unreachable_not_loading() {
    let facts = EngineFacts {
        health: HealthAnswer::Failed,
        ..EngineFacts::default()
    };
    let verdict = evaluate(&facts, &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::Unreachable);
    assert_eq!(verdict.retry_after_ms, 3_000);
    assert!(verdict.refusal().is_some());
}

#[test]
fn an_endpoint_without_the_contract_fails_closed() {
    // The loopback endpoint was selected as the local engine, so a missing
    // contract must not allow a generation to queue behind an unknown server.
    let verdict = evaluate(&EngineFacts::default(), &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::Unreachable);
    assert!(verdict.refusal().is_some());
}

#[test]
fn a_different_model_is_a_mismatch() {
    let expect = Expectation {
        model: Some("llama-3.2-3b.gguf".to_string()),
        min_per_slot_ctx: MIN_PER_SLOT_CTX,
        slots: None,
    };
    let verdict = evaluate(&loaded(), &expect);
    assert_eq!(verdict.state, EngineState::ModelMismatch);
    assert_eq!(
        verdict.retry_after_ms, 0,
        "asking again cannot change the file"
    );
    assert!(verdict
        .reason
        .as_deref()
        .unwrap_or_default()
        .contains("llama-3.2-3b.gguf"));
}

#[test]
fn the_reported_path_matches_the_configured_file_name() {
    assert!(model_matches(
        "Qwen2.5-7B-Instruct-Q4_K_M.gguf",
        "/data/llm/Qwen2.5-7B-Instruct-Q4_K_M.gguf"
    ));
    assert!(model_matches("qwen2.5-7b", "Qwen2.5-7B-Instruct"));
    assert!(!model_matches("llama-3.2-3b.gguf", "/models/qwen.gguf"));
    assert!(
        model_matches("", "/models/qwen.gguf"),
        "no expectation, no mismatch"
    );
}

#[test]
fn a_window_below_the_floor_is_refused() {
    let facts = facts(HealthAnswer::Ready, "/models/qwen.gguf", 1_024, 2);
    let verdict = evaluate(&facts, &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::ContextTooSmall);
    assert_eq!(verdict.retry_after_ms, 0);
    assert!(verdict
        .reason
        .as_deref()
        .unwrap_or_default()
        .contains("1024"));
    assert_eq!(verdict.effective_per_slot_ctx, None);
    assert_eq!(verdict.effective_slots, None);
}

#[test]
fn fewer_slots_than_the_gate_admits_is_refused() {
    let facts = facts(HealthAnswer::Ready, "/models/qwen.gguf", 8_192, 1);
    let expect = Expectation {
        model: None,
        min_per_slot_ctx: MIN_PER_SLOT_CTX,
        slots: Some(3),
    };
    let verdict = evaluate(&facts, &expect);
    assert_eq!(verdict.state, EngineState::SlotsShort);
    assert!(verdict
        .reason
        .as_deref()
        .unwrap_or_default()
        .contains("admits 3"));
    assert_eq!(verdict.effective_per_slot_ctx, None);
    assert_eq!(verdict.effective_slots, None);
}

#[test]
fn an_engine_without_props_is_judged_on_what_it_reports() {
    // An older build without `/props` publishes no window and no slots; that is
    // not a mismatch, so the verdict is ready.
    let facts = EngineFacts {
        health: HealthAnswer::Ready,
        ..EngineFacts::default()
    };
    let verdict = evaluate(&facts, &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::Ready);
}

#[test]
fn the_health_answer_separates_loading_from_unknown() {
    assert_eq!(
        health_answer(200, r#"{"status":"ok"}"#),
        HealthAnswer::Ready
    );
    let loading = r#"{"error":{"code":503,"message":"Loading model","type":"unavailable_error"}}"#;
    assert_eq!(health_answer(503, loading), HealthAnswer::Loading);
    assert_eq!(
        health_answer(200, r#"{"status":"loading"}"#),
        HealthAnswer::Loading
    );
    assert_eq!(health_answer(500, ""), HealthAnswer::Failed);
    assert_eq!(health_answer(200, r#"{"unexpected":"ok"}"#), HealthAnswer::Unknown);
    assert_eq!(health_answer(200, ""), HealthAnswer::Unknown);
    assert_eq!(
        health_answer(404, "<html>not found</html>"),
        HealthAnswer::Unknown
    );
}

#[test]
fn props_report_the_loaded_model_window_and_slots() {
    // A captured llama.cpp-shaped response is a contract fixture only; this
    // proves parsing and context/slot semantics without requiring a GPU or a
    // running local engine.
    let body = include_str!("fixtures/llama_props_qwen.json");
    assert_eq!(
        props_facts(body),
        Some((Some("qwen-local".to_string()), Some(4096), Some(2)))
    );
    let without_alias = r#"{"total_slots":1,"model_path":"/data/llm/qwen.gguf"}"#;
    assert_eq!(
        props_facts(without_alias),
        Some((Some("/data/llm/qwen.gguf".to_string()), None, Some(1)))
    );
    assert_eq!(props_facts("not json"), None);
}

#[test]
fn the_props_fixture_satisfies_the_readiness_contract() {
    let (model, per_slot_ctx, slots) = props_facts(include_str!(
        "fixtures/llama_props_qwen.json"
    ))
    .expect("the committed llama.cpp props fixture must parse");
    let verdict = evaluate(
        &EngineFacts {
            health: HealthAnswer::Ready,
            model,
            per_slot_ctx,
            slots,
        },
        &Expectation {
            model: Some("qwen-local".to_string()),
            min_per_slot_ctx: MIN_PER_SLOT_CTX,
            slots: Some(2),
        },
    );
    assert_eq!(verdict.state, EngineState::Ready);
    assert_eq!(verdict.per_slot_ctx, Some(4096));
    assert_eq!(verdict.slots, Some(2));
    assert_eq!(verdict.required_per_slot_ctx, MIN_PER_SLOT_CTX);
    assert_eq!(verdict.expected_slots, Some(2));
    assert!(verdict.reason.is_none());
}

#[test]
fn the_origin_drops_the_completion_path() {
    assert_eq!(
        origin("http://127.0.0.1:8081/v1/chat/completions"),
        "http://127.0.0.1:8081"
    );
    assert_eq!(origin("http://localhost:8081/"), "http://localhost:8081");
    assert_eq!(origin("http://localhost:8081"), "http://localhost:8081");
}

#[test]
fn a_refusal_survives_the_error_string_and_is_never_raised_for_ready() {
    let refusal = EngineRefusal {
        state: EngineState::Loading,
        retry_after_ms: 5_000,
        reason: None,
    };
    let wire = refusal.to_wire();
    assert!(wire.starts_with(ENGINE_NOT_READY));
    let parsed = EngineRefusal::parse(&format!("LLM error: {wire}")).expect("decoded");
    assert_eq!(parsed.state, EngineState::Loading);
    assert_eq!(parsed.retry_after_ms, 5_000);
    assert_eq!(parsed.client_params()["state"], "loading");

    // A ready engine never produces a refusal, even when an error mentions it.
    let ready = format!("{ENGINE_NOT_READY}:{{\"state\":\"ready\"}}");
    assert!(EngineRefusal::parse(&ready).is_none());
    assert!(EngineRefusal::parse("connection refused").is_none());
}

#[test]
fn a_request_naming_a_placeholder_does_not_expect_a_model_file() {
    assert_eq!(Expectation::for_request("local", None).model, None);
    assert_eq!(Expectation::for_request("", None).model, None);
    assert_eq!(
        Expectation::for_request("http://127.0.0.1:8081", None).model,
        None
    );
    // A display name is not a file name: comparing it with the engine's path
    // would refuse the turns of a healthy engine.
    assert_eq!(Expectation::for_request("Qwen 2.5 7B", None).model, None);
    assert_eq!(
        Expectation::for_request("qwen.gguf", Some(2)).model,
        Some("qwen.gguf".to_string())
    );
    assert_eq!(
        Expectation::for_request("qwen.gguf", Some(2)).slots,
        Some(2)
    );
    assert_eq!(Expectation::for_request("qwen.gguf", None).slots, None);
}

#[test]
fn the_probe_budget_defaults_to_ten_seconds_and_accepts_an_override() {
    use std::time::Duration;

    assert_eq!(PROBE_TIMEOUT, Duration::from_secs(10));
    assert_eq!(parse_probe_timeout(None), Duration::from_secs(10));
    assert_eq!(parse_probe_timeout(Some("10000")), Duration::from_secs(10));
    assert_eq!(
        parse_probe_timeout(Some(" 2500 ")),
        Duration::from_millis(2_500)
    );
    // A zero or malformed override must not disable the guard.
    assert_eq!(parse_probe_timeout(Some("0")), PROBE_TIMEOUT);
    assert_eq!(parse_probe_timeout(Some("ten")), PROBE_TIMEOUT);
    assert_eq!(parse_probe_timeout(Some("")), PROBE_TIMEOUT);
}

#[test]
fn a_probe_that_times_out_is_a_typed_refusal_not_a_generic_error() {
    use std::net::TcpListener;
    use std::time::Duration;

    // A listener that accepts the connection and never answers, so `probe`
    // hits its budget instead of the engine refusing the connection.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local listener");
    let port = listener.local_addr().expect("listener address").port();
    let server = std::thread::spawn(move || {
        if let Ok((_socket, _)) = listener.accept() {
            std::thread::sleep(Duration::from_millis(600));
        }
    });

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build a runtime for the probe");
    let facts = runtime.block_on(probe(
        &format!("http://127.0.0.1:{port}/v1/chat/completions"),
        Duration::from_millis(150),
    ));
    assert_eq!(
        facts.health,
        HealthAnswer::Unknown,
        "a timed-out probe reports no health answer"
    );

    let verdict = evaluate(&facts, &Expectation::any_model());
    assert_eq!(verdict.state, EngineState::Unreachable);
    let refusal = verdict
        .refusal()
        .expect("a timed-out probe refuses the turn instead of sending it");
    assert_eq!(refusal.state, EngineState::Unreachable);
    assert_eq!(refusal.retry_after_ms, 3_000);
    assert!(
        refusal.to_wire().starts_with(ENGINE_NOT_READY),
        "the timeout keeps the typed local_engine_not_ready code"
    );
    assert_eq!(refusal.client_params()["state"], "unreachable");

    let _ = server.join();
}

#[test]
fn the_cached_verdict_is_forgettable() {
    invalidate();
    assert!(last().is_none());
    store_facts(&loaded());
    let verdict = last().expect("cached facts produce a verdict");
    assert_eq!(verdict.state, EngineState::Ready);
    invalidate();
    assert!(last().is_none());
}
