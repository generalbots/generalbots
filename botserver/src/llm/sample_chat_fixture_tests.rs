//! Tests for the gated deterministic Chat fixture provider (#4734, #4375).

use super::*;

async fn collect(messages: Value) -> String {
    let provider = SampleChatFixtureProvider::for_tests();
    let (tx, mut rx) = mpsc::channel::<String>(128);
    provider
        .generate_stream("", &messages, tx, MODEL_ID, "", None)
        .await
        .expect("fixture stream");
    let mut out = String::new();
    while let Some(chunk) = rx.recv().await {
        out.push_str(&chunk);
    }
    out
}

#[test]
fn gating_requires_explicit_config_and_sample_or_env_opt_in() {
    assert!(is_active(SAMPLE_BOT_ID, Some("1"), false));
    assert!(is_active(SAMPLE_BOT_ID, Some("true"), false));
    assert!(!is_active(SAMPLE_BOT_ID, Some("0"), true));
    assert!(!is_active(SAMPLE_BOT_ID, None, true));
    let other = Uuid::from_u128(0x1111);
    assert!(!is_active(other, Some("1"), false));
    assert!(is_active(other, Some("1"), true));
    assert!(!is_active(other, None, true));
    assert_eq!(delay_ms_from(Some("1500")), 1500);
    assert_eq!(delay_ms_from(Some("99999")), 10_000);
    assert_eq!(delay_ms_from(None), 0);
}

#[tokio::test]
async fn normal_reply_is_deterministic_and_echoes_the_unique_turn() {
    let messages = json!([
        {"role":"system","content":"sample"},
        {"role":"user","content":"uc1 unique 4734"}
    ]);
    let first = collect(messages.clone()).await;
    let second = collect(messages).await;
    assert_eq!(first, second);
    assert!(first.contains("uc1 unique 4734"));
    assert!(first.starts_with("Sample fixture reply: "));
    assert!(first.contains("no external model was called"));
}

#[tokio::test]
async fn attachment_reply_names_the_uploaded_file_without_reading_it() {
    let text = collect(json!([{
        "role":"user",
        "content":"Please review\n\n[User attached a file stored at inbox/notes.txt; size=12]"
    }]))
    .await;
    assert!(text.contains("received attachment notes.txt"));
}

#[tokio::test]
async fn tool_directive_emits_a_real_tool_call_and_followup_answers_with_result() {
    let call = collect(json!([{"role":"user","content":"[fixture:tool] check"}]))
        .await;
    let parsed: Value = serde_json::from_str(&call).expect("tool call JSON");
    assert_eq!(parsed["__tool_call__"], true);
    assert_eq!(parsed["name"], tool_name());
    let followup = format!(
        "The tool finished with this result:\n\n{}\n\nAnswer now.",
        tool_result()
    );
    let final_text = collect(json!([
        {"role":"user","content":"[fixture:tool] check"},
        {"role":"assistant","content":call},
        {"role":"user","content":followup}
    ]))
    .await;
    assert!(final_text.contains("tool returned:"));
    assert!(final_text.contains("sample workspace is ready"));
}

#[tokio::test]
async fn error_directive_uses_the_classified_error_sentinel() {
    let out = collect(json!([{"role":"user","content":"[fixture:error]"}]))
        .await;
    assert!(out.starts_with(error_classify::ERROR_SENTINEL));
    assert!(out.contains("fixture_error"));
}

#[test]
fn suggestions_are_localized_and_tool_chip_invokes_the_fixture_tool() {
    let _ = botcore::i18n::init_i18n(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../botlib/locales"
    ));
    let en = suggestions(&botcore::i18n::Locale::new("en").expect("en"));
    let pt = suggestions(&botcore::i18n::Locale::new("pt-BR").expect("pt-BR"));
    assert_eq!(en.len(), 2);
    assert_ne!(en[0].text, pt[0].text);
    assert_eq!(en[0].text, "Summarize the sample notes");
    assert_eq!(pt[0].text, "Resuma as notas de exemplo");
    let action: Value =
        serde_json::from_str(en[1].action.as_deref().expect("tool action")).expect("json");
    assert_eq!(action["type"], "invoke_tool");
    assert_eq!(action["tool"], tool_name());
}

#[test]
fn fixture_declares_deterministic_error_auth_delay_and_retry_directives() {
    assert_eq!(directive("error"), "[fixture:error]");
    assert_eq!(directive("auth"), "[fixture:401]");
    assert_eq!(directive("delay"), "[fixture:delay]");
    assert_eq!(directive("retry"), "[fixture:retry]");
    assert_eq!(fixture_delay_ms(), 1500);
}

#[test]
fn effective_delay_uses_config_or_delay_directive() {
    let messages = json!([{"role":"user","content":"[fixture:delay] unique delay 4375"}]);
    assert_eq!(SampleChatFixtureProvider::for_tests().effective_delay_ms(&messages), 1500);
    assert_eq!(SampleChatFixtureProvider::new(25).effective_delay_ms(&messages), 25);
    let plain = json!([{"role":"user","content":"ordinary message"}]);
    assert_eq!(SampleChatFixtureProvider::for_tests().effective_delay_ms(&plain), 0);
}

#[tokio::test]
async fn auth_directive_classifies_as_localizable_model_auth() {
    let out = collect(json!([{"role":"user","content":"[fixture:401] unique auth 4734"}]))
        .await;
    assert!(out.starts_with(error_classify::ERROR_SENTINEL));
    let detail = error_classify::parse_sentinel(&out).expect("sentinel detail");
    assert_eq!(error_classify::classify(detail), error_classify::LlmErrorCode::ModelAuth);
    assert_eq!(
        error_classify::LlmErrorCode::ModelAuth.i18n_key(),
        "error-model-auth"
    );
}

#[tokio::test]
async fn retry_directive_fails_first_attempt_and_succeeds_on_retry() {
    let messages = json!([{"role":"user","content":"[fixture:retry] unique retry 4375"}]);
    let first = collect(messages.clone()).await;
    assert!(first.starts_with(error_classify::ERROR_SENTINEL));
    let detail = error_classify::parse_sentinel(&first).expect("sentinel detail");
    assert!(detail.contains("fixture_retry"));
    let second = collect(messages).await;
    assert!(!second.starts_with(error_classify::ERROR_SENTINEL));
    assert!(second.starts_with("Sample fixture reply: "));
    assert!(second.contains("unique retry 4375"));
}
