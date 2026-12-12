#!/usr/bin/env python3
"""Offline, deterministic legacy-XRM campaign importer.

Reads synthetic campaign records from a JSONL/JSON fixture and writes them to a
local SQLite target: ``campaigns``, ``campaign_templates``, ``campaign_targets``,
``campaign_messages`` and ``campaign_suppressions``.

The importer never sends e-mail, never talks to a mail server and never changes
a historical ``sent`` row back to draft.  Existing ``sent``/``sent_at`` values
survive a re-import, which is what prevents history from being resent.

Identity keys: campaign ``legacy_id``; template ``(campaign, touch, language)``;
target ``(campaign, contact)``; message legacy/message id; suppression e-mail.
The default is a dry run: no target file is created and an existing target is
opened read-only.  ``--apply`` persists the plan.  No credentials, production
data or external packages are used.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
import unicodedata
from pathlib import Path

TABLE_ORDER = ("campaigns", "campaign_templates", "campaign_targets",
               "campaign_messages", "campaign_suppressions")
COLUMNS = {
    "campaigns": ("legacy_id", "name", "slug", "status", "daily_cap", "template_set"),
    "campaign_templates": ("campaign_legacy_id", "touch_no", "language", "subject", "body"),
    "campaign_targets": ("campaign_legacy_id", "contact_legacy_id", "status", "touch_no",
                         "last_sent_at", "next_due_at"),
    "campaign_messages": ("legacy_id", "message_id", "campaign_legacy_id", "contact_legacy_id",
                          "touch_no", "subject", "body", "status", "sent_at"),
    "campaign_suppressions": ("email", "reason", "source"),
}
SCHEMA = (
    "CREATE TABLE IF NOT EXISTS campaigns (legacy_id TEXT PRIMARY KEY, name TEXT NOT NULL, "
    "slug TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'draft', "
    "daily_cap INTEGER NOT NULL DEFAULT 0, template_set TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS campaign_templates (campaign_legacy_id TEXT NOT NULL, "
    "touch_no INTEGER NOT NULL, language TEXT NOT NULL, subject TEXT NOT NULL DEFAULT '', "
    "body TEXT NOT NULL DEFAULT '', PRIMARY KEY (campaign_legacy_id, touch_no, language))",
    "CREATE TABLE IF NOT EXISTS campaign_targets (campaign_legacy_id TEXT NOT NULL, "
    "contact_legacy_id TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', "
    "touch_no INTEGER NOT NULL DEFAULT 0, last_sent_at TEXT NOT NULL DEFAULT '', "
    "next_due_at TEXT NOT NULL DEFAULT '', "
    "PRIMARY KEY (campaign_legacy_id, contact_legacy_id))",
    "CREATE TABLE IF NOT EXISTS campaign_messages (legacy_id TEXT PRIMARY KEY, "
    "message_id TEXT NOT NULL DEFAULT '', campaign_legacy_id TEXT NOT NULL, "
    "contact_legacy_id TEXT NOT NULL, touch_no INTEGER NOT NULL DEFAULT 0, "
    "subject TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', "
    "status TEXT NOT NULL DEFAULT 'draft', sent_at TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS campaign_suppressions (email TEXT PRIMARY KEY, "
    "reason TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '')",
)
CAMPAIGN_STATUSES = {"draft", "approved", "scheduled", "sending", "sent", "paused", "cancelled"}
TARGET_STATUSES = {"pending", "queued", "sent", "bounced", "failed", "unsubscribed",
                   "skipped", "cancelled"}
MESSAGE_STATUSES = {"draft", "queued", "sent", "failed", "bounced"}
EXCLUDED_TARGET_STATUSES = {"sent", "bounced", "failed", "unsubscribed", "skipped", "cancelled"}


def text(value: object) -> str:
    return "" if value is None else str(value).strip()


def pick(row: dict, *names: str, default: object = "") -> object:
    for name in names:
        value = row.get(name)
        if value is not None and value != "":
            return value
    return default


def as_int(value: object, default: int = 0) -> int:
    try:
        return int(str(value).strip())
    except (TypeError, ValueError):
        return default


def as_bool(value: object) -> bool:
    if isinstance(value, bool):
        return value
    return str(value or "").strip().casefold() in {"1", "true", "yes", "y", "dnc"}


def slugify(value: object) -> str:
    raw = unicodedata.normalize("NFKD", str(value or ""))
    raw = "".join(ch for ch in raw if not unicodedata.combining(ch)).casefold()
    return re.sub(r"_+", "_", re.sub(r"[^a-z0-9]+", "_", raw)).strip("_")


def normalize_language(value: object) -> str:
    return slugify(value).replace("_", "-") or "en"


def normalize_email(value: object) -> str:
    return text(value).casefold()


def normalize_status(value: object, allowed: set[str], fallback: str) -> str:
    status = slugify(value).replace("-", "_")
    return status if status in allowed else fallback


def key_for(table: str, row: dict) -> object:
    if table == "campaigns":
        return row["legacy_id"]
    if table == "campaign_templates":
        return (row["campaign_legacy_id"], int(row["touch_no"]), row["language"])
    if table == "campaign_targets":
        return (row["campaign_legacy_id"], row["contact_legacy_id"])
    if table == "campaign_messages":
        return row["legacy_id"] or row["message_id"]
    return normalize_email(row["email"])


def adapt_campaign(raw: dict) -> tuple[dict | None, list[str]]:
    legacy_id = text(pick(raw, "legacy_id", "source_id", "uuid", "id"))
    name = text(pick(raw, "name", "campaign_name", "title"))
    if not legacy_id or not name:
        return None, ["campaign without legacy_id/name skipped"]
    return {
        "legacy_id": legacy_id, "name": name,
        "slug": text(pick(raw, "slug")) or slugify(name),
        "status": normalize_status(pick(raw, "status", "state"), CAMPAIGN_STATUSES, "draft"),
        "daily_cap": max(0, as_int(pick(raw, "daily_cap", "cap", "daily_limit"), 0)),
        "template_set": text(pick(raw, "template_set", "template_group", "templateset")),
    }, []


def adapt_template(raw: dict, campaign_legacy_id: str) -> dict:
    return {
        "campaign_legacy_id": text(pick(raw, "campaign_legacy_id", default=campaign_legacy_id)),
        "touch_no": max(0, as_int(pick(raw, "touch_no", "touch", "sequence"), 0)),
        "language": normalize_language(pick(raw, "language", "lang", "locale")),
        "subject": text(pick(raw, "subject", "title")),
        "body": text(pick(raw, "body", "content", "text")),
    }


def adapt_target(raw: dict, campaign_legacy_id: str) -> dict:
    return {
        "campaign_legacy_id": text(pick(raw, "campaign_legacy_id", default=campaign_legacy_id)),
        "contact_legacy_id": text(pick(raw, "contact_legacy_id", "contact_id", "legacy_contact_id")),
        "status": normalize_status(pick(raw, "status", "state"), TARGET_STATUSES, "pending"),
        "touch_no": max(0, as_int(pick(raw, "touch_no", "touch", "sequence"), 0)),
        "last_sent_at": text(pick(raw, "last_sent_at", "sent_at")),
        "next_due_at": text(pick(raw, "next_due_at", "due_at", "scheduled_at")),
        "_email": normalize_email(pick(raw, "email", "address")),  # preview-only
        "_do_not_contact": as_bool(pick(raw, "do_not_contact", "dnc", "opt_out")),
    }


def adapt_message(raw: dict, campaign_legacy_id: str) -> dict:
    legacy_id = text(pick(raw, "legacy_id", "message_legacy_id", "source_id"))
    message_id = text(pick(raw, "message_id", "legacy_message_id", default=legacy_id))
    status = normalize_status(pick(raw, "status", "state"), MESSAGE_STATUSES, "draft")
    return {
        "legacy_id": legacy_id or message_id, "message_id": message_id or legacy_id,
        "campaign_legacy_id": text(pick(raw, "campaign_legacy_id", default=campaign_legacy_id)),
        "contact_legacy_id": text(pick(raw, "contact_legacy_id", "contact_id", "legacy_contact_id")),
        "touch_no": max(0, as_int(pick(raw, "touch_no", "touch", "sequence"), 0)),
        "subject": text(pick(raw, "subject", "title")),
        "body": text(pick(raw, "body", "content", "text")),
        "status": status,
        "sent_at": text(pick(raw, "sent_at", "sent_date")) if status == "sent" else "",
    }


def adapt_suppression(raw: dict) -> dict | None:
    email = normalize_email(pick(raw, "email", "address"))
    if "@" not in email:
        return None
    return {"email": email,
            "reason": text(pick(raw, "reason", "suppression_reason", default="manual")),
            "source": text(pick(raw, "source", "source_system", default="legacy-xrm"))}


def load_records(path: Path) -> list[dict]:
    if not path.exists():
        raise FileNotFoundError(f"source fixture not found: {path}")
    suffix = path.suffix.casefold()
    records: list[dict] = []
    if suffix in {".jsonl", ".ndjson"}:
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip():
                parsed = json.loads(line)
                if not isinstance(parsed, dict):
                    raise ValueError(f"{path}: every JSONL line must be an object")
                records.append(parsed)
    elif suffix == ".json":
        parsed = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(parsed, list):
            records = [item for item in parsed if isinstance(item, dict)]
        elif isinstance(parsed, dict):
            records = [item for key in ("campaigns", "suppressions") for item in parsed.get(key, [])]
        else:
            raise ValueError(f"{path}: JSON must be a list or an object")
    else:
        raise ValueError(f"unsupported fixture extension: {path.suffix}")
    return records


def split_records(records: list[dict]) -> tuple[list[dict], list[dict], list[str]]:
    campaigns: list[dict] = []
    suppressions: list[dict] = []
    warnings: list[str] = []
    for raw in records:
        kind = slugify(pick(raw, "kind", "record_type", "type"))
        if kind in {"suppression", "suppressions", "optout", "do_not_contact"}:
            adapted = adapt_suppression(raw)
            (suppressions.append(adapted) if adapted else
             warnings.append("suppression without a valid e-mail skipped"))
            continue
        if kind and kind not in {"campaign", "campaigns"}:
            warnings.append(f"unknown record kind {kind!r} skipped")
            continue
        campaign, campaign_warnings = adapt_campaign(raw)
        warnings.extend(campaign_warnings)
        if campaign is None:
            continue
        campaigns.append(campaign)
        for marker, adapter in (("__template__", adapt_template), ("__target__", adapt_target),
                                ("__message__", adapt_message)):
            key = marker.strip("_") + "s"
            for item in raw.get(key, []) or []:
                if isinstance(item, dict):
                    campaigns.append({marker: adapter(item, campaign["legacy_id"])})
        for item in raw.get("suppressions", []) or []:
            adapted = adapt_suppression(item) if isinstance(item, dict) else None
            if adapted:
                suppressions.append(adapted)
    return campaigns, suppressions, warnings


def preview_targets(targets: list[dict], suppressed: set[str]) -> dict[str, int]:
    counts = {"targets": len(targets), "eligible": 0, "already_sent": 0, "excluded_status": 0,
              "suppressed": 0, "do_not_contact": 0, "missing_email": 0}
    for target in targets:
        if target["status"] == "sent":
            counts["already_sent"] += 1
        elif target["status"] in EXCLUDED_TARGET_STATUSES:
            counts["excluded_status"] += 1
        elif not target["_email"]:
            counts["missing_email"] += 1
        elif target["_email"] in suppressed:
            counts["suppressed"] += 1
        elif target["_do_not_contact"]:
            counts["do_not_contact"] += 1
        else:
            counts["eligible"] += 1
    return counts


class CampaignStore:
    """SQLite target with an in-memory plan so dry runs write nothing."""

    def __init__(self, path: Path, dry_run: bool):
        self.path, self.dry_run = path, dry_run
        self.conn: sqlite3.Connection | None = None
        self.rows: dict[str, dict[object, dict]] = {table: {} for table in TABLE_ORDER}
        if path.exists():
            target = f"file:{path}?mode=ro" if dry_run else str(path)
            self.conn = sqlite3.connect(target, uri=dry_run)
            self.conn.row_factory = sqlite3.Row
            if not dry_run:
                self._create_schema()
            self._load()
        elif not dry_run:
            path.parent.mkdir(parents=True, exist_ok=True)
            self.conn = sqlite3.connect(path)
            self.conn.row_factory = sqlite3.Row
            self._create_schema()

    def _create_schema(self) -> None:
        for statement in SCHEMA:
            self.conn.execute(statement)
        self.conn.commit()

    def _load(self) -> None:
        for table in TABLE_ORDER:
            try:
                cursor = self.conn.execute(f"SELECT * FROM {table}")
            except sqlite3.OperationalError:
                continue
            for record in cursor.fetchall():
                row = dict(record)
                self.rows[table][key_for(table, row)] = row

    def upsert(self, table: str, row: dict) -> str:
        key = key_for(table, row)
        existing = self.rows[table].get(key)
        if existing is None:
            self._write(table, key, row)
            return "insert"
        merged = dict(existing)
        merged.update(row)
        if existing.get("status") == "sent":
            # A historical send is irreversible: keep it even if source says draft.
            merged["status"] = "sent"
            field = {"campaigns": "sent_at", "campaign_targets": "last_sent_at",
                     "campaign_messages": "sent_at"}.get(table)
            if field and existing.get(field):
                merged[field] = existing[field]
        if all(str(merged.get(c, "")) == str(existing.get(c, "")) for c in COLUMNS[table]):
            return "skip"
        self._write(table, key, merged)
        return "update"

    def _write(self, table: str, key: object, row: dict) -> None:
        columns = COLUMNS[table]
        if self.conn is not None and not self.dry_run:
            placeholders = ", ".join("?" for _ in columns)
            self.conn.execute(
                f"INSERT OR REPLACE INTO {table} ({', '.join(columns)}) VALUES ({placeholders})",
                [row.get(column) for column in columns],
            )
        self.rows[table][key] = dict(row)

    def close(self) -> None:
        if self.conn is not None:
            if not self.dry_run:
                self.conn.commit()
            self.conn.close()
            self.conn = None


def run(records: list[dict], target: Path, dry_run: bool) -> dict:
    campaign_records, suppressions, warnings = split_records(records)
    store = CampaignStore(target, dry_run)
    counts = {table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0} for table in TABLE_ORDER}
    preview: dict[str, list[dict]] = {}
    seen: dict[str, set[object]] = {table: set() for table in TABLE_ORDER}
    base = [item for item in campaign_records if not any(
        marker in item for marker in ("__template__", "__target__", "__message__"))]
    known = {campaign["legacy_id"] for campaign in base}
    known.update(store.rows["campaigns"])

    def store_row(table: str, row: dict) -> None:
        key = key_for(table, row)
        if not key or (isinstance(key, tuple) and not all(key)):
            warnings.append(f"{table}: row without a usable key skipped")
            return
        if key in seen[table]:
            counts[table]["duplicate"] += 1
            warnings.append(f"{table}: duplicate source key {key!r} skipped")
            return
        seen[table].add(key)
        counts[table][store.upsert(table, row)] += 1

    for campaign in base:
        store_row("campaigns", campaign)
    for item in campaign_records:
        for marker, table in (("__template__", "campaign_templates"),
                              ("__target__", "campaign_targets"),
                              ("__message__", "campaign_messages")):
            if marker not in item:
                continue
            row = item[marker]
            if row["campaign_legacy_id"] not in known:
                warnings.append(f"{table} for unknown campaign {row['campaign_legacy_id']!r} skipped")
            elif marker == "__target__":
                preview.setdefault(row["campaign_legacy_id"], []).append(row)
                store_row(table, {k: v for k, v in row.items() if not k.startswith("_")})
            else:
                store_row(table, row)
    for suppression in suppressions:
        store_row("campaign_suppressions", suppression)

    suppressed = {s["email"] for s in suppressions}
    suppressed.update(store.rows["campaign_suppressions"])
    totals = {name: sum(counts[t][name] for t in TABLE_ORDER)
              for name in ("insert", "update", "skip", "duplicate")}
    report = {
        "dry_run": dry_run,
        "source": {"rows": len(records), "campaigns": len(base),
                   "suppressions": len(suppressions)},
        "target": {"path": str(target), "written": not dry_run},
        "counts": counts, "totals": totals,
        "entities": {table: len(store.rows[table]) for table in TABLE_ORDER},
        "recipient_preview": {campaign_id: preview_targets(targets, suppressed)
                              for campaign_id, targets in sorted(preview.items())},
        "sends": 0, "approval_required": True, "warnings": warnings,
    }
    store.close()
    return report


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Import legacy XRM campaigns into GB XRM.")
    parser.add_argument("--source", type=Path,
                        default=Path(__file__).resolve().parent / "fixtures" / "sample_campaigns.jsonl")
    parser.add_argument("--target", type=Path, default=Path("xrm_target.db"))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only, write nothing (default)")
    mode.add_argument("--apply", action="store_true", help="persist to the target")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        report = run(load_records(args.source), args.target, dry_run=not args.apply)
    except (OSError, ValueError) as exc:
        print(f"xrm-campaign-import: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True))
        return 0
    print(f"xrm-campaign-import {'DRY RUN' if report['dry_run'] else 'APPLY'}: "
          f"{report['source']['rows']} source records")
    for table in TABLE_ORDER:
        row = report["counts"][table]
        print(f"  {table:21s} insert={row['insert']:3d} update={row['update']:3d} "
              f"skip={row['skip']:3d} duplicate={row['duplicate']:3d} "
              f"total={report['entities'][table]}")
    print("  sends=0 approval_required=yes (the importer never sends)")
    if report["dry_run"]:
        print("  target not written (use --apply to persist)")
    if report["warnings"]:
        print(f"  warnings={len(report['warnings'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
