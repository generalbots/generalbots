"""Static #3060 two-user Office realtime UAT contract data and evidence schema."""
from __future__ import annotations

import json
import re

SCHEMA = "gb.uat.office-realtime-two-user.plan.v1"
DRY_RUN_SCHEMA = "gb.uat.office-realtime-two-user.dry-run.v1"
EVIDENCE_SCHEMA = "gb.uat.office-realtime-two-user.evidence.v1"
ISSUE = 3060
APPS = ("docs", "sheet", "slides")
VERDICTS = ("PASS", "FAIL", "GAP")
TOPICS = (
    "presence", "avatars", "carets", "cursors", "follow", "typing",
    "conflict_convergence", "undo", "reconnect", "offline", "share", "csrf",
    "comments", "versions", "save_status", "review",
)
REQUIRED_TOPICS = (
    "presence", "avatars", "carets", "cursors", "follow", "typing",
    "conflict_convergence", "undo", "reconnect", "offline", "share", "csrf",
)
ISSUES = tuple(range(3012, 3020)) + tuple(range(3050, 3060))
EVIDENCE_KINDS = ("screenshot", "state", "dom", "console", "network")
EVIDENCE_PREFIXES = ("~/.cache/vibe/opencode/", "~/.cache/vibe/tmp/", "/tmp/")
SECRET_KEY_PARTS = (
    "password", "passwd", "token", "secret", "cookie", "authorization",
    "api_key", "apikey", "credential",
)

PROFILES = {
    "owner": {
        "id": "owner", "role": "owner", "local_fixture": "alice",
        "chromium": "separate headless single-process process with owner-only profile for this identity",
        "capabilities": {"edit": True, "comment": True, "share": True, "review_decision": True, "undo": True},
        "required_checks": [
            "signed-in /api/auth/me identity differs from collaborator",
            "desktop shell visible; /api/files/list HTTP 200",
            "loopback CDP only; profile credentials stay outside git",
        ],
    },
    "collaborator": {
        "id": "collaborator", "role": "collaborator", "local_fixture": "bob",
        "chromium": "separate headless single-process process with owner-only profile for this identity",
        "capabilities": {"edit": True, "comment": True, "share": False, "review_decision": True, "undo": True},
        "roles_exercised": ["viewer", "commenter", "editor"],
        "required_checks": [
            "signed-in /api/auth/me identity differs from owner",
            "desktop shell visible; /api/files/list HTTP 200",
            "loopback CDP only; profile credentials stay outside git",
        ],
    },
}

FIXTURES = {
    "docs": {
        "fixture_id": "GB-COLLAB-DOCS-001", "resource_type": "docs", "route": "/docs",
        "fragment_forbidden": "/suite/docs/docs.html",
        "vector_key": "office:GB-COLLAB-DOCS-001",
        "vector": "0be33ceb-5b4d-5497-9734-0cdf183e7006",
        "share_vector_key": "office:collab-share-GB-COLLAB-DOCS-001",
        "share_vector": "4dd4a652-e3d8-520b-98bc-ecfe19ffc6c2",
        "seed_content": ["paragraph 1", "paragraph with ALPHA BETA GAMMA", "last paragraph"],
        "owner": "owner", "collaborator": "collaborator", "grant_role": "editor",
    },
    "sheet": {
        "fixture_id": "GB-COLLAB-SHEET-001", "resource_type": "sheet", "route": "/sheet",
        "fragment_forbidden": "/suite/sheet/sheet.html",
        "vector_key": "office:GB-COLLAB-SHEET-001",
        "vector": "fefcf818-0e07-564a-91ba-4a476d04d07b",
        "share_vector_key": "office:collab-share-GB-COLLAB-SHEET-001",
        "share_vector": "3ee135cb-b011-5770-a815-416b18b8ce1a",
        "seed_content": ["A1=ALPHA", "B1=BETA", "C5 anchor cell"],
        "owner": "owner", "collaborator": "collaborator", "grant_role": "editor",
    },
    "slides": {
        "fixture_id": "GB-COLLAB-SLIDES-001", "resource_type": "slides", "route": "/slides",
        "fragment_forbidden": "/suite/slides/slides.html",
        "vector_key": "office:GB-COLLAB-SLIDES-001",
        "vector": "f9c8521c-2eab-518f-b6aa-7ceb480e5061",
        "share_vector_key": "office:collab-share-GB-COLLAB-SLIDES-001",
        "share_vector": "cb6c903a-259a-5005-9c2f-5c13b9f155c6",
        "seed_content": ["slide 1 title", "slide 1 movable element", "slide 3 target"],
        "owner": "owner", "collaborator": "collaborator", "grant_role": "editor",
    },
}

ISSUE_SPECS = [
    {"issue": 3012, "app": "docs", "uat_refs": ["COL-DOC-03", "COL-DOC-04"],
     "topics": ["presence", "avatars", "carets", "cursors", "typing"],
     "criteria": [
         ("docs.presence.avatars_typing", "Each client renders the peer avatar (initials and colour) without reload; typing appears while typing and clears after inactivity or leave.", ["owner", "collaborator"]),
         ("docs.presence.caret_cursor_selection", "Peer caret/cursor and selection use participant colour with name tag, follow edits/scroll/resize without moving the local caret, clear on leave and never draw in another document.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs inside the desktop shell and GB-COLLAB-DOCS-001", "desktop shell and matching document title visible in both isolated profiles"),
         ("both", "action", "type in separate paragraphs, place carets/selections, then leave and reopen", "peer avatars, typing, caret/cursor and selection appear/clear without reload"),
         ("both", "observe", "record both clients and screenshot state", "captures stored for both actors with no cross-document caret"),
     ]},
    {"issue": 3013, "app": "docs", "uat_refs": ["COL-DOC-01", "COL-DOC-02"],
     "topics": ["share"],
     "criteria": [
         ("docs.share.editor_grant_deeplink", "Owner grants Editor; grant list shows collaborator with editor role; notification deep-links to the same document and collaborator edit persists after owner reload with no duplicate document.", ["owner", "collaborator"]),
         ("docs.share.role_enforcement_link", "Viewer save is refused with permission message and document unchanged; Commenter can comment but not save edits; viewer link is read-only/revocable or localhost shows the shared-links-not-reachable warning.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs inside the desktop shell and GB-COLLAB-DOCS-001", "owner and collaborator are distinct signed-in identities"),
         ("both", "action", "owner shares as Editor; collaborator follows notification, types BETA-1 and saves; owner reloads; then exercise Viewer, Commenter and link states", "grant, deep link, saved edit and role/link refusals match expected outcomes"),
         ("both", "observe", "record grant list, persisted content and refusal messages", "captures stored for both actors"),
     ]},
    {"issue": 3014, "app": "docs", "uat_refs": ["COL-DOC-05"],
     "topics": ["conflict_convergence"],
     "criteria": [
         ("docs.concurrent.different_paragraphs", "Owner edits paragraph 1 and collaborator edits paragraph 10 for at least 30 seconds; both clients converge on identical text after save/reopen with no duplicated or reordered paragraph and save notice names the saved object.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs and the shared document with ten paragraphs", "both clients show the same ten paragraphs"),
         ("both", "action", "edit paragraph 1 as owner and paragraph 10 as collaborator simultaneously, then save with Ctrl+S and autosave", "edits remain responsive and save status is visible"),
         ("both", "observe", "close, reopen and compare text in both clients", "identical text and no duplicate/reordered paragraphs"),
     ]},
    {"issue": 3015, "app": "docs", "uat_refs": ["COL-DOC-06"],
     "topics": ["conflict_convergence"],
     "criteria": [
         ("docs.conflict.same_paragraph_convergence", "For insert+insert, insert+delete, delete+delete, replace+replace and paste+typing on ALPHA BETA GAMMA, both clients reach the same final text after save/reload with no silent loss, duplicate character or corrupted HTML.", ["owner", "collaborator"]),
         ("docs.conflict.repeatable_result", "Repeating the concurrent same-paragraph run produces the same deterministic final text.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs at the known paragraph ALPHA BETA GAMMA", "both clients show identical baseline text"),
         ("both", "action", "apply each concurrent pair at the same sentence, save and reload", "both clients converge without silent loss or corruption"),
         ("both", "observe", "repeat one pair and compare deterministic final text", "repeat result equals the first run"),
     ]},
    {"issue": 3016, "app": "docs", "uat_refs": ["COL-DOC-07", "COL-DOC-11"],
     "topics": ["save_status", "offline", "reconnect"],
     "criteria": [
         ("docs.save.status_truthful", "Save status shows saving -> saved/saved locally/failed -> retry truthfully, never green saved while a write failed, warns on degraded save and keeps the editor usable.", ["owner", "collaborator"]),
         ("docs.offline.draft_restored_reconnect", "Offline collaborator sees retry/unavailable state, keeps a visible local draft across close/reopen, and after reconnect restores/converges or surfaces conflict without clearing before confirmed save.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs and GB-COLLAB-DOCS-001 in both profiles", "desktop shell and document ready"),
         ("both", "action", "take collaborator offline, edit both sides, force a failed save, close/reopen collaborator, restore network and save", "banner and status transitions match the real network state"),
         ("both", "observe", "capture offline retry/draft and post-reconnect convergence or conflict", "no draft clears before confirmed save"),
     ]},
    {"issue": 3017, "app": "docs", "uat_refs": ["COL-DOC-08"],
     "topics": ["comments", "presence"],
     "criteria": [
         ("docs.comments.thread_reactions_mentions", "Comment binds to selection, reply nests, reaction toggles, mention autocomplete lists participants and highlights mention, resolve/reopen filter and unread badge update, and panel shows viewing/typing presence.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs and select a sentence in GB-COLLAB-DOCS-001", "comment chip appears for owner selection"),
         ("both", "action", "owner posts Please review ALPHA; collaborator replies, reacts and mentions owner; resolve/reopen and switch filters", "thread, reaction, mention, filter and badge update in both clients"),
         ("both", "observe", "capture comments panel and badge for both actors", "no missing mention or stale unread count"),
     ]},
    {"issue": 3018, "app": "docs", "uat_refs": ["COL-DOC-09"],
     "topics": ["review", "share"],
     "criteria": [
         ("docs.review.status_role_gated", "Draft -> In review -> Changes requested -> In review -> Approved transitions persist for both clients after reload; illegal Approved -> Draft is refused with clear message and unchanged status; sign-off requires the capability.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs and GB-COLLAB-DOCS-001", "review status control visible in both clients"),
         ("both", "action", "owner moves Draft -> In review; collaborator moves to Changes requested and back, then Approved and attempts Approved -> Draft", "legal transitions persist and illegal transition is refused"),
         ("both", "observe", "reload both clients and record status/permissions", "both clients show the same persisted status"),
     ]},
    {"issue": 3019, "app": "docs", "uat_refs": ["COL-DOC-10"],
     "topics": ["versions", "conflict_convergence", "follow"],
     "criteria": [
         ("docs.versions.activity_conflict", "Version history lists snapshots with author/time and restore reports result; activity lists edit events; concurrent ops conflict banner names the other actor, offers keep server/keep mine and clears after resolution.", ["owner", "collaborator"]),
         ("docs.follow.peer_caret", "Follow scrolls the local view to the collaborator caret and can be stopped immediately.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /docs and save twice with different content from GB-COLLAB-DOCS-001", "two saved snapshots exist"),
         ("both", "action", "name/restore a version, open Activity, trigger concurrent ops conflict and use Follow", "history/activity/conflict/follow states are observable in both clients"),
         ("both", "observe", "capture conflict banner and follow scroll then stop", "banner names actor and follow stops immediately"),
     ]},
    {"issue": 3050, "app": "sheet", "uat_refs": ["COL-SHEET-01"],
     "topics": ["presence", "avatars", "cursors", "typing"],
     "criteria": [
         ("sheet.presence.active_cell_typing", "Each client draws the peer active cell with colour/name tag, typing indicator near the cell, collaborator area with both users, and clears the indicator when typing stops or peer leaves.", ["owner", "collaborator"]),
         ("sheet.presence.disconnect_clears", "A cell indicator does not survive the peer disconnecting.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /sheet inside the desktop shell and GB-COLLAB-SHEET-001", "workbook visible in both profiles"),
         ("both", "action", "owner selects A1 and collaborator C3, both type, collaborator stops and closes", "active cell, typing and collaborator list appear and clear"),
         ("both", "observe", "capture both clients before and after peer disconnect", "no stale cell indicator remains"),
     ]},
    {"issue": 3051, "app": "sheet", "uat_refs": ["COL-SHEET-02", "COL-SHEET-03"],
     "topics": ["conflict_convergence"],
     "criteria": [
         ("sheet.concurrent.different_cells", "Simultaneous A1=ALPHA and B1=BETA both persist in both clients after reload with row/column rendering unchanged.", ["owner", "collaborator"]),
         ("sheet.conflict.same_cell_winner_notice", "Simultaneous A1 writes resolve to a deterministic server winner; loser sees Another author saved this cell first; both show winner after reload with no silent overwrite.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /sheet and GB-COLLAB-SHEET-001", "same saved workbook loaded"),
         ("both", "action", "owner writes A1=ALPHA and collaborator B1=BETA simultaneously; then both write A1 with different values and save", "both cells survive; same-cell loser gets deterministic notice"),
         ("both", "observe", "reload both clients and compare cells", "both clients show identical winning values"),
     ]},
    {"issue": 3052, "app": "sheet", "uat_refs": ["COL-SHEET-04", "COL-SHEET-05"],
     "topics": ["undo"],
     "criteria": [
         ("sheet.undo.per_user", "Owner undo/redo affects only owner cell and keeps peer value; collaborator undo affects only collaborator cell; overwritten-target undo is refused with skipped/partial message and both converge.", ["owner", "collaborator"]),
         ("sheet.undo.anchors_shift", "Undo target follows inserted row and column; deleting the anchored cell reports it is no longer on the sheet without writing elsewhere.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /sheet and set A1=ALPHA as owner, B1=BETA as collaborator", "both values visible"),
         ("both", "action", "owner Ctrl+Z then Ctrl+Y; collaborator Ctrl+Z; collaborator overwrites A1 and owner undoes older A1; insert row/column and delete anchored cell", "per-user undo and re-anchoring messages match expectations"),
         ("both", "observe", "capture cells and refusal messages in both clients", "peer values remain and both clients converge"),
     ]},
    {"issue": 3053, "app": "sheet", "uat_refs": ["COL-SHEET-06"],
     "topics": ["offline", "reconnect"],
     "criteria": [
         ("sheet.offline.replay_batch", "Offline collaborator edits A1, B2 and a formula cell; owner edits A1 and C3; reconnect replays one merged batch with toast count, newer A1 wins or conflict surfaces, and both clients converge after reload with no lost intent.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /sheet and GB-COLLAB-SHEET-001", "both clients show the same baseline workbook"),
         ("both", "action", "disconnect collaborator, edit offline cells, edit owner online cells, reconnect", "replay toast reports merged count and conflict state is visible"),
         ("both", "observe", "reload both clients and compare final cells/formula", "both clients converge with no lost offline intent"),
     ]},
    {"issue": 3054, "app": "sheet", "uat_refs": ["COL-SHEET-07"],
     "topics": ["comments", "share", "csrf"],
     "criteria": [
         ("sheet.comments.share_thread", "Cell comment add/reply/resolve persists and reopen works; shared workbook opens editable for collaborator from Drive -> Shared.", ["owner", "collaborator"]),
         ("sheet.share.owner_only_csrf", "Non-owner share attempt is refused by the owner-only rule; state-changing sheet requests carry X-CSRF-Token and are not rejected with csrf_validation_failed.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /sheet and GB-COLLAB-SHEET-001; open Drive -> Shared for collaborator", "shared workbook opens editable for collaborator"),
         ("both", "action", "select a cell, add/reply/resolve comment; attempt collaborator share; perform a protected save with network capture", "comment persists, share refused, request includes CSRF header and succeeds"),
         ("both", "observe", "capture comments, refusal and network status for both actors", "no 403 csrf_validation_failed on valid writes"),
     ]},
    {"issue": 3055, "app": "slides", "uat_refs": ["COL-SLIDES-04"],
     "topics": ["csrf", "versions"],
     "criteria": [
         ("slides.csrf.title_save_panels", "Title save, activity and collab version writes from the desktop route carry X-CSRF-Token and succeed; rotated token refreshes on next request; no 403 csrf_validation_failed.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /slides inside the desktop shell and GB-COLLAB-SLIDES-001", "slides app boots with security bootstrap before htmx loader"),
         ("both", "action", "edit title and save; open activity/version panel and perform a write; rotate CSRF cookie and repeat", "requests carry current X-CSRF-Token and return success"),
         ("both", "observe", "capture network status/header evidence for both actors", "no 403 csrf_validation_failed and no missing header"),
     ]},
    {"issue": 3056, "app": "slides", "uat_refs": ["COL-SLIDES-06"],
     "topics": ["share"],
     "criteria": [
         ("slides.share.roles_link_limit", "Viewer link opens read-only with shared badge and no edit controls; revoked/limited link reports unavailable; collaborator share is refused; owner role changes persist.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /slides and GB-COLLAB-SLIDES-001; owner opens Share", "share dialog visible with role controls"),
         ("both", "action", "switch collaborator Viewer/Editor, create and revoke/limit viewer link, open link as viewer, attempt collaborator share", "role enforcement, link read-only/revoked state and owner-only refusal match expectations"),
         ("both", "observe", "capture dialog, viewer badge and refusal for both actors", "no dead link without localhost warning and role state persists"),
     ]},
    {"issue": 3057, "app": "slides", "uat_refs": ["COL-SLIDES-01"],
     "topics": ["presence", "avatars", "cursors", "follow", "typing"],
     "criteria": [
         ("slides.presence.object_typing_avatars", "Remote selection draws outline and name tag on the object, typing pill appears on the element, collaborator avatars are shown, and moving slides clears old outline and shows peer slide.", ["owner", "collaborator"]),
         ("slides.follow.current_slide", "Follow moves the local view to the collaborator's current slide/selection and can be stopped immediately.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /slides and the same slide in GB-COLLAB-SLIDES-001", "same slide visible in both profiles"),
         ("both", "action", "select different objects, type in a text box, collaborator moves to slide 3, owner follows then stops", "outline, typing pill, avatars and follow indicator update correctly"),
         ("both", "observe", "capture slide 1 and slide 3 state for both actors", "old outline cleared and follow stops immediately"),
     ]},
    {"issue": 3058, "app": "slides", "uat_refs": ["COL-SLIDES-02", "COL-SLIDES-04"],
     "topics": ["conflict_convergence"],
     "criteria": [
         ("slides.edit.geometry_text_converge", "Owner moves an element while collaborator edits its text and another slide background; updates reach both clients with no jumping/duplicate element and decks match after reload.", ["owner", "collaborator"]),
         ("slides.conflict.banner_resolve", "Concurrent slide edit surfaces a conflict banner naming the actor and resolves via keep server/keep mine; state converges after reload.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /slides and slide 1 of GB-COLLAB-SLIDES-001", "same element positions in both clients"),
         ("both", "action", "owner moves element, collaborator edits text and another slide background; trigger a concurrent conflict and resolve", "updates broadcast and conflict banner offers keep server/keep mine"),
         ("both", "observe", "reload both clients and compare element geometry/text/background", "decks match with no duplicate or misplaced element"),
     ]},
    {"issue": 3059, "app": "slides", "uat_refs": ["COL-SLIDES-03", "COL-SLIDES-04"],
     "topics": ["undo", "offline", "reconnect", "versions", "comments"],
     "criteria": [
         ("slides.undo.offline_per_user", "Per-user undo/redo affects only caller's change; offline draft is kept and replayed once on reconnect; both decks converge or conflict is surfaced.", ["owner", "collaborator"]),
         ("slides.versions.comments_activity", "Version history lists snapshots with author/time and restore reports result; activity lists edits; element comments persist for both clients.", ["owner", "collaborator"]),
     ],
     "steps": [
         ("both", "setup", "open /slides and GB-COLLAB-SLIDES-001", "both clients ready on the same deck"),
         ("both", "action", "owner changes one element, collaborator another; undo/redo; disconnect collaborator, edit offline and reconnect; restore a version and comment on an element", "per-user undo, offline replay and version/comment states update in both clients"),
         ("both", "observe", "capture both clients after reload and reconnect", "decks converge and comments/versions/activity match"),
     ]},
]


def evidence_paths(issue, scenario_id, criterion_id):
    key = criterion_id.split(".")[-1].replace("_", "-")
    base = "~/.cache/vibe/opencode/uat%d_%s_%s" % (issue, scenario_id.lower(), key)
    return {"owner": base + "_owner.png", "collaborator": base + "_collaborator.png"}


def scenario_matrix():
    matrix = []
    for spec in ISSUE_SPECS:
        app = spec["app"]
        fixture = FIXTURES[app]
        scenario_id = "OC-%d" % spec["issue"]
        criteria = []
        for criterion_id, statement, observers in spec["criteria"]:
            criteria.append({
                "criterion_id": criterion_id,
                "statement": statement,
                "observers": list(observers),
                "evidence_paths": evidence_paths(spec["issue"], scenario_id, criterion_id),
            })
        steps = []
        for index, (actor, phase, action, expected) in enumerate(spec["steps"], 1):
            steps.append({
                "id": "%d.step%d" % (spec["issue"], index),
                "issue": spec["issue"],
                "app": app,
                "route": fixture["route"],
                "fixture_id": fixture["fixture_id"],
                "actor": actor,
                "phase": phase,
                "action": action,
                "expected": expected,
                "evidence_required": [
                    "state_json_owner", "state_json_collaborator",
                    "console_errors_owner", "console_errors_collaborator",
                ],
                "abort_if": [
                    "a profile resolves to the same identity as the peer",
                    "the app is opened as a direct fragment or raw application websocket",
                    "a browser action needs retry/reload beyond the one-action step contract",
                    "any credential, token or real endpoint would be written to evidence",
                ],
            })
        matrix.append({
            "scenario_id": scenario_id,
            "issue": spec["issue"],
            "app": app,
            "fixture_id": fixture["fixture_id"],
            "route": fixture["route"],
            "uat_refs": list(spec["uat_refs"]),
            "topics": list(spec["topics"]),
            "criteria": criteria,
            "steps": steps,
        })
    return matrix


def evidence_schema():
    return {
        "schema": EVIDENCE_SCHEMA,
        "root_required": ["schema", "issue", "run", "scenarios"],
        "run_required": ["driver", "commit", "base_url", "started_at", "profiles", "live_uat_claimed"],
        "run_constraints": {
            "profiles": ["owner", "collaborator"],
            "live_uat_claimed": True,
            "base_url": "loopback local stack or symbolic .invalid host; never production",
        },
        "scenario_required": ["issue", "app", "scenario_id", "fixture_id", "criteria"],
        "criterion_required": ["criterion_id", "verdict", "observed", "evidence"],
        "verdicts": list(VERDICTS),
        "evidence_kinds": list(EVIDENCE_KINDS),
        "evidence_path_prefixes": list(EVIDENCE_PREFIXES),
        "verdict_policy": {
            "PASS": "every required observer has a non-empty observation plus at least one screenshot/state evidence item under ~/.cache/vibe/opencode/",
            "FAIL": "at least one required observer has an observation and the criterion has evidence describing the observed failure",
            "GAP": "no verdict can be claimed; blocker must name the unavailable stack/profile/feature/criterion; issue stays open",
            "issue_rollup": "FAIL if any criterion FAIL; else GAP if any criterion GAP; else PASS when all criteria PASS",
            "overall_rollup": "FAIL if any issue FAIL; else GAP if any issue GAP; else PASS when all 18 issues PASS",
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
            leaks.append(match.group(0))
    for match in re.finditer(r"https?://([^/\s\"']+)", text):
        host = match.group(1).split(":", 1)[0].lower()
        if not (host.endswith(".invalid") or host in ("localhost", "127.0.0.1")):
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
