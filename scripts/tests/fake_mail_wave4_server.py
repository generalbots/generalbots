"""Stateful mocked HTTP server for scripts/tests/test_uat_mail_wave4.py (#4752)."""
from __future__ import annotations

import json
import re
import sys
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import uat_mail_wave4_lib as lib  # noqa: E402

NS = uuid.UUID("70002026-4752-0000-0000-000000000000")
REAL_ID = str(uuid.uuid5(NS, "real-account"))
FIXTURE_ID = str(uuid.uuid5(NS, "fixture-account"))


def uid(key):
    return str(uuid.uuid5(NS, key))


class FakeResponse:
    def __init__(self, status, payload):
        self.status = status
        self.payload = payload

    def read(self, limit):
        return self.payload[:limit]


class FakeMailServer:
    def __init__(self, second_delete=404, content_after=404, demote_primary=False,
                 default_404=False):
        self.requests = []
        self.second_delete = second_delete
        self.content_after = content_after
        self.demote_primary = demote_primary
        self.default_404 = default_404
        self.accounts = [{"id": REAL_ID, "email": "owner@example.invalid",
                          "display_name": "Owner", "is_primary": True,
                          "is_active": True}]
        self.fixture_created = False
        self.locale = "en"
        self.messages = {}
        self.drafts = {}
        self.labels = {}
        self.rules = {}
        self.signatures = {}
        self.folders = []
        self.seeded = False
        self.seed_locale = "en"
        self.sent_counter = 0

    def connection_class(self):
        server = self

        class FakeConnection:
            def __init__(self, host, port, timeout):
                assert host in ("127.0.0.1", "localhost", "::1"), host
                self.host, self.port, self.timeout = host, port, timeout
                self.status, self.payload = 500, b"{}"

            def request(self, method, path, body=None, headers=None):
                payload = (json.loads(body) if body else None)
                server.requests.append({"method": method, "path": path, "headers": dict(headers or {})})
                self.status, data = server.handle(method, path, payload, dict(headers or {}))
                if isinstance(data, str):
                    self.payload = data.encode("utf-8")
                elif isinstance(data, bytes):
                    self.payload = data
                else:
                    self.payload = json.dumps(data).encode("utf-8")

            def getresponse(self):
                return FakeResponse(self.status, self.payload)

            def close(self):
                pass

        return FakeConnection

    def seed_fixture(self, locale):
        first = not self.seeded
        if first:
            self.seeded = True
            self.fixture_created = True
            self.accounts.append({"id": FIXTURE_ID, "email": lib.DEMO_EMAIL,
                                  "display_name": "Demo Inbox",
                                  "is_primary": not bool(self.accounts) or self.demote_primary,
                                  "is_active": True})
            if self.demote_primary:
                for acct in self.accounts:
                    if acct["id"] == REAL_ID:
                        acct["is_primary"] = False
                    if acct["id"] == FIXTURE_ID:
                        acct["is_primary"] = True
            self.folders = ["Work", "Finance"]
            subjects = ["Welcome to General Bots", "Your invoice INV-2026-0001",
                        "Sprint planning invite", "Quarterly report ready",
                        "Project kickoff notes", "Receipt for office supplies",
                        "Re: Q3 planning follow-up", "Older project update"]
            folders = ["inbox", "inbox", "inbox", "inbox", "Work", "Finance", "sent", "archive"]
            for i, (subject, folder) in enumerate(zip(subjects, folders)):
                key = "msg-%d" % i
                self.messages[uid(key)] = {
                    "id": uid(key), "account_id": FIXTURE_ID, "folder": folder,
                    "subject": subject, "body": subject + " fixture body",
                    "thread_id": uid("thread-%d" % i), "is_read": i != 0,
                }
            self.messages[uid("msg-0")]["thread_id"] = uid("thread-welcome")
            self.labels = {
                uid("label-work"): {"id": uid("label-work"), "name": "Work", "color": "#3b82f6"},
                uid("label-finance"): {"id": uid("label-finance"), "name": "Finance", "color": "#f59e0b"},
                uid("label-personal"): {"id": uid("label-personal"), "name": "Personal", "color": "#22c55e"},
            }
            self.rules = {uid("rule-news"): {"id": uid("rule-news"), "name": "Archive newsletters",
                                             "is_active": True}}
            self.signatures = {uid("sig-default"): {"id": uid("sig-default"), "name": "Sample signature",
                                                    "is_default": True, "is_active": True}}
            self.drafts = {uid("draft-fixture"): {"id": uid("draft-fixture"), "account_id": FIXTURE_ID,
                                                  "to": "alice@sample.com", "subject": "Draft: follow-up on Q3 report",
                                                  "body": "fixture draft", "client_draft_key": None}}
        self.seed_locale = locale
        return {
            "fixture": "mail-mvp", "branch_id": str(uuid.uuid5(NS, "branch")),
            "locale": locale, "account_id": FIXTURE_ID, "mailbox_email": lib.DEMO_EMAIL,
            "messages": 8, "inbox": 4, "folders": 2, "labels": 3, "drafts": 1,
            "rules": 1, "signatures": 1, "created": 16 if first else 0,
            "delivery": "local_sent_only",
        }

    @staticmethod
    def account_id_from_headers(headers):
        cookie = headers.get("Cookie", "")
        return bool(cookie)

    def list_html(self, account, folder):
        if folder == "drafts":
            rows = [d for d in self.drafts.values()
                    if not account or d["account_id"] == account]
            if not rows:
                return '<div class="empty-state">empty</div>'
            return "".join(
                f'<div class="mail-item mail-item-draft" data-draft-id="{d["id"]}" '
                f'data-account-id="{d["account_id"]}"><div class="mail-subject">{d["subject"]}</div></div>'
                for d in rows)
        rows = [m for m in self.messages.values()
                if m["account_id"] == account and m["folder"].lower() == folder.lower()]
        if not rows:
            return '<div class="empty-state">empty</div>'
        return "".join(
            f'<div class="mail-item mail-item-thread" data-account-id="{m["account_id"]}" '
            f'data-thread-id="{m["thread_id"]}"><div class="mail-subject">{m["subject"]}</div></div>'
            for m in rows)

    def search_html(self, account, query):
        rows = [m for m in self.messages.values()
                if (not account or m["account_id"] == account)
                and (not query or query.lower() in (m["subject"] + " " + m["body"]).lower())]
        if not rows:
            return '<div class="empty-state" role="status">No messages match</div>'
        return "".join(
            f'<div class="mail-item mail-item-single" data-account-id="{m["account_id"]}" '
            f'data-message-id="{m["id"]}"><div class="mail-subject">{m["subject"]}</div></div>'
            for m in rows)

    def handle(self, method, path, body, headers):
        parsed = urlsplit(path)
        route = parsed.path
        qs = parse_qs(parsed.query)
        authed = self.account_id_from_headers(headers)
        if route == "/api/product":
            return 200, {"commit": "w4test", "apps": ["mail"], "compiled_features": ["mail"]}
        if route == "/api/auth/me":
            return (200, {"id": "user-1"}) if authed else (401, {})
        if not authed and route != "/api/ui/email/fixture":
            return 401, {"error": "missing_token"}
        if route == "/api/ui/email/fixture" and method == "POST":
            if not authed:
                return 401, {"error": "missing_token", "message": "Authentication token is required"}
            return 200, self.seed_fixture(qs.get("locale", ["en"])[0])
        if route == "/api/email/accounts" and method == "GET":
            return 200, {"success": True, "data": [a for a in self.accounts if a["is_active"]]}
        match = re.fullmatch(r"/api/email/accounts/([0-9a-f-]+)", route)
        if match and method == "DELETE":
            target = next((a for a in self.accounts if a["id"] == match.group(1)), None)
            if target:
                target["is_active"] = False
                real = [a for a in self.accounts if a["is_active"] and a["id"] != FIXTURE_ID]
                if real and not any(a["is_primary"] for a in real):
                    real[0]["is_primary"] = True
            return 200, {"success": True, "message": "Email account deleted"}
        if route == "/api/email/signatures" and method == "GET":
            active = [s for s in self.signatures.values() if s["is_active"]]
            active.sort(key=lambda s: (not s["is_default"], s["name"]))
            return 200, {"signatures": active}
        if route == "/api/email/signatures" and method == "POST":
            sig_id = uid("sig-created-%d" % len(self.signatures))
            self.signatures[sig_id] = {"id": sig_id, "name": body["name"],
                                       "is_default": bool(body.get("is_default")),
                                       "is_active": True}
            return 200, {"success": True, "id": sig_id, "name": body["name"], "has_image": False}
        if route == "/api/email/signatures/default" and method == "GET":
            if self.default_404:
                return 404, {"signature": None}
            default = next((s for s in self.signatures.values()
                            if s["is_active"] and s["is_default"]), None)
            if default is None:
                return 404, {"signature": None}
            return 200, dict(default)
        match = re.fullmatch(r"/api/email/signatures/([0-9a-f-]+)", route)
        if match:
            target = self.signatures.get(match.group(1))
            if method == "PUT" and target:
                if body.get("is_default") is True:
                    for s in self.signatures.values():
                        s["is_default"] = False
                target["is_default"] = bool(body.get("is_default", target["is_default"]))
                return 200, {"success": True, "id": target["id"]}
            if method == "DELETE" and target:
                target["is_active"] = False
                return 200, {"success": True, "id": target["id"]}
            return 404, {"success": False, "error": "Signature not found"}
        if route == "/api/ui/email/labels" and method == "GET":
            html = "".join(
                f'<button type="button" class="label-item" data-label-id="{l["id"]}" '
                f'data-label-name="{l["name"]}"><span>{l["name"]}</span></button>'
                for l in self.labels.values())
            return 200, html
        if route == "/api/email/labels" and method == "POST":
            lid = uid("label-created-%d" % len(self.labels))
            self.labels[lid] = {"id": lid, "name": body["name"], "color": body["color"]}
            return 200, {"success": True, "message": "Label created"}
        if route == "/api/email/labels/delete" and method == "POST":
            lid = body.get("label_id")
            if lid in self.labels:
                del self.labels[lid]
                return 200, {"success": True}
            return 200, {"success": False}
        if route == "/api/ui/email/rules" and method == "GET":
            html = "".join(
                f'<div class="rule-item" data-rule-id="{r["id"]}"><div class="rule-header">'
                f'<span class="rule-name">{r["name"]}</span></div></div>'
                for r in self.rules.values())
            return 200, html
        if route == "/api/email/rules" and method == "POST":
            rid = uid("rule-created-%d" % len(self.rules))
            self.rules[rid] = {"id": rid, "name": body["name"], "is_active": True}
            return 200, {"success": True, "name": body["name"]}
        match = re.fullmatch(r"/api/email/rules/([0-9a-f-]+)/enabled", route)
        if match and method == "POST":
            rule = self.rules.get(match.group(1))
            if not rule:
                return 404, {"success": False}
            rule["is_active"] = bool(body.get("is_active"))
            return 200, {"success": True, "is_active": rule["is_active"]}
        match = re.fullmatch(r"/api/email/rules/([0-9a-f-]+)", route)
        if match and method == "DELETE":
            if match.group(1) in self.rules:
                del self.rules[match.group(1)]
                return 200, {"success": True, "id": match.group(1)}
            return 404, {"success": False, "error": "Rule not found"}
        if route == "/api/ui/email/list" and method == "GET":
            folder = qs.get("folder", ["inbox"])[0]
            account = qs.get("account", [FIXTURE_ID])[0]
            return 200, self.list_html(account, folder)
        if route == "/api/ui/email/search-all" and method == "GET":
            account = qs.get("account", [FIXTURE_ID])[0]
            return 200, self.search_html(account, qs.get("q", [""])[0])
        if route == "/api/ui/email/folders" and method == "GET":
            html = '<button class="nav-item" data-folder="inbox">Inbox</button>'
            html += "".join(f'<button class="nav-item" data-folder="{f}" data-custom="true">{f}</button>'
                            for f in self.folders)
            return 200, html
        match = re.fullmatch(r"/api/ui/email/thread/([0-9a-f-]+)", route)
        if match and method == "GET":
            rows = [m for m in self.messages.values() if m["thread_id"] == match.group(1)]
            if not rows:
                return 404, "<div>not found</div>"
            return 200, '<div class="thread-view">' + "".join(
                f'<details class="thread-message" data-id="{m["id"]}">{m["subject"]}</details>'
                for m in rows) + '</div>'
        match = re.fullmatch(r"/api/ui/email/content/([0-9a-f-]+)", route)
        if match and method == "GET":
            if match.group(1) in self.messages:
                return 200, "<div>message</div>"
            return self.content_after, '<div class="empty-state"><h3>Email not found</h3></div>'
        match = re.fullmatch(r"/api/ui/email/([0-9a-f-]+)/delete", route)
        if match and method == "DELETE":
            if match.group(1) in self.messages:
                del self.messages[match.group(1)]
                return 200, '<div class="success-message"><p>Email deleted</p></div>'
            return self.second_delete, '<div class="empty-state"><h3>Email not found</h3></div>'
        if route == "/api/email/draft/auto" and method == "POST":
            key = body.get("client_draft_key")
            existing = next((d for d in self.drafts.values()
                             if key and d.get("client_draft_key") == key), None)
            did = existing["id"] if existing else uid("draft-created-%d" % len(self.drafts))
            self.drafts[did] = {"id": did, "account_id": body["account_id"],
                                "to": body["to"], "subject": body.get("subject", ""),
                                "body": body.get("body_text", ""), "client_draft_key": key}
            return 200, {"id": did, "updated_at": "2026-12-30T00:00:00Z"}
        match = re.fullmatch(r"/api/email/draft/([0-9a-f-]+)", route)
        if match:
            if method == "GET" and match.group(1) in self.drafts:
                return 200, self.drafts[match.group(1)]
            if method == "DELETE" and match.group(1) in self.drafts:
                del self.drafts[match.group(1)]
                return 200, {"success": True, "id": match.group(1)}
            return 404, "Draft not found"
        if route == "/api/email/send" and method == "POST":
            self.sent_counter += 1
            mid = uid("sent-%d" % self.sent_counter)
            thread = uid("thread-welcome") if body.get("in_reply_to") else uid("sent-thread-%d" % self.sent_counter)
            self.messages[mid] = {"id": mid, "account_id": body["account_id"], "folder": "Sent",
                                  "subject": body["subject"], "body": body.get("body", ""),
                                  "thread_id": thread, "is_read": True}
            return 200, {"success": True, "message": "Saved to Sent in the local demo mailbox. No external message was sent."}
        if route == "/api/email/bulk/archive" and method == "POST":
            archived = []
            for mid in body["ids"]:
                msg = self.messages.get(mid)
                if msg:
                    archived.append({"id": mid, "folder": msg["folder"], "is_read": False})
                    msg["folder"] = "archive"
            return 200, {"success": True, "data": {"archived": archived}, "message": "Archived"}
        if route == "/api/email/bulk/restore" and method == "POST":
            restored = 0
            for entry in body["entries"]:
                msg = self.messages.get(entry["id"])
                if msg:
                    msg["folder"] = entry["folder"]
                    restored += 1
            return 200, {"success": True, "data": {"restored": restored, "failed": []}, "message": "Restored"}
        if route == "/api/email/bulk/delete" and method == "POST":
            for mid in body["ids"]:
                if mid in self.messages:
                    self.messages[mid]["folder"] = "trash"
            return 200, {"success": True, "data": None, "message": "Emails deleted successfully"}
        if route == "/api/email/queue" and method == "GET":
            return 200, {"success": True, "data": {"now": 0, "queued": [], "dead": []}}
        if route == "/api/email/folders/delete" and method == "POST":
            name = body.get("name")
            moved = 0
            for msg in self.messages.values():
                if msg["account_id"] == body.get("account_id") and msg["folder"] == name:
                    msg["folder"] = "trash"
                    moved += 1
            if name in self.folders:
                self.folders.remove(name)
            return 200, {"success": True, "data": {"folder": name, "moved": moved, "local_only": True}}
        return 404, {"error": "unexpected route", "route": route, "method": method}
