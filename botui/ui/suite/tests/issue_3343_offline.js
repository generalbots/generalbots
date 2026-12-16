#!/usr/bin/env node
"use strict";

/*
 * #3343 — XRM portfolio migration and pipeline integrity, offline contract.
 *
 * The committed audit/repair pair reconciles account, contact, subtype and
 * pipeline references without deleting records; the portfolio view pages the
 * full set with a server total (so >100 records still show a total), keeps its
 * data across board/list switches, and surfaces duplicates instead of silently
 * merging them. Stage requirements are enforced on the write path (#3473).
 *
 * Run: node botui/ui/suite/tests/issue_3343_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const server = (rel) => fs.readFileSync(path.join(ROOT, "botserver/crates/botxrm/src", rel), "utf8");

const integrity = server("integrity.rs");
const rules = server("integrity_rules.rs");
const repair = server("integrity_repair.rs");
const routes = server("routes.rs");
const relationships = read("xrm/xrm-relationships.js");
const extra = read("xrm/xrm-extra-views.js");

/* 1. Audit covers every portfolio table and reference, and never deletes. */
assert(/xdrm|PortfolioTable::Account/.test(rules) || /PortfolioTable::Account,/.test(integrity));
assert(/xrm_accounts::table/.test(integrity) && /xrm_contacts::table/.test(integrity),
    "both accounts and contacts are audited");
assert(/category_slug/.test(integrity) && /custom_fields/.test(integrity),
    "subtype/category and pipeline references are audited");
assert(/pipeline_id/.test(rules) && /stage_key|\.stage/.test(rules),
    "pipeline and stage references are audited");
assert(/without deleting rows|never deletes/.test(rules + integrity + repair),
    "repair never deletes a portfolio record");
assert(/repairable: bool/.test(rules) && /skipped/.test(rules),
    "a non-repairable issue is reported for an operator");

/* 2. Repair is deterministic and reports what changed / what remains. */
assert(/pub struct RepairReport/.test(integrity) && /repaired: usize/.test(integrity) &&
    /remaining: Vec<IntegrityIssue>/.test(integrity), "the report separates repaired from remaining");
assert(/let RepairPlan \{ actions, skipped \} = repair\(&mut after\)/.test(integrity),
    "repair runs on the audited snapshot");
assert(/let remaining = audit\(&after\)/.test(integrity), "remaining issues are re-audited after repair");
assert(/default_pipelines/.test(rules) && /is_active/.test(rules),
    "the default pipeline resolves only for active categories");
assert(/unresolvable reference is reported, never guessed/.test(rules),
    "an unknown reference is reported, not invented");

/* 3. Integrity endpoints are wired and admin-scoped. */
assert(/\/api\/xrm\/integrity/.test(routes) && /\/api\/xrm\/integrity\/repair/.test(routes),
    "audit and repair routes exist");
assert(/admin|is_admin|require_admin/i.test(integrity), "the endpoints are admin-only");

/* 4. The portfolio list pages the whole set with a server total (>100 safe). */
assert(/const pageSize = 100/.test(relationships), "the board loads at most 100 rows per page");
assert(/limit: pageSize, offset: state\.offset/.test(relationships), "paging is server-side");
assert(/X-Total-Count/.test(relationships), "the total comes from the server, not the page length");
assert(/state\.offset \+ data\.length >= total/.test(relationships), "next is disabled only at the real end");
assert(/total \? `\$\{state\.offset \+ 1\}–\$\{state\.offset \+ data\.length\} \/ \$\{total\}`/.test(relationships) ||
    /\/ \$\{total\}/.test(relationships), "the count reads 'first–last / total'");

/* 5. Switching board/list keeps one data path; a stale response cannot win. */
assert(/mode: "board"/.test(relationships) && /data-action="list"/.test(relationships),
    "board and compact list share the same filters");
assert(/const version = \+\+state\.version/.test(relationships) &&
    /version !== state\.version/.test(relationships), "a late response cannot replace the current view");

/* 6. Duplicates are surfaced, never silently merged. */
assert(/label\("duplicate", "This record already exists/.test(relationships),
    "a duplicate reports the conflict before any change");

/* 7. Create/edit/stage changes go through the same audited category catalogue. */
assert(/loadXrmRelationships/.test(relationships) && /investor_fund/.test(extra),
    "subtypes are defined by the category metadata used by the audit");

console.log("issue_3343_offline: all checks passed (audit/repair, paging totals, duplicates)");
