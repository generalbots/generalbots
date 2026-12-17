use super::support::{line_count, require_text, suite};

#[test]
fn goal_autotask_stub_exposes_the_card_harness_contract() {
    let stub = suite("tests/webtest-goals-autotask-stub.js");
    for symbol in [
        "function makeDom()",
        "function b64url(value)",
        "function scenario(responder)",
        "const flush = () => new Promise((resolve) => setTimeout(resolve, 0));",
        "function buttonFor(card, key)",
        "function findState(card)",
        "module.exports = { makeDom, b64url, scenario, buttonFor, findState, flush,",
        "useSource: function (name, source, strings)",
    ] {
        require_text(&stub, symbol, "stub helper");
    }
    require_text(
        &stub,
        "openDeepLink(appId, params) { deepLinks.push({ appId, params }); }",
        "deep-link capture helper",
    );
    require_text(&stub, "getItem: () => \"test-token\"", "scripted session token");
    require_text(
        &stub,
        "body: { run_id: \"run-1\", program_ref: \"tool:restock-low-skus\" }",
        "default approve response",
    );
    require_text(&stub, "doc.innerHTMLWrites += 1;", "innerHTML write counter");
    require_text(&stub, "function buttonFor(card, key)", "button lookup by data-i18n");
    require_text(&stub, "b.getAttribute(\"data-i18n\") === key", "data-i18n selector");
    require_text(&stub, "card.querySelector(\".gb-autotask-state\")", "state node lookup");
    require_text(
        &stub,
        ".replace(/\\+/g, \"-\").replace(/\\//g, \"_\").replace(/=+$/, \"\")",
        "base64url encoder",
    );
    require_text(
        &stub,
        "gbT(key, fallback) { return STRINGS[key] !== undefined ? STRINGS[key] : fallback; }",
        "localized string lookup",
    );
    let lines = line_count(&stub);
    assert!(lines <= 450, "stub has {lines} lines (max 450)");
    let card_test = suite("tests/webtest-goals-autotask-card.js");
    require_text(
        &card_test,
        "stub.useSource(MODULE, SOURCE, STRINGS);",
        "card test injects module source and strings",
    );
    assert!(
        line_count(&card_test) <= 450,
        "card test stays inside the 450-line budget"
    );
}
