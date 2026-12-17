//! Pure starter decision for `scaffold_project_workspace` (#4467).
//!
//! A trimmed-empty brief uses the built-in starter immediately with no LLM
//! call; only a supplied brief for a non-bot workspace asks the LLM scaffold.
//! Kept separate so the botcheck fixture exercises the same rule.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StarterDecision {
    Template,
    Llm,
}

pub(crate) fn starter_decision(project_type: &str, description: Option<&str>) -> StarterDecision {
    let is_bot = project_type.eq_ignore_ascii_case("bot");
    let has_brief = description
        .map(str::trim)
        .is_some_and(|brief| !brief.is_empty());
    if !is_bot && has_brief {
        StarterDecision::Llm
    } else {
        StarterDecision::Template
    }
}
