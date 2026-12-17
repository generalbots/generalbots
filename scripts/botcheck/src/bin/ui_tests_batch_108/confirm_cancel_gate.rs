use super::support::{count_matches, find_index, locale_catalog, ordered, read, require_text, span};
use regex::Regex;
use std::collections::BTreeSet;

const GATE: &str = "botserver/src/core/bot/consent_gate.rs";
const PIPE: &str = "botserver/src/core/bot/pipeline/api_call/handle.rs";
const CARD: &str = "botui/ui/suite/chat/modules/40_consent_cards.js";
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn confirm_gate_predicate_marker_flag_and_pipeline_label() {
    let gate = read(GATE);
    let pipe = read(PIPE);
    assert!(
        !gate.is_empty() && !pipe.is_empty(),
        "gate and pipeline sources must be non-empty"
    );

    require_text(
        &gate,
        "pub fn destructive_confirm_required(action_class: &str) -> bool {",
        "class-scoped predicate ships",
    );
    require_text(
        &gate,
        "pub fn marker_content(request: &botconsent::PendingRequest) -> String {",
        "marker builder ships",
    );
    require_text(&gate, "#[cfg(test)]", "Rust test module ships");

    let predicate = span(
        &gate,
        "pub fn destructive_confirm_required(action_class: &str) -> bool {",
        "/// Upper bound on",
        "destructive predicate",
    );
    require_text(
        predicate,
        "action_class == \"delete\"",
        "only the delete class requires the gate",
    );
    assert!(
        !predicate.contains("||") && !predicate.contains("matches!"),
        "predicate must be a single class equality, found <{predicate}>"
    );

    let marker = span(
        &gate,
        "pub fn marker_content(request: &botconsent::PendingRequest) -> String {",
        "#[cfg(test)]",
        "marker builder",
    );
    require_text(
        marker,
        "if destructive_confirm_required(&request.action_class) {",
        "marker gates the flag on the predicate",
    );
    ordered(
        marker,
        "if destructive_confirm_required(&request.action_class) {",
        "payload[\"confirm_required\"] = serde_json::json!(true);",
        "flag assignment must be inside the predicate guard",
    );
    assert_eq!(
        count_matches(marker, "payload[\"confirm_required\"]"),
        1,
        "confirm_required flag is set exactly once"
    );
    require_text(
        marker,
        "if let Some(preview) = consent_preview(&request.detail) {",
        "optional preview ships with the gate",
    );

    let test_start = find_index(&gate, "#[cfg(test)]", "gate test module");
    let tests = &gate[test_start..];
    assert_eq!(
        count_matches(tests, "fn destructive_confirm_gate_is_class_scoped() {"),
        1,
        "class-scope test declared once"
    );
    assert_eq!(
        count_matches(tests, "fn marker_flags_confirm_gate_only_for_destructive_class() {"),
        1,
        "marker-flag test declared once"
    );
    require_text(
        tests,
        "assert!(destructive_confirm_required(\"delete\"));",
        "test asserts delete requires the gate",
    );
    require_text(
        tests,
        "\"read\", \"create\", \"update\", \"share\", \"publish\", \"payment\", \"\", \"unknown\",",
        "test enumerates non-destructive classes",
    );
    require_text(
        tests,
        "!destructive_confirm_required(class),",
        "test asserts other classes stay legacy",
    );
    require_text(
        tests,
        "assert_eq!(destructive[\"confirm_required\"], serde_json::json!(true));",
        "test asserts the destructive marker flag",
    );
    require_text(
        tests,
        "read.get(\"confirm_required\").is_none(),",
        "test asserts the read marker has no flag",
    );
    require_text(
        tests,
        "read.get(\"preview\").is_none(),",
        "test asserts the read marker has no destructive preview",
    );

    require_text(
        &pipe,
        "crate::core::bot::consent_gate::destructive_confirm_required(action_class) {",
        "the pipeline asks the shared predicate, not a class list of its own",
    );
    require_text(&pipe, "\"confirm_pending\"", "the gated label is confirm_pending");
    require_text(&pipe, "\"pending\"", "the ungated label stays pending");
    let labelled = pipe
        .split("permission_summary(")
        .skip(1)
        .filter(|tail| {
            tail.chars()
                .take(220)
                .collect::<String>()
                .contains("pending_label")
        })
        .count();
    assert!(
        labelled >= 2,
        "the pending label feeds both the started and the needs_input activity, found {labelled}"
    );
}

#[test]
fn destructive_cards_render_confirm_cancel_and_i18n_keys_in_all_catalogs() {
    let src = read(CARD);
    assert!(
        !src.is_empty(),
        "consent card renderer must be non-empty"
    );

    require_text(&src, "function isConfirmGate(r) {", "gate predicate ships in the renderer");
    require_text(&src, "function buildCard(req) {", "card builder ships");
    require_text(
        &src,
        "window.GBBuildConsentCard = buildCard;",
        "card builder hook ships",
    );

    let predicate = span(
        &src,
        "function isConfirmGate(r) {",
        "var lastConsentRequest = null;",
        "isConfirmGate",
    );
    require_text(
        predicate,
        "r.confirm_required === true || r.action_class === \"delete\"",
        "renderer recognises both the marker flag and the delete class",
    );

    let actions = span(
        &src,
        "var actions = confirmGate",
        "var card = document.createElement(\"div\");",
        "card actions",
    );
    let else_marker =
        ": '<button type=\"button\" class=\"gb-consent-btn primary\" data-decision=\"allow_once\">";
    let else_idx = find_index(&actions, else_marker, "non-destructive grant branch");
    let (confirm_branch, grant_branch) = actions.split_at(else_idx);
    assert!(
        grant_branch.contains(else_marker),
        "non-destructive grant branch must exist"
    );

    assert_eq!(
        count_matches(confirm_branch, "data-decision=\""),
        2,
        "destructive card renders exactly two buttons"
    );
    require_text(
        confirm_branch,
        "data-decision=\"confirm\"",
        "Confirm button ships in the gate branch",
    );
    require_text(
        confirm_branch,
        "data-decision=\"cancel\"",
        "Cancel button ships in the gate branch",
    );
    require_text(
        confirm_branch,
        "t(\"action-confirm\", \"Confirm\")",
        "Confirm label is localised",
    );
    require_text(
        confirm_branch,
        "t(\"action-cancel\", \"Cancel\")",
        "Cancel label is localised",
    );
    for forbidden in [
        "allow_once",
        "allow_run",
        "allow_workspace",
        "always",
        "deny",
        "grant",
    ] {
        assert!(
            !confirm_branch.contains(forbidden),
            "destructive branch must not offer {forbidden}"
        );
    }

    require_text(
        &src,
        "card.className = \"gb-consent-card\" + (confirmGate ? \" gb-consent-confirm-gate\" : \"\");",
        "gate class is conditional on isConfirmGate",
    );
    require_text(
        &src,
        "t(\"status-cancelled\", \"Cancelled\")",
        "cancelled status is localised",
    );

    let keys = ["action-confirm", "action-cancel", "status-cancelled"];
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for loc in LOCALES {
        let rel = format!("botlib/locales/{loc}/common.ftl");
        let catalog = locale_catalog(loc, "common.ftl");
        assert!(!catalog.is_empty(), "{rel} must be a non-empty catalog");
        for key in keys {
            let pattern = format!("(?m)^{key}\\s*=\\s*(\\S.*)$");
            let rx = match Regex::new(&pattern) {
                Ok(rx) => rx,
                Err(error) => {
                    assert!(false, "bad regex {pattern}: {error}");
                    continue;
                }
            };
            let caps = match rx.captures(&catalog) {
                Some(caps) => caps,
                None => {
                    assert!(false, "{rel} must define {key} on its own line");
                    continue;
                }
            };
            let value = match caps.get(1) {
                Some(m) => m.as_str().trim().to_string(),
                None => {
                    assert!(false, "{rel} {key} value must not be empty");
                    continue;
                }
            };
            assert!(
                !value.is_empty(),
                "{rel} {key} value must not be empty"
            );
            seen.insert(value);
        }
    }
    assert!(
        seen.len() >= 3,
        "the three gate keys must carry real, per-locale translations"
    );
}

#[test]
fn confirm_stages_allow_once_cancel_denies_and_legacy_cards_keep_five_grants() {
    let src = read(CARD);
    let gate = read(GATE);
    assert!(
        !src.is_empty() && !gate.is_empty(),
        "renderer and gate sources must be non-empty"
    );

    require_text(
        &src,
        "var CONFIRM_WIRE_DECISION = \"allow_once\", CANCEL_WIRE_DECISION = \"deny\";",
        "confirm/cancel wire mapping ships",
    );
    require_text(&src, "function wireDecision(d) {", "decision wire adapter ships");
    require_text(
        &src,
        "function resolve(card, requestId, decision) {",
        "consent resolver ships",
    );
    require_text(
        &gate,
        "botconsent::enforce::take_approved_match(service, user_id, app_id, action_class).await",
        "server consumes the staged one-shot approval",
    );
    require_text(
        &gate,
        "approved_detail: Some(approved.detail),",
        "approved payload travels with the staged grant",
    );

    let wire = span(
        &src,
        "function wireDecision(d) {",
        "function isConfirmGate(r) {",
        "wireDecision",
    );
    require_text(
        wire,
        "d === \"confirm\" ? CONFIRM_WIRE_DECISION",
        "Confirm maps to the allow_once wire decision",
    );
    require_text(
        wire,
        "d === \"cancel\" ? CANCEL_WIRE_DECISION",
        "Cancel maps to the deny wire decision",
    );

    let actions = span(
        &src,
        "var actions = confirmGate",
        "var card = document.createElement(\"div\");",
        "card actions",
    );
    let else_marker =
        ": '<button type=\"button\" class=\"gb-consent-btn primary\" data-decision=\"allow_once\">";
    let else_idx = find_index(&actions, else_marker, "non-destructive grant branch");
    let grant_branch = &actions[else_idx..];
    assert_eq!(
        count_matches(grant_branch, "data-decision=\""),
        5,
        "non-destructive card keeps exactly five grant buttons"
    );
    for decision in [
        "allow_once",
        "allow_run",
        "allow_workspace",
        "always",
        "deny",
    ] {
        require_text(
            grant_branch,
            &format!("data-decision=\"{decision}\""),
            &format!("grant button {decision} stays on legacy cards"),
        );
    }
    assert!(
        !grant_branch.contains("data-decision=\"confirm\""),
        "legacy cards must not expose the gate Confirm button"
    );
    assert!(
        !grant_branch.contains("data-decision=\"cancel\""),
        "legacy cards must not expose the gate Cancel button"
    );

    let resolve = span(
        &src,
        "function resolve(card, requestId, decision) {",
        "// Renders one request into a message; idempotent per request id.",
        "consent resolve",
    );
    require_text(
        resolve,
        "decision: wireDecision(decision)",
        "resolver wires the staged decision into the POST",
    );
    ordered(
        resolve,
        "if (decision === \"cancel\") {",
        "} else if (decision === \"confirm\") {",
        "Cancel branch must precede Confirm branch",
    );

    let cancel = span(
        resolve,
        "if (decision === \"cancel\") {",
        "} else if (decision === \"confirm\") {",
        "cancel branch",
    );
    require_text(
        cancel,
        "lastConsentRequest = null;",
        "Cancel clears the staged request",
    );
    require_text(
        cancel,
        "t(\"status-cancelled\", \"Cancelled\")",
        "Cancel reports the cancelled status without resuming",
    );
    assert!(!cancel.contains("sendMessage"), "Cancel must send no continuation message");
    assert!(
        !cancel.contains("resumeAfterGrant"),
        "Cancel must never take the grant-resume path"
    );
    assert!(
        !cancel.contains("wireDecision("),
        "Cancel stages no further decision client-side"
    );

    let confirm = span(
        resolve,
        "} else if (decision === \"confirm\") {",
        "} else {",
        "confirm branch",
    );
    require_text(
        confirm,
        "typeof window.sendMessage === \"function\"",
        "Confirm resumes through sendMessage",
    );
    require_text(
        confirm,
        "window.sendMessage(\"Confirmed. Continue and run the previously requested command now with the same parameters.\");",
        "Confirm sends the one-shot continuation",
    );
    ordered(
        resolve,
        "body: JSON.stringify({ request_id: requestId, decision: wireDecision(decision) }),",
        "} else if (decision === \"confirm\") {",
        "staged decision must be posted before the resume branch",
    );

    assert_eq!(
        count_matches(resolve, "resumeAfterGrant(decision);"),
        1,
        "grant resume belongs only to the final legacy branch"
    );
}
