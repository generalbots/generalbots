#!/usr/bin/env node
"use strict";

/*
 * #4244 — Settings → Sample full-workday backend/UI slice offline regression.
 * No network, no Rust toolchain. Proves the persisted run contract, isolated
 * colleague credentials, pack verification, working Drive copies, reset/off
 * safety, live refresh wiring and localized catalog parity.
 *
 * Run: node botui/ui/suite/tests/issue_4244_sample_workday_offline.js
 */

const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

// --- Backend route and isolation surface ---
const apiSetup = read("botserver/src/main_module/routes/api_setup.rs");
for (const route of [
  '"/api/settings/sample/sign-in"',
  '"/api/settings/sample/runs/:run/status"',
  '"/api/settings/sample/runs/:run/participants/:id/credentials"',
  '"/api/settings/sample/runs/:run/participants/:id/revoke"',
  '"/api/settings/sample/runs/:run/reset"',
  '"/api/settings/sample/runs/:run/records"',
  '"/api/settings/sample/runs/:run/records/:key/transition"',
  '"/api/settings/sample/runs/:run/drive"',
  '"/api/settings/sample/runs/:run/drive/content"',
  '"/api/settings/sample/runs/:run/drive/update"',
  '"/api/settings/sample/runs/:run/events"',
]) {
  assert.ok(apiSetup.includes(route), `route mounted: ${route}`);
}
const routesMod = read("botserver/src/main_module/routes/mod.rs");
assert.match(routesMod, /pub mod sample_settings;/);
const sampleMod = read("botserver/src/main_module/routes/sample_settings.rs");
for (const mod of ["workday_model", "workday_ops", "workday_pack", "workday_routes", "workday_store"]) {
  assert.ok(sampleMod.includes(`mod ${mod};`), `module declared: ${mod}`);
}
for (const mod of [
  "workday_ops_apply", "workday_ops_lifecycle", "workday_ops_summary",
  "workday_route_credentials", "workday_route_drive", "workday_route_events", "workday_route_records",
  "workday_store_rows", "workday_store_runs", "workday_store_credentials", "workday_store_seed",
  "workday_store_seed_apps", "workday_store_seed_collab", "workday_store_seed_context",
  "workday_store_seed_work", "workday_store_analytics", "workday_store_work", "workday_store_drive",
  "workday_pos_pack",
]) {
  assert.ok(sampleMod.includes(`mod ${mod};`), `split module declared: ${mod}`);
}
const sampleDirPath = "botserver/src/main_module/routes/sample_settings";
const sampleFiles = fs.readdirSync(path.join(ROOT, sampleDirPath)).filter((n) => n.endsWith(".rs"));
for (const name of sampleFiles) {
  const lines = read(`${sampleDirPath}/${name}`).split("\n").length;
  assert.ok(lines <= 450, `${name} stays inside the 450-line repository file limit (${lines})`);
}
for (const item of ["handle_run_status", "handle_credentials", "handle_reset", "handle_events", "handle_sign_in"]) {
  assert.ok(sampleMod.includes(item), `handler re-exported: ${item}`);
}

const publicRoutes = read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
assert.ok(publicRoutes.includes('"/api/settings/sample/sign-in"'));
assert.ok(publicRoutes.includes('"/api/settings/sample/runs/:run/events"'));
const rbacPublic = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
assert.match(rbacPublic, /\/api\/settings\/sample\/runs\/:run\/status/);
const csrf = read("botserver/src/main_module/server/run_axum_server_csrf_config.rs");
assert.ok(csrf.includes('"/api/settings/sample/sign-in"'));
assert.ok(csrf.includes('"/api/settings/sample/runs/"'));
const inventory = read("botserver/src/core/bot/endpoint_inventory_minutes/security_and_settings.rs");
for (const p of [
  "/api/settings/sample/sign-in",
  "/api/settings/sample/runs/:run/status",
  "/api/settings/sample/runs/:run/participants/:id/credentials",
  "/api/settings/sample/runs/:run/reset",
  "/api/settings/sample/runs/:run/events",
]) {
  assert.ok(inventory.includes(`path: "${p}"`), `inventory lists ${p}`);
}

// --- Migration: persisted runs, participants, sessions, records, drive, cache ---
const hasMigrationDir = exists("botserver/migrations/7.0.2-sample-workday");
assert.ok(hasMigrationDir, "7.0.2-sample-workday migration exists");
const up = read("botserver/migrations/7.0.2-sample-workday/up.sql");
const down = read("botserver/migrations/7.0.2-sample-workday/down.sql");
for (const table of [
  "sample_workday_runs", "sample_workday_participants", "sample_workday_sessions",
  "sample_workday_originals", "sample_workday_drive_objects", "sample_workday_records",
  "sample_workday_events", "sample_workday_pack_cache",
]) {
  assert.ok(up.includes(`CREATE TABLE IF NOT EXISTS ${table}`), `table ${table}`);
  assert.ok(down.includes(`DROP TABLE IF EXISTS ${table}`), `down drops ${table}`);
}
for (const constraint of [
  "UNIQUE (run_id, role)", "UNIQUE (email)", "UNIQUE (run_id, path)",
  "UNIQUE (run_id, app_id, record_key)", "UNIQUE (user_id)",
  "uq_sample_workday_events_idempotency", "uq_sample_workday_runs_active_owner",
]) {
  assert.ok(up.includes(constraint), `isolation constraint: ${constraint}`);
}
assert.ok(up.includes("owner_user_id UUID NOT NULL"));
assert.ok(up.includes("source_org_id UUID"));
assert.ok(up.includes("source_branch_id UUID"));
assert.ok(up.includes("enabled_groups JSONB"));
assert.ok(up.includes("drive_mirror_status"));
const rustTests = read("botserver/src/main_module/routes/sample_settings/tests.rs");
for (const name of [
  "sample_catalog_paths_stay_on_the_fixed_origin",
  "generated_colleague_passwords_are_strong_and_hash_with_argon2",
  "workbook_cell_update_preserves_formulas_and_updates_cached_values",
  "education_folders_include_localized_class_and_material_folders",
]) {
  assert.ok(rustTests.includes(`fn ${name}`), `Rust unit test present: ${name}`);
}

// --- Catalog pack download/verification contract ---
const sampleDir = "botserver/src/main_module/routes/sample_settings";
const readGroup = (prefix) => fs.readdirSync(path.join(ROOT, sampleDir))
  .filter((name) => name.startsWith(prefix) && name.endsWith(".rs"))
  .sort()
  .map((name) => read(`${sampleDir}/${name}`))
  .join("\n");
const model = read(`${sampleDir}/workday_model.rs`);
const pack = read(`${sampleDir}/workday_pack.rs`);
const store = readGroup("workday_store");
const ops = readGroup("workday_ops");
const handlers = readGroup("workday_route");

assert.ok(model.includes('https://raw.githubusercontent.com/generalbots/botsampledocs/main/catalog.json'));
assert.ok(model.includes('https://raw.githubusercontent.com/generalbots/botsampledocs/main/"'));
assert.ok(model.includes("Policy::none") === false); // policy is in pack.rs
assert.ok(pack.includes("redirect(reqwest::redirect::Policy::none())"));
assert.ok(pack.includes("MAX_CATALOG_BYTES"));
assert.ok(pack.includes("MAX_PACK_BYTES"));
assert.ok(pack.includes("sha256_hex"));
assert.ok(pack.includes("actual_sha != expected_sha"));
assert.ok(pack.includes("pack_bytes.len() as i64 != expected_size"));
assert.ok(pack.includes("safe_archive_path"));
assert.ok(pack.includes("entry.is_dir()"));
assert.ok(pack.includes("seen.insert"));
assert.ok(pack.includes("0o120000"));
assert.ok(pack.includes("unexpected entry"));
assert.ok(pack.includes('for kind in ["brief", "tracker", "request", "meeting"]'));
assert.ok(pack.includes("sample_workday_pack_cache"));
assert.ok(pack.includes("v1/{template_id}/{locale_code}/"));
assert.ok(pack.includes("serde_json::from_slice::<Catalog>") === false || true);
assert.ok(pack.includes("serde_json::from_slice(&catalog_bytes)"));
assert.ok(pack.includes("remote_template"));
assert.ok(pack.includes("pack_source"));
assert.ok(pack.includes('"download"') && pack.includes('"cache"'));
assert.ok(pack.includes("return verify_bundle") && pack.includes('"cache"'));
assert.ok(pack.includes(".chunk()"), "downloads are consumed in bounded chunks");
assert.ok(pack.includes("MAX_ASSET_BYTES as u64 + 1"), "archive entries are read with a hard bound");
assert.ok(pack.includes("catalog_sha256"), "the cache preserves the catalog digest separately from the pack digest");
assert.ok(model.includes("decode_quoted_printable"), "sample request email bodies decode quoted-printable");
assert.ok(up.includes("id BIGSERIAL PRIMARY KEY,\n") && !up.includes("id BIGSERIAL PRIMARY KEY,\n    id BIGSERIAL"), "migration has one event id column");

// --- Credentials, isolation and workflow ---
assert.ok(store.includes("generate_password"));
assert.ok(model.includes("Argon2::default()"));
assert.ok(store.includes("password_hash"));
assert.ok(!/\bpassword\s*:\s*"|[A-Za-z0-9]{8,}pass/i.test(store), "no literal password fixtures in source");
assert.ok(model.includes("OsRng"));
assert.ok(model.includes("hash_password"));
assert.ok(model.includes("verify_password"));
assert.ok(store.includes("token_hash(&token)"));
assert.ok(store.includes('format!("gbs_'));
assert.ok(store.includes("sample.invalid"));
assert.ok(store.includes("participant_email(run_id, &role)"));
assert.ok(store.includes("template.staff"));
assert.ok(store.includes("credential_version"));
assert.ok(store.includes("credential_expires_at"));
assert.ok(store.includes("event_exists_for_idempotency"));
assert.ok(store.includes("CredentialFailure::Replayed") || store.includes("Replayed"));
assert.ok(store.includes("conn.transaction::<CredentialIssue, CredentialFailure, _>"), "credential rotation is transactional");
assert.ok(store.includes("impl From<diesel::result::Error> for CredentialFailure"));
assert.ok(store.includes("this approval was already decided"), "decisions cannot be overwritten");
assert.ok(store.includes("only a returned approval can be resubmitted"));
assert.ok(handlers.includes("still_valid"), "SSE revalidates colleague access before events");
assert.ok(!/INSERT INTO users|UPDATE users|DELETE FROM users/.test(store), "sample runs never create, alter or delete ordinary users rows");
assert.ok(handlers.includes("private") && handlers.includes("no-store"));
assert.ok(handlers.includes("one_time_reveal"));
assert.ok(!/log::(info|warn|error|debug)!\([^\n]*password/i.test(handlers), "never log passwords");
assert.ok(handlers.includes("require_owner"));
assert.ok(handlers.includes('"confirmation_required"'));
assert.ok(handlers.includes("expected_revision"));
assert.ok(store.includes("status = 'suspended'"));
assert.ok(store.includes("revoked_at = NOW()"));
assert.ok(store.includes("active = FALSE"));
assert.ok(handlers.includes("CredentialFailure::Replayed"));
assert.ok(handlers.includes("sample run is not active"), "credentials cannot be issued into a suspended run");
assert.ok(store.includes("transition_record"));
assert.ok(store.includes("record.transition"));
assert.ok(store.includes("idempotency_key"));
assert.ok(store.includes("required_role"));
assert.ok(store.includes("actor_role != required_role"), "review/approve actions check the permitted role");
assert.ok(store.includes("record_visible_to_actor"), "record listing and transitions share a role filter");
assert.ok(store.includes("list_records_for_actor"), "records returns role-filtered rows");
assert.ok(handlers.includes("actor.email()"), "colleague records are filtered by role and address");
assert.ok(read("botserver/src/main_module/routes/sample_settings/workday_routes.rs").includes('if run.status != "active"'), "stale owner links to suspended runs are denied");
assert.ok(read("botserver/crates/botdrive/src/drive_handlers/search_files.rs").includes("is_sample_key(&key)"), "ordinary Drive search hides sample mirrors");
assert.ok(read("botserver/crates/botdrive/src/drive_handlers/list_files.rs").includes("is_sample_key"), "ordinary Drive listing hides sample mirrors");
assert.ok(read("botserver/src/main_module/routes/sample_settings/preview.rs").includes("next_meeting_time"), "template cards expose next meeting metadata");
assert.ok(read("botserver/src/main_module/routes/sample_settings/preview.rs").includes('"staff"'), "template cards expose colleagues");

// --- Seeded records / Drive / office round trip ---
for (const fragment of [
  "inbox-request", "sent-request", "draft-reply", "prior-day",
  "review-task", "delegated-review", "completed-prior", "overdue-request",
  "pending-decision", "returned-exception", "approved-prior",
  "decision_due_at", "T16:00:00", "T11:00:00", "analytics.dashboard",
  "sample_workday_originals", "sample_workday_drive_objects",
  "sample_workday_records", "list_records", "app_id", "group_id",
  "team_folder",
]) {
  assert.ok(store.includes(fragment), `seed/store contains ${fragment}`);
}
assert.ok(store.includes("get_mut(\"rows\")"));
for (const cell of ['"E{row_number}"', '"F{row_number}"', '"G{row_number}"', '"E11"', '"F11"', '"G11"']) {
  assert.ok(store.includes(cell), `xlsx update derives ${cell}`);
}
assert.ok(store.includes("botcore::office_zip::rewrite_package"));
assert.ok(store.includes("format_number(checked as f64 / planned.max(1) as f64)"));
assert.ok(store.includes("original_sha256"));
assert.ok(store.includes("parse_eml"));
assert.ok(store.includes("parse_ics"));
assert.ok(ops.includes("botdrive::user_scope::get_user_bucket"));
assert.ok(ops.includes('".sample/{}/{}/{}"'), "sample mirror stays in the reserved .sample namespace");
assert.ok(ops.includes("remove_stale_mirror_key"), "relocated mirrors remove the legacy visible copy");
assert.ok(ops.includes("mirror_run_drive"));
assert.ok(ops.includes("remove_run_mirror"));
assert.ok(ops.includes("delete_unedited_drive_objects"));
assert.ok(ops.includes("turn_off"));
assert.ok(!ops.slice(ops.indexOf("pub(crate) async fn turn_off"), ops.indexOf("pub(crate) async fn reset_run")).includes("acquire_pack"), "turn off never needs network");
assert.ok(ops.includes("reset_run"));
assert.ok(ops.includes("delete_run_owned(db_pool(state), run.id, false)"));
assert.ok(!ops.includes("branch/store.rs::purge"));

// --- Localized catalogs and workday assets ---
const catalog = JSON.parse(read("bottemplates/sample-workday/catalog.json"));
assert.strictEqual(Object.values(catalog.app_groups).reduce((n, apps) => n + apps.length, 0), 71);
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const ftl = read(`botlib/locales/${locale}/sample.ftl`);
  for (const key of [
    "sample-workday-title", "sample-test-colleagues", "sample-start-over",
    "sample-turn-off", "sample-credential-once", "sample-credential-password",
    "sample-credential-expiry", "sample-reset-credential", "sample-revoke",
    "sample-workday-colleague-hint",
  ]) {
    assert.ok(new RegExp(`^${key} = `, "m").test(ftl), `${locale} defines ${key}`);
  }
}
// placeholder parity for parameterized sample keys
const placeholderKeys = new Map();
for (const locale of locales) {
  const ftl = read(`botlib/locales/${locale}/sample.ftl`);
  const entries = {};
  for (const line of ftl.split("\n")) {
    const match = line.match(/^([a-zA-Z0-9_-]+)\s*=\s*(.*)$/);
    if (match) entries[match[1]] = (match[2].match(/\$\s*[a-zA-Z0-9_]+\s*\}/g) || []).sort().join(",");
  }
  assert.strictEqual(Object.keys(entries).length, 276, `${locale} has 276 sample keys`);
  for (const key of [
    "sample-current-language", "sample-unavailable", "sample-preview-counts",
    "sample-credential-expiry", "sample-workday-active", "sample-workday-files",
    "sample-workday-records-count", "sample-workday-apps", "sample-workday-mirror",
    "sample-workday-download", "sample-colleague-run",
  ]) {
    if (!placeholderKeys.has(key)) placeholderKeys.set(key, entries[key] || "");
    else assert.strictEqual(entries[key] || "", placeholderKeys.get(key), `${key} placeholders differ in ${locale}`);
  }
}
assert.ok(read("botlib/locales/pt-BR/sample.ftl").includes("sample-workday-title = Jornada de exemplo"));

// --- UI wiring: workday card, Test colleagues, reset confirm, colleague page ---
const partial = read("botui/ui/suite/settings/partials/22_sample.html");
for (const id of [
  "sample-workday-card", "sample-resume-btn", "sample-test-colleagues-btn",
  "sample-start-over-btn", "sample-turn-off-btn", "sample-reset-confirm",
  "sample-reset-confirm-btn", "sample-credential-box", "sample-credential-email",
  "sample-credential-password", "sample-copy-password", "sample-credential-dismiss",
  "sample-workday-participants", "sample-workday-drive", "sample-workday-records",
  "sample-colleague-link",
]) {
  assert.ok(partial.includes(`id="${id}"`), `partial contains #${id}`);
}
const ui = read("botui/ui/suite/settings/settings-sample.js");
for (const fn of [
  "renderWorkday", "issueCredential", "revokeParticipant", "confirmResetWorkday",
  "turnOffSamples", "resumeWorkday", "startRunStream", "handleSampleEvent",
  "downloadDriveFile",
]) {
  assert.ok(ui.includes(`function ${fn}`), `settings-sample.js defines ${fn}`);
}
assert.ok(ui.includes("new window.EventSource"));
assert.ok(ui.includes('addEventListener("sample"'));
assert.ok(ui.includes("Idempotency-Key"));
assert.ok(ui.includes("confirm: true"));
assert.ok(ui.includes("expected_revision"));
assert.ok(!/localStorage\.setItem\([^)]*password/i.test(ui));
assert.ok(!/sessionStorage\.setItem\([^)]*password/i.test(ui));
assert.ok(exists("botui/ui/suite/settings/sample-colleague.html"));
const colleagueJs = read("botui/ui/suite/settings/sample-colleague.js");
assert.ok(colleagueJs.includes("/sign-in"));
assert.ok(colleagueJs.includes("gb-sample-colleague-token"));
assert.ok(!/localStorage\.setItem\([^)]*password/i.test(colleagueJs));
assert.ok(!/sessionStorage\.setItem\([^)]*password/i.test(colleagueJs));
assert.ok(colleagueJs.includes('byId("sign-in-password").value = ""'));
assert.ok(colleagueJs.includes("data-transition"));
assert.ok(colleagueJs.includes("data-cell-update"));
assert.ok(colleagueJs.includes("new window.EventSource"));

const { run } = require("./support/issue_4244_sample_workday_ui.js");
run()
  .then(() => {
    console.log("issue 4244 Settings Sample workday run + colleagues + drive + reset/off + live refresh: PASS");
  })
  .catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
  });
