#!/usr/bin/env bash
# #4721 Q05 — process-level Docs rollback exercise (staging-like, NOT deployed
# staging). Drives the real botdocs Axum router in a test-only process harness
# with persistent on-disk storage and a disposable PostgreSQL database.
#
# Phases:
#   start-enabled       boot with the Rust writer enabled, import a DOCX via
#                       HTTP, classify it, run one allowed story patch, stop.
#   start-rollback      reboot the same state with GB_OFFICE_RELEASE_ROLLBACK=1
#                       and prove the story patch is refused with zero writes.
#   verify-cold-reopen  stop the rollback process, verify byte-identical package
#                       retention, reboot a fresh process and verify cold load
#                       + export.
#
# This script never claims live staging evidence by itself; the workflow
# artifact is the evidence and names the exact tested build SHA.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work_dir="${Q05_WORK_DIR:-${RUNNER_TEMP:-/tmp}/q05-rollback}"
evidence_dir="${Q05_EVIDENCE_DIR:-$work_dir/evidence}"
storage_dir="${Q05_STORAGE_DIR:-$work_dir/storage}"
bucket="${Q05_BUCKET:-q05-tenant}"
owner="${Q05_OWNER:-q05-owner}"
port="${Q05_PORT:-18085}"
base_url="${Q05_BASE_URL:-http://127.0.0.1:$port}"
harness_bin="${Q05_HARNESS_BIN:-$repo_root/target/debug/examples/q05_rollback_stage}"
fixture="${Q05_FIXTURE:-$repo_root/botserver/crates/botdocs/tests/fixtures/q05_rollback_story.docx}"
build_sha="${Q05_BUILD_SHA:-$(git -C "$repo_root" rev-parse HEAD 2>/dev/null || echo unknown)}"
owner_key="$(printf '%s' "$owner" | tr '[:upper:]' '[:lower:]')"

log() { printf '%s\n' "$*"; }
fail() { printf 'Q05 ERROR: %s\n' "$*" >&2; exit 1; }

snapshot_storage() {
  local out="$1"
  (
    cd "$storage_dir"
    find . -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum
  ) > "$out"
}

file_sha256() {
  sha256sum "$1" | awk '{print $1}'
}

stop_server() {
  local phase="$1"
  local pid_file="$work_dir/$phase.pid"
  if [[ -f "$pid_file" ]]; then
    local pid
    pid="$(cat "$pid_file")"
    if [[ "$pid" =~ ^[0-9]+$ ]] && kill -0 "$pid" 2>/dev/null; then
      kill -TERM "$pid" 2>/dev/null || true
      for _ in $(seq 1 40); do
        kill -0 "$pid" 2>/dev/null || break
        sleep 0.25
      done
      kill -KILL "$pid" 2>/dev/null || true
    fi
    rm -f "$pid_file"
  fi
}

start_server() {
  local phase="$1"
  local rollback="$2"
  [[ -n "${DATABASE_URL:-}" ]] || fail "DATABASE_URL is required"
  [[ -x "$harness_bin" ]] || fail "harness binary is not executable: $harness_bin"
  stop_server "$phase"
  mkdir -p "$storage_dir" "$work_dir" "$evidence_dir/snapshots"
  local log_file="$evidence_dir/$phase.log"
  : > "$log_file"
  env \
    Q05_HARNESS_ACK=1 \
    Q05_STORAGE_DIR="$storage_dir" \
    Q05_BUCKET="$bucket" \
    Q05_BIND="127.0.0.1:$port" \
    Q05_BUILD_SHA="$build_sha" \
    Q05_FIXTURE="$fixture" \
    DATABASE_URL="$DATABASE_URL" \
    GB_OFFICE_RELEASE_DOCS_SAVE=true \
    GB_OFFICE_RELEASE_DOCS_SAVE_TEST_TENANTS=1 \
    GB_OFFICE_RELEASE_OPT_IN_TENANTS="$bucket" \
    GB_OFFICE_RELEASE_ROLLBACK="$rollback" \
    nohup "$harness_bin" > "$log_file" 2>&1 &
  local pid=$!
  printf '%s\n' "$pid" > "$work_dir/$phase.pid"
  for _ in $(seq 1 90); do
    if ! kill -0 "$pid" 2>/dev/null; then
      tail -120 "$log_file" >&2 || true
      fail "harness exited during $phase startup"
    fi
    if curl -fsS --max-time 2 "$base_url/__q05/health" >/dev/null 2>&1; then
      log "started $phase harness pid=$pid"
      return 0
    fi
    sleep 1
  done
  tail -120 "$log_file" >&2 || true
  fail "timed out waiting for $phase harness at $base_url"
}

start_enabled() {
  [[ -f "$fixture" ]] || fail "fixture missing: $fixture"
  mkdir -p "$work_dir" "$storage_dir" "$evidence_dir/snapshots"
  {
    echo "tested_build_sha=$build_sha"
    echo "workflow_ref=${GITHUB_REF:-local}"
    echo "workflow_run_id=${GITHUB_RUN_ID:-local}"
    echo "harness_binary=$harness_bin"
    echo "harness_sha256=$(file_sha256 "$harness_bin")"
    echo "fixture=$fixture"
    echo "fixture_sha256=$(file_sha256 "$fixture")"
    echo "storage_dir=$storage_dir"
    echo "bucket=$bucket"
    echo "owner=$owner"
    echo "kind=process-level botdocs router harness with on-disk Drive and Postgres lookups (not deployed staging)"
  } > "$evidence_dir/build-info.txt"

  start_server enabled 0

  local import_file="$evidence_dir/01-import.json"
  local status
  status="$(curl -sS --max-time 90 -o "$import_file" -w '%{http_code}' \
    -H "x-q05-owner: $owner" \
    -F "file=@${fixture};filename=q05_rollback_story.docx;type=application/vnd.openxmlformats-officedocument.wordprocessingml.document" \
    "$base_url/api/docs/import")"
  [[ "$status" == 200 ]] || { cat "$import_file" >&2; fail "import returned HTTP $status"; }
  jq -e '.id | type == "string" and length > 0' "$import_file" >/dev/null || fail "import response has no id"
  jq -e '.content | (contains("Repeated") and contains("Second"))' "$import_file" >/dev/null \
    || { cat "$import_file" >&2; fail "imported HTML does not contain the fixture paragraphs"; }
  local doc_id
  doc_id="$(jq -r '.id' "$import_file")"
  printf '%s\n' "$doc_id" > "$work_dir/doc-id"

  local classification_payload
  classification_payload="$(jq -n --arg id "$doc_id" '{id:$id,classification:{level:"internal",label:"Internal"}}')"
  status="$(curl -sS --max-time 30 -o "$evidence_dir/02-classification.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" -H 'content-type: application/json' \
    --data "$classification_payload" "$base_url/api/docs/classification")"
  [[ "$status" == 200 ]] || { cat "$evidence_dir/02-classification.json" >&2; fail "classification returned HTTP $status"; }
  jq -e '.ok == true' "$evidence_dir/02-classification.json" >/dev/null || fail "classification was not accepted"

  status="$(curl -sS --max-time 30 -o "$evidence_dir/03-load-before-enabled-patch.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" "$base_url/api/docs/load?id=$doc_id")"
  [[ "$status" == 200 ]] || { cat "$evidence_dir/03-load-before-enabled-patch.json" >&2; fail "initial load returned HTTP $status"; }

  local enabled_request="$evidence_dir/04-enabled-patch-request.json"
  jq -n --arg id "$doc_id" \
    '{id:$id,part:"word/document.xml",para_id:"BODY_B",text:"Enabled writer baseline"}' \
    > "$enabled_request"
  status="$(curl -sS --max-time 60 -o "$evidence_dir/04-enabled-patch-response.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" -H 'content-type: application/json' \
    --data-binary "@$enabled_request" "$base_url/api/docs/docx/story-patch")"
  [[ "$status" == 200 ]] || { cat "$evidence_dir/04-enabled-patch-response.json" >&2; fail "enabled story patch returned HTTP $status"; }
  jq -e --arg id "$doc_id" \
    '.id == $id and .changed == true and .version > .previous_version and .para_id == "BODY_B"' \
    "$evidence_dir/04-enabled-patch-response.json" >/dev/null \
    || { cat "$evidence_dir/04-enabled-patch-response.json" >&2; fail "enabled story patch response mismatch"; }

  status="$(curl -sS --max-time 30 -o "$evidence_dir/04-loaded-after-enabled-patch.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" "$base_url/api/docs/load?id=$doc_id")"
  [[ "$status" == 200 ]] || fail "load after enabled patch returned HTTP $status"
  jq -e '.content | (contains("Enabled writer baseline") and (contains("Second") | not))' \
    "$evidence_dir/04-loaded-after-enabled-patch.json" >/dev/null \
    || { cat "$evidence_dir/04-loaded-after-enabled-patch.json" >&2; fail "enabled patch did not reach the stored HTML"; }

  stop_server enabled

  local docs_dir="$storage_dir/$bucket/users/$owner_key/docs"
  local package_file="$docs_dir/$doc_id.docx"
  local fingerprint_file="$docs_dir/$doc_id.docx.source.json"
  [[ -f "$package_file" ]] || fail "stored DOCX package missing after enabled patch: $package_file"
  [[ -f "$fingerprint_file" ]] || fail "stored package fingerprint missing: $fingerprint_file"
  printf '%s\n' "$package_file" > "$work_dir/package.path"
  file_sha256 "$package_file" > "$work_dir/package.sha256"
  file_sha256 "$fingerprint_file" > "$work_dir/fingerprint.sha256"
  cp "$package_file" "$evidence_dir/04-pre-rollback-package.docx"
  snapshot_storage "$evidence_dir/snapshots/pre-rollback.sha256"
  log "enabled writer phase complete; doc_id=$doc_id package_sha=$(cat "$work_dir/package.sha256")"
}

start_rollback() {
  [[ -f "$work_dir/doc-id" ]] || fail "run start-enabled first (missing doc id)"
  local doc_id
  doc_id="$(cat "$work_dir/doc-id")"
  start_server rollback 1
  snapshot_storage "$evidence_dir/snapshots/rollback-before.sha256"

  local request="$evidence_dir/05-rollback-refusal-request.json"
  jq -n --arg id "$doc_id" \
    '{id:$id,part:"word/document.xml",para_id:"BODY_B",text:"Must not land under rollback"}' \
    > "$request"
  local status
  status="$(curl -sS --max-time 60 -o "$evidence_dir/05-rollback-refusal.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" -H 'content-type: application/json' \
    --data-binary "@$request" "$base_url/api/docs/docx/story-patch")"
  [[ "$status" == 409 ]] || { cat "$evidence_dir/05-rollback-refusal.json" >&2; fail "rollback story patch returned HTTP $status, expected 409"; }
  jq -e \
    '.code == "office_release_rollback_active" and .fallback_allowed == false and .legacy_route_available == true and .legacy_route == "/api/docs/save" and .rollback_active == true' \
    "$evidence_dir/05-rollback-refusal.json" >/dev/null \
    || { cat "$evidence_dir/05-rollback-refusal.json" >&2; fail "rollback refusal contract mismatch"; }

  snapshot_storage "$evidence_dir/snapshots/rollback-after-refusal.sha256"
  if ! cmp -s "$evidence_dir/snapshots/rollback-before.sha256" "$evidence_dir/snapshots/rollback-after-refusal.sha256"; then
    diff -u "$evidence_dir/snapshots/rollback-before.sha256" "$evidence_dir/snapshots/rollback-after-refusal.sha256" >&2 || true
    fail "rollback refusal wrote storage objects"
  fi
  {
    echo "PASS: POST /api/docs/docx/story-patch returned 409 office_release_rollback_active"
    echo "PASS: fallback_allowed=false legacy_route_available=true legacy_route=/api/docs/save"
    echo "PASS: every storage object remained byte-identical across the refused request"
  } > "$evidence_dir/05-no-write.txt"
  log "rollback refusal phase complete; process left running for the Node client test"
}

verify_cold_reopen() {
  [[ -f "$work_dir/doc-id" ]] || fail "run start-enabled first (missing doc id)"
  [[ -f "$work_dir/package.path" ]] || fail "missing package path metadata"
  local doc_id package_file expected_package_hash expected_fingerprint_hash
  doc_id="$(cat "$work_dir/doc-id")"
  package_file="$(cat "$work_dir/package.path")"
  expected_package_hash="$(cat "$work_dir/package.sha256")"
  expected_fingerprint_hash="$(cat "$work_dir/fingerprint.sha256")"

  stop_server rollback
  local actual_package_hash
  actual_package_hash="$(file_sha256 "$package_file")"
  [[ "$actual_package_hash" == "$expected_package_hash" ]] \
    || fail "stored DOCX package changed: $actual_package_hash != $expected_package_hash"
  local fingerprint_file="$storage_dir/$bucket/users/$owner_key/docs/$doc_id.docx.source.json"
  local actual_fingerprint_hash
  actual_fingerprint_hash="$(file_sha256 "$fingerprint_file")"
  [[ "$actual_fingerprint_hash" == "$expected_fingerprint_hash" ]] \
    || fail "stored package fingerprint changed: $actual_fingerprint_hash != $expected_fingerprint_hash"

  [[ -f "$evidence_dir/node-result.json" ]] \
    || fail "old-client draft recovery evidence missing; run the Node recovery step first"
  jq -e '.status == "PASS" and (.failures | type == "array" and length == 0)' \
    "$evidence_dir/node-result.json" >/dev/null \
    || fail "old-client draft recovery did not pass"

  start_server cold 1
  local status
  status="$(curl -sS --max-time 30 -o "$evidence_dir/07-cold-load.json" -w '%{http_code}' \
    -H "x-q05-owner: $owner" "$base_url/api/docs/load?id=$doc_id")"
  [[ "$status" == 200 ]] || { cat "$evidence_dir/07-cold-load.json" >&2; fail "cold load returned HTTP $status"; }
  local expected_body
  expected_body="$(jq -r '.restored_body' "$evidence_dir/node-result.json")"
  jq -e --arg body "$expected_body" '.content == $body' "$evidence_dir/07-cold-load.json" >/dev/null \
    || { cat "$evidence_dir/07-cold-load.json" >&2; fail "cold load did not match the old-client restored body"; }

  status="$(curl -sS --max-time 60 -D "$evidence_dir/08-cold-export.headers" \
    -o "$evidence_dir/08-cold-export.docx" -w '%{http_code}' \
    -H "x-q05-owner: $owner" "$base_url/api/docs/export/docx?id=$doc_id")"
  [[ "$status" == 200 ]] || fail "cold DOCX export returned HTTP $status"
  [[ -s "$evidence_dir/08-cold-export.docx" ]] || fail "cold DOCX export is empty"
  grep -iq '^x-gb-docx-fidelity:' "$evidence_dir/08-cold-export.headers" \
    || fail "cold DOCX export did not report its fidelity header"

  local cold_package_hash cold_fingerprint_hash
  cold_package_hash="$(file_sha256 "$package_file")"
  [[ "$cold_package_hash" == "$expected_package_hash" ]] \
    || fail "cold export/load changed the stored DOCX package"
  cold_fingerprint_hash="$(file_sha256 "$fingerprint_file")"
  [[ "$cold_fingerprint_hash" == "$expected_fingerprint_hash" ]] \
    || fail "cold export/load changed the stored package fingerprint"
  snapshot_storage "$evidence_dir/snapshots/post-cold-reopen.sha256"
  stop_server cold

  local harness_sha fixture_sha node_status
  harness_sha="$(file_sha256 "$harness_bin")"
  fixture_sha="$(file_sha256 "$fixture")"
  node_status="$(jq -r '.status // "unknown"' "$evidence_dir/node-result.json")"

  jq -n \
    --arg build_sha "$build_sha" \
    --arg harness_sha "$harness_sha" \
    --arg fixture_sha "$fixture_sha" \
    --arg doc_id "$doc_id" \
    --arg package_before "$expected_package_hash" \
    --arg package_after "$cold_package_hash" \
    --arg fingerprint_before "$expected_fingerprint_hash" \
    --arg fingerprint_after "$cold_fingerprint_hash" \
    --arg node_status "$node_status" \
    '{
      issue: 4721,
      task: "Q05",
      kind: "process-level botdocs rollback exercise (staging-like harness, NOT deployed staging)",
      status: "PASS",
      tested_build_sha: $build_sha,
      harness_sha256: $harness_sha,
      fixture_sha256: $fixture_sha,
      doc_id: $doc_id,
      enabled_writer_story_patch: "PASS (200 changed=true before rollback)",
      rollback_story_patch_refusal: "PASS (409 office_release_rollback_active, no storage writes)",
      old_client_browser_draft_recovery: $node_status,
      cold_reopen: "PASS (fresh process loaded restored old-client body and exported DOCX)",
      package_sha256_before_rollback: $package_before,
      package_sha256_after_cold_reopen: $package_after,
      package_byte_identical: ($package_before == $package_after),
      fingerprint_sha256_before: $fingerprint_before,
      fingerprint_sha256_after: $fingerprint_after,
      limitations: [
        "Not a deployed staging or full botserver distribution run: the harness boots only the actual botdocs Axum route table in an example process with loopback test-header identity, on-disk Drive stand-in and a PostgreSQL pool for the drive_public_links/resource_permissions lookups.",
        "Storage is a local filesystem stand-in implementing DriveRepository, not OtterIO/S3; the imported fixture is a synthetic two-paragraph DOCX, not tenant data.",
        "No real browser or visual DOM UAT ran; the Node test loads the shipped GBOfflineDraft and Docs save modules in a vm sandbox and talks to the real harness over HTTP.",
        "The loopback test-only harness registers a fixture-scoped malware scanner stub that returns Clean only for the exact bundled synthetic DOCX bytes; it is not a real malware scan. Production botserver boot still registers ClamAV fail-closed.",
        "Only the Docs save/story-patch capability was exercised at runtime; Sheets, Slides, Project and native MPP writing remain contract-only/disabled.",
        "The Docs UI does not yet call /api/docs/docx/story-patch directly; the new-client refusal is a real HTTP story-patch request whose rejected edit is stored via GBOfflineDraft, then recovered by the old-client /api/docs/save path.",
        "office_release_gates.json keeps status contract-only, live_proof not-run and tested_build null until a real staging run supplies evidence; this scheduled CI artifact names its own tested build SHA."
      ]
    }' > "$evidence_dir/evidence.json"

  {
    echo "# Q05 (#4721) process-level rollback exercise"
    echo
    echo "- Result: **PASS** (scheduled/dispatch CI artifact; not deployed staging)"
    echo "- Tested build SHA: \`$build_sha\`"
    echo "- Harness binary SHA-256: \`$harness_sha\`"
    echo "- Fixture SHA-256: \`$fixture_sha\`"
    echo "- Document id: \`$doc_id\`"
    echo "- Stored package SHA-256 before rollback: \`$expected_package_hash\`"
    echo "- Stored package SHA-256 after cold reopen: \`$cold_package_hash\`"
    echo "- Package byte-identical: $([[ "$expected_package_hash" == "$cold_package_hash" ]] && echo yes || echo no)"
    echo
    echo "## Observed phases"
    echo "1. Enabled writer: imported DOCX via HTTP, classified it, story patch succeeded (200, changed=true)."
    echo "2. Restarted process with \`GB_OFFICE_RELEASE_ROLLBACK=1\`: story patch returned 409 \`office_release_rollback_active\`, \`fallback_allowed=false\`, \`legacy_route_available=true\`; storage snapshot unchanged."
    echo "3. Node client recovery (real rollback 409): \`$node_status\`; old-client \`/api/docs/save\` restored the browser-local draft while the stored package stayed byte-identical."
    echo "4. Cold reopen in a fresh process: loaded the restored body and exported DOCX (200, fidelity header present) with the stored package still byte-identical."
    echo
    echo "## Honest limitations"
    echo "- Not deployed staging or full botserver: only the real \`botdocs\` router in a test-only example process, loopback header identity, local-disk \`DriveRepository\`, and PostgreSQL tables for public-link revocation/permission checks."
    echo "- No OtterIO/S3, no real tenant data, no real browser/DOM UAT; the Node test drives shipped draft/save modules in a vm sandbox against real HTTP."
    echo "- The loopback test-only harness registers a fixture-scoped malware scanner stub that returns Clean only for the exact bundled synthetic DOCX bytes; it is not a real malware scan. Production botserver boot still registers ClamAV fail-closed."
    echo "- Only Docs save/story-patch was exercised; Sheets, Slides, Project and native MPP stay contract-only/disabled."
    echo "- The Docs UI does not yet call \`/api/docs/docx/story-patch\`; refusal recovery is a direct HTTP request stored through \`GBOfflineDraft\`, then restored through legacy \`/api/docs/save\`."
    echo "- \`office_release_gates.json\` remains \`contract-only\` / \`live_proof: not-run\` / \`tested_build: null\` because this is a CI harness artifact, not a deployed staging run."
  } > "$evidence_dir/evidence.md"

  log "cold reopen phase complete; evidence written to $evidence_dir"
}

stop_all() {
  stop_server enabled
  stop_server rollback
  stop_server cold
}

case "${1:-}" in
  start-enabled) start_enabled ;;
  start-rollback) start_rollback ;;
  verify-cold-reopen) verify_cold_reopen ;;
  stop-all) stop_all ;;
  *)
    echo "usage: $0 {start-enabled|start-rollback|verify-cold-reopen|stop-all}" >&2
    exit 2
    ;;
esac
