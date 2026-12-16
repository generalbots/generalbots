"""CDP event bucketing for the suite app 404 smoke (`app-404-smoke.py`).

Chrome pushes `Network.*`, `Runtime.*` and `Log.*` events after the matching
domains are enabled. This module turns that stream into the three lists the
smoke needs — responses, console entries and the most recent requests — and
applies the two narrow, opt-in exemptions (`GB_SMOKE_ALLOW_503`,
`GB_SMOKE_ALLOW_403`). Everything else stays a failure.

Kept separate from `app-404-smoke.py` so the entry point stays under the 450-line
file limit (AGENTS.md) and the filter rules can be exercised by `--self-test`.
"""

from __future__ import annotations

from typing import Any
from urllib.parse import urlsplit


def allowed_path(url: str, prefixes: list[str]) -> bool:
    """True when `url` sits under one of the configured allowed prefixes."""
    path = urlsplit(url).path
    return any(path.startswith(prefix) for prefix in prefixes)


def allowed_cross_owner_403(url: str, prefixes: list[str]) -> bool:
    """True for the narrow viewer-scoped reads that are allowed to return 403."""
    path = urlsplit(url).path
    return any(
        path.startswith(prefix) and ("/files" in path if prefix.startswith("/api/vibe/") else True)
        for prefix in prefixes
    )


def console_text(params: dict[str, Any]) -> str:
    """Flatten Runtime.consoleAPICalled arguments into one line."""
    parts = []
    for argument in params.get("args") or []:
        value = argument.get("value")
        parts.append(str(value) if value is not None else str(argument.get("description") or ""))
    return " ".join(parts)[:500]


def stack_url(params: dict[str, Any]) -> str:
    """Best-effort source URL for a console event."""
    frames = (params.get("stackTrace") or {}).get("callFrames") or []
    if frames and isinstance(frames[0], dict):
        return str(frames[0].get("url") or "")
    return ""


class Buckets:
    """CDP events for the current step; notes survive across apps."""

    def __init__(self) -> None:
        self.responses: list[dict[str, Any]] = []
        self.console: list[dict[str, str]] = []
        self.recent: list[dict[str, str]] = []
        self.allowed: list[dict[str, str]] = []

    def reset(self) -> None:
        self.responses.clear()
        self.console.clear()
        self.recent.clear()

    def absorb(self, events: list[dict[str, Any]]) -> None:
        for event in events:
            method = event.get("method")
            params = event.get("params") or {}
            if method == "Network.responseReceived":
                response = params.get("response") or {}
                self.responses.append({
                    "url": str(response.get("url") or ""),
                    "status": response.get("status"),
                })
            elif method == "Network.requestWillBeSent":
                request = params.get("request") or {}
                headers = request.get("headers") or {}
                self.recent.append({
                    "url": str(request.get("url") or ""),
                    "auth": "yes" if any(str(key).lower() == "authorization" for key in headers) else "no",
                })
                del self.recent[:-5]
            elif method == "Runtime.consoleAPICalled":
                if params.get("type") in ("error", "warning"):
                    self.console.append({
                        "source": "console." + str(params.get("type")),
                        "text": console_text(params),
                        "url": stack_url(params),
                    })
            elif method == "Runtime.exceptionThrown":
                details = params.get("exceptionDetails") or {}
                exception = details.get("exception") or {}
                text = exception.get("description") or details.get("text") or "exception"
                self.console.append({
                    "source": "pageerror",
                    "text": str(text)[:500],
                    "url": str(details.get("url") or ""),
                })
            elif method == "Log.entryAdded":
                entry = params.get("entry") or {}
                if entry.get("level") in ("error", "warning"):
                    self.console.append({
                        "source": "console." + str(entry.get("level")),
                        "text": str(entry.get("text") or "")[:500],
                        "url": str(entry.get("url") or ""),
                    })

    def not_found(self, classify: Any) -> list[str]:
        """404 paths, deduplicated by the caller's `classify` helper."""
        return classify([item["url"] for item in self.responses if item["status"] == 404])

    def forbidden(self) -> list[str]:
        return [item["url"] for item in self.responses if item["status"] == 403]

    def take_console(self) -> list[dict[str, str]]:
        hits = list(self.console)
        self.console.clear()
        return hits

    def split_503(self, prefixes: list[str]) -> None:
        """Move an allowed optional backend's 503 to notes; keep the rest.

        A resource load can surface only as a console error (no response event
        with a URL), so the browser's message location is checked too. Only 503
        is ever filtered, only when the prefix list is configured, and every
        filtered entry is written to the report as a note.
        """
        if not prefixes:
            return
        urls = [item["url"] for item in self.responses if item["status"] == 503]
        if not urls or not all(allowed_path(url, prefixes) for url in urls):
            return
        self.responses[:] = [item for item in self.responses if item["status"] != 503]
        kept = []
        for item in self.console:
            if "503" not in item["text"]:
                kept.append(item)
                continue
            location = item.get("url", "")
            if location and not allowed_path(location, prefixes):
                kept.append(item)
                continue
            self.allowed.append({
                "source": "console.503 (allowed by GB_SMOKE_ALLOW_503)",
                "text": location or "console.503 (browser did not expose a URL)",
            })
        self.console[:] = kept
        self.allowed.extend({
            "source": "http.503 (allowed by GB_SMOKE_ALLOW_503)",
            "text": url,
        } for url in urls)

    def split_403(self, prefixes: list[str]) -> None:
        """Move the viewer-scoped cross-owner 403 reads to notes."""
        urls = self.forbidden()
        if not urls or not all(allowed_cross_owner_403(url, prefixes) for url in urls):
            return
        self.responses[:] = [item for item in self.responses if item["status"] != 403]
        self.allowed.extend({
            "source": "http.403 (allowed cross-owner scoped read)",
            "text": url,
        } for url in urls)
        self.console[:] = [item for item in self.console if "403" not in item["text"]]
