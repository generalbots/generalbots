use super::*;
use serde_json::json;

const LIGHTNING: &str = "nvidia/nemotron-3.5-lightning:free";
const ULTRA: &str = "nvidia/nemotron-3-ultra-550b-a55b:free";
const NANO: &str = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free";

fn sample_list() -> Vec<serde_json::Value> {
    vec![
        json!({"id": "kilo-auto/free", "isFree": true, "context_length": 256000}),
        json!({"id": "inclusionai/ling-3.2-flash:free", "isFree": true, "context_length": 1048576}),
        json!({"id": LIGHTNING, "isFree": true, "context_length": 1000000}),
        json!({"id": ULTRA, "isFree": true, "context_length": 1000000}),
        json!({"id": "baidu/ernie-5.5-flash-preview:free", "isFree": true, "context_length": 1024000}),
        json!({"id": "liquid/lfm-3-1.7b:free", "isFree": true, "context_length": 262144}),
        json!({"id": "particle-ai/particle-1:free", "isFree": true, "context_length": 1048576}),
        json!({"id": NANO, "isFree": true, "context_length": 256000}),
        json!({"id": "openai/gpt-4o", "isFree": false, "context_length": 128000}),
    ]
}

#[test]
fn picks_the_default_model_first() {
    assert_eq!(pick_from_list(&sample_list(), &[]).unwrap(), LIGHTNING);
}

#[test]
fn falls_back_to_next_preferred_when_first_absent() {
    let list = vec![
        json!({"id": "particle-ai/particle-1:free", "isFree": true, "context_length": 1048576}),
        json!({"id": ULTRA, "isFree": true, "context_length": 1000000}),
    ];
    assert_eq!(pick_from_list(&list, &[]).unwrap(), ULTRA);
}

#[test]
fn falls_back_to_largest_ctx_of_the_same_vendor_when_no_preferred() {
    let list = vec![
        json!({"id": "inclusionai/ling-3.2-flash:free", "isFree": true, "context_length": 4000000}),
        json!({"id": "nvidia/model-small:free", "isFree": true, "context_length": 100000}),
        json!({"id": "nvidia/model-large:free", "isFree": true, "context_length": 500000}),
    ];
    assert_eq!(pick_from_list(&list, &[]).unwrap(), "nvidia/model-large:free");
}

#[test]
fn other_vendors_are_never_picked() {
    let list = vec![
        json!({"id": "particle-ai/particle-1:free", "isFree": true, "context_length": 1048576}),
        json!({"id": "liquid/lfm-3-1.7b:free", "isFree": true, "context_length": 262144}),
        json!({"id": "inclusionai/ling-3.2-flash:free", "isFree": true, "context_length": 1048576}),
    ];
    assert!(pick_from_list(&list, &[]).is_none());
}

#[test]
fn skips_auto_router() {
    let picked = pick_from_list(&sample_list(), &[]).unwrap();
    assert!(!picked.contains("auto"));
}

#[test]
fn skips_non_free_models() {
    let list = vec![
        json!({"id": "openai/gpt-4o", "isFree": false, "context_length": 128000}),
        json!({"id": "nvidia/paid-model", "isFree": false, "context_length": 128000}),
    ];
    assert!(pick_from_list(&list, &[]).is_none());
}

#[test]
fn falls_back_to_dominated_when_no_good_candidate() {
    let list = vec![json!({"id": NANO, "isFree": true, "context_length": 256000})];
    assert_eq!(pick_from_list(&list, &[]).unwrap(), NANO);
}

#[test]
fn vendor_is_the_part_before_the_slash() {
    assert_eq!(vendor_of(LIGHTNING), "nvidia");
    assert_eq!(vendor_of("no-slash:free"), "");
    assert!(same_vendor_as_default(ULTRA));
    assert!(same_vendor_as_default("NVIDIA/other:free"));
    assert!(!same_vendor_as_default("particle-ai/particle-1:free"));
    assert!(!same_vendor_as_default("nvidia-like:free"));
}

#[test]
fn detects_free_model_404() {
    assert!(is_free_model_404(
        r#"LLM request failed with status: 404 Not Found: {"error":"The requested model 'dots-studio/dots-3-note-preview:free' does not exist"}"#
    ));
    assert!(!is_free_model_404("connection refused"));
    assert!(!is_free_model_404("404 not found")); // no :free
}

#[test]
fn should_replace_blocks_same_model() {
    assert!(!should_replace("model-a:free", "model-a:free", None, 60));
}

#[test]
fn should_replace_blocks_during_cooldown() {
    assert!(!should_replace("model-a:free", "model-b:free", Some(10), 60));
}

#[test]
fn should_replace_allows_after_cooldown() {
    assert!(should_replace("model-a:free", "model-b:free", Some(61), 60));
}

#[test]
fn should_replace_allows_first_time() {
    assert!(should_replace("model-a:free", "model-b:free", None, 60));
}

#[test]
fn detects_free_model_stall_apart_from_404() {
    let stall = super::super::free_stall::stall_detail(ULTRA);
    assert!(is_free_model_stall(&stall));
    assert!(!is_free_model_404(&stall));
    assert!(!is_free_model_stall("Turn timed out after 300s"));
    assert!(!is_free_model_stall("LLM request failed with status: 404 Not Found: model x:free"));
}

#[test]
fn picker_skips_excluded_and_takes_next_preferred() {
    let picked = pick_from_list(&sample_list(), &[LIGHTNING.to_string()]).unwrap();
    assert_eq!(picked, ULTRA);
    let both = vec![LIGHTNING.to_string(), ULTRA.to_string()];
    assert_eq!(pick_from_list(&sample_list(), &both).unwrap(), NANO);
}

#[test]
fn picker_gives_none_when_all_excluded() {
    let list = vec![
        json!({"id": LIGHTNING, "isFree": true, "context_length": 1000000}),
        json!({"id": ULTRA, "isFree": true, "context_length": 1000000}),
    ];
    let all = vec![LIGHTNING.to_string(), ULTRA.to_string()];
    assert!(pick_from_list(&list, &all).is_none());
}

#[test]
fn loop_guard_first_stall_moves_on_second_within_cooldown_stops() {
    assert!(should_replace(LIGHTNING, ULTRA, None, REPLACEMENT_COOLDOWN_SECS));
    assert!(!should_replace(ULTRA, NANO, Some(46), REPLACEMENT_COOLDOWN_SECS));
}

#[test]
fn retries_with_a_different_good_configured_model() {
    // Another turn swapped ULTRA -> LIGHTNING while this one ran on ULTRA.
    let bad = vec![ULTRA.to_string()];
    assert!(retry_configured(ULTRA, Some(LIGHTNING), &bad, false));
}

#[test]
fn no_configured_retry_for_same_bad_foreign_or_repeated() {
    let bad = vec![ULTRA.to_string()];
    assert!(!retry_configured(ULTRA, Some(ULTRA), &bad, false));
    assert!(!retry_configured(LIGHTNING, Some(ULTRA), &bad, false));
    assert!(!retry_configured(ULTRA, Some("particle-ai/particle-1:free"), &bad, false));
    assert!(!retry_configured(ULTRA, Some(LIGHTNING), &bad, true));
    assert!(!retry_configured(ULTRA, None, &bad, false));
    assert!(!retry_configured(ULTRA, Some("  "), &bad, false));
}

#[test]
fn free_turn_detection() {
    assert!(botsettings::model_config::is_free_endpoint("https://api.kilo.ai/api/gateway/chat/completions"));
    assert!(!botsettings::model_config::is_free_endpoint("https://api.openai.com/v1/chat/completions"));
}
