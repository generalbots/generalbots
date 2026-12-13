#!/usr/bin/env python3
"""Offline, deterministic importer for the legacy XRM form state (#3330).

Reads synthetic legacy ``form_fill_runs`` and ``system_prompts`` rows from a
JSONL/JSON fixture and writes them to a local SQLite target. The default is a
dry run: it never creates the target and opens an existing target read-only.

Identity keys are the legacy run id and ``(slug, version)`` for prompts, so a
second import inserts nothing. A historical ``submitted`` run stays submitted
even when the source later reports a draft status; the importer never rewrites
submission history. No network, secrets or production records are used.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
import unicodedata
from pathlib import Path
from typing import Any

TABLE_ORDER = ("xrm_form_fill_runs", "xrm_prompts")
COLUMNS = {
    "xrm_form_fill_runs": ("legacy_id", "url", "status", "vendor", "page_fingerprint",
                           "field_map", "missing_facts", "evidence", "browser_session_id",
                           "screenshot_url", "submitted", "created_at"),
    "xrm_prompts": ("slug", "version", "body", "is_active", "metadata", "created_at"),
}
SCHEMA = (
    "CREATE TABLE IF NOT EXISTS xrm_form_fill_runs (legacy_id TEXT PRIMARY KEY, "
    "url TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'blocked', vendor TEXT NOT NULL DEFAULT '', "
    "page_fingerprint TEXT NOT NULL DEFAULT '', field_map TEXT NOT NULL DEFAULT '{}', "
    "missing_facts TEXT NOT NULL DEFAULT '[]', evidence TEXT NOT NULL DEFAULT '{}', "
    "browser_session_id TEXT NOT NULL DEFAULT '', screenshot_url TEXT NOT NULL DEFAULT '', "
    "submitted INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS xrm_prompts (slug TEXT NOT NULL, version INTEGER NOT NULL, "
    "body TEXT NOT NULL, is_active INTEGER NOT NULL DEFAULT 0, metadata TEXT NOT NULL DEFAULT '{}', "
    "created_at TEXT NOT NULL DEFAULT '', PRIMARY KEY (slug, version))",
)
RUN_STATUSES = {"blocked", "ready", "handoff", "submitted", "failed"}


def text(value: Any) -> str:
    return "" if value is None else str(value).strip()


def pick(row: dict, *names: str, default: Any = "") -> Any:
    for name in names:
        value = row.get(name)
        if value is not None and value != "":
            return value
    return default


def as_int(value: Any, default: int = 0) -> int:
    try:
        return int(str(value).strip())
    except (TypeError, ValueError):
        return default


def as_bool(value: Any) -> bool:
    if isinstance(value, bool):
        return value
    return str(value or "").strip().casefold() in {"1", "true", "yes", "y", "submitted", "sent"}


def slugify(value: Any) -> str:
    raw = unicodedata.normalize("NFKD", str(value or ""))
    raw = "".join(ch for ch in raw if not unicodedata.combining(ch)).casefold()
    return "_".join(part for part in "".join(
        ch if ch.isalnum() else " " for ch in raw).split())


def json_text(value: Any, fallback: str) -> str:
    if value is None or value == "":
        return fallback
    if isinstance(value, str):
        stripped = value.strip()
        try:
            value = json.loads(stripped)
        except json.JSONDecodeError:
            return json.dumps(stripped, ensure_ascii=False)
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def string_list(value: Any) -> list[str]:
    if isinstance(value, list):
        return [text(item) for item in value if text(item)]
    return [part.strip() for part in text(value).split(",") if part.strip()]


def normalize_status(value: Any) -> str:
    status = slugify(value).replace(" ", "_")
    return status if status in RUN_STATUSES else "blocked"


def adapt_run(raw: dict) -> tuple[dict | None, list[str]]:
    legacy_id = text(pick(raw, "legacy_id", "source_id", "uuid", "id"))
    url = text(pick(raw, "url", "form_url", "page_url"))
    if not legacy_id or not url:
        return None, ["form run without legacy_id/url skipped"]
    status = normalize_status(pick(raw, "status", "state"))
    submitted = as_bool(pick(raw, "submitted", "is_submitted", "sent"))
    if submitted:
        status = "submitted"
    elif status == "submitted":
        # A submitted status with submitted=false is contradictory; keep the
        # run reviewable instead of claiming a send that never happened.
        status = "handoff"
    field_map = pick(raw, "field_map", "fields")
    if isinstance(field_map, list):
        field_map = {"fields": field_map}
    return {
        "legacy_id": legacy_id,
        "url": url,
        "status": status,
        "vendor": text(pick(raw, "vendor", "form_vendor")) or "native",
        "page_fingerprint": text(pick(raw, "page_fingerprint", "fingerprint")),
        "field_map": json_text(field_map, "{}"),
        "missing_facts": json_text(string_list(pick(raw, "missing_facts", "blockers")), "[]"),
        "evidence": json_text(pick(raw, "evidence", "outcome"), "{}"),
        "browser_session_id": text(pick(raw, "browser_session_id", "session_id")),
        "screenshot_url": text(pick(raw, "screenshot_url", "screenshot")),
        "submitted": 1 if status == "submitted" else 0,
        "created_at": text(pick(raw, "created_at", "created", "submitted_at")),
    }, []


def adapt_prompt(raw: dict) -> tuple[dict | None, list[str]]:
    slug = slugify(pick(raw, "slug", "name", "prompt_slug"))
    body = text(pick(raw, "body", "content", "prompt", "text"))
    if not slug or not body:
        return None, ["prompt without slug/body skipped"]
    version = max(0, as_int(pick(raw, "version", "prompt_version"), 1))
    return {
        "slug": slug,
        "version": version,
        "body": body,
        "is_active": 1 if as_bool(pick(raw, "is_active", "active", "enabled")) else 0,
        "metadata": json_text(pick(raw, "metadata", "meta"), "{}"),
        "created_at": text(pick(raw, "created_at", "created")),
    }, []


def load_records(path: Path) -> list[dict]:
    if not path.exists():
        raise FileNotFoundError(f"source fixture not found: {path}")
    suffix = path.suffix.casefold()
    records: list[dict] = []
    if suffix in {".jsonl", ".ndjson"}:
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            parsed = json.loads(line)
            if not isinstance(parsed, dict):
                raise ValueError(f"{path}: every JSONL line must be an object")
            records.append(parsed)
    elif suffix == ".json":
        parsed = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(parsed, list):
            records = [item for item in parsed if isinstance(item, dict)]
        elif isinstance(parsed, dict):
            for key in ("form_runs", "runs", "prompts"):
                for item in parsed.get(key, []) or []:
                    if isinstance(item, dict):
                        records.append({"kind": key, **item})
        else:
            raise ValueError(f"{path}: JSON must be a list or an object")
    else:
        raise ValueError(f"unsupported fixture extension: {path.suffix}")
    return records


def split_records(records: list[dict]) -> tuple[list[dict], list[dict], list[str]]:
    runs: list[dict] = []
    prompts: list[dict] = []
    warnings: list[str] = []
    for raw in records:
        kind = slugify(pick(raw, "kind", "record_type", "type"))
        run_like = kind in {"run", "runs", "form_run", "form_runs", "form_fill_run", "form_fill_runs"}
        prompt_like = kind in {"prompt", "prompts", "system_prompt", "system_prompts"}
        if not kind:
            run_like = bool(pick(raw, "url", "form_url"))
            prompt_like = bool(pick(raw, "slug", "prompt_slug"))
        if prompt_like:
            adapted, adapted_warnings = adapt_prompt(raw)
            warnings.extend(adapted_warnings)
            if adapted:
                prompts.append(adapted)
            continue
        if not run_like:
            warnings.append(f"unknown record kind {kind!r} skipped")
            continue
        adapted, adapted_warnings = adapt_run(raw)
        warnings.extend(adapted_warnings)
        if adapted:
            runs.append(adapted)
        for item in raw.get("prompts", []) or []:
            if isinstance(item, dict):
                prompt, prompt_warnings = adapt_prompt(item)
                warnings.extend(prompt_warnings)
                if prompt:
                    prompts.append(prompt)
    return runs, prompts, warnings


def key_for(table: str, row: dict) -> object:
    if table == "xrm_form_fill_runs":
        return row["legacy_id"]
    return (row["slug"], int(row["version"]))


class FormStateStore:
    """SQLite target with an in-memory plan so a dry run writes nothing."""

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
        if existing.get("status") == "submitted":
            # Submission history is irreversible: never reopen a submitted run.
            merged["status"] = "submitted"
            merged["submitted"] = 1
        if all(str(merged.get(column, "")) == str(existing.get(column, "")) for column in COLUMNS[table]):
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
    runs, prompts, warnings = split_records(records)
    store = FormStateStore(target, dry_run)
    counts = {table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0} for table in TABLE_ORDER}
    try:
        for table, rows in (("xrm_form_fill_runs", runs), ("xrm_prompts", prompts)):
            for row in rows:
                outcome = store.upsert(table, row)
                counts[table][outcome] += 1
    finally:
        store.close()
    return {
        "dry_run": dry_run,
        "source": {"type": "fixture", "rows": len(records)},
        "counts": counts,
        "totals": {key: sum(table[key] for table in counts.values())
                   for key in ("insert", "update", "skip", "duplicate")},
        "entities": {"form_runs": len(runs), "prompts": len(prompts)},
        "warnings": warnings,
    }


def report_text(report: dict) -> str:
    mode = "DRY RUN" if report["dry_run"] else "APPLIED"
    lines = [f"XRM form-state import ({mode})",
             f"source rows: {report['source']['rows']}",
             f"form runs: {report['entities']['form_runs']}",
             f"prompts: {report['entities']['prompts']}"]
    for table, counts in report["counts"].items():
        lines.append(f"{table}: +{counts['insert']} ~{counts['update']} "
                     f"={counts['skip']} !{counts['duplicate']}")
    for warning in report["warnings"]:
        lines.append(f"warning: {warning}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Import legacy XRM form runs and prompts")
    parser.add_argument("--source", required=True, help="JSONL/JSON fixture")
    parser.add_argument("--target", default="xrm_forms_target.db", help="SQLite target")
    parser.add_argument("--apply", action="store_true", help="write the plan (default: dry run)")
    parser.add_argument("--json", action="store_true", help="machine-readable report")
    args = parser.parse_args(argv)
    records = load_records(Path(args.source))
    report = run(records, Path(args.target), dry_run=not args.apply)
    print(json.dumps(report, indent=1) if args.json else report_text(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
