#!/usr/bin/env node
"use strict";

/*
 * #3228 — offline regression for the conversational AutoTask consent card.
 *
 * Runs the shipped `botui/ui/suite/chat/chat-goals.js` against a stub DOM and a
 * scripted fetch, and proves the contract the issue asks for:
 *
 *   1. the message marker decodes and is stripped from the visible text;
 *   2. the card renders the program source as text, so program text cannot
 *      inject HTML (no innerHTML assignment while building the card);
 *   3. rendering the card sends no request, and neither do Edit and Discard;
 *   4. Approve posts exactly the documented body to the documented route;
 *   5. a typed refusal (expired / already bound / invalid / forbidden / repo)
 *      renders its own state message in a role=status aria-live=polite region
 *      and offers the Runs-tab deep link instead of a second wizard;
 *   6. Edit → Update draft posts to the draft route without a hash and turns
 *      the result into a new consent the next Approve must repeat.
 *
 * Run: node botui/ui/suite/tests/webtest-goals-autotask-card.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const stub = require("./webtest-goals-autotask-stub");
const makeDom = stub.makeDom, b64url = stub.b64url, scenario = stub.scenario;
const buttonFor = stub.buttonFor, findState = stub.findState, flush = stub.flush;


const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/chat/chat-goals.js";
const SOURCE = fs.readFileSync(path.join(ROOT, MODULE), "utf8");

const OBJ = "11111111-1111-4111-8111-111111111111";
const KR = "22222222-2222-4222-8222-222222222222";
const CODE = [
    "' AUTOTASK PROGRAM (generated) - do not edit this header",
    "' objective: Grow repeat sales",
    "' key-result: Restock low SKUs",
    "'",
    'IF COUNT(low) > 0 THEN',
    '    TALK "<script>alert(1)</script> \\"quoted\\" \'single\'"',
    "END IF"
].join("\n");

const DRAFT = {
    objective_id: OBJ,
    key_result_id: KR,
    objective: "Grow repeat sales",
    key_result: "Restock low SKUs",
    description: "make this KR happen every Monday 8am and post to the support channel",
    name: "restock-low-skus",
    relative_path: "restock-low-skus.bas",
    code: CODE,
    hash: "sha256:abc123",
    interval_seconds: 604800,
    auto_check_in: true
};

const STRINGS = {
    "chat-autotask-draft-title": "AutoTask draft",
    "chat-autotask-draft-goal": "Binds to",
    "chat-autotask-draft-program": "Program source",
    "chat-autotask-draft-actions": "Draft actions",
    "chat-autotask-draft-approve": "Approve",
    "chat-autotask-draft-edit": "Edit",
    "chat-autotask-draft-discard": "Discard",
    "chat-autotask-draft-save": "Update draft",
    "chat-autotask-draft-cancel-edit": "Cancel edit",
    "chat-autotask-draft-editor-hint": "Edit the program; saving creates a new draft.",
    "chat-autotask-draft-edit-hint": "New draft. Approve again to bind it.",
    "chat-autotask-draft-approved": "Program approved and bound. The first checkpoint is scheduled.",
    "chat-autotask-draft-saved": "Program approved and saved.",
    "chat-autotask-draft-discarded": "Draft discarded. Nothing was saved.",
    "chat-autotask-draft-expired": "This draft expired. Request a new draft before approving.",
    "chat-autotask-draft-bound": "This key result already has a running AutoTask.",
    "chat-autotask-draft-refused": "The program was refused: it does not parse.",
    "chat-autotask-draft-forbidden": "You are not allowed to bind a program to this key result.",
    "chat-autotask-draft-repo-required": "This bot has no repository, so the program cannot be committed.",
    "chat-autotask-draft-failed": "The approval could not be sent. Try again.",
    "chat-autotask-draft-open-runs": "Open the Runs tab"
};

stub.useSource(MODULE, SOURCE, STRINGS);

const STATE_KEY = {
    approved: "chat-autotask-draft-approved",
    saved: "chat-autotask-draft-saved",
    discarded: "chat-autotask-draft-discarded",
    expired: "chat-autotask-draft-expired",
    bound: "chat-autotask-draft-bound",
    refused: "chat-autotask-draft-refused",
    forbidden: "chat-autotask-draft-forbidden",
    repo: "chat-autotask-draft-repo-required",
    failed: "chat-autotask-draft-failed"
};

function testAllChatLocalesHaveConsentStrings() {
    const localeRoot = path.join(ROOT, "botlib", "locales");
    const locales = fs.readdirSync(localeRoot).filter((name) =>
        fs.existsSync(path.join(localeRoot, name, "ui-chat.ftl"))
    );
    assert.strictEqual(locales.length, 10, "the consent test covers all ten UI locales");
    locales.forEach((locale) => {
        const text = fs.readFileSync(path.join(localeRoot, locale, "ui-chat.ftl"), "utf8");
        Object.keys(STRINGS).forEach((key) => {
            assert(new RegExp("^" + key.replace(/[.*+?^${}()|[\\]\\\\]/g, "\\\\$&") + "\\s*=", "m").test(text),
                locale + " is missing " + key);
        });
    });
    console.log("ok all ten locales contain the consent-card strings");
}


function testMarkerRoundTrip() {
    const { G } = scenario();
    const marker = G.draftMarker + b64url(DRAFT);
    const content = "Here is the draft.\n\n" + marker;
    assert.strictEqual(G.decodeDraft(content).code, DRAFT.code, "the marker decodes to the draft");
    assert.strictEqual(G.stripDraft(content), "Here is the draft.", "the marker leaves the visible text");
    assert.strictEqual(G.decodeDraft("plain answer"), null, "no marker -> no draft");
    assert.strictEqual(G.decodeDraft("GB-AUTOTASK-DRAFT:not-base64!"), null, "garbage -> no draft");
    const noHash = Object.assign({}, DRAFT, { hash: undefined });
    assert.strictEqual(G.decodeDraft("x " + G.draftMarker + b64url(noHash)), null, "a draft without a hash is unusable");
    const noObjective = Object.assign({}, DRAFT, { objective_id: undefined });
    assert.strictEqual(G.decodeDraft("x " + G.draftMarker + b64url(noObjective)), null, "a draft without an objective is unusable");
    console.log("ok  marker decodes, strips and rejects malformed payloads");
}

function testCardEscapesProgramAndSendsNothing() {
    const { G, doc, stats, requests } = scenario();
    const card = G.buildDraftCard(DRAFT);
    const code = card.querySelector(".gb-autotask-code");
    assert.strictEqual(code.textContent, CODE, "the program renders verbatim (including <script>)");
    assert.strictEqual(stats.innerHTMLWrites, 0, "the card is built with text nodes only — no innerHTML");
    assert.strictEqual(requests.length, 0, "rendering the card makes no request");
    assert.strictEqual(card.getAttribute("data-draft-hash"), DRAFT.hash);
    const app = card.querySelector(".gb-consent-app");
    assert.strictEqual(app.textContent, "Binds to: Grow repeat sales \u203a Restock low SKUs",
        "the card shows the label and the bound objective/key result");
    const appLabel = app.querySelector(".gb-consent-app-label");
    assert.strictEqual(appLabel.textContent, STRINGS["chat-autotask-draft-goal"],
        "the static label is rendered from its locale key");
    assert.strictEqual(appLabel.getAttribute("data-i18n"), "chat-autotask-draft-goal",
        "the static label keeps the existing i18n key");
    const appValue = app.querySelector(".gb-consent-app-value");
    assert.strictEqual(appValue.textContent, "Grow repeat sales \u203a Restock low SKUs",
        "the objective/key-result titles are dynamic text");
    assert.strictEqual(appValue.getAttribute("data-i18n"), null,
        "the dynamic binding carries no i18n key, so the i18n pass cannot overwrite it");
    const state = findState(card);
    assert.strictEqual(state.el.getAttribute("role"), "status", "the state region is a status region");
    assert.strictEqual(state.el.getAttribute("aria-live"), "polite");
    console.log("ok  card renders the program escaped and makes no request");
}

async function testApprovePostsDocumentedBody() {
    const { G, requests } = scenario();
    const card = G.buildDraftCard(DRAFT);
    buttonFor(card, "chat-autotask-draft-approve").click();
    await flush();
    assert.strictEqual(requests.length, 1, "Approve makes exactly one request");
    const call = requests[0];
    assert.strictEqual(call.url, "/api/goals/automation/approve");
    assert.strictEqual(call.options.method, "POST");
    assert.strictEqual(call.options.headers.Authorization, "Bearer test-token");
    assert.strictEqual(call.options.headers["Content-Type"], "application/json");
    assert.deepStrictEqual(call.body, {
        objective_id: OBJ,
        key_result_id: KR,
        description: DRAFT.description,
        code: CODE,
        approved_hash: "sha256:abc123",
        interval_seconds: 604800,
        auto_check_in: true
    });
    const state = findState(card);
    assert.strictEqual(state.state, "approved");
    assert.strictEqual(state.text, STRINGS["chat-autotask-draft-approved"]);
    assert.strictEqual(card.getAttribute("data-run-id"), "run-1");
    console.log("ok  Approve posts the documented body and reports the bound run");
}

async function testApproveWithoutKeyResultSavesOnly() {
    const { G, requests } = scenario(() => ({ ok: true, status: 200, body: { run_id: null } }));
    const noKr = Object.assign({}, DRAFT, { key_result_id: null, key_result: null });
    const card = G.buildDraftCard(noKr);
    buttonFor(card, "chat-autotask-draft-approve").click();
    await flush();
    assert.strictEqual(requests[0].body.key_result_id, undefined, "an unbound draft sends no key result");
    const state = findState(card);
    assert.strictEqual(state.state, "saved", "a draft with no key result is saved, not bound");
    assert.strictEqual(state.text, STRINGS["chat-autotask-draft-saved"]);
    assert.strictEqual(card.getAttribute("data-run-id"), null, "no run id without a binding");
    console.log("ok  a draft without a key result says saved, never 'bound'");
}

async function testTypedRefusals() {
    const refusalLink = scenario(() => ({ ok: false, status: 409, body: { code: "draft_not_approved" } }));
    const cases = [
        [{ ok: false, status: 409, body: { code: "draft_not_approved", message: "stale" } }, "expired"],
        [{ ok: false, status: 409, body: { code: "error-goal-run-already-active" } }, "bound"],
        [{ ok: false, status: 400, body: { code: "error-goals-automation-invalid", message: "parse" } }, "refused"],
        [{ ok: false, status: 403, body: { code: "error-goals-automation-forbidden" } }, "forbidden"],
        [{ ok: false, status: 409, body: { code: "program_repo_required" } }, "repo"],
        [{ ok: false, status: 502, body: null }, "failed"]
    ];
    for (const [reply, expected] of cases) {
        const { G } = scenario(() => reply);
        const card = G.buildDraftCard(DRAFT);
        buttonFor(card, "chat-autotask-draft-approve").click();
        await flush();
        const state = findState(card);
        assert.strictEqual(state.state, expected, "refusal renders its own typed state");
        assert.strictEqual(state.text, STRINGS[STATE_KEY[expected]], "the typed message is the localized one");
        assert.strictEqual(state.el.getAttribute("role"), "status");
        assert.strictEqual(state.el.getAttribute("aria-live"), "polite");
        card.querySelectorAll("button").forEach((button) => {
            assert.ok(button.disabled, "a resolved draft stops accepting decisions");
        });
        const link = card.querySelector(".gb-autotask-runs-link");
        assert.ok(link && link.hidden === false, "the Runs-tab fallback is offered");
        assert.strictEqual(link.getAttribute("href"), "/goals?okr_id=" + OBJ + "&kr_id=" + KR + "&tab=runs");
        assert.strictEqual(link.hidden, false);
    }
    const fallback = refusalLink.G.buildDraftCard(DRAFT);
    const href = fallback.querySelector(".gb-autotask-runs-link");
    href.click();
    assert.strictEqual(JSON.stringify(refusalLink.deepLinks[0]), JSON.stringify({
        appId: "goals",
        params: { okr_id: OBJ, kr_id: KR, tab: "runs" }
    }), "the fallback opens the Goals Runs tab through the shell deep link");
    assert.strictEqual(href.getAttribute("href"), "/goals?okr_id=" + OBJ + "&kr_id=" + KR + "&tab=runs",
        "without the shell the link is still a plain deep link");
    console.log("ok  expired / bound / refused / forbidden / repo / failed render distinct states");
}

function testDiscardAndEditSendNothing() {
    const { G, requests } = scenario();
    const card = G.buildDraftCard(DRAFT);
    const edit = buttonFor(card, "chat-autotask-draft-edit");
    edit.click();
    assert.strictEqual(card.querySelector(".gb-autotask-editor").hidden, false, "Edit opens the editor");
    assert.strictEqual(requests.length, 0, "Edit alone sends nothing");
    buttonFor(card, "chat-autotask-draft-discard").click();
    assert.strictEqual(findState(card).state, "discarded");
    assert.strictEqual(findState(card).text, STRINGS["chat-autotask-draft-discarded"]);
    assert.strictEqual(requests.length, 0, "Discard sends nothing — the draft was never committed");
    console.log("ok  Edit and Discard never touch the network");
}
async function testEditedDraftBecomesANewConsent() {
    const fresh = Object.assign({}, DRAFT, {
        code: CODE.replace("IF COUNT(low) > 0 THEN", "IF COUNT(low) > 5 THEN"),
        hash: "sha256:def456"
    });
    const { G, requests } = scenario(() => ({ ok: true, status: 200, body: { draft: fresh } }));
    const card = G.buildDraftCard(DRAFT);
    buttonFor(card, "chat-autotask-draft-edit").click();
    card.querySelector(".gb-autotask-editor-input").value = fresh.code;
    buttonFor(card, "chat-autotask-draft-save").click();
    await flush();
    assert.strictEqual(requests.length, 1);
    assert.strictEqual(requests[0].url, "/api/goals/automation/draft");
    const expectedProgram = [
        "IF COUNT(low) > 5 THEN",
        '    TALK "<script>alert(1)</script> \\"quoted\\" \'single\'"',
        "END IF"
    ].join("\n");
    assert.deepStrictEqual(requests[0].body, {
        objective_id: OBJ,
        key_result_id: KR,
        description: DRAFT.description,
        program: expectedProgram
    }, "an edit posts the body without the generated header and no approval hash");
    assert.strictEqual(card.getAttribute("data-draft-hash"), "sha256:def456");
    assert.strictEqual(findState(card).state, "revised", "the edit is a new consent");
    assert.strictEqual(findState(card).text, STRINGS["chat-autotask-draft-edit-hint"]);
    assert.strictEqual(card.querySelector(".gb-autotask-code").textContent, fresh.code);
    buttonFor(card, "chat-autotask-draft-approve").click();
    await flush();
    assert.strictEqual(requests[1].body.approved_hash, "sha256:def456", "the next Approve repeats the new hash");
    console.log("ok  editing re-drafts, and the next Approve repeats the new hash");
}

function testMarkerInMessageRendersCard() {
    const { G, doc } = scenario();
    const msg = doc.createElement("div");
    msg.className = "message bot";
    const content = doc.createElement("div");
    content.className = "message-content";
    content.textContent = "x <b>y</b>: " + G.draftMarker + b64url(DRAFT);
    msg.appendChild(content);
    G.renderMessageMarker(msg);
    const card = content.querySelector(".gb-autotask-draft");
    assert.ok(card, "the marker turns into the consent card");
    assert.strictEqual(content.querySelector(".gb-autotask-code").textContent, CODE);
    const html = content.innerHTML;
    assert.strictEqual(html.indexOf("GB-AUTOTASK-DRAFT"), -1, "the marker is not left visible");
    assert.ok(html.indexOf("&lt;b&gt;y&lt;/b&gt;") !== -1, "the lead text is escaped, not parsed");
    assert.strictEqual(html.indexOf("<b>y</b>"), -1, "the lead text never reaches the DOM as markup");
    console.log("ok  a message marker renders the card, strips the marker and escapes the lead text");
}

(async function run() {
    testAllChatLocalesHaveConsentStrings();
    testMarkerRoundTrip();
    testCardEscapesProgramAndSendsNothing();
    await testApprovePostsDocumentedBody();
    await testApproveWithoutKeyResultSavesOnly();
    await testTypedRefusals();
    testDiscardAndEditSendNothing();
    await testEditedDraftBecomesANewConsent();
    testMarkerInMessageRendersCard();
    console.log("\nwebtest-goals-autotask-card: all assertions passed");
})().catch((error) => {
    console.error("webtest-goals-autotask-card: FAILED");
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
