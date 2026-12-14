//! Tests for the run lifecycle in [`super`].

use super::*;

fn term(source: &str, target: &str) -> GlossaryTerm {
    GlossaryTerm {
        source: source.to_string(),
        target: target.to_string(),
        note: String::new(),
        case_sensitive: false,
    }
}

fn segment(position: i32, hits: &[&str]) -> Segment {
    Segment {
        id: format!("segment-{position}"),
        position,
        source: "source".to_string(),
        target: "target".to_string(),
        status: "translated".to_string(),
        glossary_hits: hits.iter().map(|hit| (*hit).to_string()).collect(),
        glossary_differences: Vec::new(),
    }
}

#[test]
fn a_request_defaults_to_fast_and_refuses_an_unknown_mode() {
    assert_eq!(JobMode::parse(None), Ok(JobMode::Fast));
    assert_eq!(JobMode::parse(Some("  ")), Ok(JobMode::Fast));
    assert_eq!(JobMode::parse(Some("faithful")), Ok(JobMode::Faithful));
    assert_eq!(JobMode::parse(Some("Glossary")), Ok(JobMode::Faithful));
    assert_eq!(JobMode::parse(Some("one-pass")), Ok(JobMode::Fast));
    let refusal = JobMode::parse(Some("some-model-id")).err();
    let refusal = refusal.as_ref();
    assert_eq!(
        refusal.map(|refusal| refusal.reason),
        Some(reason::UNKNOWN_MODE)
    );
    assert_eq!(
        refusal.map(|refusal| refusal.code),
        Some("translation_unknown_mode")
    );
    assert_eq!(refusal.map(|refusal| refusal.unprocessable), Some(false));
}

#[test]
fn each_mode_names_the_strategy_and_the_terms_it_needs() {
    assert_eq!(JobMode::Fast.default_strategy(), Strategy::Direct);
    assert_eq!(JobMode::Faithful.default_strategy(), Strategy::Reflective);
    assert!(!JobMode::Fast.requires_terms());
    assert!(JobMode::Faithful.requires_terms());
    assert_eq!(JobMode::Fast.as_str(), "fast");
    assert_eq!(JobMode::Faithful.as_str(), "faithful");
}

#[test]
fn a_run_is_queued_then_running_then_done() {
    let state = run_state::QUEUED;
    assert!(can_transition(state, run_state::RUNNING));
    let state = run_state::RUNNING;
    assert!(can_transition(state, run_state::DONE));
    assert!(is_terminal(run_state::DONE));
    // A finished run cannot start again.
    assert!(!can_transition(run_state::DONE, run_state::RUNNING));
    assert!(!can_transition(run_state::DONE, run_state::FAILED));
    // A run that died mid-flight is resumable.
    assert!(can_transition(run_state::RUNNING, run_state::RUNNING));
    // Nothing goes back to the queue.
    assert!(!can_transition(run_state::RUNNING, run_state::QUEUED));
}

#[test]
fn cancelling_is_legal_while_waiting_or_running_and_then_terminal() {
    assert!(can_transition(run_state::QUEUED, run_state::CANCELLED));
    assert!(can_transition(run_state::RUNNING, run_state::CANCELLED));
    assert!(is_terminal(run_state::CANCELLED));
    // A cancelled run cannot be finished, failed or restarted afterwards.
    assert!(!can_transition(run_state::CANCELLED, run_state::DONE));
    assert!(!can_transition(run_state::CANCELLED, run_state::RUNNING));
    assert!(!can_transition(run_state::CANCELLED, run_state::CANCELLED));
    // Cancelling wins over a model reply that arrives late.
    assert_eq!(conflict_code(run_state::CANCELLED), "translation_cancelled");
}

#[test]
fn a_failed_run_keeps_its_typed_reason() {
    assert!(can_transition(run_state::QUEUED, run_state::FAILED));
    assert!(can_transition(run_state::RUNNING, run_state::FAILED));
    assert!(!can_transition(run_state::FAILED, run_state::RUNNING));
    assert_eq!(
        reason_from_engine(&EngineError::NoProvider),
        reason::PROVIDER_UNAVAILABLE
    );
    assert_eq!(
        reason_from_engine(&EngineError::Model),
        reason::MODEL_FAILED
    );
    assert_eq!(
        reason_from_engine(&EngineError::Budget {
            cap_micro: 10,
            spent_micro: 9,
        }),
        reason::BUDGET_EXHAUSTED
    );
    assert_eq!(
        wire_code(reason_from_engine(&EngineError::Budget {
            cap_micro: 10,
            spent_micro: 9,
        })),
        "translation_budget_exhausted"
    );
    assert_eq!(conflict_code(run_state::FAILED), "translation_failed");
}

#[test]
fn an_unsupported_target_is_refused_with_its_code_and_the_alternatives() {
    assert_eq!(validate_target("en"), Ok("en".to_string()));
    assert_eq!(validate_target("pt-BR"), Ok("pt-BR".to_string()));
    assert_eq!(validate_target("pt"), Ok("pt-BR".to_string()));
    assert_eq!(validate_target(" ZH "), Ok("zh-CN".to_string()));
    let refusal = validate_target("tlh").err();
    let refusal = refusal.as_ref();
    assert_eq!(
        refusal.map(|refusal| refusal.reason),
        Some(reason::UNSUPPORTED_TARGET)
    );
    assert_eq!(
        refusal.map(|refusal| refusal.code),
        Some("translation_unsupported_target")
    );
    assert_eq!(refusal.map(|refusal| refusal.unprocessable), Some(true));
    let allowed = refusal
        .map(|refusal| refusal.allowed.clone())
        .unwrap_or_default();
    assert!(allowed.iter().any(|tag| tag == "en"));
    assert!(!allowed.iter().any(|tag| tag == "tlh"));
}

#[test]
fn the_glossary_report_names_each_term_once_in_reading_order() {
    let segments = vec![
        segment(0, &["Prazo", "Contrato"]),
        segment(1, &["Contrato", "Cliente"]),
    ];
    assert_eq!(
        glossary_applied(&segments),
        vec![
            "Prazo".to_string(),
            "Contrato".to_string(),
            "Cliente".to_string()
        ]
    );
    assert!(glossary_applied(&[]).is_empty());
    let untranslated = vec![Segment {
        status: "pending".to_string(),
        target: String::new(),
        ..segment(0, &[])
    }];
    assert!(glossary_applied(&untranslated).is_empty());
}

#[test]
fn the_same_request_fingerprints_to_the_same_key() {
    let first = fingerprint(
        "owner-1",
        "O contrato vence amanhã.",
        "en",
        JobMode::Faithful,
        Strategy::Reflective,
        &["g1".to_string(), "g2".to_string()],
        &[term("Contrato", "Contract")],
    );
    // Same request: glossary order and line endings differ, nothing else.
    let second = fingerprint(
        "owner-1",
        "O contrato vence amanhã.\r\n",
        "en",
        JobMode::Faithful,
        Strategy::Reflective,
        &[" G2 ".to_string(), "g1".to_string()],
        &[term("Contrato", "Contract")],
    );
    assert_eq!(first, second);
    assert_eq!(first.len(), 64);
}

#[test]
fn a_different_request_fingerprints_to_a_different_key() {
    let base = fingerprint(
        "owner-1", "texto", "en", JobMode::Fast, Strategy::Direct, &[], &[],
    );
    assert_ne!(
        base,
        fingerprint(
            "owner-1", "texto", "pt-BR", JobMode::Fast, Strategy::Direct, &[], &[],
        )
    );
    assert_ne!(
        base,
        fingerprint(
            "owner-1", "texto", "en", JobMode::Faithful, Strategy::Reflective, &[], &[],
        )
    );
    assert_ne!(
        base,
        fingerprint(
            "owner-1", "outro texto", "en", JobMode::Fast, Strategy::Direct, &[], &[],
        )
    );
    assert_ne!(
        base,
        fingerprint(
            "owner-2", "texto", "en", JobMode::Fast, Strategy::Direct, &[], &[],
        )
    );
    assert_ne!(
        base,
        fingerprint(
            "owner-1",
            "texto",
            "en",
            JobMode::Fast,
            Strategy::Direct,
            &[],
            &[term("texto", "text")]
        )
    );
    assert_ne!(
        fingerprint(
            "owner-1", "texto", "en", JobMode::Fast, Strategy::Direct, &[], &[],
        ),
        fingerprint(
            "owner-1",
            "texto",
            "en",
            JobMode::Fast,
            Strategy::Direct,
            &["g1".to_string()],
            &[]
        )
    );
}

#[test]
fn the_fingerprint_is_taken_over_the_resolved_target() {
    let resolved = validate_target("pt").unwrap_or_default();
    assert_eq!(
        fingerprint(
            "owner-1", "texto", &resolved, JobMode::Fast, Strategy::Direct, &[], &[],
        ),
        fingerprint(
            "owner-1", "texto", "pt-BR", JobMode::Fast, Strategy::Direct, &[], &[],
        )
    );
}

#[test]
fn different_strategies_never_share_an_idempotency_key() {
    let direct = fingerprint(
        "owner-1", "texto", "en", JobMode::Fast, Strategy::Direct, &[], &[],
    );
    let reflective = fingerprint(
        "owner-1", "texto", "en", JobMode::Fast, Strategy::Reflective, &[], &[],
    );
    assert_ne!(direct, reflective);
}
