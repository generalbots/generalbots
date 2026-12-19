use super::read_repo;

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn index_of(haystack: &str, needle: &str) -> Option<usize> {
    haystack.find(needle)
}

#[test]
fn suggestion_authority_maps_ui_and_backend_gates() -> Result<(), String> {
    let ui = read_repo("botui/ui/suite/chat/chat-suggestions.js")?;
    let producer = read_repo("botserver/crates/botbasic_comms/src/keywords/add_suggestion/suggestions.rs")?;
    let direct = read_repo("botserver/src/core/bot/pipeline/tool_exec/direct.rs")?;
    let script = read_repo("botserver/src/core/bot/pipeline/tool_exec/script.rs")?;
    let legacy = read_repo("botserver/src/core/bot/ws/stream/tool_call.rs")?;

    assert!(ui.contains("chip.textContent = suggestion.text"));
    assert!(!ui.contains("chip.innerHTML"));

    assert_eq!(count(&ui, "message_type: 6"), 1);
    let invoke_start = index_of(&ui, "if (actionData.type === \"invoke_tool\")");
    let invoke_end = index_of(&ui, "} else if (actionData.type === \"switch_context\"");
    let start = invoke_start.ok_or("invoke_tool branch missing")?;
    let end = invoke_end.ok_or("switch_context branch missing")?;
    assert!(end > start);
    let invoke_branch = &ui[start..end];
    assert!(invoke_branch.contains("message_type: 6"));
    assert!(invoke_branch.contains("tool_name: actionData.tool"));
    assert!(invoke_branch.contains("if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN)"));

    for kind in ["switch_context", "send_message", "select_context"] {
        let marker = format!("actionData.type === \"{kind}\"");
        assert!(ui.contains(&marker), "action {kind} is handled");
    }
    assert!(ui.contains("window.sendMessage(sugg.text)"));

    for (name, src) in [("direct", &direct), ("script", &script), ("legacy ws", &legacy)] {
        assert!(src.contains("tool_action_is_authorized"), "{name} authority gate");
        assert!(src.contains("is_tool_associated_with_session"), "{name} association check");
        let association = index_of(src, "is_tool_associated_with_session")
            .ok_or_else(|| format!("{name} association missing"))?;
        let authority = index_of(src, "tool_action_is_authorized")
            .ok_or_else(|| format!("{name} authority missing"))?;
        assert!(association < authority, "{name} reads association before deciding");
    }
    assert!(legacy.contains("#3574"));

    assert!(producer.contains("\"type\": \"invoke_tool\""));
    assert!(!producer.contains("authorized"));
    assert!(!producer.contains("\"role\""));
    Ok(())
}
