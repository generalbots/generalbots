use super::*;

pub fn issue_3542_goal_unavailable() -> Result<(), String> {
    let mut chat = EntityChat::new();
    chat.window_manager = false;
    ensure(
        !chat.plan_goal("Ship the launch"),
        "an unavailable Chat refuses the handoff",
    )?;
    ensure(
        chat.toasts.len() == 1 && chat.toasts[0].to_lowercase().contains("unavailable"),
        "the unavailable path explains itself without sending",
    )?;
    ensure(
        chat.selected_mentions.is_empty(),
        "the unavailable path leaves mentions untouched",
    )?;
    require_absent(
        r"fetch\(",
        &read_suite("js/entity-chat-goal.js")?,
        "goal handoff never sends a request",
    )?;
    Ok(())
}
