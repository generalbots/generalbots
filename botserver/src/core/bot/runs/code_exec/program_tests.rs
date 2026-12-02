//! Tests for the `gbcode/1` envelope: parse, bounds, placeholders, rendering.

use serde_json::json;

use super::*;

fn envelope() -> Value {
    json!({
        "language": "gbcode/1",
        "items": [{ "sku": "A1", "qty": 3 }, { "sku": "B2", "qty": 0 }],
        "calls": [
            { "tool": "curl", "args": { "url": "https://example.invalid/${item.sku}" } },
            { "tool": "jq", "args": { "q": ".qty" } }
        ],
        "summary": "checked ${count} items"
    })
}

#[test]
fn a_well_formed_program_parses_with_its_items_and_calls() {
    let program = parse(&envelope()).expect("a valid program parses");
    assert_eq!(program.language, LANGUAGE);
    assert_eq!(program.items.len(), 2);
    assert_eq!(program.calls.len(), 2);
    assert_eq!(program.item_var, "item");
    assert_eq!(program.calls[0].tool, "curl");
    assert_eq!(program.summary, "checked ${count} items");
    assert!(program.source.starts_with("gbcode/1"));
}

#[test]
fn the_model_own_source_is_kept_verbatim_in_the_trace() {
    let mut payload = envelope();
    payload["source"] = json!("for item in items\n    call curl\nend");
    let program = parse(&payload).expect("a valid program parses");
    assert_eq!(program.source, "for item in items\n    call curl\nend");
}

#[test]
fn a_missing_language_defaults_and_an_unknown_one_is_refused() {
    let mut payload = envelope();
    payload.as_object_mut().map(|map| map.remove("language"));
    let program = parse(&payload).expect("gbcode/1 is the default");
    assert_eq!(program.language, LANGUAGE);

    payload["language"] = json!("python3");
    let error = parse(&payload).expect_err("another dialect is refused");
    assert_eq!(error, ProgramError::UnknownLanguage("python3".to_string()));
    assert!(error.message().contains("expected gbcode/1"));
}

#[test]
fn bounds_are_enforced_before_anything_runs() {
    let mut payload = envelope();
    payload["items"] = json!((0..=MAX_ITEMS as i32).collect::<Vec<i32>>());
    assert_eq!(
        parse(&payload).expect_err("too many items"),
        ProgramError::TooManyItems(MAX_ITEMS + 1)
    );

    let mut payload = envelope();
    payload["calls"] = json!((0..=MAX_CALLS)
        .map(|index| json!({ "tool": format!("t{index}") }))
        .collect::<Vec<_>>());
    assert_eq!(
        parse(&payload).expect_err("too many calls"),
        ProgramError::TooManyCalls(MAX_CALLS + 1)
    );

    let mut payload = envelope();
    payload["calls"] = json!([]);
    assert_eq!(
        parse(&payload).expect_err("no calls"),
        ProgramError::NoCalls
    );

    let mut payload = envelope();
    payload["calls"] = json!([{ "tool": "curl" }, { "tool": "  " }]);
    assert_eq!(
        parse(&payload).expect_err("a call with no tool"),
        ProgramError::InvalidCall(1)
    );

    let mut payload = envelope();
    payload["calls"] = json!([{ "tool": "curl", "args": { "a": 1 } }]);
    payload["calls"][0]["args"] = json!(["not", "an", "object"]);
    assert_eq!(
        parse(&payload).expect_err("args must be an object"),
        ProgramError::ArgsNotAnObject(0)
    );

    let mut payload = envelope();
    let many: serde_json::Map<String, Value> = (0..=MAX_CALL_ARGS)
        .map(|index| (format!("k{index}"), json!(index)))
        .collect();
    payload["calls"] = json!([{ "tool": "curl", "args": Value::Object(many) }]);
    assert_eq!(
        parse(&payload).expect_err("too many args"),
        ProgramError::TooManyArgs(0, MAX_CALL_ARGS + 1)
    );
}

#[test]
fn a_non_object_or_non_array_envelope_is_refused() {
    assert_eq!(parse(&json!([1, 2])), Err(ProgramError::NotAnObject));
    assert_eq!(
        parse(&json!({ "calls": "curl" })),
        Err(ProgramError::CallsNotAnArray)
    );
    assert_eq!(
        parse(&json!({ "calls": [{ "tool": "curl" }], "items": 7 })),
        Err(ProgramError::ItemsNotAnArray)
    );
}

#[test]
fn placeholders_resolve_per_item_and_unknown_ones_stay_literal() {
    let item = json!({ "sku": "A1", "qty": 3, "meta": { "zone": "north" } });
    let args = json!({
        "url": "https://example.invalid/${item.sku}",
        "qty": "${item.qty}",
        "whole": "${item}",
        "missing": "${item.nope}",
        "nested": ["${item.meta.zone}", 2],
        "plain": 5
    });
    let resolved = resolve_args(&args, &item, "item");
    assert_eq!(resolved["url"], json!("https://example.invalid/A1"));
    // A whole-template placeholder keeps the looked-up type: a number stays a
    // number, so a tool receives 3 and not "3".
    assert_eq!(resolved["qty"], json!(3));
    assert_eq!(
        resolved["whole"],
        json!({ "sku": "A1", "qty": 3, "meta": { "zone": "north" } })
    );
    assert_eq!(resolved["missing"], json!("${item.nope}"));
    assert_eq!(resolved["nested"], json!(["north", 2]));
    assert_eq!(resolved["plain"], json!(5));
}

#[test]
fn another_loop_variable_name_is_honoured() {
    let mut payload = envelope();
    payload["item_var"] = json!("row");
    payload["calls"] = json!([{ "tool": "curl", "args": { "u": "${row.sku}" } }]);
    let program = parse(&payload).expect("a valid program parses");
    assert_eq!(program.item_var, "row");
    let resolved = resolve_args(&program.calls[0].args, &program.items[0], &program.item_var);
    assert_eq!(resolved["u"], json!("A1"));
}

#[test]
fn the_rendering_shows_items_the_loop_and_the_final_summary() {
    let program = parse(&envelope()).expect("a valid program parses");
    let text = render(&program);
    assert!(text.contains("items: 2"));
    assert!(text.contains("for item in items"));
    assert!(text.contains("call curl url=https://example.invalid/${item.sku}"));
    assert!(text.contains("call jq q=.qty"));
    assert!(text.ends_with("return \"checked ${count} items\""));
}
