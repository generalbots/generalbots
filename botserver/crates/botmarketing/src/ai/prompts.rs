//! Campaign prompt construction (#4539): detail-first prompts for weaker
//! models that also carry the bot's `PROMPT.md` and installed skills.

use super::body::ContactInfo;
use super::{ContentGenerationRequest, DEFAULT_LENGTH, DEFAULT_TONE};

/// Numbered workflow, JSON schema + valid example, self-check and bot context.
pub(super) fn build_generation_prompt_with_context(
    req: &ContentGenerationRequest,
    context: &str,
) -> String {
    let tone = req.tone.as_deref().unwrap_or(DEFAULT_TONE);
    let length = req.length.as_deref().unwrap_or(DEFAULT_LENGTH);
    let context_section = if context.trim().is_empty() {
        String::new()
    } else {
        format!("\nBOT CONTEXT\n{}\n", context.trim())
    };
    let skill_line = match req.skill_ref.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(skill) => format!(
            "Apply the referenced skill/playbook: {skill}. Read it with `skills.find {{query}}` if its body is not included above.\n"
        ),
        None => "If an INSTALLED SKILLS line matches the goal, read its body with `skills.find {{query}}` before writing.\n".to_string(),
    };

    format!(
        "You are a marketing expert. Create {length} marketing content for the {channel} channel.\n\
         Follow this numbered workflow exactly:\n\
         1. Read BOT CONTEXT first and follow every rule in BOT PROMPT.md (brand rules, banned claims, required sections, consent/approval constraints).\n\
         2. {skill_line}\
         3. Draft the subject (if email), body and CTA for the goal, audience and tone.\n\
         4. Write 2 variations with different tones.\n\
         5. Self-check before answering: every PROMPT.md/skill rule is respected, there are no banned terms or unapproved promises, the channel and length are correct, and the JSON matches the schema with no prose or markdown fences.\n\
         Goal: {goal}\nAudience: {audience}\nTone: {tone}\n{context_section}\n\
         Respond with JSON only:\n\
         {{\"subject\":\"...\",\"body\":\"...\",\"cta\":\"...\",\
         \"variations\":[{{\"name\":\"friendly\",\"body\":\"...\",\"tone\":\"friendly\"}},\
         {{\"name\":\"urgent\",\"body\":\"...\",\"tone\":\"urgent\"}}]}}\n\
         Valid example: {{\"subject\":\"Your weekly update\",\"body\":\"Here is what changed...\",\"cta\":\"Learn more\",\"variations\":[{{\"name\":\"friendly\",\"body\":\"...\",\"tone\":\"friendly\"}},{{\"name\":\"urgent\",\"body\":\"...\",\"tone\":\"urgent\"}}]}}",
        length = length, channel = req.channel, goal = req.goal,
        audience = req.audience_description, tone = tone,
        skill_line = skill_line, context_section = context_section,
    )
}

/// Personalization (campaign template rendering) also honours `PROMPT.md`.
pub(super) fn build_personalization_prompt_with_context(
    contact: &ContactInfo,
    template: &str,
    context: &serde_json::Value,
    bot_context: &str,
) -> String {
    let context_str = if context.is_null() {
        String::new()
    } else {
        format!("\nAdditional context: {}", context)
    };
    let bot_context_section = if bot_context.trim().is_empty() {
        String::new()
    } else {
        format!("\nBOT CONTEXT\n{}\nFollow every rule in BOT PROMPT.md.", bot_context.trim())
    };

    let first_name = contact.first_name.as_deref().unwrap_or("there");
    let last_name = contact.last_name.as_deref().unwrap_or("");
    let email = contact.email.as_deref().unwrap_or("");
    let phone = contact.phone.as_deref().unwrap_or("");
    let company = contact.company.as_deref().unwrap_or("");

    format!(
        "Personalize this marketing message for: {} {} ({}, {}, {}){}{}\n\nTemplate:\n{}\n\nFollow this numbered workflow: 1) read BOT CONTEXT; 2) personalize only the template fields with the contact data; 3) keep every PROMPT.md/skill constraint intact; 4) return the personalized message only, no preamble or markdown fences.",
        first_name, last_name, email, phone, company, context_str, bot_context_section, template
    )
}
