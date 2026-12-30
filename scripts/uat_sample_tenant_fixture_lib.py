"""Validation, live-transport, probe and cleanup helpers for #4792 C7."""
from __future__ import annotations
import http.client
import json
import os
import re
import stat
from pathlib import Path
from urllib.parse import quote, urlsplit

MAX_CONFIG_BYTES, MAX_DISPOSABLES_BYTES, MAX_BASELINE_BYTES = 32 * 1024, 32 * 1024, 512 * 1024
MAX_REQUESTS, DEFAULT_MAX_REQUESTS = 96, 64
DEFAULT_TIMEOUT_S, MIN_TIMEOUT_S, MAX_TIMEOUT_S = 10, 1, 15
MAX_COOKIE_BYTES, MAX_RESPONSE_BYTES, MAX_DISPOSABLES = 64 * 1024, 256 * 1024, 64
DELETE_OK = (200, 204, 404)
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
    """Safe, secrets-free validation or live-mode failure."""


def find_secret_leaks(value, path: str = "$") -> list[str]:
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
    leaks = find_secret_leaks(value)
    if leaks:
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
    if port is None or not 1 <= port <= 65535:
        raise FixtureError("api_base requires an explicit valid port")
    shown = f"[{parts.hostname}]" if ":" in parts.hostname else parts.hostname
    return f"http://{shown}:{port}"


def default_config() -> dict:
    return {"api_base": None, "max_requests": DEFAULT_MAX_REQUESTS, "timeout_s": DEFAULT_TIMEOUT_S}


def validate_config(config: dict) -> dict:
    if not isinstance(config, dict):
        raise FixtureError("config must be a JSON object")
    unknown = set(config) - set(default_config())
    if unknown:
        raise FixtureError("unsupported config key(s): " + ", ".join(sorted(unknown)))
    merged = default_config()
    merged.update(config)
    requests, timeout = merged["max_requests"], merged["timeout_s"]
    if isinstance(requests, bool) or not isinstance(requests, int) or not 1 <= requests <= MAX_REQUESTS:
        raise FixtureError(f"max_requests must be an integer in 1..{MAX_REQUESTS}")
    if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not MIN_TIMEOUT_S <= timeout <= MAX_TIMEOUT_S:
        raise FixtureError(f"timeout_s must be in {MIN_TIMEOUT_S}..{MAX_TIMEOUT_S}")
    merged["timeout_s"] = int(timeout) if float(timeout).is_integer() else float(timeout)
    if merged["api_base"] is not None:
        merged["api_base"] = validate_loopback_url(merged["api_base"])
    return merged


def _bounded_json(path: Path, label: str, limit: int):
    try:
        meta = path.lstat()
    except OSError as error:
        raise FixtureError(f"cannot read {label}: {path}") from error
    if stat.S_ISLNK(meta.st_mode) or not stat.S_ISREG(meta.st_mode):
        raise FixtureError(f"{label} must be a regular file")
    if meta.st_size > limit:
        raise FixtureError(f"{label} exceeds {limit} bytes")
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise FixtureError(f"{label} must be valid UTF-8 JSON") from error


def load_config(path) -> dict:
    if path is None:
        return default_config()
    data = _bounded_json(Path(path), "config", MAX_CONFIG_BYTES)
    if not isinstance(data, dict):
        raise FixtureError("config must be a JSON object")
    assert_no_secrets(data, "config")
    return validate_config(data)


def validate_disposables(data) -> dict:
    if not isinstance(data, dict) or set(data) != {"resources"} or not isinstance(data["resources"], list):
        raise FixtureError("disposables must be {\"resources\": [...]}")
    if len(data["resources"]) > MAX_DISPOSABLES:
        raise FixtureError(f"disposables exceed {MAX_DISPOSABLES} entries")
    assert_no_secrets(data, "disposables")
    resources, seen = [], set()
    for item in data["resources"]:
        if not isinstance(item, dict) or item.get("kind") not in ("note", "drive"):
            raise FixtureError("each disposable needs kind note or drive")
        allowed = {"kind", "id", "path", "parent", "name", "fixture_id"}
        if set(item) - allowed:
            raise FixtureError("disposable has unsupported key(s): " + ", ".join(sorted(set(item) - allowed)))
        fixture_id = item.get("fixture_id", "")
        if not isinstance(fixture_id, str) or len(fixture_id) > 120:
            raise FixtureError("disposable fixture_id must be a bounded string")
        if item["kind"] == "note":
            note_id = item.get("id")
            if not isinstance(note_id, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,128}", note_id):
                raise FixtureError("note disposable needs a safe id")
            key = ("note", note_id)
            entry = {"kind": "note", "id": note_id, "fixture_id": fixture_id}
        else:
            path = item.get("path")
            if not isinstance(path, str) or not path.startswith("/") or len(path) > 300 or any(ch in path for ch in "?#\r\n ") or ".." in path.split("/"):
                raise FixtureError("drive disposable needs a safe absolute path")
            parent = item.get("parent") or str(Path(path).parent)
            name = item.get("name") or Path(path).name
            if parent != str(Path(path).parent) or name != Path(path).name:
                raise FixtureError("drive disposable parent/name must match path")
            key = ("drive", path)
            entry = {"kind": "drive", "path": path, "parent": parent, "name": name, "fixture_id": fixture_id}
        if key in seen:
            raise FixtureError("duplicate disposable resource")
        seen.add(key)
        resources.append(entry)
    resources.sort(key=lambda r: (r["kind"], r.get("id") or r.get("path")))
    return {"schema": "gb-sample-disposables/v1", "resources": resources}


def load_disposables(path) -> dict:
    return validate_disposables(_bounded_json(Path(path), "disposables", MAX_DISPOSABLES_BYTES))


def load_baseline(path) -> dict:
    data = _bounded_json(Path(path), "baseline", MAX_BASELINE_BYTES)
    assert_no_secrets(data, "baseline")
    if not isinstance(data, dict):
        raise FixtureError("baseline must be a JSON object")
    return data.get("observed") if isinstance(data.get("observed"), dict) else data


def expected_rows(manifest: dict) -> list[dict]:
    rows = []
    for fixture in manifest["fixtures"]:
        for row in fixture["rows"]:
            rows.append({"row_id": row["row_id"], "fixture_id": fixture["id"], "module": row["module"],
                         "table": row["table"], "key": row["key"], "branch_id": fixture["branch_id"],
                         "owner_id": fixture["owner_id"]})
    for item in manifest["office_fixtures"]:
        rows.append({"row_id": item["row_id"], "fixture_id": item["id"], "module": item["module"],
                     "table": item["table"], "key": item["key"], "branch_id": item["branch_id"],
                     "owner_id": item["owner_id"]})
    return rows


def analyze_seed_state(manifest: dict, observed: list[dict], reports: list[dict] | None = None) -> dict:
    expected = {row["row_id"]: row for row in expected_rows(manifest)}
    if not isinstance(observed, list) or not all(isinstance(row, dict) for row in observed):
        raise FixtureError("observed rows must be a list of objects")
    assert_no_secrets(observed, "observed")
    scope = manifest["scope"]
    seen = {}
    foreign_branch, foreign_owner, unexpected = [], [], []
    for row in observed:
        rid = row.get("row_id")
        if not isinstance(rid, str):
            raise FixtureError("observed row is missing a string row_id")
        seen[rid] = seen.get(rid, 0) + 1
        if rid not in expected:
            unexpected.append(rid)
            continue
        if row.get("branch_id") != scope["branch_id"]:
            foreign_branch.append(rid)
        if row.get("owner_id") != scope["user_id"]:
            foreign_owner.append(rid)
    missing = sorted(set(expected) - set(seen))
    duplicates = sorted(rid for rid, count in seen.items() if count > 1)
    rerun_inserted = 0
    if reports is not None:
        if not isinstance(reports, list) or not all(isinstance(item, dict) for item in reports):
            raise FixtureError("seed reports must be a list of objects")
        for item in reports[1:]:
            inserted = item.get("inserted", 0)
            if isinstance(inserted, bool) or not isinstance(inserted, int) or inserted < 0:
                raise FixtureError("seed report inserted must be a non-negative integer")
            rerun_inserted += inserted
    passed = not (missing or duplicates or foreign_branch or foreign_owner or unexpected or rerun_inserted)
    return {"passed": passed, "expected_rows": len(expected), "observed_rows": len(observed),
            "missing": missing, "duplicates": duplicates, "foreign_branch": sorted(foreign_branch),
            "foreign_owner": sorted(foreign_owner), "unexpected": sorted(unexpected),
            "rerun_inserted": rerun_inserted}


def _extract_items(data) -> list:
    if isinstance(data, list):
        return data
    if isinstance(data, dict):
        for key in ("files", "items", "notes", "events", "tasks", "objectives", "rooms", "minutes", "data"):
            if isinstance(data.get(key), list):
                return data[key]
        for value in data.values():
            if isinstance(value, list):
                return value
        return [data]
    return []


def _item_text(item) -> str:
    return json.dumps(item, sort_keys=True, ensure_ascii=False) if not isinstance(item, str) else item


def execute_probes(manifest: dict, transport) -> dict:
    results = []
    for probe in manifest["probes"]["requests"]:
        status, data = transport.request("sample", probe["method"], probe["path"])
        if status != probe["expect_status"]:
            raise FixtureError(f"probe {probe['id']}: unexpected HTTP {status}")
        items = _extract_items(data)
        counts = {token: sum(1 for item in items if token in _item_text(item)) for token in probe["expected"]}
        results.append({"id": probe["id"], "status": status, "counts": counts,
                        "missing": [token for token, count in counts.items() if count == 0],
                        "duplicates": [token for token, count in counts.items() if count > 1]})
    return {"requests": results, "missing": [f"{r['id']}:{t}" for r in results for t in r["missing"]],
            "duplicates": [f"{r['id']}:{t}" for r in results for t in r["duplicates"]],
            "passed": not any(r["missing"] or r["duplicates"] for r in results)}


def compare_probe_runs(manifest: dict, first: dict, second: dict) -> dict:
    def as_map(run):
        if not isinstance(run, dict) or not isinstance(run.get("requests"), list):
            raise FixtureError("probe run must contain a requests list")
        out = {}
        for entry in run["requests"]:
            for token, count in entry.get("counts", {}).items():
                out[f"{entry['id']}:{token}"] = count
        return out
    before, after = as_map(first), as_map(second)
    added = sorted(key for key in after if after[key] > before.get(key, 0))
    removed = sorted(key for key in before if after.get(key, 0) < before[key])
    duplicates = sorted(key for key, count in after.items() if count > 1)
    passed = not (added or removed or duplicates) and before == after
    return {"passed": passed, "added": added, "removed": removed, "duplicates": duplicates,
            "identical_counts": before == after, "compared_counts": len(after)}


def cleanup_disposables(manifest: dict, transport, disposables: dict) -> dict:
    resources = disposables["resources"]
    deletes, checks, leaked = [], [], []
    notes = [item for item in resources if item["kind"] == "note"]
    drives = [item for item in resources if item["kind"] == "drive"]
    for item in resources:
        if item["kind"] == "note":
            path, method = "/api/notes/" + item["id"], "DELETE"
            status, _ = transport.request("sample", method, path)
        else:
            path, method = manifest["cleanup"]["drive_delete_path"], "POST"
            status, _ = transport.request("sample", method, path, {"path": item["path"]})
        ok = status in DELETE_OK
        deletes.append({"fixture_id": item["fixture_id"], "kind": item["kind"],
                        "path": item.get("path") or item.get("id"), "method": method,
                        "status": status, "ok": ok})
        if not ok:
            raise FixtureError(f"cleanup delete returned HTTP {status}")
    if notes:
        status, data = transport.request("sample", "GET", manifest["cleanup"]["notes_list_path"])
        if status != 200:
            raise FixtureError(f"notes list cleanup check returned HTTP {status}")
        text = _item_text(_extract_items(data))
        for item in notes:
            if item["id"] in text or (item["fixture_id"] and item["fixture_id"] in text):
                leaked.append({"kind": "note", "id": item["id"]})
        checks.append({"id": "notes-list-clean", "status": status,
                       "clean": not any(l["kind"] == "note" for l in leaked)})
    for item in drives:
        meta_path = manifest["cleanup"]["drive_metadata_path"] + "?path=" + quote(item["path"], safe="/")
        status, _ = transport.request("sample", "GET", meta_path)
        if status == 200:
            leaked.append({"kind": "drive", "path": item["path"], "reason": "metadata still present"})
        elif status != 404:
            raise FixtureError(f"drive metadata cleanup check returned HTTP {status}")
        checks.append({"id": "drive-metadata-404", "path": item["path"], "status": status, "ok": status == 404})
    for parent in sorted({item["parent"] for item in drives}):
        list_path = manifest["cleanup"]["drive_list_path"] + "?path=" + quote(parent, safe="/")
        status, data = transport.request("sample", "GET", list_path)
        if status != 200:
            raise FixtureError(f"drive list cleanup check returned HTTP {status}")
        text = _item_text(_extract_items(data))
        for item in drives:
            if item["parent"] == parent and (item["name"] in text or item["path"] in text):
                leaked.append({"kind": "drive", "path": item["path"], "reason": "listed after cleanup"})
        checks.append({"id": "drive-list-clean", "path": parent, "status": status,
                       "clean": not any(l["kind"] == "drive" and l.get("path", "").startswith(parent + "/") for l in leaked)})
    return {"applied": True, "resources": len(resources), "deletes": deletes,
            "checks": checks, "leaked": leaked, "verified": not leaked and all(item["ok"] for item in deletes)}


def load_cookie_header(path: Path) -> str:
    try:
        meta = path.lstat()
    except OSError as error:
        raise FixtureError("cannot read local UAT cookie file") from error
    if stat.S_ISLNK(meta.st_mode) or not stat.S_ISREG(meta.st_mode):
        raise FixtureError("cookie file must be a regular file")
    if meta.st_size > MAX_COOKIE_BYTES:
        raise FixtureError("cookie file exceeds the bounded size")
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
        if not isinstance(item, dict):
            continue
        name, value = item.get("name"), item.get("value")
        if str(item.get("domain", "")).lstrip(".") not in ("localhost", "127.0.0.1", "::1"):
            continue
        if isinstance(name, str) and isinstance(value, str) and name and not any(ch in name + value for ch in "\r\n;"):
            pairs.append(f"{name}={value}")
    if not pairs:
        raise FixtureError("cookie file has no loopback cookies")
    return "; ".join(pairs)


class LoopbackTransport:
    """Bounded stdlib HTTP transport for explicit --probe/--cleanup only."""

    def __init__(self, api_base: str, cookie_header: str, timeout_s: float = DEFAULT_TIMEOUT_S,
                 max_requests: int = DEFAULT_MAX_REQUESTS):
        self.api_base = validate_loopback_url(api_base)
        if isinstance(max_requests, bool) or not isinstance(max_requests, int) or not 1 <= max_requests <= MAX_REQUESTS:
            raise FixtureError("transport max_requests is out of bounds")
        if not MIN_TIMEOUT_S <= timeout_s <= MAX_TIMEOUT_S:
            raise FixtureError("transport timeout_s is out of bounds")
        parts = urlsplit(self.api_base)
        self.host, self.port = parts.hostname, parts.port
        self.timeout_s, self.max_requests, self.requests = float(timeout_s), max_requests, 0
        self.cookie_header = cookie_header

    def request(self, actor: str, method: str, path: str, body=None):
        if self.requests >= self.max_requests:
            raise FixtureError("live request budget exceeded")
        if method not in ("GET", "POST", "DELETE"):
            raise FixtureError("only bounded GET/POST/DELETE live checks are supported")
        if not isinstance(path, str) or not path.startswith("/api/") or "://" in path or any(ch in path for ch in "\r\n "):
            raise FixtureError("live path must be a local /api/ path")
        payload, headers = None, {"Accept": "application/json", "Cookie": self.cookie_header}
        if body is not None:
            payload = json.dumps(body, separators=(",", ":"), sort_keys=True).encode("utf-8")
            headers["Content-Type"] = "application/json"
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
