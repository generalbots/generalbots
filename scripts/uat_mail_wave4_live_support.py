"""Base state, cleanup and loopback parsing helpers for Mail wave4 live API."""
from __future__ import annotations

import re
import sys
import uuid
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_mail_wave4_lib import (  # noqa: E402
    DEMO_EMAIL, Wave4Error, find_attr_values,
)

LIVE_SCHEMA = "gb.uat.mail-wave4.live-api.v1"
BROWSER_RESIDUAL_STEPS = [
    "W4-02", "W4-08 (browser DOM)", "W4-09 (browser DOM)", "W4-10 (browser DOM)",
    "W4-11 (browser DOM)", "W4-12", "W4-13 (browser DOM)", "W4-14 (browser DOM)",
    "W4-16 (browser DOM)", "W4-17", "W4-18 (browser DOM)", "W4-19",
    "W4-22", "W4-23", "W4-24", "W4-28",
]
STEP_IDS_EXECUTED = ["W4-01", "W4-03", "W4-04", "W4-05", "W4-06", "W4-07", "W4-08",
                     "W4-09", "W4-10", "W4-11", "W4-13", "W4-14", "W4-15", "W4-16",
                     "W4-18", "W4-19", "W4-20", "W4-21", "W4-25", "W4-26", "W4-27"]
LABEL_FIXTURE_NAMES = ("Work", "Finance", "Personal")
RULE_FIXTURE_NAMES = ("Archive newsletters",)
SIG_FIXTURE_NAMES = ("Sample signature",)


def _is_uuid(value: str) -> bool:
    try:
        uuid.UUID(str(value))
        return True
    except (ValueError, AttributeError, TypeError):
        return False


class LiveSupport:
    def __init__(self, transport):
        self.t = transport
        self.checks: list[dict] = []
        self.fixture_account_id: str | None = None
        self.fixture_account_deleted = False
        self.before_real_ids: list[str] = []
        self.before_real_primary_id: str | None = None
        self.compose_message_id: str | None = None
        self.reply_message_id: str | None = None
        self.fixture_signature_id: str | None = None

    def add(self, cid: str, passed: bool, observed: dict | None = None, detail: str = "") -> bool:
        entry = {"id": cid, "verdict": "PASS" if passed else "FAIL",
                 "observed": observed or {}, "detail": detail}
        self.checks.append(entry)
        return passed

    @staticmethod
    def _classify(accounts: list) -> dict:
        active = [a for a in accounts if isinstance(a, dict) and a.get("is_active", True)]
        real = [a for a in active
                if str(a.get("email", "")).lower() != DEMO_EMAIL]
        fixture = [a for a in active
                   if str(a.get("email", "")).lower() == DEMO_EMAIL]
        return {
            "active_ids": [str(a.get("id")) for a in active],
            "real_ids": [str(a.get("id")) for a in real],
            "real_primary_ids": [str(a.get("id")) for a in real if a.get("is_primary") is True],
            "fixture_ids": [str(a.get("id")) for a in fixture],
            "fixture_entries": fixture,
        }

    def _get_accounts(self) -> tuple[int, dict]:
        resp = self.t.request("GET", "/api/email/accounts")
        body = resp.json() if resp.status == 200 else None
        rows = body.get("data") if isinstance(body, dict) else None
        if not isinstance(rows, list):
            rows = []
        return resp.status, self._classify(rows)

    def _ids_snapshot(self, account_id: str) -> dict:
        labels = self.t.request("GET", "/api/ui/email/labels")
        rules = self.t.request("GET", "/api/ui/email/rules")
        sigs = self.t.request("GET", "/api/email/signatures")
        drafts = self.t.request(
            "GET", "/api/ui/email/list?folder=drafts&account=" + quote(account_id))
        msgs = self.t.request(
            "GET", "/api/ui/email/search-all?account=" + quote(account_id) + "&limit=100")
        sig_json = sigs.json() if sigs.status == 200 else None
        sig_ids = sorted(str(s.get("id")) for s in (sig_json or {}).get("signatures", [])
                         if isinstance(s, dict) and s.get("id")) if isinstance(sig_json, dict) else []
        return {
            "status_ok": all(r.status == 200 for r in (labels, rules, sigs, drafts, msgs)),
            "labels": sorted(find_attr_values(labels.text, "data-label-id")),
            "rules": sorted(find_attr_values(rules.text, "data-rule-id")),
            "signatures": sig_ids,
            "drafts": sorted(find_attr_values(drafts.text, "data-draft-id")),
            "messages": sorted(find_attr_values(msgs.text, "data-message-id")),
        }
    def _find_message_id(self, query: str) -> str | None:
        resp = self.t.request(
            "GET", "/api/ui/email/search-all?q=" + quote(query)
            + "&account=" + quote(self.fixture_account_id) + "&limit=20")
        if resp.status != 200:
            return None
        ids = find_attr_values(resp.text, "data-message-id")
        return ids[0] if ids else None

    def _cleanup_metadata_rows(self) -> None:
        acct = self.fixture_account_id
        drafts = self.t.request("GET", "/api/ui/email/list?folder=drafts&account=" + quote(acct))
        draft_ids = find_attr_values(drafts.text, "data-draft-id")
        draft_results = []
        for draft_id in draft_ids:
            resp = self.t.request("DELETE", "/api/email/draft/" + quote(draft_id))
            draft_results.append(resp.status)
        self.add("w4_26_draft_cleanup", drafts.status == 200
                 and all(status in (200, 404) for status in draft_results),
                 {"status": drafts.status, "draft_count": len(draft_ids),
                  "delete_statuses": draft_results})

        labels = self.t.request("GET", "/api/ui/email/labels")
        label_items = re.findall(
            r'data-label-id="([^"]+)"\s+data-label-name="([^"]+)"', labels.text)
        label_targets = [(lid, name) for lid, name in label_items
                         if name in LABEL_FIXTURE_NAMES or name.startswith("UAT4752W4")]
        label_results = [self.t.request("POST", "/api/email/labels/delete",
                                        {"label_id": lid}).status for lid, _ in label_targets]
        rules = self.t.request("GET", "/api/ui/email/rules")
        rule_items = re.findall(
            r'data-rule-id="([^"]+)"[^>]*>.*?<span class="rule-name">([^<]+)</span>',
            rules.text, re.S)
        rule_targets = [(rid, name) for rid, name in rule_items
                        if name in RULE_FIXTURE_NAMES or name.startswith("UAT4752W4")]
        rule_results = [self.t.request("DELETE", "/api/email/rules/" + quote(rid)).status
                        for rid, _ in rule_targets]
        sigs = self.t.request("GET", "/api/email/signatures")
        sig_body = sigs.json() if sigs.status == 200 else None
        sig_items = sig_body.get("signatures", []) if isinstance(sig_body, dict) else []
        sig_targets = [str(s.get("id")) for s in sig_items
                       if isinstance(s, dict) and (s.get("name") in SIG_FIXTURE_NAMES
                                                   or str(s.get("name", "")).startswith("UAT4752W4"))]
        sig_results = [self.t.request("DELETE", "/api/email/signatures/" + quote(sid)).status
                       for sid in sig_targets]
        self.add("w4_26_metadata_cleanup",
                 all(s in (200, 404) for s in label_results + rule_results + sig_results),
                 {"labels_removed": len(label_targets), "rules_removed": len(rule_targets),
                  "signatures_removed": len(sig_targets),
                  "delete_statuses_ok": all(s in (200, 404)
                                            for s in label_results + rule_results + sig_results)})
        folder_names = ["Work", "Finance"]
        folder_results = []
        for name in folder_names:
            resp = self.t.request("POST", "/api/email/folders/delete",
                                  {"account_id": acct, "name": name})
            folder_results.append(resp.status)
        nav = self.t.request("GET", "/api/ui/email/folders?folder=inbox")
        folders_gone = (nav.status == 200 and 'data-folder="Work"' not in nav.text
                        and 'data-folder="Finance"' not in nav.text)
        self.add("w4_26_folder_cleanup",
                 all(s == 200 for s in folder_results) and folders_gone,
                 {"delete_statuses": folder_results, "folders_gone": folders_gone})

        sig_list = self.t.request("GET", "/api/email/signatures")
        sig_data = sig_list.json() if sig_list.status == 200 else None
        remaining = [s for s in (sig_data or {}).get("signatures", [])
                     if isinstance(s, dict) and s.get("is_active", True)] if isinstance(sig_data, dict) else []
        default = next((s for s in remaining if s.get("is_default") is True), None)
        default_resp = self.t.request("GET", "/api/email/signatures/default")
        default_body = default_resp.json()
        if default is None:
            ok = (default_resp.status == 404 and isinstance(default_body, dict)
                  and default_body.get("signature") is None)
            self.add("w4_26_default_404_only_absent", ok,
                     {"status": default_resp.status, "absent_shape_ok": ok})
        else:
            sig = (default_body.get("signature")
                   if isinstance(default_body, dict) and "signature" in default_body else default_body)
            ok = (default_resp.status == 200 and isinstance(sig, dict)
                  and str(sig.get("id")) == str(default.get("id")))
            self.add("w4_26_default_200_matches_remaining", ok,
                     {"status": default_resp.status, "matches_list_default": ok})
        queue = self.t.request("GET", "/api/email/queue")
        queue_body = queue.json() if queue.status == 200 else None
        data = queue_body.get("data") if isinstance(queue_body, dict) else None
        queued = data.get("queued") if isinstance(data, dict) else None
        dead = data.get("dead") if isinstance(data, dict) else None
        self.add("w4_26_queue_clean", queue.status == 200
                 and (queued is None or queued == []) and (dead is None or dead == []),
                 {"status": queue.status})

    def _cleanup_messages(self) -> None:
        acct = self.fixture_account_id
        listing = self.t.request(
            "GET", "/api/ui/email/search-all?account=" + quote(acct) + "&limit=100")
        ids = find_attr_values(listing.text, "data-message-id") if listing.status == 200 else []
        results = []
        for message_id in ids:
            resp = self.t.request("DELETE", "/api/ui/email/" + quote(message_id) + "/delete")
            results.append(resp.status)
        remaining = self.t.request(
            "GET", "/api/ui/email/search-all?account=" + quote(acct) + "&limit=100")
        remaining_ids = (find_attr_values(remaining.text, "data-message-id")
                         if remaining.status == 200 else ["listing_failed"])
        folders = ["inbox", "sent", "drafts", "archive", "Work", "Finance", "trash"]
        list_statuses, no_fixture = {}, {}
        for folder in folders:
            resp = self.t.request("GET", "/api/ui/email/list?folder=" + quote(folder)
                                  + "&account=" + quote(acct))
            list_statuses[folder] = resp.status
            no_fixture[folder] = acct not in resp.text
        self.add("w4_25_messages_cleanup",
                 listing.status == 200 and all(s in (200, 404) for s in results)
                 and not remaining_ids and all(s == 200 for s in list_statuses.values())
                 and all(no_fixture.values()),
                 {"deleted_count": len(ids), "remaining": len(remaining_ids),
                  "list_statuses": list_statuses, "no_fixture_rows": no_fixture})

    def _cleanup_account(self) -> None:
        acct = self.fixture_account_id
        deleted = self.t.request("DELETE", "/api/email/accounts/" + quote(acct))
        deleted_body = deleted.json() if deleted.status == 200 else None
        status, after = self._get_accounts()
        fixture_gone = acct not in after["active_ids"] and not after["fixture_ids"]
        self.fixture_account_deleted = deleted.status == 200 and fixture_gone
        self.add("w4_27_account_deactivated",
                 deleted.status == 200 and isinstance(deleted_body, dict)
                 and deleted_body.get("success") is True and fixture_gone,
                 {"status": deleted.status, "fixture_absent": fixture_gone})
        preserved = set(self.before_real_ids).issubset(set(after["real_ids"]))
        if self.before_real_ids:
            if self.before_real_primary_id:
                primary_ok = after["real_primary_ids"] == [self.before_real_primary_id]
            else:
                primary_ok = (len(after["real_primary_ids"]) == 1
                              and after["real_primary_ids"][0] in self.before_real_ids)
        else:
            primary_ok = True
        self.add("w4_27_real_primary_preserved",
                 status == 200 and preserved and primary_ok,
                 {"status": status, "real_accounts_preserved": preserved,
                  "primary_ok": primary_ok})

    def _cleanup(self) -> None:
        for func in (self._cleanup_metadata_rows, self._cleanup_messages, self._cleanup_account):
            try:
                func()
            except Wave4Error as error:
                self.add("cleanup_error_" + func.__name__, False, {}, str(error))
