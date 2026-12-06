use super::*;

fn props(per_slot_ctx: Option<u32>, slots: Option<u32>) -> EngineProps {
    EngineProps {
        per_slot_ctx,
        slots,
    }
}

#[test]
fn a_matching_window_is_not_a_mismatch() {
    assert_eq!(
        window_mismatch(32_768, 1, &props(Some(32_768), Some(1))),
        None
    );
    assert_eq!(
        window_mismatch(32_768, 2, &props(Some(16_384), Some(2))),
        None
    );
}

#[test]
fn a_context_divided_differently_is_reported() {
    let problem = window_mismatch(32_768, 1, &props(Some(16_384), Some(1)))
        .expect("a different per-slot window");
    assert!(problem.contains("16384"), "{problem}");
    assert!(problem.contains("32768"), "{problem}");
}

#[test]
fn a_different_slot_count_is_reported() {
    let problem =
        window_mismatch(8_192, 1, &props(Some(8_192), Some(4))).expect("a different slot count");
    assert!(problem.contains("opened 4 slot"), "{problem}");
}

#[test]
fn an_engine_that_reports_nothing_is_not_a_mismatch() {
    assert_eq!(window_mismatch(8_192, 1, &props(None, None)), None);
    assert_eq!(
        window_mismatch(8_192, 1, &props(Some(8_192), None)),
        None,
        "a build without total_slots still confirms the window"
    );
}

#[test]
fn the_props_body_is_read_like_llama_cpp_writes_it() {
    let body = r#"{
        "default_generation_settings": { "n_ctx": 16384, "temperature": 0.6 },
        "total_slots": 2,
        "model_path": "/data/llm/model.gguf"
    }"#;
    assert_eq!(props_from_body(body), Some(props(Some(16_384), Some(2))));
}

#[test]
fn an_unreadable_props_body_yields_nothing() {
    assert_eq!(props_from_body("not json"), None);
    assert_eq!(props_from_body("{}"), None);
    assert_eq!(
        props_from_body(r#"{"total_slots": 0}"#),
        Some(props(None, Some(0)))
    );
}
