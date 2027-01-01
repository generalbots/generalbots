#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline day-flow contract checks for the two-user UAT.
 *
 * Covers the missing day-1 Chat, day-2 Drive, day-3 Goals, day-6 Meet,
 * day-7 regression and identity-isolation contracts. It is source/fixture
 * metadata only: no server, browser or cargo runs and it never claims live
 * UAT. A live PASS requires two real browser sessions and attached evidence.
 *
 * Run: node scripts/tests/issue_2996_two_user_day_flows_offline.js
 */
const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const nonEmpty = (rel) => exists(rel) && fs.statSync(path.join(ROOT, rel)).size > 0;

const manifest = JSON.parse(
  read("scripts/tests/fixtures/issue_2996_two_user_uat.json")
);
const uat = read(manifest.matrix.path);
const uatFlat = uat.replace(/\s+/g, " ");
let checks = 0;
let currentSection = "";

function section(name, fn) {
  currentSection = name;
  fn();
}
function ok(condition, message) {
  assert(condition, `${currentSection}: ${message}`);
  checks += 1;
}
function tokens(text, wanted, prefix) {
  for (const token of wanted) {
    ok(text.includes(token), `${prefix}: ${token}`);
  }
}

function uuidBytes(uuid) {
  return Buffer.from(uuid.replace(/-/g, ""), "hex");
}
function bytesUuid(bytes) {
  const hex = bytes.toString("hex");
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20, 32),
  ].join("-");
}
function uuidV5(namespace, name) {
  const digest = crypto
    .createHash("sha1")
    .update(uuidBytes(namespace))
    .update(Buffer.from(name, "utf8"))
    .digest();
  digest[6] = (digest[6] & 0x0f) | 0x50;
  digest[8] = (digest[8] & 0x3f) | 0x80;
  return bytesUuid(digest.subarray(0, 16));
}


section("manifest honesty", () => {
  ok(manifest.issue === 2996, "issue number");
  ok(manifest.live_uat_claimed === false, "live_uat_claimed stays false");
  ok(manifest.offline_only === true, "offline_only marker");
  ok(manifest.live_uat_status === "pending_live_two_browser_evidence", "pending live status");
  ok(manifest.day7_regression.status === "pending_live_uat", "day-7 pending");
  for (const day of manifest.day_checklists) {
    ok(day.status === "pending_live_uat", `day ${day.day} does not claim live PASS`);
  }
  ok(uat.includes("is **not** live UAT evidence"), "UAT matrix disclaims live evidence");
  ok(uat.includes("Do not mark this matrix as a UAT PASS"), "UAT forbids a false PASS");
  ok(
    !/live_uat_claimed\s*[:=]\s*true/.test(read("scripts/tests/fixtures/issue_2996_two_user_uat.json")),
    "fixture never sets live_uat_claimed true"
  );
});


section("day 1 Chat flow", () => {
  const chatTypes = read("botlib/src/message_types.rs");
  tokens(chatTypes, [
    "pub const TOOL_EXEC: Self = Self(6);",
    '6 => "TOOL_EXEC"',
    "pub const USER: Self = Self(1);",
  ], "message protocol");
  const chatState = read("botui/ui/suite/chat/chat-state.js");
  tokens(chatState, ["TOOL_EXEC: 6", "USER: 1", "BOT_RESPONSE: 2"], "chat state");
  const suggestions = read("botui/ui/suite/chat/chat-suggestions.js");
  tokens(suggestions, [
    "function renderSuggestions",
    "suggestion-chip",
    'actionData.type === "invoke_tool"',
    "message_type: 6",
    "_toolFlags: { tool_type: 6, from_tool: true }",
  ], "chat suggestions/TOOL_EXEC");
  const session = read("botui/ui/suite/chat/chat-session.js");
  tokens(session, [
    "/api/chat/history/sessions/",
    "function fetchSessionHistory",
    "function loadSessionHistory",
    "gb-chat-session-changed",
  ], "per-session history");
  const ws = read("botui/ui/suite/chat/chat-websocket_b.js");
  tokens(ws, [
    'ws.close(4008, "Session mismatch")',
    "CHAT_CONNECT_TIMEOUT_MS",
    "pendingSocket",
  ], "chat websocket identity binding");
  const handler = read("botserver/src/core/bot/ws/handler.rs");
  tokens(handler, [
    "fn resolve_ws_token_user",
    "fn resolve_ws_identity",
    "anonymous_auth::resolve_token_user",
    "guest_session_uuid",
    "check_bot_access_typed",
  ], "server WS identity resolution");
  const suggestionSource = read("botserver/src/core/bot/ws/suggestions.rs");
  tokens(suggestionSource, [
    "ADD_SUGGESTION",
    "fn suggestions_from_start_bas",
    "fn fallback_suggestions",
    "send_start_suggestions",
  ], "server suggestions");
  ok(
    nonEmpty("botui/ui/suite/tests/issue_4344_chat_ws_legacy_account_offline.js"),
    "chat websocket offline suite present"
  );
  const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
  ok(
    layers.includes('layer!("chat", ClientFixture, "", &[], "chat is user conversation")'),
    "chat seeds no conversation rows"
  );
  const sampleDrive = read("botserver/crates/botsampledata/src/drive.rs");
  tokens(sampleDrive, ["SAMPLE_PROMPT_MD", "sample.gbot/PROMPT.md"], "sample bot prompt");
  const day = manifest.day_checklists.find((entry) => entry.day === 1);
  for (const item of ["greeting + suggestions", "normal turn", "TOOL_EXEC type 6", "multi-turn history"]) {
    ok(day.cases.includes(item), `day-1 case: ${item}`);
  }
  ok(day.cases.some((item) => item.includes("own sessions/history")), "day-1 session isolation");
});

section("day 2 Drive flow", () => {
  const vectors = manifest.deterministic_vectors;
  for (const [key, expected] of Object.entries(vectors.row_ids)) {
    if (!key.startsWith("office:")) continue;
    const fixtureKey = key.slice("office:".length);
    ok(
      uuidV5(vectors.namespace_oid, `${vectors.marker}:${vectors.branch_id}:office:${fixtureKey}`) === expected,
      `drive vector ${key}`
    );
    ok(
      uuidV5(vectors.namespace_oid, `${vectors.marker}:${vectors.other_branch_id}:office:${fixtureKey}`) !== expected,
      `drive vector ${key} stays branch-scoped`
    );
  }
  for (const key of ["docs-brief", "sheet-tracker", "slides-recap", "paper-note", "drive-share", "drive-star"]) {
    ok(vectors.row_ids[`office:${key}`], `drive fixture vector office:${key}`);
  }
  ok(
    vectors.other_branch_row_id["office:sheet-tracker"] ===
      uuidV5(vectors.namespace_oid, `${vectors.marker}:${vectors.other_branch_id}:office:sheet-tracker`),
    "other-branch drive file vector"
  );
  const office = read("botserver/crates/botsampledata/src/branch/common/office.rs");
  tokens(office, [
    '"docs-brief"',
    '"sheet-tracker"',
    '"slides-recap"',
    '"paper-note"',
    '"drive-share"',
    '"drive-star"',
    '"sample-colleague@example.com"',
    'permissions: "read"',
    "scope.branch_id",
    "ON CONFLICT (id) DO NOTHING",
    "drive_files",
    "drive_shares",
    "drive_starred",
  ], "office fixture source");
  const loader = read("botui/ui/suite/drive/drive-module-loader.js");
  tokens(loader, [
    "/suite/drive/modules/05d_upload_files.js",
    "/suite/drive/modules/98_actions.js",
    "/suite/drive/modules/13_move.js",
    "/suite/drive/modules/08_preview.js",
  ], "drive UI module loading");
  const upload = read("botui/ui/suite/drive/modules/05d_upload_files.js");
  tokens(upload, [
    "async function uploadFiles",
    'apiRequest("/write"',
    "scope: scope",
    "showUploadFailures",
  ], "drive upload flow");
  const actions = read("botui/ui/suite/drive/modules/98_actions.js");
  tokens(actions, [
    "async function deleteItem",
    '"/trash/move"',
    "async function downloadSelected",
    '"/export"',
    "async function renameItem",
    '"/move"',
  ], "drive download/rename/delete flow");
  const move = read("botui/ui/suite/drive/modules/13_move.js");
  tokens(move, [
    "async function moveStage",
    "async function moveExecute",
    '"/move"',
    "moveCheckDescendants",
  ], "drive move flow");
  const preview = read("botui/ui/suite/drive/modules/08_preview.js");
  tokens(preview, ["function closeDrivePreview", "function openDrivePreviewShell", "preview-modal"], "drive preview flow");
  const readScope = read("botserver/crates/botdrive/src/drive_handlers/read_scope_tests.rs");
  tokens(readScope, [
    "fn recipient_reads_the_shared_owner_key()",
    "fn stranger_without_a_grant_is_refused()",
    "fn grant_for_another_path_does_not_cover_the_requested_one()",
    "fn grant_for_another_bucket_does_not_cover_the_requested_one()",
    "fn two_identities_in_one_request_are_ambiguous()",
  ], "drive read isolation");
  const shareGuard = read("botserver/crates/botdrive/src/drive_handlers/share_guard.rs");
  tokens(shareGuard, [
    "pub fn caller_may_write_shared",
    "lower(permissions) = 'write'",
    "drive_shares",
    "fails closed",
  ], "drive write share guard (#3031)");
  const transfer = read("botserver/crates/botdrive/src/drive_handlers/transfer.rs");
  ok(transfer.includes("#3033"), "drive drop-box write handler references #3033");
  const day = manifest.day_checklists.find((entry) => entry.day === 2);
  for (const item of ["folder nav", "upload/download/preview", "share Alice↔Bob", "private vs shared visibility", "move/rename/delete"]) {
    ok(day.cases.includes(item), `day-2 case: ${item}`);
  }
});

section("day 3 Goals flow", () => {
  const workplace = read("botserver/crates/botsampledata/src/branch/common/workplace.rs");
  tokens(workplace, [
    "pub(super) fn seed_goals",
    "INSERT INTO okr_objectives",
    "INSERT INTO okr_key_results",
    "ARRAY['gb-sample']",
    "'Sample objective'",
    "'Sample key result'",
    "ON CONFLICT (id) DO NOTHING",
  ], "goals fixture seed");
  const collab = read("botserver/crates/botsampledata/src/branch/common/collab.rs");
  tokens(collab, [
    "seed_goal_fixture",
    "'private'",
    "GB-COLLAB-GOALS-001",
    "collab-objective",
  ], "private goals fixture");
  const vectors = manifest.deterministic_vectors;
  for (const key of ["goals:objective", "goals:key-result"]) {
    ok(vectors.row_ids[key], `goals fixture vector ${key}`);
    ok(
      vectors.other_branch_row_id[key] !== vectors.row_ids[key],
      `${key} stays branch-scoped`
    );
  }
  const crud = read("botui/ui/suite/goals/modules/05_crud.js");
  tokens(crud, [
    "async function createObjective",
    'method: "POST"',
    "/api/goals/objectives",
    "async function updateObjective",
    'method: "PUT"',
    "async function deleteObjective",
    'method: "DELETE"',
  ], "goals CRUD UI");
  const form = read("botui/ui/suite/goals/modules/14d_objective_form.js");
  tokens(form, [
    'fieldValue(form, "visibility")',
    "if (values.visibility) payload.visibility = values.visibility",
    "buildObjectivePayload",
  ], "goals visibility form");
  const views = read("botui/ui/suite/goals/modules/03_objectives.js");
  tokens(views, [
    "function progressPercent",
    "state.filters",
    "status-badge",
    "goals-check-in-label",
  ], "goals progress/filter/complete UI");
  const history = read("botui/ui/suite/goals/modules/19_kr_history.js");
  tokens(history, [
    "/api/goals/key-results/",
    "/history",
    "function historyRows",
    "goals-kr-history",
    "goals-commitment-history-title",
  ], "goals progress/history UI");
  const listObjectives = read("botserver/crates/botanalytics/src/goals/list_objectives.rs");
  tokens(listObjectives, ["#3037", "private", "owner"], "goals private list visibility");
  const activity = read("botserver/crates/botanalytics/src/goals/activity_read.rs");
  tokens(activity, [
    "#3037",
    "fn visible_to",
    "private objective belongs to its owner",
  ], "goals private activity visibility");
  const activityTests = read("botserver/crates/botanalytics/src/goals/activity_tests.rs");
  tokens(activityTests, [
    "fn a_private_objective_hides_its_feed_from_colleagues()",
    'visible_to("private", owner, colleague, false)',
  ], "goals private activity test");
  const linksTests = read("botserver/crates/botanalytics/src/goals/links_tests.rs");
  tokens(linksTests, [
    "fn a_private_goal_is_never_offered_to_a_colleague()",
    "goal_visible_to",
  ], "goals private links test");
  const orgTests = read("botserver/crates/botanalytics/src/goals/org_unit_tests.rs");
  tokens(orgTests, [
    "fn private_is_owner_only_even_for_admins()",
    "objective_visible_in_scope",
  ], "goals private scope test");
  for (const suite of [
    "botui/ui/suite/tests/issue_4294_goals_chat_goal_offline.js",
    "botui/ui/suite/tests/issue_4299_goals_initiatives_ui_offline.js",
    "botui/ui/suite/goals/tests/issue_4297_growth_plan_review_retry_offline.js",
  ]) {
    ok(nonEmpty(suite), `goals offline suite present: ${path.basename(suite)}`);
  }
  const day = manifest.day_checklists.find((entry) => entry.day === 3);
  for (const item of ["create/edit/complete per user", "progress/history", "list/filter", "no cross-user leakage"]) {
    ok(day.cases.includes(item), `day-3 case: ${item}`);
  }
  ok(day.cases.some((item) => item.includes("#3037")), "day-3 closed #3037 live re-test");
});

section("day 6 Meet flow", () => {
  const platform = read("botserver/crates/botsampledata/src/branch/common/platform.rs");
  tokens(platform, [
    "pub(super) fn seed_meet",
    "INSERT INTO meeting_rooms",
    'format!("SAMPLE-ROOM-{}", branch_suffix(branch))',
    "INSERT INTO meet_minutes",
    "'published', 1",
    "INSERT INTO minutes_actions",
    "'open', NOW()",
    "ON CONFLICT (id) DO NOTHING",
  ], "meet fixture seed");
  const collab = read("botserver/crates/botsampledata/src/branch/common/collab.rs");
  tokens(collab, [
    "seed_meet_fixture",
    "GB-COLLAB-MEET-001",
    "GB-COLLAB-MINUTES-001",
    "meeting_rooms",
    "meet_minutes",
    "minutes_actions",
  ], "meet collaboration fixture");
  const vectors = manifest.deterministic_vectors;
  for (const key of ["meet:room", "meet:minutes", "meet:action"]) {
    ok(vectors.row_ids[key], `meet fixture vector ${key}`);
  }
  ok(
    vectors.other_branch_row_id["meet:room"] ===
      uuidV5(vectors.namespace_oid, `${vectors.marker}:${vectors.other_branch_id}:meet:room`),
    "other-branch meet room vector"
  );
  const room = read("botui/ui/suite/meet/modules/30_room.js");
  tokens(room, [
    "window.joinRoom = async function",
    "navigator.mediaDevices.getUserMedia",
    "'/ws/meet/'",
    "case 'user_joined':",
    "case 'chat_message':",
    "case 'user_left':",
    "window.leaveRoom = function",
    "window.enterMeeting = function",
    "window.leaveMeeting = function",
  ], "meet room/signaling flow");
  const controls = read("botui/ui/suite/meet/modules/40_controls.js");
  tokens(controls, [
    "window.toggleMic = function",
    "window.toggleCamera = function",
    "window.sendChatMessage = function",
    "sendSignal({ type: 'chat_message', content: message })",
    "participants: 'participants-btn'",
  ], "meet media/chat controls");
  const panels = read("botui/ui/suite/meet/modules/50_panels.js");
  tokens(panels, ["['participants', 'chat', 'transcription', 'minutes', 'polls']", "togglePanel"], "meet panels");
  const members = read("botui/ui/suite/meet/modules/79_members.js");
  tokens(members, ["MM.myRole", "created_by", "display_name"], "meet participant membership");
  const template = read("botui/ui/suite/meet/meet-templates.js");
  tokens(template, [
    "api/meet/create",
    "api/meet/join",
    "meeting_code",
    "participants-list",
    "chat-input",
    "mic-btn",
    "camera-btn",
    "end-call-btn",
    "leaveMeeting()",
  ], "meet template controls");
  const botmeet = read("botserver/crates/botmeet/src/conversation_search.rs");
  tokens(botmeet, [
    "fn every_search_is_scoped_to_the_room()",
    "fn filters_only_narrow_the_room_scope()",
  ], "meet room-scoped search tests");
  const conversations = read("botserver/crates/botmeet/src/conversations.rs");
  tokens(conversations, [
    "pub async fn create_conversation",
    "pub async fn join_conversation",
    "pub async fn leave_conversation",
    "pub async fn get_conversation_members",
    "pub async fn mute_call",
  ], "meet conversation handlers");
  const day = manifest.day_checklists.find((entry) => entry.day === 6);
  for (const item of ["create/join room from both browsers", "media controls", "participant list", "in-meeting chat", "end session"]) {
    ok(day.cases.includes(item), `day-6 case: ${item}`);
  }
});


console.log(`day 2996 two-user day flows offline: PASS`);
console.log(`sections=5 checks=${checks} live_uat_claimed=${manifest.live_uat_claimed}`);
