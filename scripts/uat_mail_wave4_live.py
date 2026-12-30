"""Loopback API subset for #4752 Mail wave4 retest (mocked-HTTP testable)."""
from __future__ import annotations

import sys
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_mail_wave4_lib import (  # noqa: E402
    Wave4Error, assert_no_secrets, find_attr_values, find_item_attr,
)
from uat_mail_wave4_live_mutations import LiveMutations  # noqa: E402
from uat_mail_wave4_live_support import (  # noqa: E402
    BROWSER_RESIDUAL_STEPS, LIVE_SCHEMA, STEP_IDS_EXECUTED, LiveSupport, _is_uuid,
)
from uat_mail_wave4_plan import FIXTURE_EXPECTED  # noqa: E402


class LiveRunner(LiveMutations, LiveSupport):
    def _preflight(self) -> bool:
        resp = self.t.request("GET", "/api/product")
        product = resp.json() if resp.status == 200 else None
        mail_feature = isinstance(product, dict) and (
            "mail" in (product.get("compiled_features") or [])
            or "mail" in (product.get("apps") or []))
        commit = product.get("commit") if isinstance(product, dict) else None
        self.add("w4_01_product_200", resp.status == 200 and mail_feature,
                 {"status": resp.status, "mail_feature": bool(mail_feature),
                  "commit": commit if isinstance(commit, str) else None})
        me = self.t.request("GET", "/api/auth/me")
        me_body = me.json() if me.status == 200 else None
        identity_ok = me.status == 200 and isinstance(me_body, dict) and bool(
            me_body.get("id") or me_body.get("user_id") or me_body.get("email"))
        self.add("w4_01_auth_200", identity_ok,
                 {"status": me.status, "identity_present": identity_ok})
        status, accounts = self._get_accounts()
        self.before_real_ids = accounts["real_ids"]
        self.before_real_primary_id = (accounts["real_primary_ids"][0]
                                       if accounts["real_primary_ids"] else None)
        ok = status == 200
        self.add("w4_01_accounts_snapshot_200", ok,
                 {"status": status, "active_count": len(accounts["active_ids"]),
                  "real_active_count": len(accounts["real_ids"]),
                  "real_primary_present": self.before_real_primary_id is not None})
        return ok

    def _fixture_seed_summary(self, response) -> dict | None:
        body = response.json()
        if not isinstance(body, dict):
            return None
        return body

    def _fixture_flow(self) -> bool:
        unauth = self.t.request("POST", "/api/ui/email/fixture?locale=en", auth=False)
        self.add("w4_03_fixture_unauth_401", unauth.status == 401,
                 {"status": unauth.status})
        seeded = self.t.request("POST", "/api/ui/email/fixture?locale=en")
        summary = self._fixture_seed_summary(seeded) or {}
        account_id = summary.get("account_id")
        valid_id = isinstance(account_id, str) and _is_uuid(account_id)
        counts_ok = all(summary.get(k) == v for k, v in FIXTURE_EXPECTED.items())
        if valid_id:
            self.fixture_account_id = account_id
        ok = seeded.status == 200 and counts_ok and valid_id
        self.add("w4_04_fixture_seed_200", ok,
                 {"status": seeded.status, "fixture": summary.get("fixture"),
                  "delivery": summary.get("delivery"), "messages": summary.get("messages"),
                  "inbox": summary.get("inbox"), "folders": summary.get("folders"),
                  "labels": summary.get("labels"), "drafts": summary.get("drafts"),
                  "rules": summary.get("rules"), "signatures": summary.get("signatures"),
                  "account_ok": valid_id})
        if not ok:
            return False
        first_ids = self._ids_snapshot(account_id)
        self.add("w4_04_fixture_ids_visible", first_ids["status_ok"] and bool(first_ids["messages"]),
                 {"status_ok": first_ids["status_ok"], "message_count": len(first_ids["messages"]),
                  "draft_count": len(first_ids["drafts"]), "label_count": len(first_ids["labels"]),
                  "rule_count": len(first_ids["rules"]), "signature_count": len(first_ids["signatures"])})
        rerun = self.t.request("POST", "/api/ui/email/fixture?locale=en")
        rerun_body = self._fixture_seed_summary(rerun) or {}
        rerun_ids = self._ids_snapshot(account_id)
        same_rerun = (rerun.status == 200 and rerun_body.get("created") == 0
                      and rerun_body.get("account_id") == account_id
                      and all(rerun_body.get(k) == summary.get(k)
                              for k in ("messages", "inbox", "folders", "labels", "drafts", "rules", "signatures"))
                      and rerun_ids == first_ids)
        self.add("w4_05_fixture_rerun_idempotent", same_rerun,
                 {"status": rerun.status, "created": rerun_body.get("created"),
                  "ids_stable": rerun_ids == first_ids})
        pt = self.t.request("POST", "/api/ui/email/fixture?locale=pt-BR")
        pt_body = self._fixture_seed_summary(pt) or {}
        pt_ids = self._ids_snapshot(account_id)
        same_pt = (pt.status == 200 and pt_body.get("locale") == "pt-BR"
                   and pt_body.get("created") == 0 and pt_body.get("account_id") == account_id
                   and all(pt_body.get(k) == summary.get(k)
                           for k in ("messages", "inbox", "folders", "labels", "drafts", "rules", "signatures"))
                   and pt_ids == first_ids)
        self.add("w4_05_fixture_ptbr_stable", same_pt,
                 {"status": pt.status, "locale": pt_body.get("locale"),
                  "created": pt_body.get("created"), "ids_stable": pt_ids == first_ids})
        back_en = self.t.request("POST", "/api/ui/email/fixture?locale=en")
        back_body = self._fixture_seed_summary(back_en) or {}
        back_ids = self._ids_snapshot(account_id)
        self.add("w4_05_fixture_en_restored", back_en.status == 200 and back_body.get("locale") == "en"
                 and back_body.get("created") == 0 and back_ids == first_ids,
                 {"status": back_en.status, "locale": back_body.get("locale"),
                  "created": back_body.get("created"), "ids_stable": back_ids == first_ids})
        return True

    def _primary_after_seed(self) -> None:
        status, after = self._get_accounts()
        fixture_entries = after["fixture_entries"]
        fixture_active = any(str(a.get("id")) == self.fixture_account_id
                             for a in fixture_entries)
        preserved = set(self.before_real_ids).issubset(set(after["real_ids"]))
        before_primary = self.before_real_primary_id
        after_primary_ids = after["real_primary_ids"]
        if self.before_real_ids:
            if before_primary:
                primary_ok = after_primary_ids == [before_primary]
            else:
                primary_ok = len(after_primary_ids) == 1 and after_primary_ids[0] in self.before_real_ids
            fixture_primary = any(str(a.get("id")) == self.fixture_account_id
                                  and a.get("is_primary") is True for a in fixture_entries)
            fixture_not_primary = not fixture_primary
        else:
            primary_ok = True
            fixture_not_primary = True
        passed = (status == 200 and fixture_active and preserved and primary_ok
                  and fixture_not_primary)
        self.add("w4_06_real_primary_preserved", passed,
                 {"status": status, "fixture_active": fixture_active,
                  "real_accounts_preserved": preserved,
                  "primary_ok": primary_ok, "fixture_not_primary": fixture_not_primary})

    def _signature_default(self) -> None:
        status = self.t.request("GET", "/api/email/signatures")
        body = status.json()
        signatures = body.get("signatures") if isinstance(body, dict) else None
        active = [s for s in (signatures or []) if isinstance(s, dict)
                  and s.get("is_active", True)]
        default = next((s for s in active if s.get("is_default") is True), None)
        if default and default.get("id"):
            self.fixture_signature_id = str(default["id"])
        self.add("w4_07_seed_default_listed",
                 status.status == 200 and default is not None,
                 {"status": status.status, "active_count": len(active),
                  "seeded_default_present": default is not None})
        response = self.t.request("GET", "/api/email/signatures/default")
        payload = response.json()
        if default is not None:
            sig = payload.get("signature") if isinstance(payload, dict) and "signature" in payload else payload
            matches = (response.status == 200 and isinstance(sig, dict)
                       and str(sig.get("id")) == str(default.get("id"))
                       and sig.get("name") == default.get("name"))
            self.add("w4_07_default_200_matches_list", matches,
                     {"status": response.status, "matches_list_default": bool(matches)})
        else:
            ok = (response.status == 404 and isinstance(payload, dict)
                  and payload.get("signature") is None)
            self.add("w4_07_default_404_only_absent", ok,
                     {"status": response.status,
                      "absent_shape_ok": ok})

    def _lists_read_search(self) -> None:
        acct = self.fixture_account_id
        folders = ["inbox", "sent", "drafts", "archive", "Work", "Finance", "trash"]
        statuses, fixture_rows = {}, {}
        inbox_html = ""
        for folder in folders:
            resp = self.t.request("GET", "/api/ui/email/list?folder=" + quote(folder)
                                  + "&account=" + quote(acct))
            statuses[folder] = resp.status
            if folder == "inbox":
                inbox_html = resp.text
            if folder != "trash":
                fixture_rows[folder] = acct in resp.text
        self.add("w4_08_lists_200", all(v == 200 for v in statuses.values()),
                 {"statuses": statuses})
        self.add("w4_08_fixture_rows", all(fixture_rows.values()),
                 {"folders": fixture_rows})
        nav = self.t.request("GET", "/api/ui/email/folders?folder=inbox")
        nav_ok = nav.status == 200 and "Work" in nav.text and "Finance" in nav.text
        self.add("w4_08_folders_nav", nav_ok,
                 {"status": nav.status, "custom_folders_visible": nav_ok})
        thread_id = find_item_attr(inbox_html, '<div class="mail-item',
                                   "data-thread-id", "Welcome")
        if not thread_id:
            thread_id = find_item_attr(inbox_html, '<div class="mail-item', "data-thread-id")
        thread = None
        if thread_id:
            thread = self.t.request(
                "GET", "/api/ui/email/thread/" + quote(thread_id)
                + "?folder=inbox&account=" + quote(acct))
        thread_ids = find_attr_values(thread.text, "data-id") if thread else []
        self.add("w4_08_read_thread_200",
                 thread is not None and thread.status == 200 and bool(thread_ids) and "thread-message" in thread.text,
                 {"status": thread.status if thread else None,
                  "message_count": len(thread_ids)})
        hit = self.t.request(
            "GET", "/api/ui/email/search-all?q=Welcome&account=" + quote(acct) + "&limit=20")
        hit_ok = hit.status == 200 and "data-message-id=" in hit.text and "Welcome" in hit.text
        self.add("w4_08_search_hit", hit_ok,
                 {"status": hit.status, "message_rows": len(find_attr_values(hit.text, "data-message-id"))})
        empty = self.t.request(
            "GET", "/api/ui/email/search-all?q=zzz-no-such-4752%40example.invalid&account="
            + quote(acct) + "&limit=20")
        empty_ok = (empty.status == 200 and "data-message-id=" not in empty.text
                    and "empty-state" in empty.text)
        self.add("w4_08_search_empty", empty_ok,
                 {"status": empty.status, "no_rows": "data-message-id=" not in empty.text})

    def _find_message_id(self, query: str) -> str | None:
        resp = self.t.request(
            "GET", "/api/ui/email/search-all?q=" + quote(query)
            + "&account=" + quote(self.fixture_account_id) + "&limit=20")
        if resp.status != 200:
            return None
        ids = find_attr_values(resp.text, "data-message-id")
        return ids[0] if ids else None

    def _draft_flow(self) -> None:
        acct = self.fixture_account_id
        created = self.t.request("POST", "/api/email/draft/auto", {
            "account_id": acct, "to": "alice@sample.com",
            "subject": "UAT 4752 Wave4 Draft",
            "body_text": "UAT 4752 Wave4 draft body.",
            "client_draft_key": "uat4752w4-draft",
        })
        body = created.json() if created.status == 200 else None
        draft_id = body.get("id") if isinstance(body, dict) else None
        ok = created.status == 200 and isinstance(draft_id, str) and _is_uuid(draft_id)
        self.add("w4_09_draft_auto_200", ok,
                 {"status": created.status, "draft_id_present": bool(draft_id)})
        if not ok:
            return
        fetched = self.t.request("GET", "/api/email/draft/" + quote(draft_id))
        draft = fetched.json() if fetched.status == 200 else None
        reopen_ok = (fetched.status == 200 and isinstance(draft, dict)
                     and draft.get("to") == "alice@sample.com"
                     and draft.get("subject") == "UAT 4752 Wave4 Draft"
                     and "UAT 4752 Wave4 draft body." in str(draft.get("body", "")))
        self.add("w4_09_draft_reopen", reopen_ok,
                 {"status": fetched.status, "fields_match": reopen_ok})
        removed = self.t.request("DELETE", "/api/email/draft/" + quote(draft_id))
        removed_body = removed.json() if removed.status == 200 else None
        self.add("w4_09_draft_delete", removed.status == 200
                 and isinstance(removed_body, dict) and removed_body.get("success") is True,
                 {"status": removed.status})

    def _send_flow(self) -> None:
        acct = self.fixture_account_id
        sent = self.t.request("POST", "/api/email/send", {
            "account_id": acct, "to": "alice@sample.com",
            "subject": "UAT 4752 Wave4 Send",
            "body": "<p>UAT 4752 Wave4 compose body.</p>", "is_html": True,
            "track_opens": False, "tracking_disclosure": False, "notify_opens": False,
        })
        sent_body = sent.json() if sent.status == 200 else None
        msg = sent_body.get("message") if isinstance(sent_body, dict) else None
        local_ok = (sent.status == 200 and isinstance(sent_body, dict)
                    and sent_body.get("success") is True
                    and isinstance(msg, str) and "local demo mailbox" in msg.lower())
        self.add("w4_11_compose_send_local_demo", local_ok,
                 {"status": sent.status, "local_demo_message": bool(local_ok)})
        compose_id = self._find_message_id("UAT 4752 Wave4 Send") if local_ok else None
        self.compose_message_id = compose_id
        self.add("w4_11_sent_visible", compose_id is not None,
                 {"message_id_found": compose_id is not None})
        reply = self.t.request("POST", "/api/email/send", {
            "account_id": acct, "to": "alice@sample.com",
            "subject": "Re: Welcome to General Bots",
            "body": "<p>UAT 4752 Wave4 Reply body.</p>", "is_html": True,
            "in_reply_to": "<fixture-welcome@generalbots.local>",
            "track_opens": False, "tracking_disclosure": False, "notify_opens": False,
        })
        reply_body = reply.json() if reply.status == 200 else None
        reply_msg = reply_body.get("message") if isinstance(reply_body, dict) else None
        reply_ok = (reply.status == 200 and isinstance(reply_body, dict)
                    and reply_body.get("success") is True
                    and isinstance(reply_msg, str) and "local demo mailbox" in reply_msg.lower())
        self.add("w4_13_reply_send_local_demo", reply_ok,
                 {"status": reply.status, "local_demo_message": bool(reply_ok)})
        reply_id = self._find_message_id("UAT 4752 Wave4 Reply") if reply_ok else None
        self.reply_message_id = reply_id
        self.add("w4_13_reply_visible", reply_id is not None,
                 {"message_id_found": reply_id is not None})
        queue = self.t.request("GET", "/api/email/queue")
        queue_body = queue.json() if queue.status == 200 else None
        data = queue_body.get("data") if isinstance(queue_body, dict) else None
        queued = data.get("queued") if isinstance(data, dict) else None
        dead = data.get("dead") if isinstance(data, dict) else None
        queue_ok = queue.status == 200 and (queued is None or queued == []) and (dead is None or dead == [])
        self.add("w4_10_queue_ok", queue_ok,
                 {"status": queue.status, "queued_empty": queued == [] if queued is not None else None})

    def run(self) -> dict:
        try:
            if self._preflight() and self._fixture_flow():
                self._primary_after_seed()
                self._signature_default()
                self._lists_read_search()
                self._draft_flow()
                self._send_flow()
                self._labels_rules_signatures()
                self._bulk_and_delete_flow()
            else:
                self.add("flow_blocked_by_preflight_or_fixture", False, {})
        except Wave4Error as error:
            self.add("live_api_error", False, {}, str(error))
        finally:
            if self.fixture_account_id:
                self._cleanup()
            else:
                self.add("cleanup_skipped_no_fixture", True,
                         {"reason": "fixture account was not created"})
        failed = [c["id"] for c in self.checks if c["verdict"] != "PASS"]
        report = {
            "schema": LIVE_SCHEMA,
            "issue": 4752,
            "mode": "live_api",
            "api_only": True,
            "loopback_only": True,
            "network_used": True,
            "live_uat_claimed": False,
            "browser_uat_claimed": False,
            "base_url": self.t.config["api_base"],
            "status": "PASS" if self.checks and not failed else "FAIL",
            "steps_executed": list(STEP_IDS_EXECUTED),
            "checks": self.checks,
            "failed_checks": failed,
            "fixture_account_cleaned": self.fixture_account_deleted,
            "residual_browser_steps": list(BROWSER_RESIDUAL_STEPS),
            "redaction_guard": {"passed": True},
            "note": "live-api verifies loopback API checks only; full browser UAT remains for the live CDP lane",
        }
        assert_no_secrets(report, "live report")
        return report



def run_live_api(transport) -> dict:
    report = LiveRunner(transport).run()
    assert_no_secrets(report, "live report")
    return report
