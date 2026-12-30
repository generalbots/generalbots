#!/usr/bin/env python3
"""Deterministic offline-first fixture/provisioning helper for #3705/#3716.
Default mode is a network-free, secrets-free --dry-run/--plan that prints the
identities, saved workbook seed, controlled conflict/offline/latency scenarios
and relative provisioning steps as JSON. --provision is the only mutating
mode: it requires an explicit loopback http://localhost:<port> API, a
local/test BOTSERVER_ENV and owner-only local UAT browser cookie files. It
never stores cookies, passwords or tokens in the output manifest.
"""
from __future__ import annotations
import argparse
import copy
import hashlib
import http.client
import json
import os
import re
import stat
import sys
import uuid
from pathlib import Path
from urllib.parse import urlsplit
SCHEMA = "gb-office-collab-fixture/v1"
WORKBOOK_SCHEMA = "gb-sheet-workbook-fixture/v1"
ISSUE, ISSUES = 3705, (3705, 3716)
WORKBOOK_ID = "wb-3705-five-editors"
WORKSPACE_SLUG = "uat-3705-office-collab"
NAMESPACE = uuid.uuid5(uuid.NAMESPACE_DNS, "gb-uat:office-collab:3705")
MAX_CONFIG_BYTES, MAX_REQUESTS, DEFAULT_MAX_REQUESTS = 32 * 1024, 64, 24
DEFAULT_TIMEOUT_S, MIN_TIMEOUT_S, MAX_TIMEOUT_S = 10, 1, 15
MAX_LATENCY_MS, MAX_COOKIE_BYTES, MAX_RESPONSE_BYTES = 5000, 64 * 1024, 256 * 1024
OWNER_SCOPES = ("sheet:read", "sheet:write", "sheet:comment", "sheet:share", "collab:presence", "collab:connect")
EDITOR_SCOPES = ("sheet:read", "sheet:write", "sheet:comment", "collab:presence", "collab:connect")
OBSERVER_SCOPES = ("sheet:read",)
IDENTITY_SPECS = (
    ("alice", "alice-3705", "Alice", "owner", OWNER_SCOPES, "owner", False),
    ("bob", "bob-3705", "Bob", "editor", EDITOR_SCOPES, "edit", False),
    ("carol", "carol-3705", "Carol", "editor", EDITOR_SCOPES, "edit", False),
    ("dave", "dave-3705", "Dave", "editor", EDITOR_SCOPES, "edit", False),
    ("erin", "erin-3705", "Erin", "editor", EDITOR_SCOPES, "edit", False),
    ("observer", "observer-3705", "Olga", "observer", OBSERVER_SCOPES, "view", True),
)
LATENCY_PROFILES = {
    "zero": {"write_ack_ms": 0, "broadcast_ms": 0, "save_ms": 0, "reconnect_ms": 0},
    "local": {"write_ack_ms": 75, "broadcast_ms": 125, "save_ms": 250, "reconnect_ms": 2000},
    "slow": {"write_ack_ms": 250, "broadcast_ms": 500, "save_ms": 1000, "reconnect_ms": 4000},
}
ALLOWED_CONFIG_KEYS = {"api_base", "latency_profile", "max_requests", "timeout_s"}
FORBIDDEN_KEY_FRAGMENTS = (
    "password", "passwd", "secret", "token", "authorization", "cookie",
    "credential", "private_key", "api_key", "apikey", "bearer",
)
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN [A-Z ]+PRIVATE KEY-----"),
    re.compile(r"\bBearer\s+[A-Za-z0-9._~+/-]{8,}"),
    re.compile(r"\b(?:gh[pousr]|glpat)_[A-Za-z0-9_-]{12,}"),
    re.compile(r"\bsk-[A-Za-z0-9_-]{12,}"),
    re.compile(r"\beyJ[A-Za-z0-9_-]{12,}\.[A-Za-z0-9_-]{8,}"),
    re.compile(r"[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@", re.I),
    re.compile(r"(?i)\b(?:password|passwd|token|secret|api[_-]?key|authorization)\s*[:=]\s*\S+"),
)
class FixtureError(ValueError):
    """Safe, secrets-free validation or provisioning failure."""
def uuid_for(kind: str, name: str) -> str:
    return str(uuid.uuid5(NAMESPACE, f"{kind}:{name}"))
def default_config() -> dict:
    return {"api_base": None, "latency_profile": "local", "max_requests": DEFAULT_MAX_REQUESTS,
            "timeout_s": DEFAULT_TIMEOUT_S}
def find_secret_leaks(value, path: str = "$") -> list[str]:
    """Return paths of forbidden keys or secret-looking strings, never values."""
    leaks: list[str] = []
    if isinstance(value, dict):
        for key, item in value.items():
            if any(fragment in str(key).lower() for fragment in FORBIDDEN_KEY_FRAGMENTS):
                leaks.append(f"{path}.{key}: forbidden key name")
            leaks.extend(find_secret_leaks(item, f"{path}.{key}"))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            leaks.extend(find_secret_leaks(item, f"{path}[{index}]"))
    elif isinstance(value, str) and any(pattern.search(value) for pattern in SECRET_PATTERNS):
        leaks.append(f"{path}: secret-like value")
    return leaks
def assert_no_secrets(value, label: str) -> None:
    if leaks := find_secret_leaks(value):
        raise FixtureError(f"{label} contains secret-like data at " + ", ".join(leaks[:4]))
def validate_loopback_url(url) -> str:
    if not isinstance(url, str) or not url or len(url) > 200:
        raise FixtureError("api_base must be a non-empty loopback URL")
    parts = urlsplit(url)
    if parts.scheme != "http":
        raise FixtureError("api_base must use plain http on the local stack")
    if parts.username or parts.password or parts.query or parts.fragment or parts.path not in ("", "/"):
        raise FixtureError("api_base must not carry credentials, query, fragment or path")
    if parts.hostname not in ("localhost", "127.0.0.1", "::1"):
        raise FixtureError("api_base must be localhost, 127.0.0.1 or ::1")
    try:
        port = parts.port
    except ValueError as error:
        raise FixtureError("api_base has an invalid port") from error
    if port is None or not (1 <= port <= 65535):
        raise FixtureError("api_base requires an explicit valid port")
    shown = f"[{parts.hostname}]" if ":" in parts.hostname else parts.hostname
    return f"http://{shown}:{port}"
def _bounded_regular_meta(path: Path, label: str, limit: int):
    try:
        meta = path.lstat()
    except OSError as error:
        raise FixtureError(f"cannot read {label}: {path}") from error
    if stat.S_ISLNK(meta.st_mode) or not stat.S_ISREG(meta.st_mode):
        raise FixtureError(f"{label} must be a regular file")
    if meta.st_size > limit:
        raise FixtureError(f"{label} exceeds {limit} bytes")
    return meta
def validate_config(config: dict) -> dict:
    if not isinstance(config, dict): raise FixtureError("config must be a JSON object")
    unknown = set(config) - ALLOWED_CONFIG_KEYS
    if unknown: raise FixtureError("unsupported config key(s): " + ", ".join(sorted(unknown)))
    merged = default_config()
    merged.update(config)
    if merged["latency_profile"] not in LATENCY_PROFILES:
        raise FixtureError("latency_profile must be zero, local or slow")
    requests, timeout = merged["max_requests"], merged["timeout_s"]
    if isinstance(requests, bool) or not isinstance(requests, int) or not (1 <= requests <= MAX_REQUESTS):
        raise FixtureError(f"max_requests must be an integer in 1..{MAX_REQUESTS}")
    if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not (MIN_TIMEOUT_S <= timeout <= MAX_TIMEOUT_S):
        raise FixtureError(f"timeout_s must be in {MIN_TIMEOUT_S}..{MAX_TIMEOUT_S}")
    merged["timeout_s"] = int(timeout) if float(timeout).is_integer() else float(timeout)
    if merged["api_base"] is not None:
        merged["api_base"] = validate_loopback_url(merged["api_base"])
    return merged
def load_config(path) -> dict:
    if path is None:
        return default_config()
    source = Path(path)
    _bounded_regular_meta(source, "config", MAX_CONFIG_BYTES)
    try:
        data = json.loads(source.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise FixtureError("config must be valid UTF-8 JSON") from error
    if not isinstance(data, dict): raise FixtureError("config must be a JSON object")
    assert_no_secrets(data, "config")
    return validate_config(data)
def identities() -> list[dict]:
    rows = []
    for key, profile, name, role, scopes, acl, read_only in IDENTITY_SPECS:
        rows.append({
            "key": key, "profile": profile, "name": name, "email": f"{profile}@example.test",
            "fixture_user_id": uuid_for("identity", profile), "role": role, "scopes": list(scopes),
            "workbook_acl": acl, "read_only": read_only, "can_edit": not read_only,
        })
    return rows
def workbook_fixture() -> dict:
    people = {item["key"]: item for item in identities()}
    return {
        "schema": WORKBOOK_SCHEMA, "id": WORKBOOK_ID, "name": "Five editors",
        "owner": people["alice"]["profile"],
        "saved": {"saved": True, "revision": 1, "saved_at": "2026-01-01T00:00:00Z", "drive_id": uuid_for("drive", WORKBOOK_ID)},
        "acl": {item["profile"]: item["workbook_acl"] for item in people.values()},
        "worksheets": [
            {"name": "Inputs", "data": {
                "0,0": {"value": "1", "formula": None, "style": {"bold": True}},
                "0,1": {"value": "2", "formula": None},
                "1,0": {"value": "3", "formula": None},
                "1,1": {"value": "4", "formula": None},
                "2,0": {"value": "seed-a", "formula": None},
            }},
            {"name": "Summary", "data": {
                "0,0": {"value": "10", "formula": None},
                "0,1": {"value": "20", "formula": "=A1*2", "style": {"italic": True}},
            }},
        ],
        "comments": [
            {"id": "c1", "worksheet": 0, "worksheet_name": "Inputs", "row": 0, "col": 0,
             "cell": "A1", "author": people["alice"]["profile"], "text": "seed comment", "resolved": False},
            {"id": "c2", "worksheet": 1, "worksheet_name": "Summary", "row": 0, "col": 1,
             "cell": "B1", "author": people["bob"]["profile"],
             "text": "seeded formula must stay deterministic", "resolved": False},
        ],
        "import_identity": {"bucket": "fixture", "path": "five-editors.xlsx", "bytes": 2048},
    }
def canonical_hash(value) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")).hexdigest()
def scenario_plan(latency_profile: str = "local") -> dict:
    latency = {"profile": latency_profile, "unit": "ms", "max_latency_ms": MAX_LATENCY_MS, "bounded": True}
    latency.update(LATENCY_PROFILES[latency_profile])
    delays = ("write_ack_ms", "broadcast_ms", "save_ms", "reconnect_ms")
    if any(latency[key] > MAX_LATENCY_MS for key in delays):
        raise FixtureError("latency profile exceeds the bounded maximum")
    scenarios = [
        {"id": "S1-cold-open-presence", "issue": 3705, "kind": "presence", "actors": ["alice", "bob", "carol", "dave", "erin", "observer"],
         "steps": [{"action": "load_saved_workbook", "workbook": WORKBOOK_ID, "clients": 6}, {"action": "assert_presence", "actor": "alice", "other_identities": 5}],
         "expected": {"materializations": 1, "loads": 6, "presence_other_identities": 5, "observer_read_only": True}},
        {"id": "S2-conflict-take-theirs", "issue": 3705, "kind": "conflict", "actors": ["alice", "bob"], "cell": "Inputs!D1",
         "steps": [{"actor": "alice", "action": "write", "value": "A-first"}, {"actor": "bob", "action": "stale_write", "value": "B-loses"},
                   {"actor": "bob", "action": "resolve_conflict", "choice": "take_theirs"}],
         "expected": {"stale": True, "conflict_actor": "alice", "final_value": "A-first"}},
        {"id": "S3-conflict-keep-mine", "issue": 3705, "kind": "conflict", "actors": ["alice", "bob"], "cell": "Inputs!D2",
         "steps": [{"actor": "alice", "action": "write", "value": "A-second"}, {"actor": "bob", "action": "stale_write", "value": "B-second"},
                   {"actor": "bob", "action": "resolve_conflict", "choice": "keep_mine"}],
         "expected": {"stale": True, "rebased": True, "final_value": "B-second", "seq_gt_conflict_seq": True}},
        {"id": "S4-offline-replay", "issue": 3716, "kind": "offline", "actors": ["erin", "carol"],
         "steps": [{"actor": "erin", "action": "disconnect"}, {"actor": "erin", "action": "offline_edit", "cell": "Inputs!B1", "value": "offline-intent", "queued": 1},
                   {"actor": "carol", "action": "online_write", "cell": "Summary!B1", "value": "peer-online"},
                   {"actor": "erin", "action": "reconnect", "advance_ms": 29000, "backoff_window_ms": 2000}],
         "expected": {"offline_replay_frames": 1, "queue_after": 0, "converged": "offline-intent"}},
        {"id": "S5-resync-required", "issue": 3716, "kind": "resync", "actors": ["erin", "alice"],
         "steps": [{"action": "force_resync_required", "reason": "retained_tail_truncated"},
                   {"action": "reconcile_ops", "method": "GET", "path": "/api/sheet/" + WORKBOOK_ID + "/ops?since={cursor}"},
                   {"action": "reload_authoritative_workbook"}],
         "expected": {"reconcile_before_flush": True, "duplicate_replay": 0, "authoritative_reload": True}},
        {"id": "S6-observer-read-only", "issue": 3705, "kind": "read_only", "actors": ["observer"],
         "steps": [{"actor": "observer", "action": "load_saved_workbook", "can_read": True},
                   {"actor": "observer", "action": "write_probe", "cell": "Inputs!C3", "value": "observer-write"}],
         "expected": {"read_only": True, "write_allowed": False, "http_status": 403, "value_unchanged": "seed-a"}},
        {"id": "S7-latency-save", "issue": 3705, "kind": "latency", "actors": ["alice", "carol"], "latency_ref": latency_profile,
         "steps": [{"action": "inject_latency", "delays": ["write_ack_ms", "broadcast_ms", "save_ms"]},
                   {"actor": "alice", "action": "edit", "cell": "Inputs!A10", "value": "acked-before-durable"},
                   {"action": "save", "wait_for_pending": True}, {"action": "restart_and_reload", "clients": 6}],
         "expected": {"save_waits_for_pending": True, "durable": True, "converged_clients": 6}},
    ]
    return {"latency": latency, "scenarios": scenarios}
def _cell_rows(cells: dict) -> list[list[str]]:
    bounds = [(int(key.split(",")[0]), int(key.split(",")[1])) for key in cells]
    rows = [["" for _ in range(max(col for _, col in bounds) + 1)] for _ in range(max(row for row, _ in bounds) + 1)]
    for key, cell in cells.items():
        row, col = (int(part) for part in key.split(","))
        rows[row][col] = str(cell.get("value", ""))
    return rows
def provisioning_plan(workbook: dict, people: list[dict]) -> list[dict]:
    input_cells, summary_cells = workbook["worksheets"][0]["data"], workbook["worksheets"][1]["data"]
    steps = [
        {"step": "create_workbook", "actor": "alice", "method": "POST", "path": "/api/sheet/new",
         "body": {"title": workbook["name"], "rows": _cell_rows(input_cells), "styles": {"0,0": {"bold": True}}}, "expect": {"status": [200, 201]}},
        {"step": "add_summary_worksheet", "actor": "alice", "method": "POST", "path": "/api/sheet/worksheets/add",
         "body": {"id": "$sheet_id"}, "expect": {"status": [200, 201]}},
    ]
    for key in sorted(summary_cells):
        row, col = (int(part) for part in key.split(","))
        cell = summary_cells[key]
        body = {"sheet_id": "$sheet_id", "worksheet_index": 1, "row": row, "col": col, "value": str(cell.get("value", ""))}
        if cell.get("formula"):
            body["formula"] = cell["formula"]
        steps.append({"step": f"seed_summary_{row}_{col}", "actor": "alice", "method": "POST", "path": "/api/sheet/cell", "body": body, "expect": {"status": [200]}})
    for ws, rng, style, name in ((0, "A1", {"bold": True}, "seed_style_inputs_a1"), (1, "B1", {"italic": True}, "seed_style_summary_b1")):
        steps.append({"step": name, "actor": "alice", "method": "POST", "path": "/api/sheet/format",
                      "body": {"sheet_id": "$sheet_id", "worksheet_index": ws, "range": rng, "style": style}, "expect": {"status": [200]}})
    for comment in workbook["comments"]:
        body = {"sheet_id": "$sheet_id", "worksheet_index": comment["worksheet"], "row": comment["row"], "col": comment["col"], "content": comment["text"]}
        steps.append({"step": f"seed_comment_{comment['id']}", "actor": "alice", "method": "POST", "path": "/api/sheet/comment", "body": body, "expect": {"status": [200]}})
    for person in people:
        if person["key"] != "alice":
            steps.append({"step": f"share_{person['key']}", "actor": "alice", "method": "POST", "path": "/api/sheet/share",
                          "body": {"sheet_id": "$sheet_id", "email": person["email"], "permission": "edit" if person["can_edit"] else "view"},
                          "expect": {"status": [200]}})
    steps.extend([
        {"step": "observer_load", "actor": "observer", "method": "GET", "path": "/api/sheet/load?id=$sheet_id", "expect": {"status": [200]}},
        {"step": "observer_write_probe", "actor": "observer", "method": "POST", "path": "/api/sheet/cell",
         "body": {"sheet_id": "$sheet_id", "worksheet_index": 0, "row": 2, "col": 2, "value": "observer-write"},
         "expect": {"status": [403], "error_any": ["Access denied", "sheet_acl_denied", "insufficient-role", "forbidden"]}},
        {"step": "save_workbook", "actor": "alice", "method": "POST", "path": "/api/sheet/save",
         "body": {"id": "$sheet_id", "name": workbook["name"], "action": "save"}, "expect": {"status": [200, 201]}},
    ])
    return steps
def build_manifest(config: dict | None = None) -> dict:
    cfg = validate_config(config or {})
    people, workbook = identities(), workbook_fixture()
    steps = provisioning_plan(workbook, people)
    if len(steps) > cfg["max_requests"]:
        raise FixtureError(f"provisioning plan ({len(steps)} steps) exceeds max_requests={cfg['max_requests']}")
    manifest = {
        "schema": SCHEMA, "issue": ISSUE, "issues": list(ISSUES),
        "kind": "five-editor-office-collab-uat-fixture", "live_uat_claimed": False,
        "mode": "dry-run", "network_used": False, "workspace_slug": WORKSPACE_SLUG,
        "namespace": str(NAMESPACE), "branch_id": uuid_for("branch", WORKSPACE_SLUG),
        "identities": people,
        "identity_summary": {
            "total": len(people), "editors": sum(1 for item in people if item["can_edit"]),
            "observers": sum(1 for item in people if item["read_only"]),
            "read_only_profiles": [item["profile"] for item in people if item["read_only"]],
        },
        "workbook": workbook, "workbook_hash": canonical_hash(workbook),
        "scenario_plan": scenario_plan(cfg["latency_profile"]),
        "provisioning": {"api_base": cfg["api_base"], "max_requests": cfg["max_requests"],
                         "timeout_s": cfg["timeout_s"], "plan": steps},
        "provisioning_result": {"applied": False, "requests": 0, "mode": "dry-run"},
    }
    assert_no_secrets(manifest, "manifest")
    return manifest
def render_manifest(manifest: dict) -> str:
    assert_no_secrets(manifest, "manifest")
    return json.dumps(manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
def _substitute(value, context: dict):
    if isinstance(value, str):
        result = value
        for key, replacement in context.items():
            result = result.replace(f"${key}", str(replacement))
        if "$sheet_id" in result:
            raise FixtureError("provisioning step references an unresolved sheet id")
        return result
    if isinstance(value, dict):
        return {key: _substitute(item, context) for key, item in value.items()}
    if isinstance(value, list):
        return [_substitute(item, context) for item in value]
    return value
def apply_provisioning(manifest: dict, transport) -> dict:
    context: dict[str, str] = {}
    observer_status = None
    steps = manifest["provisioning"]["plan"]
    for step in steps:
        body = _substitute(step.get("body"), context) if "body" in step else None
        status, data = transport.request(step["actor"], step["method"], _substitute(step["path"], context), body)
        expected = step["expect"]
        if status not in expected["status"]:
            raise FixtureError(f"{step['step']}: unexpected HTTP {status}")
        text = data if isinstance(data, str) else json.dumps(data, sort_keys=True)
        if expected.get("error_any") and not any(term.lower() in text.lower() for term in expected["error_any"]):
            raise FixtureError(f"{step['step']}: expected refusal reason was not observed")
        if step["step"] == "create_workbook":
            sheet_id = data.get("id") if isinstance(data, dict) else None
            if not isinstance(sheet_id, str) or not sheet_id:
                raise FixtureError("create_workbook response is missing a string id")
            context["sheet_id"] = sheet_id
        if step["step"] == "observer_write_probe":
            observer_status = status
    if observer_status != 403:
        raise FixtureError("observer read-only provisioning probe was not verified")
    result = copy.deepcopy(manifest)
    result["mode"], result["network_used"] = "provision", True
    result["provisioning_result"] = {
        "applied": True, "mode": "provision", "requests": len(steps), "sheet_id": context.get("sheet_id"),
        "observer_write_status": observer_status, "observer_write_denied": True,
    }
    assert_no_secrets(result, "manifest")
    return result
def _load_cookie_header(path: Path) -> str:
    meta = _bounded_regular_meta(path, "local UAT cookie file", MAX_COOKIE_BYTES)
    if meta.st_uid != os.getuid() or meta.st_mode & 0o077:
        raise FixtureError("cookie file must be owner-only (0600/0700 parent)")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise FixtureError("cookie file is not valid JSON") from error
    if not isinstance(data, list):
        raise FixtureError("cookie file must be a list of local browser cookies")
    pairs = []
    for item in data:
        if not isinstance(item, dict) or str(item.get("domain", "")).lstrip(".") not in ("localhost", "127.0.0.1", "::1"):
            continue
        name, value = item.get("name"), item.get("value")
        if isinstance(name, str) and isinstance(value, str) and name and not any(ch in name + value for ch in "\r\n;"):
            pairs.append(f"{name}={value}")
    if not pairs: raise FixtureError("cookie file has no loopback cookies")
    return "; ".join(pairs)
def load_cookie_dir(cookie_dir, required_actors) -> dict:
    root = Path(cookie_dir)
    if not root.is_dir():
        raise FixtureError("cookie_dir must be a directory of local UAT browser profiles")
    headers = {}
    for actor in required_actors:
        candidates = [root / actor / "Cookies.json", root / f"{actor}-3705" / "Cookies.json"]
        found = next((path for path in candidates if path.exists()), None)
        if found is None:
            raise FixtureError(f"cookie_dir is missing a Cookies.json for actor {actor}")
        headers[actor] = _load_cookie_header(found)
    return headers
class LoopbackTransport:
    """Bounded stdlib HTTP transport for the explicitly requested --provision."""
    def __init__(self, api_base: str, cookies: dict, timeout_s: float = DEFAULT_TIMEOUT_S,
                 max_requests: int = DEFAULT_MAX_REQUESTS):
        self.api_base = validate_loopback_url(api_base)
        if isinstance(max_requests, bool) or not isinstance(max_requests, int) or not (1 <= max_requests <= MAX_REQUESTS):
            raise FixtureError("transport max_requests is out of bounds")
        if not (MIN_TIMEOUT_S <= timeout_s <= MAX_TIMEOUT_S):
            raise FixtureError("transport timeout is out of bounds")
        parts = urlsplit(self.api_base)
        self.host, self.port, self.timeout_s = parts.hostname, parts.port, float(timeout_s)
        self.max_requests, self.requests, self._cookies = max_requests, 0, dict(cookies)
    def request(self, actor: str, method: str, path: str, body=None):
        if self.requests >= self.max_requests:
            raise FixtureError("provisioning request budget exceeded")
        if method not in ("GET", "POST") or not isinstance(path, str) or not path.startswith("/api/") or "://" in path or any(ch in path for ch in "\r\n "):
            raise FixtureError("provisioning method/path must be a local /api/ GET or POST")
        payload, headers = None, {"Accept": "application/json"}
        if body is not None:
            payload = json.dumps(body, separators=(",", ":"), sort_keys=True).encode("utf-8")
            headers["Content-Type"] = "application/json"
        if actor in self._cookies:
            headers["Cookie"] = self._cookies[actor]
        self.requests += 1
        connection = http.client.HTTPConnection(self.host, self.port, timeout=self.timeout_s)
        try:
            connection.request(method, path, body=payload, headers=headers)
            response = connection.getresponse()
            raw, status = response.read(MAX_RESPONSE_BYTES + 1), response.status
        except OSError as error:
            raise FixtureError(f"local API request failed: {error.__class__.__name__}") from error
        finally:
            connection.close()
        if len(raw) > MAX_RESPONSE_BYTES:
            raise FixtureError("local API response exceeds the bounded size")
        text = raw.decode("utf-8", errors="replace")
        try:
            return status, json.loads(text)
        except json.JSONDecodeError:
            return status, text
def _parse_args(argv=None):
    parser = argparse.ArgumentParser(description="Deterministic #3705/#3716 five-editor office collaboration fixture helper")
    parser.add_argument("--plan", "--dry-run", dest="plan", action="store_true", help="emit the network-free dry-run plan (default)")
    parser.add_argument("--provision", action="store_true", help="apply the bounded plan to a loopback local API")
    parser.add_argument("--config", help="bounded secrets-free JSON config")
    parser.add_argument("--api-base", help="explicit loopback local API base for --provision")
    parser.add_argument("--cookie-dir", help="directory of owner-only local UAT browser profiles with Cookies.json")
    parser.add_argument("--latency-profile", choices=sorted(LATENCY_PROFILES), help="controlled latency profile")
    parser.add_argument("--output", default="-", help="manifest output path, or - for stdout")
    return parser.parse_args(argv)
def main(argv=None) -> int:
    args = _parse_args(argv)
    try:
        if (args.provision and args.plan) or (not args.provision and args.cookie_dir):
            raise FixtureError("--provision cannot be combined with --plan/--dry-run; --cookie-dir requires --provision")
        config = load_config(args.config)
        if args.latency_profile:
            config["latency_profile"] = args.latency_profile
        if args.api_base is not None:
            config["api_base"] = validate_loopback_url(args.api_base)
        config = validate_config(config)
        manifest = build_manifest(config)
        if args.provision:
            if os.environ.get("BOTSERVER_ENV", "development") not in {"development", "local", "test"}:
                raise FixtureError("--provision is restricted to development/local/test environments")
            if not config["api_base"]:
                raise FixtureError("--provision requires --api-base or config.api_base on loopback")
            if not args.cookie_dir:
                raise FixtureError("--provision requires --cookie-dir with local UAT browser profiles")
            required = {step["actor"] for step in manifest["provisioning"]["plan"]}
            transport = LoopbackTransport(config["api_base"], load_cookie_dir(args.cookie_dir, sorted(required)),
                                          config["timeout_s"], config["max_requests"])
            manifest = apply_provisioning(manifest, transport)
        rendered = render_manifest(manifest)
        if args.output == "-":
            sys.stdout.write(rendered)
        else:
            Path(args.output).write_text(rendered, encoding="utf-8")
        return 0
    except FixtureError as error:
        sys.stderr.write(f"uat_office_collab_fixture: {error}\n")
        return 2
if __name__ == "__main__":
    raise SystemExit(main())
