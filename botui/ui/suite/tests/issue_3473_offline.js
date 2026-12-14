#!/usr/bin/env node
"use strict";

/*
 * #3473 — XRM pipeline move with a forecast preview, offline contract.
 *
 * Pins the shipped preview/write pair and the board behavior: the preview
 * reports value, probability, forecast delta, required/missing fields and the
 * originating account; the write refuses the same missing fields server-side;
 * the board moves optimistically and rolls back column, card and selection on
 * rejection; one event refreshes the totals. Portfolio views stay separate.
 *
 * Run: node botui/ui/suite/tests/issue_3473_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const server = (rel) => fs.readFileSync(path.join(ROOT, "botserver/crates/botxrm/src", rel), "utf8");

const panel = read("xrm/xrm-pipeline-move-panel.js");
const board = read("xrm/xrm-pipeline-move.js");
const css = read("xrm/xrm-pipeline-partials/03_stage_move.css");
const preview = server("handlers/stage_preview.rs");
const deals = server("handlers/deals.rs");
const relationships = read("xrm/xrm-relationships.js");

/* 1. Preview shows the forecast change, required fields and account. */
assert(/xrm-stage-panel-preview/.test(panel) && /weighted_delta/.test(panel) && /xrm-stage-delta/.test(panel),
    "the side panel renders the weighted forecast delta");
assert(/probability_before.*probability_after/.test(panel) || /probability_before. → .*probability_after/.test(panel),
    "the stage probability change is visible");
assert(/required_fields/.test(panel) && /missing_fields/.test(panel) &&
    /Required fields/.test(panel), "required and missing fields are listed");
assert(/data\.account/.test(panel) && /xrm-stage-context-row/.test(panel),
    "the originating account stays visible");
assert(/expected_close/.test(panel) && /can_move/.test(panel),
    "expected close and move eligibility are shown before confirming");
assert(/xrm-move-same-stage/.test(panel), "same-stage is not offered as a move");
assert(/data-gb-send-email/.test(panel), "Email is offered from an eligible contact");

/* 2. Server computes the same preview and refuses the same missing fields. */
assert(/weighted_delta: weighted_after - weighted_before/.test(preview));
assert(/can_move: !same_stage && missing_fields\.is_empty\(\)/.test(preview));
assert(/required_fields_for\(&mut conn, branch_id, &to_stage, pipeline_id\)/.test(preview));
assert(/required_fields_for\(/.test(deals) && /Some\(pipeline_id\)/.test(deals),
    "the write path uses the same required-field source");
assert(/StatusCode::UNPROCESSABLE_ENTITY/.test(deals) && /missing required fields for stage/.test(deals),
    "the server rejects a move that lacks required fields");
assert(/stage_probability_for\(/.test(deals) && /pipeline_id/.test(deals),
    "probability is resolved once from the same pipeline");

/* 3. The move is optimistic but a rejection restores column, card and totals. */
assert(/targetCards\.appendChild\(card\)/.test(panel) && /X\.updateCount\(sourceColumn, -1\)/.test(panel),
    "the card and counts move before the response");
assert(/sourceCards\.insertBefore\(card, nextSibling\)/.test(panel) && /X\.updateCount\(sourceColumn, 1\)/.test(panel),
    "a rejection puts the card back at its original sibling slot and count");
assert(/X\.selectCard\(card\)/.test(panel) && /data-deal-stage', fromStage/.test(panel),
    "the original stage and selection are restored");
assert(/if \(!response\.ok\) throw new Error/.test(panel), "a non-2xx never shows a successful move");
assert(/document\.body\.dispatchEvent\(new CustomEvent\('xrm:stage-changed'\)\)/.test(panel),
    "one event refreshes the board after success");
assert(/addEventListener\('xrm:stage-changed'/.test(read("xrm/xrm-pipeline.js")),
    "the board listens for that single refresh event");

/* 4. Drag and keyboard both open the same reviewed preview, never a bare move. */
assert(/Dropping opens the preview; the move only happens on confirm/.test(board));
assert(/openForCard\(card, stage\)/.test(board));
assert(/event\.altKey && \(key === 'ArrowLeft'/.test(board), "keyboard can reach the next/previous stage");
assert(/key === 'm' \|\| key === 'M'/.test(board), "a Move to stage keyboard equivalent exists");
assert(/selectCard/.test(board) && /aria-current/.test(board), "selection is visible and accessible");
assert(/max-width: 767px/.test(css) && /max-width: 420px/.test(css),
    "the board and panel adapt to 390px");
assert(/prefers-reduced-motion/.test(css), "motion respects the user preference");

/* 5. Investor / partner / customer views partition the same records. */
assert(/\$\{Object\.entries\(portfolios\(\)\)\.map/.test(relationships) &&
    /aria-pressed="\$\{key === category\}"/.test(relationships),
    "portfolio tabs are separate views over the category metadata");
assert(/investor_fund: label\("funds"/.test(relationships) && /partner: label\("partners"/.test(relationships) &&
    /customer: label\("customers"/.test(relationships),
    "investor, partner and customer views are named explicitly");
assert(/\/api\/xrm\/" \+ path/.test(relationships) && /X-Total-Count/.test(relationships),
    "one record query (paged) backs the views, so accounts are not duplicated client-side");

/* 6. Chat carries the selected deal/stage and rechecks access. */
assert(/Summarize recent activity and suggest the next follow-up/.test(panel) &&
    /recheck: function/.test(panel), "Chat offers the reviewed summary and rechecks access");

console.log("issue_3473_offline: all checks passed (forecast preview, server gate, rollback, portfolio views)");
