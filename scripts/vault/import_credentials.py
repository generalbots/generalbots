#!/usr/bin/env python3
"""Import legacy credential *metadata* into the Vault app (#3321).

The input is JSON Lines, one metadata object per line. Secret values are never
read, accepted or sent: this tool only feeds ``POST /api/vault/import``, which
writes metadata and never a secret. It is a dry run unless ``--apply`` is
given.

Examples::

    python3 scripts/vault/import_credentials.py
    python3 scripts/vault/import_credentials.py --apply \
        --endpoint http://localhost:8080/api/vault/import \
        --cookie "gb-access-token=…" --csrf "…"
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.error
import urllib.request
from pathlib import Path
from typing import Iterable

DEFAULT_FIXTURE = Path(__file__).resolve().parent / "fixtures" / "sample_credentials.jsonl"
DEFAULT_ENDPOINT = "http://localhost:8080/api/vault/import"
ALLOWED_STATUSES = ("active", "archived", "expired")
METADATA_FIELDS = (
    "name",
    "category",
    "environment",
    "username",
    "url",
    "notes",
    "status",
    "expires_at",
    "last_rotated_at",
    "tags",
    "metadata",
    "vault_path",
)
# Defensive allowlist: even a hand-made file containing these keys never sends
# them. The server ignores them too, but the client must not be the weak link.
SECRET_FIELDS = (
    "secret",
    "password",
    "passwd",
    "api_key",
    "apikey",
    "secret_value",
    "private_key",
    "client_secret",
    "access_key",
    "token",
    "value",
)


def normalize_status(value: object) -> str:
    """Preserve the three legacy states; anything else becomes active."""
    text = str(value or "active").strip().lower()
    return text if text in ALLOWED_STATUSES else "active"


def sanitize_metadata(value: object) -> object:
    """Drop secret-shaped keys recursively from a metadata object."""
    if isinstance(value, dict):
        return {
            key: sanitize_metadata(item)
            for key, item in value.items()
            if str(key).strip().lower() not in SECRET_FIELDS
        }
    if isinstance(value, list):
        return [sanitize_metadata(item) for item in value]
    return value


def sanitize_item(row: dict) -> dict | None:
    """Keep only metadata the Vault API accepts, never a secret field."""
    if not isinstance(row, dict):
        return None
    name = str(row.get("name") or "").strip()
    if not name:
        return None
    item: dict = {"name": name[:200]}
    for field in METADATA_FIELDS[1:]:
        if field not in row or field in SECRET_FIELDS:
            continue
        value = row[field]
        if field == "status":
            value = normalize_status(value)
        if field in ("category", "environment", "username", "url", "notes", "vault_path"):
            if value is None:
                continue
            value = str(value).strip()
            if not value:
                continue
        if field == "tags":
            if not isinstance(value, list):
                continue
            value = [str(tag).strip() for tag in value if str(tag).strip()]
            if not value:
                continue
        if field == "metadata":
            if not isinstance(value, dict):
                continue
            value = sanitize_metadata(value)
        item[field] = value
    return item


def parse_jsonl_text(text: str) -> list[dict]:
    items: list[dict] = []
    for number, line in enumerate(text.splitlines(), start=1):
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError as error:
            raise ValueError(f"line {number}: invalid JSON: {error}") from error
        item = sanitize_item(row)
        if item is not None:
            items.append(item)
    return items


def parse_jsonl(path: Path) -> list[dict]:
    return parse_jsonl_text(path.read_text(encoding="utf-8"))


def build_payload(items: Iterable[dict]) -> dict:
    clean = [item for item in (sanitize_item(row) for row in items) if item is not None]
    return {"items": clean}


def batches(items: list[dict], size: int) -> list[list[dict]]:
    if size < 1:
        raise ValueError("batch size must be at least 1")
    return [items[start:start + size] for start in range(0, len(items), size)]


def post_batch(endpoint: str, payload: dict, cookie: str, csrf: str, timeout: float) -> dict:
    body = json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(endpoint, data=body, method="POST")
    request.add_header("Content-Type", "application/json")
    request.add_header("Accept", "application/json")
    if cookie:
        request.add_header("Cookie", cookie)
    if csrf:
        request.add_header("X-CSRF-Token", csrf)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            data = response.read().decode("utf-8") or "{}"
            parsed = json.loads(data)
            return parsed if isinstance(parsed, dict) else {}
    except urllib.error.HTTPError as error:
        detail = error.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {error.code}: {detail}") from error
    except urllib.error.URLError as error:
        raise RuntimeError(f"request failed: {error.reason}") from error


def run(
    items: list[dict],
    endpoint: str = DEFAULT_ENDPOINT,
    cookie: str = "",
    csrf: str = "",
    batch_size: int = 100,
    apply: bool = False,
    timeout: float = 30.0,
) -> dict:
    payload_items = build_payload(items)["items"]
    if not apply:
        return {"inserted": 0, "updated": 0, "skipped": 0, "planned": len(payload_items), "applied": False}
    totals = {"inserted": 0, "updated": 0, "skipped": 0, "planned": len(payload_items), "applied": True}
    for batch in batches(payload_items, batch_size):
        result = post_batch(endpoint, {"items": batch}, cookie, csrf, timeout)
        totals["inserted"] += int(result.get("inserted") or 0)
        totals["updated"] += int(result.get("updated") or 0)
        totals["skipped"] += int(result.get("skipped") or 0)
    return totals


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Import Vault credential metadata (never secrets).")
    parser.add_argument("--file", type=Path, default=DEFAULT_FIXTURE, help="JSONL metadata file")
    parser.add_argument("--endpoint", default=DEFAULT_ENDPOINT, help="Vault import endpoint")
    parser.add_argument("--cookie", default="", help="Cookie header value for an authenticated session")
    parser.add_argument("--csrf", default="", help="X-CSRF-Token value")
    parser.add_argument("--batch-size", type=int, default=100)
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument("--apply", action="store_true", help="send the batches (default: dry run)")
    args = parser.parse_args(argv)

    try:
        items = parse_jsonl(args.file)
        totals = run(
            items,
            endpoint=args.endpoint,
            cookie=args.cookie,
            csrf=args.csrf,
            batch_size=args.batch_size,
            apply=args.apply,
            timeout=args.timeout,
        )
    except (OSError, ValueError, RuntimeError) as error:
        print(f"vault import failed: {error}", file=sys.stderr)
        return 1

    if args.apply:
        print(f"inserted={totals['inserted']} updated={totals['updated']} skipped={totals['skipped']}")
    else:
        print(f"dry-run: {totals['planned']} metadata items ready; pass --apply to send")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
