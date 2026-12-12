#!/usr/bin/env python3
"""Offline, deterministic legacy-XRM entity importer.

Reads legacy rows from a JSONL/CSV fixture or a source PostgreSQL (via the
``XRM_SOURCE_DSN`` environment variable / ``--source-dsn``).  Each legacy row
is split into an account (organisation) and, when a person exists, a contact.
Rows whose mapped category is ``lead`` become leads.

Identity rules
--------------
* ``legacy_id`` is the primary natural key (one key per target table).
* The fallback key is normalised ``name + category``.
* An e-mail address is stored as an alias attribute only.  It is never a key
  and never used to match, merge or skip an entity.

The importer is idempotent: a second run over the same source updates nothing
and inserts nothing.  The default mode is a dry run that writes no files; pass
``--apply`` to persist to the target SQLite database.

No credentials, production data or external Python packages are used.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import shutil
import subprocess
import sys
import uuid
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from xrm.categories import (  # noqa: E402
    CANONICAL_CATEGORIES,
    identity_key,
    map_category,
    normalize_name,
)
from xrm.store import COLUMNS, Store  # noqa: E402

NAMESPACE = uuid.uuid5(uuid.NAMESPACE_URL, "general-bots/xrm/entity-import")


def pick(row: dict, *names: str, default: object = "") -> object:
    """Return the first non-empty value among legacy field aliases."""
    for name in names:
        value = row.get(name)
        if value is not None and value != "":
            return value
    return default


def as_bool(value: object) -> bool:
    if isinstance(value, bool):
        return value
    return str(value or "").strip().casefold() in {"1", "true", "yes", "y", "sim", "dnc"}


def parse_tags(value: object) -> list[str]:
    """Parse a list, JSON array or comma/semicolon separated tag string."""
    if value is None:
        return []
    if isinstance(value, (list, tuple, set)):
        items = [str(item) for item in value]
    else:
        text = str(value).strip()
        if not text:
            return []
        if text.startswith("["):
            try:
                parsed = json.loads(text)
            except json.JSONDecodeError:
                parsed = None
            items = [str(item) for item in parsed] if isinstance(parsed, list) else []
        else:
            items = re.split(r"[,;]", text)
    seen: list[str] = []
    for item in items:
        clean = item.strip()
        if clean and clean not in seen:
            seen.append(clean)
    return seen


def adapt(row: dict) -> dict:
    """Normalise legacy field aliases into one deterministic shape."""
    first_name = str(pick(row, "first_name", "firstname", "given_name")).strip()
    last_name = str(pick(row, "last_name", "lastname", "surname", "family_name")).strip()
    person_name = str(pick(row, "person_name", "contact_name")).strip()
    if not person_name and (first_name or last_name):
        person_name = " ".join(part for part in (first_name, last_name) if part)
    website = str(pick(row, "website", "url", "homepage")).strip()
    email = str(pick(row, "email", "primary_email", "contact_email")).strip().casefold()
    domain = str(pick(row, "domain")).strip().casefold()
    if not domain and "@" in email:
        domain = email.rsplit("@", 1)[1]
    return {
        "legacy_id": str(pick(row, "legacy_id", "source_id", "uuid", "id")).strip(),
        "kind": str(pick(row, "kind", "entity_kind")).strip(),
        "contact_type": str(pick(row, "contact_type", "contactType", "subtype", "category")).strip(),
        "name": str(pick(row, "name", "display_name", "full_name")).strip(),
        "org_name": str(pick(row, "org_name", "organization", "organisation", "company")).strip(),
        "person_name": person_name,
        "first_name": first_name,
        "last_name": last_name,
        "role": str(pick(row, "role", "job_title", "position")).strip(),
        "title": str(pick(row, "title")).strip(),
        "email": email,
        "phone": str(pick(row, "phone", "telephone", "mobile")).strip(),
        "website": website,
        "domain": domain,
        "source": str(pick(row, "source", "source_system", default="legacy-xrm")).strip(),
        "status": str(pick(row, "status", "stage", default="active")).strip(),
        "tags": parse_tags(pick(row, "tags", "labels")),
        "owner": str(pick(row, "owner", "owner_id", "responsible")).strip(),
        "do_not_contact": as_bool(pick(row, "do_not_contact", "dnc", "opt_out")),
    }


def target_id(table: str, legacy_id: str, name: str, category: str) -> str:
    basis = legacy_id or identity_key(name, category)
    return str(uuid.uuid5(NAMESPACE, f"{table}:{basis}"))


def derive(row: dict) -> list[dict]:
    """Split one normalised legacy row into account/contact/lead entities."""
    category = map_category(row["kind"], row["contact_type"])
    common = {
        "legacy_id": row["legacy_id"] or None,
        "category": category,
        "legacy_kind": row["kind"],
        "legacy_contact_type": row["contact_type"],
        "domain": row["domain"],
        "source": row["source"],
        "status": row["status"],
        "tags": json.dumps(row["tags"], ensure_ascii=True, sort_keys=False),
        "owner": row["owner"],
        "do_not_contact": int(row["do_not_contact"]),
    }

    if category == "lead":
        title = row["title"] or row["person_name"] or row["name"] or row["org_name"]
        if not title:
            return []
        entity = dict(common)
        entity.update(
            table="leads",
            title=title,
            normalized_name=normalize_name(title),
            email=row["email"],
            phone=row["phone"],
        )
        entity["id"] = target_id("leads", row["legacy_id"], title, category)
        return [entity]

    account_name = row["org_name"] or row["name"] or row["person_name"]
    if not account_name:
        return []

    entities: list[dict] = []
    account = dict(common)
    account.update(
        table="accounts",
        name=account_name,
        normalized_name=normalize_name(account_name),
        email=row["email"] if not row["person_name"] else "",
        phone=row["phone"],
        website=row["website"],
        domain=row["domain"],
    )
    account["id"] = target_id("accounts", row["legacy_id"], account_name, category)
    entities.append(account)

    if row["person_name"]:
        contact = dict(common)
        contact.update(
            table="contacts",
            account_id=account["id"],
            first_name=row["first_name"],
            last_name=row["last_name"],
            full_name=row["person_name"],
            normalized_name=normalize_name(row["person_name"]),
            email=row["email"],
            phone=row["phone"],
            role=row["role"],
        )
        contact["id"] = target_id("contacts", row["legacy_id"], row["person_name"], category)
        entities.append(contact)
    return entities


def load_jsonl(path: Path) -> list[dict]:
    rows: list[dict] = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            if not line.strip():
                continue
            parsed = json.loads(line)
            if not isinstance(parsed, dict):
                raise ValueError(f"{path}: every JSONL line must be an object")
            rows.append(parsed)
    return rows


def load_csv(path: Path) -> list[dict]:
    with path.open("r", encoding="utf-8", newline="") as handle:
        return [dict(row) for row in csv.DictReader(handle)]


def load_postgres(dsn: str, table: str) -> list[dict]:
    """Read a source table through the ``psql`` client (stdlib only)."""
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", table):
        raise ValueError(f"invalid source table name: {table!r}")
    psql = shutil.which("psql")
    if not psql:
        raise RuntimeError("psql client not found; install it or use a fixture")
    query = f'SELECT row_to_json(t)::text FROM (SELECT * FROM "{table}") t'
    completed = subprocess.run(
        [psql, "-X", "-q", "-A", "-t", "-c", query],
        text=True,
        capture_output=True,
        env={**os.environ, "PGDATABASE": dsn, "PGCLIENTENCODING": "UTF8"},
    )
    if completed.returncode != 0:
        detail = completed.stderr.strip().splitlines()[-1] if completed.stderr.strip() else "no detail"
        raise RuntimeError(f"psql exited {completed.returncode}: {detail[:240]}")
    rows: list[dict] = []
    for line in completed.stdout.splitlines():
        if line.strip():
            parsed = json.loads(line)
            if isinstance(parsed, dict):
                rows.append(parsed)
    return rows


def load_source(source: Path | None, dsn: str | None, table: str) -> tuple[list[dict], dict]:
    if source is not None:
        if not source.exists():
            raise FileNotFoundError(f"source fixture not found: {source}")
        suffix = source.suffix.casefold()
        if suffix in {".jsonl", ".ndjson", ".json"}:
            rows = load_jsonl(source)
            kind = "jsonl"
        elif suffix == ".csv":
            rows = load_csv(source)
            kind = "csv"
        else:
            raise ValueError(f"unsupported fixture extension: {source.suffix}")
        return rows, {"type": kind, "path": str(source), "rows": len(rows)}
    if dsn:
        rows = load_postgres(dsn, table)
        return rows, {"type": "postgres", "table": table, "rows": len(rows)}
    raise ValueError("provide --source FILE or XRM_SOURCE_DSN")


def empty_counts() -> dict[str, dict[str, int]]:
    return {table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0} for table in COLUMNS}


def run(rows: list[dict], source_meta: dict, target: Path, dry_run: bool) -> dict:
    store = Store(target, dry_run)
    counts = empty_counts()
    warnings: list[dict] = []

    for raw in rows:
        legacy = adapt(raw)
        current_account: dict | None = None
        for entity in derive(legacy):
            table = entity["table"]
            if table == "contacts" and current_account is not None:
                entity["account_id"] = current_account["id"]
            status, stored, matched_by = store.upsert(table, entity)
            counts[table][status] += 1
            if status == "duplicate":
                warnings.append(
                    {
                        "code": "identity_conflict",
                        "table": table,
                        "legacy_id": entity.get("legacy_id"),
                        "existing_legacy_id": stored.get("legacy_id"),
                        "matched_by": matched_by,
                        "note": "name+category matched a row with a different legacy_id; skipped",
                    }
                )
            alias_warning = store.add_alias(stored.get("email", ""), table, stored["id"])
            if alias_warning:
                warnings.append(alias_warning)
            if table == "accounts":
                current_account = stored

    totals = {key: sum(counts[table][key] for table in counts) for key in ("insert", "update", "skip", "duplicate")}
    report = {
        "dry_run": dry_run,
        "source": source_meta,
        "target": {"path": str(target), "written": not dry_run},
        "counts": counts,
        "totals": totals,
        "entities": store.counts(),
        "categories": list(CANONICAL_CATEGORIES),
        "warnings": warnings,
    }
    store.close()
    return report


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Import legacy XRM entities into GB XRM.")
    parser.add_argument("--source", type=Path, help="JSONL or CSV fixture to read")
    parser.add_argument("--source-dsn", help="PostgreSQL DSN (default: XRM_SOURCE_DSN)")
    parser.add_argument("--source-table", default=os.environ.get("XRM_SOURCE_TABLE", "contacts"))
    parser.add_argument("--target", type=Path, default=Path(os.environ.get("XRM_TARGET_DB", "xrm_target.db")))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only, write nothing (default)")
    mode.add_argument("--apply", action="store_true", help="persist to the target")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    dsn = args.source_dsn or os.environ.get("XRM_SOURCE_DSN")
    try:
        rows, source_meta = load_source(args.source, dsn, args.source_table)
        report = run(rows, source_meta, args.target, dry_run=not args.apply)
    except (OSError, ValueError, RuntimeError) as exc:
        print(f"xrm-import: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2))
    else:
        mode = "DRY RUN" if report["dry_run"] else "APPLY"
        print(f"xrm-import {mode}: {report['source']['rows']} source rows from {report['source']['type']}")
        for table in COLUMNS:
            row = report["counts"][table]
            print(
                f"  {table:9s} insert={row['insert']:3d} update={row['update']:3d} "
                f"skip={row['skip']:3d} duplicate={row['duplicate']:3d} total={report['entities'][table]}"
            )
        print(
            f"  totals    insert={report['totals']['insert']:3d} update={report['totals']['update']:3d} "
            f"skip={report['totals']['skip']:3d} duplicate={report['totals']['duplicate']:3d}"
        )
        if report["warnings"]:
            print(f"  warnings  {len(report['warnings'])}")
        if report["dry_run"]:
            print("  target not written (use --apply to persist)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
