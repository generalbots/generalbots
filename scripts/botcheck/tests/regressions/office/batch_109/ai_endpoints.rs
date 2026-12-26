use super::support::{
    count_matches, count_regex, forbid_text, read_with_probe, require_text, span,
};

const SLIDES: &str = "botserver/crates/botslides/src/handlers/ai.rs";
const SLIDES_TESTS: &str = "botserver/crates/botslides/src/handlers/ai_tests.rs";
const SLIDES_DTO: &str = "botserver/crates/botslides/src/types/requests.rs";
const SHEET: &str = "botserver/crates/botsheet/src/handlers/ai.rs";
const SHEET_TESTS: &str = "botserver/crates/botsheet/src/handlers/ai_tests.rs";
const SHEET_DTO: &str = "botserver/crates/botsheet-core/src/types/requests_feature.rs";

fn verbs_in(src: &str) -> usize {
    let block = span(
        src,
        "const ALLOWED_ACTIONS: &[&str] = &[",
        "];",
        "allowed actions",
    );
    count_regex(block, r#""(?:slides|sheet)\.[a-z.]+""#, "typed verbs")
}

#[test]
fn slides_ai_handler_has_no_keyword_to_hints_table() {
    let src = read_with_probe(SLIDES);
    assert!(src.len() > 5000, "Slides handler must be non-trivial");
    forbid_text(&src, "fn ai_reply_for", "keyword table removed from Slides");
    for hint in [
        "This chat endpoint",
        "cannot modify the",
        "cannot insert",
        "only explains how to use the editor",
        "Use the + button",
        "the slide insert menu",
    ] {
        forbid_text(&src, hint, "canned Slides hint removed");
    }
}

#[test]
fn sheet_ai_handler_has_no_keyword_to_hints_table() {
    let src = read_with_probe(SHEET);
    assert!(src.len() > 5000, "Sheet handler must be non-trivial");
    forbid_text(&src, "fn ai_reply_for", "keyword table removed from Sheet");
    for hint in [
        "This chat endpoint",
        "cannot modify the",
        "cannot insert",
        "cannot sort data",
        "only explains how to use the editor",
        "AutoSum in the toolbar",
        "number-format control",
    ] {
        forbid_text(&src, hint, "canned Sheet hint removed");
    }
}

#[test]
fn slides_ai_calls_configured_llm_and_returns_typed_verbs() {
    let src = read_with_probe(SLIDES);
    let complete = span(&src, "fn llm_config(settings:", "fn system_prompt(", "slides LLM");
    require_text(&complete, "ModelSettings", "scoped model settings are accepted");
    require_text(&complete, "settings.url", "configured URL is used");
    require_text(&complete, "settings.key", "configured key is used");
    require_text(&complete, "settings.model", "model override is supported");
    require_text(&complete, "async fn llm_complete(", "LLM completion helper ships");
    require_text(&complete, "post_authorized", "Bearer key sent");
    require_text(&complete, "Unavailable::NotConfigured", "missing config explicit");
    require_text(&complete, "Unavailable::Provider", "provider failures explicit");
    require_text(&complete, "choices", "completion envelope read");
    let handler = span(&src, "pub async fn handle_slides_ai", "#[cfg(test)]", "slides handler");
    require_text(
        &handler,
        "platform_model_settings_for_principal",
        "handler resolves entitlement-scoped settings",
    );
    require_text(
        &handler,
        "llm_complete(&settings, &system_prompt(), &user_prompt(&req)).await",
        "handler calls LLM",
    );
    require_text(
        &handler,
        "Json(parse_llm_answer(&content, &req)).into_response()",
        "LLM answer returned",
    );
    require_text(&handler, "unavailable_response(reason)", "failure explicit 503");
    assert!(
        verbs_in(&src) >= 9,
        "Slides verb allowlist complete, got {}",
        verbs_in(&src)
    );
    require_text(&src, "\"slides.slide.add\"", "add slide verb");
    require_text(&src, "\"slides.transition.set\"", "transition verb");
}

#[test]
fn sheet_ai_reuses_existing_call_llm_path_and_typed_verbs() {
    let src = read_with_probe(SHEET);
    let handler = span(
        &src,
        "pub async fn handle_sheet_ai",
        "pub async fn handle_evaluate_ai_prompt",
        "sheet handler",
    );
    require_text(&handler, "llm_available()", "configuration checked first");
    require_text(&handler, "call_llm(&prompt).await", "existing Sheet LLM path reused");
    require_text(&handler, "build_prompt(&req)", "request reaches LLM prompt");
    require_text(
        &handler,
        "parse_llm_answer(&content, &req)",
        "LLM answer parsed into DTO",
    );
    require_text(
        &handler,
        "unavailable_response(Unavailable::NotConfigured)",
        "missing config is 503",
    );
    require_text(
        &handler,
        "unavailable_response(Unavailable::Provider)",
        "provider error is 503",
    );
    let available = span(&src, "fn llm_available()", "fn build_prompt(", "llm_available");
    require_text(&available, "\"BOT_AI_PROMPT_URL\"", "existing provider variable");
    assert!(
        verbs_in(&src) >= 10,
        "Sheet verb allowlist complete, got {}",
        verbs_in(&src)
    );
    require_text(&src, "\"sheet.formula.set\"", "formula verb");
    require_text(&src, "\"sheet.pivot.create\"", "pivot verb");
}

#[test]
fn unavailability_is_typed_503_with_no_instruction_reply() {
    for file in [SLIDES, SHEET] {
        let src = read_with_probe(file);
        let body = span(&src, "fn unavailable_body(", "fn unavailable_response(", "unavailable body");
        require_text(&body, "\"error\": \"ai_unavailable\"", "typed error code");
        require_text(&body, "\"reason\": reason.reason()", "typed reason");
        forbid_text(&body, "response", "no instruction text in error body");
        let response = span(
            &src,
            "fn unavailable_response(",
            "pub async fn handle_",
            "unavailable response",
        );
        require_text(&response, "StatusCode::SERVICE_UNAVAILABLE", "503 status");
        require_text(&response, "Json(unavailable_body(reason))", "typed JSON body");
    }
}

#[test]
fn typed_verbs_are_allowlisted_and_context_is_injected() {
    for file in [SLIDES, SHEET] {
        let src = read_with_probe(file);
        let parsed = span(&src, "fn parse_llm_answer(", "fn unavailable_body(", "parse answer");
        require_text(&parsed, "ALLOWED_ACTIONS.contains", "action allowlisted");
        require_text(&parsed, "serde_json::Value::Object", "data must be object");
        require_text(&parsed, "data = None", "stripped actions carry no data");
    }
    let slides = read_with_probe(SLIDES);
    let sheet = read_with_probe(SHEET);
    require_text(
        span(&slides, "fn parse_llm_answer(", "fn unavailable_body(", "slides parse"),
        "\"presentation_id\"",
        "slides injects deck context",
    );
    require_text(
        span(&sheet, "fn parse_llm_answer(", "fn unavailable_body(", "sheet parse"),
        "\"file_id\"",
        "sheet injects file context",
    );
}

#[test]
fn dto_fields_match_handlers() {
    let slides = read_with_probe(SLIDES_DTO);
    let slides_req = span(&slides, "pub struct SlidesAiRequest {", "}", "SlidesAiRequest");
    require_text(&slides_req, "#[serde(alias = \"prompt\")]", "editor form alias");
    require_text(&slides_req, "pub command: String,", "required command");
    require_text(&slides_req, "pub slide_index: Option<usize>,", "optional slide index");
    require_text(
        &slides_req,
        "pub presentation_id: Option<String>,",
        "optional deck id",
    );
    let slides_resp = span(&slides, "pub struct SlidesAiResponse {", "}", "SlidesAiResponse");
    require_text(&slides_resp, "pub response: String,", "response field");
    require_text(&slides_resp, "pub action: Option<String>,", "action field");
    require_text(&slides_resp, "pub data: Option<serde_json::Value>,", "data field");

    let sheet = read_with_probe(SHEET_DTO);
    let sheet_req = span(&sheet, "pub struct SheetAiRequest {", "}", "SheetAiRequest");
    for field in ["command", "selection", "active_cell", "sheet_id"] {
        require_text(
            &sheet_req,
            &format!("pub {field}:"),
            "Sheet DTO field",
        );
    }
    let sheet_resp = span(&sheet, "pub struct SheetAiResponse {", "}", "SheetAiResponse");
    for field in ["response", "action", "data"] {
        require_text(
            &sheet_resp,
            &format!("pub {field}:"),
            "Sheet response field",
        );
    }
}

#[test]
fn offline_unit_tests_cover_typed_actions_and_unavailability() {
    for file in [SLIDES_TESTS, SHEET_TESTS] {
        let src = read_with_probe(file);
        assert!(src.len() > 2500, "non-vacuity: {file} must be substantial");
        assert!(
            count_matches(&src, "#[test]") >= 6,
            "{file} needs at least six tests"
        );
        for name in [
            "typed_action_is_extracted",
            "unlisted_action_is_never_executable",
            "unavailability_is_typed_without_instructions",
            "handler_has_no_keyword_hint_table",
        ] {
            require_text(&src, name, &format!("{file} must test {name}"));
        }
        require_text(&src, "include_str!(\"ai.rs\")", &format!("{file} handler hint-free check"));
    }
    require_text(
        &read_with_probe(SLIDES_TESTS),
        "prompts_carry_every_allowed_verb_and_the_request_context",
        "slides prompt coverage test",
    );
    require_text(
        &read_with_probe(SHEET_TESTS),
        "every_action_command_reaches_the_llm_prompt",
        "sheet prompt coverage test",
    );
}
