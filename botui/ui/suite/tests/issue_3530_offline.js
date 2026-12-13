#!/usr/bin/env node
"use strict";

/*
 * #3530 — offline contract for handoff ownership and transfer.
 *
 * A transfer must:
 *   1. let exactly one agent win a simultaneous claim;
 *   2. keep the current owner when the recipient is unavailable;
 *   3. create one timeline event per successful transfer, even on retry;
 *   4. show owner/availability beside the active conversation;
 *   5. share only a private, removable Chat context — never send it.
 *
 * Run: node botui/ui/suite/tests/issue_3530_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

const queue = read("botserver/crates/bothandoff/src/handlers/queue.rs");
const transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
const mod = read("botserver/crates/bothandoff/src/handlers/mod.rs");
const conversation = read("botserver/crates/bothandoff/src/handlers/conversation.rs");
const ownership = read("botui/ui/suite/handoff/modules/06_ownership_transfer.js");
const queueUi = read("botui/ui/suite/handoff/modules/02_queue_agents.js");
const transcripts = read("botui/ui/suite/handoff/modules/03_sla_transcripts.js");
const chat = read("botui/ui/suite/handoff/modules/07_chat_handoff.js");
const html = read("botui/ui/suite/handoff/handoff.html");

/* Server: one claim wins, the loser sees the confirmed owner. */
assert(queue.includes("agent_id IS NULL OR agent_id = $3"), "claim is conditional on ownership");
assert(queue.includes("RETURNING id"), "claim uses the conditional UPDATE result");
assert(queue.includes("claim_conflict"), "a lost claim returns a conflict");
assert(queue.includes("owned_by_me"), "queue rows carry the server-side ownership flag");
assert(queueUi.includes("e.status === 409"), "a lost claim reloads the confirmed owner");
assert(queueUi.includes("renderConversationContext"), "a lost claim updates the open conversation");

/* Server: availability is checked before any write; retry is idempotent. */
assert(transfer.includes("is_available"), "transfer validates the recipient state");
assert(transfer.includes("\"offline\" | \"unavailable\" | \"inactive\""), "unavailable states are explicit");
assert(transfer.includes("already_assigned"), "a repeated transfer to the same owner is idempotent");
assert(transfer.includes("\"kind\": \"transferred\""), "a transfer returns its timeline event");
assert(transfer.includes("from_agent_id"), "the timeline event records the previous owner");
assert(transfer.indexOf("target.is_available()") < transfer.indexOf("set_agent_load(&mut conn"),
    "availability is checked before the owner or load changes");
assert(mod.includes("pub(crate) fn events_for"), "events are projected for the conversation");
assert(conversation.includes("\"events\": events_for"), "opening a conversation returns its timeline");

/* UI: ownership preview, failure draft/owner retention and one event. */
assert(ownership.includes("owned_by_me"), "the queue uses the confirmed ownership flag");
assert(ownership.includes("data-owner-state"), "ownership is rendered on each queue row");
assert(ownership.includes("data-transfer-state"), "proposed, pending and accepted states stay visible");
assert(ownership.includes("transfer-preview-availability"), "the preview shows recipient availability");
assert(ownership.includes("handoff-retry-transfer"), "a lost recipient becomes a retry action");
assert(ownership.includes("handoff-transfer-target-lost"), "a lost recipient explains the preserved draft");
assert(ownership.includes("appendConversationEvents"), "transfers are linked to the conversation timeline");
assert(ownership.includes("data-transfer-event"), "the timeline event has a stable key");
assert(ownership.includes("refreshOwner"), "the original owner is reloaded after a conflict");
assert(!ownership.includes("state.current = null"), "a transfer never drops the open conversation");

/* UI: transcript shows the persisted transfer and contextual Chat stays private. */
assert(transcripts.includes("row.events"), "the transcript detail renders its events");
assert(transcripts.includes("handoff-timeline-event"), "the transcript uses the timeline style");
assert(queueUi.includes("appendConversationEvents"), "the conversation view appends persisted events");
assert(chat.includes("GBEntityChat.attach"), "Chat uses the shared handoff");
assert(chat.includes("chatDraft"), "an existing question draft survives reopening Chat");
assert(chat.includes("handoff-chat-note"), "the summary previews what is shared");
assert(chat.includes("handoff-chat-suggest"), "the question has editable suggestions");
assert(chat.includes("recheck"), "access is rechecked when resolving the reference");
assert(!/method:\s*['"]POST['"]/.test(chat), "the Chat handoff never posts or sends automatically");
assert(!chat.includes("transferNote"), "internal transfer notes never become Chat context");

/* Markup + locales. */
assert(html.includes("id=\"transfer-preview-availability\""), "the preview exposes availability");
assert(html.includes("id=\"handoff-transfer-confirm\""), "the transfer action is addressable");
assert(html.includes("07_chat_handoff.js"), "the Chat handoff module is loaded");
for (const locale of LOCALES) {
    const catalog = read(`botlib/locales/${locale}/ui-app-workflows.ftl`);
    for (const key of [
        "handoff-owner-age",
        "handoff-availability",
        "handoff-can-control",
        "handoff-owned-by",
        "handoff-transfer-preview",
        "handoff-state-proposed",
        "handoff-state-pending",
        "handoff-state-accepted",
        "handoff-retry-transfer",
        "handoff-transfer-target-lost",
        "handoff-timeline-transfer",
        "handoff-chat-note",
        "handoff-chat-suggest-1",
        "handoff-chat-suggest-2",
    ]) {
        assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
    }
}

console.log("issue_3530_offline: all checks passed");
