"""Static contract data for the #2996/#3060 two-user day-by-day live UAT prep.

Offline-only: this module never opens sockets, browsers, credentials or a
server. It defines the Alice/Bob profile-isolation contract, the deterministic
days 1-7 plan for Chat/Drive/Goals/Mail/Calendar/Meet, and the PASS/FAIL/GAP
evidence schema. Live browser actions remain the responsibility of a separate
Python-over-CDP driver on an authorized local stack.
"""
from __future__ import annotations

import json
import re

SCHEMA = "gb.uat.two-user-days-live.plan.v1"
DRY_RUN_SCHEMA = "gb.uat.two-user-days-live.dry-run.v1"
EVIDENCE_SCHEMA = "gb.uat.two-user-days-live.evidence.v1"
ISOLATION_SCHEMA = "gb.uat.two-user-days-live.isolation.v1"
ISSUE = 2996
RELATED_ISSUES = (3060,)
BRANCH_CONTEXT = "integrate-mpp"
VERDICTS = ("PASS", "FAIL", "GAP")
EVIDENCE_KINDS = ("screenshot", "state", "dom", "console", "network", "cleanup")
EVIDENCE_PREFIXES = ("~/.cache/vibe/opencode/", "~/.cache/vibe/tmp/")
APPS = ("chat", "drive", "goals", "mail", "calendar", "meet")
IDENTITIES = ("alice", "bob")
REFERENCE_FIXTURE = "scripts/tests/fixtures/issue_2996_two_user_uat.json"
SECRET_KEY_PARTS = (
    "password", "passwd", "token", "secret", "cookie", "cookies",
    "authorization", "api_key", "apikey", "credential", "private_key",
)
ALLOWED_ENVS = ("development", "local", "test")
ALLOWED_BASE_HOSTS = ("localhost", "127.0.0.1", "::1")
FORBIDDEN_AUTOMATION = ("playwright", "puppeteer", "selenium")

PROFILE_ISOLATION = {
    "required": True,
    "identities": ["alice", "bob"],
    "one_browser_process_per_identity": True,
    "one_authenticated_page_per_process": True,
    "separate_chromium_user_data_dirs": True,
    "separate_loopback_cdp_ports": True,
    "loopback_cdp_only": True,
    "shared_profile_forbidden": True,
    "shared_cookies_or_storage_forbidden": True,
    "reuse_shared_rodriguez_pool_default_context_forbidden": True,
    "forbidden_contexts": [
        "rodriguez pool default browser context",
        "shared Chromium default context",
        "lp_session_cookies.json shared across lanes",
        "production rodriguez/eric session reuse",
        "shared cookie jar or localStorage between alice and bob",
    ],
    "cookie_files": {
        "required": True,
        "owner_only_mode": "0600",
        "directory_mode": "0700",
        "location_pattern": "~/.cache/vibe/tmp/gb-uat-<run>/<identity>/cookies.json",
        "distinct_per_identity": True,
        "never_shared_between_identities": True,
        "never_in_repo_or_output": True,
        "mode_verified_before_and_after_login": True,
        "regular_non_symlink_file": True,
    },
    "profile_dirs": {
        "pattern": "~/.cache/vibe/tmp/gb-uat-<run>/<identity>/profile",
        "distinct_per_identity": True,
        "never_repo": True,
        "disposable_after_run": True,
    },
    "ports": {
        "scripts_local_uat_defaults": {"alice": 9222, "bob": 9224},
        "dynamic_assignment_allowed_but_must_be_distinct": True,
        "evidence_records_actual_distinct_loopback_ports": True,
    },
    "local_stack": {
        "botserver_env_allowed": list(ALLOWED_ENVS),
        "base_url": "http://localhost:3000",
        "production_forbidden": True,
        "production_api_or_login_forbidden": True,
        "allowed_base_hosts": list(ALLOWED_BASE_HOSTS),
    },
    "secret_policy": {
        "never_emit": [
            "passwords", "session values", "authorization headers", "vault tokens",
            "private keys", "production endpoints", "peer session data",
        ],
        "cookie_values_never_read_into_plan_or_evidence": True,
        "owner_only_cookie_files_stay_outside_repo": True,
        "evidence_contains_paths_and_modes_only": True,
    },
    "preflight_checks": [
        "assert BOTSERVER_ENV is development, local or test",
        "assert base_url is loopback localhost on the local stack, never production",
        "assert alice and bob use distinct Chromium processes, user-data-dirs and loopback CDP ports",
        "assert neither profile reuses the shared rodriguez pool default context or lp_session_cookies.json",
        "assert each cookie file is a regular non-symlink file under the private run dir with mode 0600 in a 0700 dir",
        "assert neither cookie file is inside the repository or copied into plan/evidence output",
        "assert /api/auth returns two distinct ids in the same fixture-keyed uat-<hash> workspace",
    ],
    "abort_if": [
        "alice and bob resolve to the same identity, profile directory, cookie file or CDP port",
        "a profile reuses the shared rodriguez pool default context or a shared production session",
        "a production URL, remote API or login origin would be contacted",
        "any password, session value, authorization header or cookie content would be written to output",
        "the local stack is not running or either identity cannot load its workspace",
    ],
}

PROFILES = {
    "alice": {
        "id": "alice", "role": "user1", "local_fixture": "alice",
        "browser": "chromium", "driver": "python-cdp",
        "profile_dir_pattern": "~/.cache/vibe/tmp/gb-uat-<run>/alice/profile",
        "cookie_file_pattern": "~/.cache/vibe/tmp/gb-uat-<run>/alice/cookies.json",
        "default_loopback_port": 9222,
        "required_checks": [
            "distinct profile dir, cookie file and loopback CDP port from bob",
            "cookie file owner-only mode 0600 under private run dir 0700",
            "signed-in identity differs from bob in the same uat-<hash> workspace",
            "shared rodriguez pool default context rejected",
        ],
    },
    "bob": {
        "id": "bob", "role": "user2", "local_fixture": "bob",
        "browser": "chromium", "driver": "python-cdp",
        "profile_dir_pattern": "~/.cache/vibe/tmp/gb-uat-<run>/bob/profile",
        "cookie_file_pattern": "~/.cache/vibe/tmp/gb-uat-<run>/bob/cookies.json",
        "default_loopback_port": 9224,
        "required_checks": [
            "distinct profile dir, cookie file and loopback CDP port from alice",
            "cookie file owner-only mode 0600 under private run dir 0700",
            "signed-in identity differs from alice in the same uat-<hash> workspace",
            "shared rodriguez pool default context rejected",
        ],
    },
}

BROWSER_CONTRACT = {
    "driver": "python-cdp",
    "browser": "chromium",
    "forbidden_automation": list(FORBIDDEN_AUTOMATION),
    "one_action_per_script": True,
    "direct_fragments_forbidden": True,
    "raw_application_websocket_forbidden": True,
    "loopback_cdp_only": True,
    "two_isolated_profiles": True,
    "tab_pool_limit": 4,
    "recycle_finished_tabs": True,
    "shared_browser_process_between_identities_forbidden": True,
    "screenshot_dir": "~/.cache/vibe/opencode/",
    "step_contract": "one short Python CDP script per action; print compact state; stop; reuse only this run's page",
}

# Each tuple is (section, key); section "mail_namespace" uses key None.
DAY_SPECS = [
    {
        "day": 1, "app": "chat", "title": "Day 1 — Accounts & Chat", "route": "/chat",
        "issue_links": ["#2996"],
        "criteria": [
            ("chat.identity.distinct_profiles", "Alice and Bob sign in from separate local Chromium profiles and loopback CDP ports; /api/auth returns distinct ids in the same fixture-keyed uat-<hash> workspace and neither session exposes the peer's stored state."),
            ("chat.greeting.suggestions", "Both identities see the greeting and start suggestions from the sample prompt without sharing conversation state."),
            ("chat.turn.normal", "Each identity completes a normal message turn and renders the assistant response in its own conversation without console or network errors."),
            ("chat.tool_exec.type6", "Invoking a suggestion produces a TOOL_EXEC message rendered with type 6/tool state for the invoking identity only."),
            ("chat.history.multiturn", "A multi-turn conversation keeps ordered history after reload for each identity."),
            ("chat.isolation.own_sessions", "Alice and Bob list and reopen only their own chat sessions/history; the peer session is absent and the existing 4008 mismatch guard is cited without driving raw application websockets."),
        ],
        "steps": [
            ("both", "setup", "open /chat inside the desktop shell in each isolated profile", "distinct signed-in identity JSON for alice and bob"),
            ("both", "action", "send greeting and a normal turn, then invoke a suggestion", "response renders and TOOL_EXEC type 6 appears for the invoking identity"),
            ("both", "action", "reload and reopen the conversation from own session history", "ordered multi-turn history persists for each identity"),
            ("both", "observe", "capture session listing and screenshots for alice and bob", "peer session absent and no cross-user content"),
        ],
        "cleanup": [
            ("chat.cleanup.session_artifacts", "Record or remove run-created chat sessions/messages through supported identity-scoped routes; confirm the peer identity cannot list them; never use raw database access."),
            ("chat.cleanup.close_tabs", "Close only this run's Alice/Bob chat tabs; do not stop launcher or browser processes belonging to other lanes."),
            ("chat.cleanup.secret_scan", "Scan emitted evidence for session values, secrets or peer session data and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/tests/issue_4344_chat_ws_legacy_account_offline.js",
            "botui/ui/suite/tests/issue_4554_chat_workshop_browser_plugin_offline.js",
            "botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js",
            "botui/ui/suite/tests/issue_4634_taskbar_mail_chat_search_offline.js",
        ],
        "rust_guards": ["cargo test -p botsampledata branch::tests", "botserver ws suggestions tests"],
        "vectors": [],
        "source_contracts": [
            ("botlib/src/message_types.rs", "pub const TOOL_EXEC: Self = Self(6);"),
            ("botui/ui/suite/chat/chat-suggestions.js", "message_type: 6"),
            ("botui/ui/suite/chat/chat-session.js", "/api/chat/history/sessions/"),
            ("botui/ui/suite/chat/chat-websocket_b.js", 'ws.close(4008, "Session mismatch")'),
            ("botserver/crates/botsampledata/src/branch/layers.rs", 'layer!("chat", ClientFixture, "", &[], "chat is user conversation")'),
            ("botserver/crates/botsampledata/src/drive.rs", "SAMPLE_PROMPT_MD"),
            ("botserver/src/core/bot/ws/suggestions.rs", "send_start_suggestions"),
        ],
    },
    {
        "day": 2, "app": "drive", "title": "Day 2 — Drive", "route": "/drive",
        "issue_links": ["#2996", "#3031", "#3033"],
        "criteria": [
            ("drive.nav.listing", "Both identities navigate Drive folders and see the expected branch fixture listing with HTTP 200."),
            ("drive.file.upload_download_preview", "Alice uploads a deterministic temporary file, downloads it byte-for-byte and opens preview; Bob does not see it before sharing."),
            ("drive.share.alice_to_bob", "Alice explicitly shares the file with Bob; Bob sees only the shared path and owner receives the expected share state."),
            ("drive.visibility.private_vs_shared", "Unshared private files stay invisible to the other identity; only a matching drive_shares row grants that bucket/path."),
            ("drive.issues.write_and_dropbox", "Closed #3031 write-permission and #3033 drop-box fixes are verified live: a read grant refuses writes and a permitted drop-box upload behaves as designed."),
            ("drive.lifecycle.move_rename_delete", "Move, rename and delete work for the owner and the removed item disappears from both listings."),
        ],
        "steps": [
            ("both", "setup", "open /drive and list the branch sample folder in both profiles", "both listings load with HTTP 200 and branch fixture rows"),
            ("alice", "action", "upload, download and preview a unique run file", "bytes match and preview opens"),
            ("both", "action", "share the file Alice to Bob, then attempt a Bob write with only read access", "Bob sees the shared path and the write is refused"),
            ("both", "action", "rename, move and delete the run file", "owner actions succeed and both listings reflect removal"),
            ("both", "observe", "capture before/after listings, HTTP statuses and share state", "private and shared visibility match expectations"),
        ],
        "cleanup": [
            ("drive.cleanup.fixtures", "Delete the uploaded/renamed run file and revoke the share; record HTTP statuses and verify both identity listings no longer contain the fixture."),
            ("drive.cleanup.close_tabs", "Close only this run's Drive tabs and remove run download scratch; leave other lanes' browser processes untouched."),
            ("drive.cleanup.secret_scan", "Scan evidence for cookie values, secrets or production endpoints and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/drive/tests/issue_4663_archive_preview.test.js",
            "botui/ui/suite/drive/tests/issue_4663_compress_api.test.js",
            "botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js",
        ],
        "rust_guards": [
            "cargo test -p botsampledata branch::tests",
            "cargo test -p botdrive drive_handlers::read_scope_tests",
            "cargo test -p botdrive drive_handlers::share_guard",
            "cargo test -p botdrive drive_handlers::version_restore_tests",
            "cargo test -p botdrive drive_handlers::public_link_tests",
        ],
        "vectors": [
            ("row_ids", "office:docs-brief"), ("row_ids", "office:sheet-tracker"),
            ("row_ids", "office:slides-recap"), ("row_ids", "office:paper-note"),
            ("row_ids", "office:drive-share"), ("row_ids", "office:drive-star"),
        ],
        "source_contracts": [
            ("botserver/crates/botsampledata/src/branch/common/office.rs", '"drive-share"'),
            ("botserver/crates/botdrive/src/drive_handlers/read_scope_tests.rs", "fn stranger_without_a_grant_is_refused()"),
            ("botserver/crates/botdrive/src/drive_handlers/share_guard.rs", "pub fn caller_may_write_shared"),
            ("botserver/crates/botdrive/src/drive_handlers/transfer.rs", "#3033"),
        ],
    },
    {
        "day": 3, "app": "goals", "title": "Day 3 — Goals", "route": "/goals",
        "issue_links": ["#2996", "#3037"],
        "criteria": [
            ("goals.create_edit_complete", "Each identity creates and edits its own objective/key result and marks progress or completes it."),
            ("goals.progress_history", "Progress percentage and key-result history update for the owner and render after reload."),
            ("goals.list_filter", "List and status filters return the expected owner objectives for each identity."),
            ("goals.isolation.private_3037", "Closed #3037 private visibility is verified live: Alice's private objective, links, comments and activity are hidden from Bob in list, search, links and activity."),
            ("goals.ownership.distinct_ids", "Run-created objective and key-result IDs are distinct per owner and never leak across identities."),
        ],
        "steps": [
            ("both", "setup", "open /goals and list the branch sample objectives in both profiles", "expected branch fixtures load for both identities"),
            ("alice", "action", "create a private objective and key result, edit and update progress", "objective progress/history updates for Alice"),
            ("bob", "action", "create and complete a Bob objective, then list/filter/search for Alice's private objective", "Bob sees only permitted objectives and no Alice private row"),
            ("both", "observe", "capture objective IDs, per-user list JSON and negative link/activity checks", "no cross-user leakage and distinct IDs per owner"),
        ],
        "cleanup": [
            ("goals.cleanup.fixtures", "Delete run-created objectives, key results and check-ins; verify absent for both identities and record HTTP statuses."),
            ("goals.cleanup.close_tabs", "Close only this run's Goals tabs; leave shared browser processes belonging to other lanes untouched."),
            ("goals.cleanup.secret_scan", "Scan evidence for secrets, peer private data or production endpoints and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/tests/issue_4294_goals_chat_goal_offline.js",
            "botui/ui/suite/tests/issue_4299_goals_initiatives_ui_offline.js",
            "botui/ui/suite/goals/tests/issue_4297_growth_plan_review_retry_offline.js",
        ],
        "rust_guards": [
            "cargo test -p botsampledata branch::tests",
            "cargo test -p botsampledata goals_pack fixture_tests",
            "botanalytics goals visibility tests",
        ],
        "vectors": [
            ("row_ids", "goals:objective"), ("row_ids", "goals:key-result"),
        ],
        "source_contracts": [
            ("botserver/crates/botsampledata/src/branch/common/workplace.rs", "pub(super) fn seed_goals"),
            ("botserver/crates/botsampledata/src/branch/common/collab.rs", "GB-COLLAB-GOALS-001"),
            ("botserver/crates/botanalytics/src/goals/list_objectives.rs", "#3037"),
            ("botserver/crates/botanalytics/src/goals/activity_read.rs", "#3037"),
            ("botserver/crates/botanalytics/src/goals/activity_tests.rs", "fn a_private_objective_hides_its_feed_from_colleagues()"),
            ("botserver/crates/botanalytics/src/goals/links_tests.rs", "fn a_private_goal_is_never_offered_to_a_colleague()"),
        ],
    },
    {
        "day": 4, "app": "mail", "title": "Day 4 — Email / Mail", "route": "/mail",
        "issue_links": ["#2996"],
        "criteria": [
            ("mail.local_delivery.alice_bob", "Alice composes to Bob and Bob composes to Alice; local sends are recorded with an explicit no-external-send state and no SMTP/IMAP outbound delivery."),
            ("mail.thread.reply_forward", "Inbox read, reply and forward update the right local threads for each identity."),
            ("mail.attachments", "A deterministic local attachment downloads with matching bytes and stays account-scoped."),
            ("mail.folders_search", "Folders, labels and search are account-scoped and return only the signed-in identity's messages."),
            ("mail.isolation.accounts", "Per-user fixture IDs never overlap between Alice and Bob and the sample mailbox attaches only to sample-organization members."),
        ],
        "steps": [
            ("both", "setup", "open /mail and load each identity's own mailbox", "per-user fixture folders/messages load without peer rows"),
            ("alice", "action", "compose to Bob, attach the local fixture and send with local delivery state", "message is recorded locally with explicit no-external-send state"),
            ("bob", "action", "open inbox, reply, forward, move/label and search; Alice searches for Bob-only mail", "thread actions persist and search/folders stay account-scoped"),
            ("both", "observe", "capture message IDs/subjects, local delivery state and API statuses", "message IDs differ per mailbox and no peer mailbox leakage"),
        ],
        "cleanup": [
            ("mail.cleanup.fixtures", "Delete or clear run-created local messages, drafts and attachments; verify no outbound transport was used and peer mailbox is unchanged."),
            ("mail.cleanup.close_tabs", "Close only this run's Mail tabs; leave shared browser processes belonging to other lanes untouched."),
            ("mail.cleanup.secret_scan", "Scan evidence for secrets, session values or real addresses/endpoints and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/tests/issue_3680_mail_narrow_offline.js",
            "botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js",
            "botui/ui/suite/tests/issue_4634_taskbar_mail_chat_search_offline.js",
        ],
        "rust_guards": ["botsampledata email_fixture tests", "botemail crate tests"],
        "vectors": [
            ("mail_namespace", None), ("mail_users", "alice"), ("mail_users", "bob"),
            ("mail_ids", "alice:message:welcome"), ("mail_ids", "alice:message:invoice"),
            ("mail_ids", "alice:folder:Work"), ("mail_ids", "alice:label:Work"),
            ("mail_ids", "bob:message:welcome"), ("mail_ids", "bob:message:invoice"),
            ("mail_ids", "bob:folder:Work"), ("mail_ids", "bob:label:Work"),
        ],
        "source_contracts": [
            ("botserver/crates/botsampledata/src/email.rs", "JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1"),
            ("botserver/crates/botsampledata/src/email_fixture.rs", "fn fixture_ids_are_isolated_per_sample_user"),
            ("botserver/crates/botsampledata/src/branch/layers.rs", 'layer!("mail", Blocked, "", &[], "sample data never sends or queues mail")'),
        ],
    },
    {
        "day": 5, "app": "calendar", "title": "Day 5 — Calendar", "route": "/calendar",
        "issue_links": ["#2996"],
        "criteria": [
            ("calendar.event.create_invite", "Alice creates a timed event and invites Bob; the attendee row is stored for the invited identity."),
            ("calendar.rsvp.accept_decline", "Bob accepts/declines and the RSVP state is visible only on that event and attendee row."),
            ("calendar.edit_delete", "Alice edits and deletes the event; changes and removal appear in both calendars."),
            ("calendar.timezone.recurrence", "Timezone and recurrence options render and round-trip correctly for the created event."),
            ("calendar.isolation.private", "A private event not shared with Bob cannot be listed or edited by Bob."),
        ],
        "steps": [
            ("both", "setup", "open /calendar in both profiles", "both calendars load in the fixture workspace"),
            ("alice", "action", "create an event with recurrence/timezone and invite Bob; also create a separate private event", "event and attendee rows are created"),
            ("bob", "action", "accept or decline the invitation, inspect calendar and try to open the private event", "RSVP updates and private event is refused/hidden"),
            ("alice", "action", "edit and delete the shared event", "edit persists and deletion removes it from both calendars"),
            ("both", "observe", "capture event IDs, attendee RSVP rows and both calendar listings", "no cross-user private leakage"),
        ],
        "cleanup": [
            ("calendar.cleanup.fixtures", "Delete run-created events and cancel invitations; verify both calendars lack them and no orphan attendee rows remain."),
            ("calendar.cleanup.close_tabs", "Close only this run's Calendar tabs; leave shared browser processes belonging to other lanes untouched."),
            ("calendar.cleanup.secret_scan", "Scan evidence for secrets, real addresses/endpoints or peer private events and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/tests/issue_4656_contact_calendar_events_scope_offline.js",
            "botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js",
            "botui/ui/suite/tests/issue_3680_calendar_recurrence_timezone_offline.js",
        ],
        "rust_guards": ["cargo test -p botsampledata branch::tests", "cargo test -p botcalendar"],
        "vectors": [
            ("row_ids", "calendar:primary"), ("row_ids", "calendar:event-1"),
            ("row_ids", "calendar:resource-1"), ("row_ids", "calendar:attendee-1"),
        ],
        "source_contracts": [
            ("botserver/crates/botsampledata/src/branch/seed.rs", "fn seed_calendar"),
            ("botserver/crates/botcalendar/src/invitations.rs", "pub async fn rsvp_event"),
            ("botserver/crates/botcalendar/src/invitations.rs", "calendar_event_attendees"),
            ("botserver/crates/botcalendar/src/scope.rs", "pub(crate) async fn ensure_calendar_in_scope"),
        ],
    },
    {
        "day": 6, "app": "meet", "title": "Day 6 — Meet", "route": "/meet",
        "issue_links": ["#2996"],
        "criteria": [
            ("meet.room.create_join", "Alice creates a room and Bob joins the same room from the second isolated profile; no live call is claimed from offline fixtures."),
            ("meet.media.controls", "Mic and camera controls toggle state and release local media when leaving/ending; headless media limitations are recorded explicitly."),
            ("meet.participants.list", "The participant list shows two distinct identities in the same room with no duplicate self entry."),
            ("meet.chat.scope", "In-meeting chat messages render for participants in that room and stay scoped to the room/branch."),
            ("meet.end.session_cleanup", "Leaving/ending the session removes the participant and stops local media tracks."),
        ],
        "steps": [
            ("alice", "action", "open /meet, create a unique run room and capture room ID", "room opens with Alice as participant"),
            ("bob", "action", "open /meet from the second profile and join the same room", "participant list shows Alice and Bob with distinct identities"),
            ("both", "action", "toggle mic/camera, send in-meeting chat and then end the session", "controls reflect state, chat appears for both and ending removes membership"),
            ("both", "observe", "capture room/participant state, chat scope and media cleanup", "both-browser room evidence and no residual participant"),
        ],
        "cleanup": [
            ("meet.cleanup.fixtures", "Leave/end the run room, stop local media tracks and delete any run-created room; verify participant list is empty and retention state is recorded."),
            ("meet.cleanup.close_tabs", "Close only this run's Meet tabs; leave shared browser processes belonging to other lanes untouched."),
            ("meet.cleanup.secret_scan", "Scan evidence for secrets, TURN credentials or peer session data and require no matches."),
        ],
        "offline_suites": [
            "botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js",
        ],
        "rust_guards": ["cargo test -p botsampledata branch::tests", "cargo test -p botmeet"],
        "vectors": [
            ("row_ids", "meet:room"), ("row_ids", "meet:minutes"), ("row_ids", "meet:action"),
        ],
        "source_contracts": [
            ("botserver/crates/botsampledata/src/branch/common/platform.rs", "pub(super) fn seed_meet"),
            ("botserver/crates/botsampledata/src/branch/common/platform.rs", 'format!("SAMPLE-ROOM-{}", branch_suffix(branch))'),
            ("botserver/crates/botsampledata/src/branch/common/collab.rs", "GB-COLLAB-MEET-001"),
            ("botui/ui/suite/meet/modules/30_room.js", "window.joinRoom = async function"),
            ("botserver/crates/botmeet/src/conversation_search.rs", "fn every_search_is_scoped_to_the_room()"),
        ],
    },
    {
        "day": 7, "app": "regression", "title": "Day 7 — Regression sweep", "route": "/desktop.html",
        "issue_links": ["#2996", "#3031", "#3033", "#3037", "#3060"],
        "criteria": [
            ("regression.days1_6.rerun", "Every defect case from days 1-6 is re-run with both identities and each row records app, day, users, steps, expected, observed, PASS/FAIL and screenshot path."),
            ("regression.closed_3031_3033_3037", "Closed issues #3031, #3033 and #3037 are re-verified live in the two-browser sweep, not waived."),
            ("regression.docs_collab_2026_12_24", "Live Docs collaboration defects from the 2026-12-24 slice are re-verified and remaining defects stay open and documented."),
            ("regression.table.evidence_links", "A per-criterion PASS/FAIL table cites screenshot and API/session evidence for Alice and Bob plus issue links for remaining defects."),
        ],
        "steps": [
            ("both", "setup", "start from two fresh isolated Alice/Bob profiles after day-7 preflight passes", "distinct identities, loopback ports and owner-only session files verified"),
            ("both", "action", "re-run each day 1-6 defect case with both identities", "observed states match expected or produce a documented FAIL/GAP"),
            ("both", "action", "re-verify #3031, #3033, #3037 and the 2026-12-24 Docs collaboration defects", "each closed issue has fresh two-browser evidence or remains documented"),
            ("both", "observe", "publish the per-criterion PASS/FAIL table with evidence and issue links", "no unsupported PASS and every defect row has a screenshot/API reference"),
        ],
        "cleanup": [
            ("regression.cleanup.all_artifacts", "Re-run days 1-6 artifact cleanup and verify no created objects remain in either identity's listings with recorded HTTP statuses."),
            ("regression.cleanup.processes_profiles", "Recycle this run's tabs, remove only this run's disposable profiles/downloads and orphan helper processes; do not stop other lanes' browsers."),
            ("regression.cleanup.no_secrets_residual", "Validate final evidence has no secrets, no production or shared rodriguez context references, and no PASS/GAP claim without evidence."),
        ],
        "offline_suites": [
            "scripts/tests/issue_2996_two_user_readiness_offline.js",
            "scripts/tests/issue_2996_two_user_day_flows_offline.js",
            "scripts/tests/issue_2996_two_user_isolation_offline.js",
            "scripts/tests/issue_3060_office_collab_readiness_offline.js",
            "scripts/tests/test_uat_office_realtime_two_user.py",
        ],
        "rust_guards": [
            "cargo test -p botsampledata branch::tests",
            "cargo test -p botcalendar",
            "cargo test -p botmeet",
        ],
        "vectors": [
            ("row_ids", "office:drive-share"),
            ("row_ids", "goals:objective"),
            ("row_ids", "meet:room"),
        ],
        "source_contracts": [
            ("botserver/crates/botdrive/src/drive_handlers/share_guard.rs", "pub fn caller_may_write_shared"),
            ("botserver/crates/botdrive/src/drive_handlers/transfer.rs", "#3033"),
            ("botserver/crates/botanalytics/src/goals/list_objectives.rs", "#3037"),
            ("UAT.md", "re-verify live Docs collaboration defects from the 2026-12-24 slice"),
        ],
    },
]


def evidence_paths(day, criterion_id):
    key = criterion_id.split(".")[-1].replace("_", "-")
    base = "~/.cache/vibe/opencode/uat%d_day%d_%s" % (ISSUE, day, key)
    return {identity: base + "_" + identity + ".png" for identity in IDENTITIES}


def cleanup_path(day, check_id):
    key = check_id.split(".")[-1].replace("_", "-")
    return "~/.cache/vibe/opencode/uat%d_day%d_cleanup_%s.json" % (ISSUE, day, key)


def scenario_matrix():
    matrix = []
    for spec in DAY_SPECS:
        criteria = []
        for criterion_id, statement in spec["criteria"]:
            criteria.append({
                "criterion_id": criterion_id,
                "statement": statement,
                "observers": list(IDENTITIES),
                "evidence_paths": evidence_paths(spec["day"], criterion_id),
            })
        steps = []
        for index, (actor, phase, action, expected) in enumerate(spec["steps"], 1):
            steps.append({
                "id": "day%d.step%d" % (spec["day"], index),
                "day": spec["day"],
                "app": spec["app"],
                "route": spec["route"],
                "actor": actor,
                "phase": phase,
                "action": action,
                "expected": expected,
                "evidence_required": [
                    "state_json_alice", "state_json_bob",
                    "console_errors_alice", "console_errors_bob",
                ],
                "abort_if": [
                    "alice and bob resolve to the same identity, profile, session file or CDP port",
                    "a profile reuses the shared rodriguez pool default context or lp_session_cookies.json",
                    "the app is opened as a direct fragment or raw application websocket",
                    "a production endpoint, credential or session value would be written to output",
                    "a browser action needs a second action inside the same script",
                ],
            })
        cleanup = []
        for check_id, statement in spec["cleanup"]:
            cleanup.append({
                "check_id": check_id,
                "statement": statement,
                "actor": "both",
                "evidence_path": cleanup_path(spec["day"], check_id),
            })
        matrix.append({
            "day": spec["day"],
            "app": spec["app"],
            "title": spec["title"],
            "route": spec["route"],
            "issue_links": list(spec["issue_links"]),
            "fixture_ref": "issue_2996_two_user_uat.json",
            "criteria": criteria,
            "steps": steps,
            "cleanup_checks": cleanup,
            "offline": {
                "suites": list(spec["offline_suites"]),
                "rust_guards_ci_only": list(spec["rust_guards"]),
                "source_contracts": list(spec["source_contracts"]),
                "vector_refs": [list(ref) for ref in spec["vectors"]],
            },
        })
    return matrix


def evidence_schema():
    return {
        "schema": EVIDENCE_SCHEMA,
        "isolation_schema": ISOLATION_SCHEMA,
        "root_required": ["schema", "issue", "related_issues", "run", "days"],
        "run_required": [
            "driver", "commit", "base_url", "started_at", "botserver_env",
            "live_uat_claimed", "evidence_dir", "profile_isolation",
        ],
        "profile_isolation_required": {
            "flags_true": [
                "separate_chromium_profiles",
                "separate_loopback_cdp_ports",
                "shared_rodriguez_pool_default_context_rejected",
                "shared_session_storage_rejected",
                "owner_only_session_files",
                "session_files_under_private_run_dir",
                "session_files_absent_from_repo_and_output",
                "distinct_auth_identities",
            ],
            "profiles": ["alice", "bob"],
            "profile_fields": [
                "profile_dir", "cdp_port", "session_file",
                "session_file_mode", "auth_user_id", "workspace_slug",
            ],
            "session_file_mode": "0600",
            "negative_checks_true": [
                "no_shared_session_store",
                "no_rodriguez_pool_default_context",
                "no_production_session_reuse",
                "no_identity_cross_visibility",
            ],
            "distinct_fields": ["profile_dir", "cdp_port", "session_file", "auth_user_id"],
        },
        "day_required": ["day", "app", "title", "criteria", "cleanup"],
        "criterion_required": ["criterion_id", "verdict", "observed", "evidence", "issue_links", "blocker"],
        "cleanup_required": ["checks"],
        "cleanup_check_required": ["check_id", "verdict", "observed", "evidence", "blocker"],
        "verdicts": list(VERDICTS),
        "evidence_kinds": list(EVIDENCE_KINDS),
        "evidence_path_prefixes": list(EVIDENCE_PREFIXES),
        "verdict_policy": {
            "PASS": "every observer (alice and bob) has a non-empty observation and at least one screenshot/state evidence item under an approved cache directory.",
            "FAIL": "at least one observer has an observation and the criterion has evidence describing the observed failure; issue links are recorded for defects.",
            "GAP": "no verdict can be claimed; blocker must name the unavailable stack/profile/feature/criterion; issue stays open.",
            "cleanup": "every day cleanup check needs PASS/FAIL/GAP; PASS requires observation and cleanup/state/network evidence; cleanup FAIL makes the day FAIL.",
            "day_rollup": "FAIL if any criterion or cleanup check FAIL; else GAP if any GAP; else PASS when all criteria and cleanup checks PASS.",
            "overall_rollup": "FAIL if any day FAIL; else GAP if any day GAP; else PASS when all seven days PASS.",
        },
    }


def canonical_json(value):
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=True) + "\n"


def find_secret_leaks(text):
    patterns = [
        r"(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?![\w.])",
        r"(?i)(?:password|passwd|token|secret|api[_-]?key|cookie|authorization)\s*[:=]\s*['\"]?[A-Za-z0-9_\-./+]{6,}",
        r"(?i)Bearer\s+[A-Za-z0-9._~+/-]{8,}",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
        r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}",
    ]
    leaks = []
    for pattern in patterns:
        for match in re.finditer(pattern, text):
            value = match.group(0)
            if value == "127.0.0.1":
                continue
            leaks.append(value)
    for match in re.finditer(r"https?://([^/\s\"']+)", text):
        host = match.group(1).split(":", 1)[0].lower()
        if not (host.endswith(".invalid") or host in ("localhost", "127.0.0.1", "::1")):
            leaks.append(match.group(1))
    return leaks


def find_forbidden_keys(value, trail=""):
    found = []
    if isinstance(value, dict):
        for key, nested in value.items():
            if any(part in str(key).lower() for part in SECRET_KEY_PARTS):
                found.append(trail + str(key))
            found.extend(find_forbidden_keys(nested, trail + str(key) + "."))
    elif isinstance(value, list):
        for index, nested in enumerate(value):
            found.extend(find_forbidden_keys(nested, trail + "[%d]." % index))
    return found
