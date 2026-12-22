//! Offline contract tests for the shared #4539 bot context builder.

use super::*;

#[test]
fn missing_prompt_and_skills_render_nothing() {
    let context = BotPromptContext::from_parts(None, std::iter::empty(), Vec::new(), Vec::new());
    assert!(context.is_empty());
    assert_eq!(context.render_for_prompt(), "");
}

#[test]
fn prompt_md_and_enabled_skill_lines_are_both_included() {
    let context = BotPromptContext::from_parts(
        Some("Always answer in English and never promise discounts."),
        vec![
            ("brand-voice".to_string(), Some("Tone and wording rules".to_string())),
            ("invoice-helper".to_string(), None),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert!(!context.is_empty());
    let rendered = context.render_for_prompt();
    assert!(rendered.contains("BOT PROMPT.md"));
    assert!(rendered.contains("never promise discounts"));
    assert!(rendered.contains("INSTALLED SKILLS"));
    assert!(rendered.contains("- brand-voice: Tone and wording rules"));
    assert!(rendered.contains("- invoice-helper: "));
    assert!(rendered.contains("skills.find"));
}

#[test]
fn relevant_skill_bodies_are_appended_as_guidance() {
    let context = BotPromptContext::from_parts(
        Some("Prompt"),
        vec![("deck".to_string(), Some("Slide rules".to_string()))],
        vec![BotSkillBody {
            name: "deck".to_string(),
            description: "Slide rules".to_string(),
            body: "Use 16:9 slides with one idea per slide.".to_string(),
            truncated: false,
        }],
        Vec::new(),
    );
    let rendered = context.render_for_prompt();
    assert!(rendered.contains("RELEVANT SKILL BODIES"));
    assert!(rendered.contains("### Skill: deck"));
    assert!(rendered.contains("Use 16:9 slides with one idea per slide."));
}

#[test]
fn prompt_skill_lines_and_rendered_context_stay_bounded() {
    let long_prompt = "p".repeat(MAX_PROMPT_CHARS + 500);
    let long_description = "d".repeat(MAX_SKILL_DESCRIPTION_CHARS + 100);
    let skills: Vec<(String, Option<String>)> = (0..100)
        .map(|index| (format!("skill-{index}"), Some(long_description.clone())))
        .collect();
    let context = BotPromptContext::from_parts(
        Some(&long_prompt),
        skills,
        vec![BotSkillBody {
            name: "huge".to_string(),
            description: "huge".to_string(),
            body: "b".repeat(MAX_SKILL_BODY_CHARS * 4),
            truncated: false,
        }],
        Vec::new(),
    );
    assert!(context.prompt_md.chars().count() <= MAX_PROMPT_CHARS);
    assert!(context.prompt_md.contains("PROMPT.md truncated"));
    assert!(!context.skills_block.contains(&long_description));
    assert_eq!(context.skill_bodies.len(), 1);
    assert!(context.skill_bodies[0].truncated);
    assert!(context.skill_bodies[0].body.chars().count() <= MAX_SKILL_BODY_CHARS);
    let rendered = context.render_for_prompt();
    assert!(rendered.chars().count() <= MAX_CONTEXT_CHARS);
    assert!(rendered.contains("bot context truncated"));
}

#[test]
fn multiple_skill_bodies_share_the_total_budget() {
    let body = || BotSkillBody {
        name: "wide".to_string(),
        description: String::new(),
        body: "w".repeat(MAX_SKILL_BODY_CHARS),
        truncated: false,
    };
    let context = BotPromptContext::from_parts(
        None,
        std::iter::empty(),
        vec![body(), body(), body()],
        Vec::new(),
    );
    assert_eq!(context.skill_bodies.len(), 2);
    let total: usize = context
        .skill_bodies
        .iter()
        .map(|skill| skill.body.chars().count())
        .sum();
    assert!(total <= MAX_SKILL_BODY_TOTAL_CHARS);
}

#[test]
fn skill_search_terms_mirror_skills_find() {
    assert_eq!(
        skill_search_terms("branded deck"),
        vec!["branded", "brand", "deck"]
    );
    assert!(skill_search_terms("presentations").contains(&"presentation".to_string()));
    assert!(skill_search_terms("  ").is_empty());
    assert!(skill_search_terms("a!").is_empty());
}

#[test]
fn prompt_loader_reads_both_org_layouts_and_rejects_traversal() {
    let root = std::env::temp_dir().join(format!("gb-bot-context-{}", uuid::Uuid::new_v4()));
    let org_dir = root.join("org.gborg").join("bot.gbai").join("bot.gbot");
    assert!(std::fs::create_dir_all(&org_dir).is_ok());
    assert!(std::fs::write(org_dir.join("PROMPT.md"), "Be brief.").is_ok());
    assert!(std::fs::write(org_dir.join("PROMPT-WEB.md"), "Web rules.").is_ok());
    let root_str = root.to_str().unwrap_or("");
    assert_eq!(load_prompt_md(root_str, "bot").as_deref(), Some("Be brief."));
    assert_eq!(
        load_prompt_md_for_channel(root_str, "bot", Some("web")).as_deref(),
        Some("Web rules.\n\nBe brief.")
    );
    assert_eq!(load_prompt_md(root_str, "../secret"), None);
    assert_eq!(resolve_bot_file_in(root_str, "bot", "gbot", "../x"), None);
    assert!(std::fs::remove_dir_all(&root).is_ok());
}
