//! Offline tests for campaign AI prompt context and scope resolution (#4539).

use super::super::prompts::{
    build_generation_prompt_with_context, build_personalization_prompt_with_context,
};
use super::{resolve_scope, ContactInfo};
use crate::ai::ContentGenerationRequest;
use uuid::Uuid;

#[test]
fn verified_caller_claims_win() {
    let (org, branch) = (Uuid::new_v4(), Uuid::new_v4());
    let got = resolve_scope(Some(org), Some(branch), Uuid::nil(), Uuid::nil());
    assert_eq!(got, (org, branch));
}

#[test]
fn nil_and_missing_claims_fall_back_to_default() {
    let default = (Uuid::new_v4(), Uuid::new_v4());
    let resolved = |o, b| resolve_scope(o, b, default.0, default.1);
    assert_eq!(resolved(None, None), default);
    assert_eq!(resolved(Some(Uuid::nil()), Some(Uuid::nil())), default);
}

#[test]
fn each_component_falls_back_independently() {
    let (org, branch) = (Uuid::new_v4(), Uuid::new_v4());
    assert_eq!(resolve_scope(Some(org), None, Uuid::nil(), branch), (org, branch));
    assert_eq!(resolve_scope(None, Some(branch), org, Uuid::nil()), (org, branch));
}

fn generation_request(skill_ref: Option<&str>) -> ContentGenerationRequest {
    ContentGenerationRequest {
        channel: "email".to_string(),
        goal: "announce the new plan".to_string(),
        audience_description: "existing customers".to_string(),
        template_variables: None,
        tone: None,
        length: None,
        skill_ref: skill_ref.map(str::to_string),
    }
}

#[test]
fn generation_prompt_carries_prompt_md_and_installed_skills() {
    let context = "\n\nBOT PROMPT.md (bot-specific rules — follow these together with this task):\nNever promise discounts.\n\nINSTALLED SKILLS\n- brand-voice: concise and factual\n";
    let prompt = build_generation_prompt_with_context(&generation_request(None), context);
    assert!(prompt.contains("BOT CONTEXT"));
    assert!(prompt.contains("Never promise discounts."));
    assert!(prompt.contains("- brand-voice: concise and factual"));
    assert!(prompt.contains("skills.find"));
    assert!(prompt.contains("numbered workflow"));
    assert!(prompt.contains("Self-check"));
    assert!(prompt.contains("Valid example"));
}

#[test]
fn generation_prompt_without_context_is_a_graceful_no_op() {
    let prompt = build_generation_prompt_with_context(&generation_request(None), "");
    assert!(prompt.contains("You are a marketing expert"));
    assert!(prompt.contains("announce the new plan"));
    assert!(!prompt.contains("BOT CONTEXT"));
}

#[test]
fn generation_request_accepts_a_playbook_reference() {
    let req: ContentGenerationRequest = serde_json::from_str(
        r#"{"channel":"email","goal":"g","audience_description":"a","template_variables":null,"tone":null,"length":null,"playbook":"brand-voice"}"#,
    )
    .expect("deserialize playbook alias");
    assert_eq!(req.skill_ref.as_deref(), Some("brand-voice"));
    let prompt = build_generation_prompt_with_context(&req, "context");
    assert!(prompt.contains("Apply the referenced skill/playbook: brand-voice"));
}

#[test]
fn personalization_prompt_carries_bot_context_without_marking_template() {
    let contact = ContactInfo {
        first_name: Some("Ana".to_string()),
        last_name: None,
        email: None,
        phone: None,
        company: None,
    };
    let prompt = build_personalization_prompt_with_context(
        &contact,
        "Hello {first_name}",
        &serde_json::Value::Null,
        "\n\nBOT PROMPT.md:\nBe concise.\n",
    );
    assert!(prompt.contains("BOT CONTEXT"));
    assert!(prompt.contains("Be concise."));
    assert!(prompt.contains("Hello {first_name}"));
}
