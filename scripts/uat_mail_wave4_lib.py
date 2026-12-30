"""Shared guards and loopback transport for scripts/uat_mail_wave4.py (#4752).

No live network or credentials are used at import time. Live API mode is
loopback-only, reads an owner-only session file, and never prints the session
value or raw response bodies.
"""
from __future__ import annotations

import http.client
import json
import os
import re
import stat
from pathlib import Path
from urllib.parse import urlsplit

ISSUE = 4752
DEMO_EMAIL = "demo@generalbots.local"
LOOPBACK_HOSTS = ("localhost", "127.0.0.1", "::1")
MAX_SESSION_BYTES = 65536
MAX_BODY_BYTES = 2_000_000
DEFAULT_TIMEOUT_S = 20
DEFAULT_MAX_REQUESTS = 160

SECRET_PATTERNS = (
    re.compile(r"-----BEGIN [A-Z ]+PRIVATE KEY-----"),
    re.compile(r"\bBearer\s+[A-Za-z0-9._~+/-]{8,}"),
    re.compile(r"\b(?:gh[pousr]|glpat)_[A-Za-z0-9_-]{12,}"),
    re.compile(r"\bsk-[A-Za-z0-9_-]{12,}"),
    re.compile(r"\beyJ[A-Za-z0-9_-]{12,}\.[A-Za-z0-9_-]{8,}"),
    re.compile(r"[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@", re.I),
    re.compile(r"(?i)\b(?:password|passwd|token|secret|api[_-]?key|cookie|authorization)\s*[:=]\s*\S+"),
)
FORBIDDEN_KEY_FRAGMENTS = (
    "password", "passwd", "token", "secret", "cookie", "authorization",
    "api_key", "apikey", "credential",
)


class Wave4Error(ValueError):
    """Safe, secrets-free plan/config/live error."""


def canonical_json(value) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def find_secret_leaks(value, path: str = "$") -> list[str]:
    leaks: list[str] = []
    if isinstance(value, dict):
        for key, item in value.items():
            lowered = str(key).lower()
            if any(fragment in lowered for fragment in FORBIDDEN_KEY_FRAGMENTS):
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
        raise Wave4Error(f"{label} contains forbidden data at " + ", ".join(leaks[:4]))


def validate_loopback_url(url) -> str:
    if not isinstance(url, str) or not url or len(url) > 200:
        raise Wave4Error("base URL must be a non-empty loopback URL")
    parts = urlsplit(url)
    if parts.scheme != "http":
        raise Wave4Error("base URL must use plain http on the local stack")
    if parts.username or parts.password or parts.query or parts.fragment or parts.path not in ("", "/"):
        raise Wave4Error("base URL must not carry credentials, query, fragment or path")
    if parts.hostname not in LOOPBACK_HOSTS:
        raise Wave4Error("base URL must be localhost, 127.0.0.1 or ::1")
    try:
        port = parts.port
    except ValueError as error:
        raise Wave4Error("base URL has an invalid port") from error
    if port is None or not 1 <= port <= 65535:
        raise Wave4Error("base URL requires an explicit valid port")
    shown = f"[{parts.hostname}]" if ":" in parts.hostname else parts.hostname
    return f"http://{shown}:{port}"


def validate_loopback_ws_url(url) -> str:
    if not isinstance(url, str) or not url or len(url) > 200:
        raise Wave4Error("CDP URL must be a non-empty loopback WebSocket URL")
    parts = urlsplit(url)
    if parts.scheme != "ws":
        raise Wave4Error("CDP URL must use plain ws on loopback")
    if parts.username or parts.password or parts.query or parts.fragment or parts.path not in ("", "/"):
        raise Wave4Error("CDP URL must not carry credentials, query, fragment or path")
    if parts.hostname not in LOOPBACK_HOSTS:
        raise Wave4Error("CDP URL must be localhost, 127.0.0.1 or ::1")
    try:
        port = parts.port
    except ValueError as error:
        raise Wave4Error("CDP URL has an invalid port") from error
    if port is None or not 1 <= port <= 65535:
        raise Wave4Error("CDP URL requires an explicit valid port")
    shown = f"[{parts.hostname}]" if ":" in parts.hostname else parts.hostname
    return f"ws://{shown}:{port}/"


def validate_live_config(base_url, cdp_url=None, max_requests=DEFAULT_MAX_REQUESTS,
                         timeout_s=DEFAULT_TIMEOUT_S) -> dict:
    if isinstance(max_requests, bool) or not isinstance(max_requests, int) or not 1 <= max_requests <= 500:
        raise Wave4Error("max_requests must be an integer in 1..500")
    if isinstance(timeout_s, bool) or not isinstance(timeout_s, (int, float)) or not 1 <= timeout_s <= 120:
        raise Wave4Error("timeout_s must be in 1..120")
    return {
        "api_base": validate_loopback_url(base_url),
        "cdp_url": validate_loopback_ws_url(cdp_url or "ws://127.0.0.1:9222/"),
        "max_requests": max_requests,
        "timeout_s": int(timeout_s) if float(timeout_s).is_integer() else float(timeout_s),
    }


def load_session_headers(path) -> dict:
    """Load an owner-only JSON cookie list; the header value never leaves here."""
    try:
        meta = Path(path).lstat()
    except OSError as error:
        raise Wave4Error("session file is missing or unreadable") from error
    if stat.S_ISLNK(meta.st_mode) or not stat.S_ISREG(meta.st_mode):
        raise Wave4Error("session file must be a regular file")
    if meta.st_uid != os.getuid():
        raise Wave4Error("session file must be owned by the current user")
    if meta.st_mode & 0o077:
        raise Wave4Error("session file must be owner-only (0600)")
    if meta.st_size > MAX_SESSION_BYTES:
        raise Wave4Error("session file is too large")
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise Wave4Error("session file is not valid JSON") from error
    if not isinstance(data, list) or not data:
        raise Wave4Error("session file must hold a non-empty cookie list")
    pairs, csrf = [], ""
    for item in data:
        if not isinstance(item, dict):
            raise Wave4Error("session cookie entries must be objects")
        name, value = item.get("name"), item.get("value")
        if not isinstance(name, str) or not isinstance(value, str) or not name:
            raise Wave4Error("session cookie entry needs name and value")
        if any(ch in name + value for ch in "\r\n;"):
            raise Wave4Error("session cookie entry contains invalid characters")
        domain = str(item.get("domain", "")).lower().lstrip(".")
        if domain and domain not in ("localhost", "127.0.0.1"):
            raise Wave4Error("session cookie domain must be loopback")
        pairs.append(f"{name}={value}")
        if name == "csrf_token":
            csrf = value
    if not pairs:
        raise Wave4Error("session file has no cookies")
    return {"cookie_header": "; ".join(pairs), "csrf": csrf}


class HttpResponse:
    def __init__(self, status: int, body: bytes):
        self.status = status
        self.body = body

    @property
    def text(self) -> str:
        return self.body.decode("utf-8", errors="replace")

    def json(self):
        try:
            return json.loads(self.text)
        except json.JSONDecodeError:
            return None


class HttpTransport:
    """Loopback-only HTTP client with request cap and owner-only auth headers."""

    def __init__(self, config: dict, session: dict | None = None):
        self.config = validate_live_config(config["api_base"], config.get("cdp_url"),
                                           config.get("max_requests", DEFAULT_MAX_REQUESTS),
                                           config.get("timeout_s", DEFAULT_TIMEOUT_S))
        parts = urlsplit(self.config["api_base"])
        self.host, self.port = parts.hostname, parts.port
        self.origin = self.config["api_base"]
        self.session = session or {}
        self.requests = 0
        self.calls: list[tuple[str, str]] = []

    def request(self, method: str, path: str, body=None, auth: bool = True) -> HttpResponse:
        if method not in ("GET", "POST", "PUT", "DELETE"):
            raise Wave4Error("unsupported HTTP method")
        if not isinstance(path, str) or not path.startswith("/") or path.startswith("//"):
            raise Wave4Error("request path must be a local absolute path")
        if any(ord(ch) < 0x20 or ch in "\r\n" for ch in path):
            raise Wave4Error("request path contains control characters")
        self.requests += 1
        if self.requests > self.config["max_requests"]:
            raise Wave4Error("request cap exceeded")
        headers = {"Accept": "application/json", "Origin": self.origin,
                   "Referer": self.origin + "/mail"}
        if auth:
            if not self.session:
                raise Wave4Error("live API mode requires an owner-only session file")
            headers["Cookie"] = self.session["cookie_header"]
            if self.session.get("csrf"):
                headers["X-CSRF-Token"] = self.session["csrf"]
        payload = None
        if body is not None:
            payload = json.dumps(body, separators=(",", ":")).encode("utf-8")
            headers["Content-Type"] = "application/json"
        conn = http.client.HTTPConnection(self.host, self.port, timeout=self.config["timeout_s"])
        try:
            conn.request(method, path, body=payload, headers=headers)
            response = conn.getresponse()
            data = response.read(MAX_BODY_BYTES + 1)
            if len(data) > MAX_BODY_BYTES:
                raise Wave4Error("response body exceeds the safety limit")
            self.calls.append((method, path.split("?", 1)[0]))
            return HttpResponse(response.status, data)
        except OSError as error:
            raise Wave4Error(f"loopback request failed: {method} {path.split('?', 1)[0]}") from error
        finally:
            conn.close()


def _item_blocks(html: str, marker: str):
    if not html:
        return
    parts = html.split(marker)
    for part in parts[1:]:
        yield part


def find_item_attr(html: str, marker: str, attr: str, needle: str | None = None) -> str | None:
    """Finds an attribute inside HTML blocks starting at marker, optionally by text."""
    pattern = re.compile(re.escape(attr) + r'="([^"]+)"')
    for block in _item_blocks(html, marker):
        if needle is not None and needle not in block:
            continue
        match = pattern.search(block)
        if match:
            return match.group(1)
    return None


def find_item_pair(html: str, marker: str, attr: str, name_needle: str) -> tuple[str, str] | None:
    """Finds (attr value, text block) for an item carrying name_needle."""
    pattern = re.compile(re.escape(attr) + r'="([^"]+)"')
    for block in _item_blocks(html, marker):
        if name_needle in block:
            match = pattern.search(block)
            if match:
                return match.group(1), block
    return None


def find_attr_values(html: str, attr: str) -> list[str]:
    values, seen = [], set()
    for match in re.finditer(re.escape(attr) + r'="([^"]+)"', html or ""):
        value = match.group(1)
        if value not in seen:
            seen.add(value)
            values.append(value)
    return values
