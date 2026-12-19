use super::support::{require_text, suite};
use serde_json::Value;

#[derive(Debug, Clone, Copy)]
enum ThemeInput<'a> {
    Text(&'a str),
    Null,
    Number(i64),
}

fn parse_theme_event_content(input: ThemeInput<'_>) -> Option<Value> {
    let content = match input {
        ThemeInput::Text(text) => text,
        ThemeInput::Null | ThemeInput::Number(_) => return None,
    };
    if content.trim().chars().next() != Some('{') {
        return None;
    }
    let parsed: Value = serde_json::from_str(content).ok()?;
    if parsed.get("event").and_then(Value::as_str) == Some("change_theme") {
        Some(parsed)
    } else {
        None
    }
}

#[test]
fn guarded_theme_parser_ignores_plain_text_and_decodes_real_events() {
    let source = suite("chat/chat-websocket_b.js");
    require_text(&source, "function parseThemeEventContent(c)", "parser defined");
    require_text(
        &source,
        "if (typeof c !== \"string\" || c.trim().charAt(0) !== \"{\") return null;",
        "non-string and non-object guard",
    );
    require_text(
        &source,
        "return o && o.event === \"change_theme\" ? o : null;",
        "change_theme discriminator",
    );
    require_text(
        &source,
        "var contentObj = parseThemeEventContent(data.content);",
        "onmessage uses guarded parser",
    );

    for plain in [
        ThemeInput::Text("Hello, how can I help?"),
        ThemeInput::Text("Unexpected token 'P' — not valid JSON"),
        ThemeInput::Text(""),
        ThemeInput::Text("   "),
        ThemeInput::Text("Here is {not JSON at all}"),
        ThemeInput::Text("[1,2,3]"),
        ThemeInput::Null,
        ThemeInput::Number(42),
    ] {
        assert!(
            parse_theme_event_content(plain).is_none(),
            "non-theme input must be ignored"
        );
    }

    for unrelated in [
        ThemeInput::Text("{\"some\":\"payload\"}"),
        ThemeInput::Text("{\"broken\":"),
    ] {
        assert!(
            parse_theme_event_content(unrelated).is_none(),
            "JSON without change_theme must be ignored"
        );
    }

    let event = parse_theme_event_content(ThemeInput::Text(
        "  {\"event\":\"change_theme\",\"data\":{\"theme\":\"sentient\"}}  ",
    ));
    let event = match event {
        Some(value) => value,
        None => {
            assert!(false, "valid theme event was not decoded");
            return;
        }
    };
    assert_eq!(event.get("event").and_then(Value::as_str), Some("change_theme"));
    assert_eq!(
        event
            .get("data")
            .and_then(|data| data.get("theme"))
            .and_then(Value::as_str),
        Some("sentient")
    );
}
