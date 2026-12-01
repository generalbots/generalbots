//! Tests for the named-agent model and its validation (#3089).

use super::*;

fn agent(name: &str, title: &str) -> NamedAgent {
    NamedAgent::new(name, title)
}

#[test]
fn validation_rejects_unusable_agents() {
    assert!(validate(&agent("  ", "Writer")).is_err());
    assert!(validate(&agent("ana", "  ")).is_err());
    assert!(validate(&agent("ana brun", "Writer")).is_err());
    assert!(validate(&agent(".ana", "Writer")).is_err());
    let long_name = "a".repeat(MAX_NAME_LEN + 1);
    assert!(validate(&agent(&long_name, "W")).is_err());
    let long_title = "t".repeat(MAX_TITLE_LEN + 1);
    assert!(validate(&agent("ana", &long_title)).is_err());
    let long_model = "m".repeat(MAX_MODEL_LEN + 1);
    assert!(validate(&agent("ana", "W").with_model(&long_model)).is_err());
    let long_memory = "x".repeat(MAX_MEMORY_LEN + 1);
    assert!(validate(&agent("ana", "W").with_memory(&long_memory)).is_err());
    assert!(validate(&agent("ana", "W").with_avatar("https://example.test/a.png")).is_err());
    assert!(validate(&agent("ana", "W").with_skills(&["  "])).is_err());
    let too_many: Vec<String> = (0..=MAX_SKILLS).map(|index| format!("s{index}")).collect();
    let refs: Vec<&str> = too_many.iter().map(String::as_str).collect();
    assert!(validate(&agent("ana", "W").with_skills(&refs)).is_err());
}

#[test]
fn validation_accepts_a_complete_agent() {
    let agent = agent("ana", "Writer")
        .with_model("own-model")
        .with_memory("prefers short answers")
        .with_skills(&["drafting", "editing"])
        .with_avatar(":memo:");
    assert!(validate(&agent).is_ok());
}

#[test]
fn handles_are_normalized_for_comparison() {
    assert_eq!(normalize_name("  Ana "), "ana");
    let agent = agent("Ana", "Writer");
    assert_eq!(agent.normalized_name(), "ana");
}

#[test]
fn the_stored_form_trims_and_drops_empty_skills() {
    let stored = stored(&agent("  ana ", "  Writer  ").with_skills(&[" drafting ", "  "]));
    assert_eq!(stored.name, "ana");
    assert_eq!(stored.title, "Writer");
    assert_eq!(stored.skills, vec!["drafting".to_string()]);
}

#[test]
fn the_roster_thread_is_canonical() {
    let bot = uuid::Uuid::nil();
    assert_eq!(roster_thread(bot), format!("agent-roster:{bot}"));
}
