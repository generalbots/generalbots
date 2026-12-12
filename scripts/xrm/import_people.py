#!/usr/bin/env python3
"""Offline, deterministic legacy-XRM people/jobs importer (#3322).

Writes ``people`` (public directory fields), ``people_private`` (restricted
HR/finance fields) and ``jobs`` (recruitment postings) to local SQLite.

Identity: ``legacy_id`` is the primary key and first match.  Without it the
fallback is normalised ``full_name + employer`` with a stable ``derived:`` id;
a later real ``legacy_id`` adopts the derived row.  E-mail is never a key.

Privacy: private values are persisted but never printed or reported.  The role
ACL (``self``/``manager``/``hr``/``admin``), export controls and read auditing
are target concerns and intentionally not implemented by this SQLite fixture.
Only synthetic ``example.com`` data is used.

Idempotent: a second run inserts nothing and reports zero duplicates.  The
default is a dry run that writes no file; ``--apply`` persists the target.
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from xrm.categories import normalize_name  # noqa: E402

PEOPLE_COLUMNS = (
    "legacy_id", "full_name", "display_name", "mobile", "email", "status",
    "location", "employer", "role", "seniority", "linkedin", "source",
)
PRIVATE_COLUMNS = (
    "person_legacy_id", "cpf", "bank", "agency", "account", "account_type",
    "pix", "birth_date", "address",
)
PRIVATE_FIELDS = PRIVATE_COLUMNS[1:]
JOB_COLUMNS = (
    "legacy_id", "title", "description", "skills", "wage", "company", "status",
)
COLUMNS = {"people": PEOPLE_COLUMNS, "people_private": PRIVATE_COLUMNS, "jobs": JOB_COLUMNS}
PRIMARY_KEYS = {"people": "legacy_id", "people_private": "person_legacy_id", "jobs": "legacy_id"}

DERIVED_PERSON = "derived:person:"
DERIVED_JOB = "derived:job:"

def _create(table: str, columns: tuple[str, ...], primary: str, suffix: str = "") -> str:
    fields = [
        f"{column} TEXT PRIMARY KEY{suffix}"
        if column == primary
        else f"{column} TEXT NOT NULL DEFAULT ''"
        for column in columns
    ]
    return f"CREATE TABLE IF NOT EXISTS {table} ({', '.join(fields)})"


SCHEMA = (
    _create("people", PEOPLE_COLUMNS, "legacy_id"),
    _create("people_private", PRIVATE_COLUMNS, "person_legacy_id", " REFERENCES people(legacy_id)"),
    _create("jobs", JOB_COLUMNS, "legacy_id"),
)


def pick(row: dict, *names: str, default: object = "") -> object:
    """Return the first non-empty value among legacy field aliases."""
    for name in names:
        value = row.get(name)
        if value is not None and value != "":
            return value
    return default


def parse_skills(value: object) -> list[str]:
    """Parse a list, JSON array or comma/semicolon separated skill string."""
    if value is None:
        return []
    if isinstance(value, (list, tuple, set)):
        items = [str(item) for item in value]
    else:
        text = str(value).strip()
        if not text:
            return []
        try:
            parsed = json.loads(text) if text.startswith("[") else None
        except json.JSONDecodeError:
            parsed = None
        items = [str(item) for item in parsed] if isinstance(parsed, list) else text.replace(";", ",").split(",")
    return list(dict.fromkeys(clean for clean in (item.strip() for item in items) if clean))


def fallback_key(full_name: object, employer: object) -> tuple[str, str]:
    return normalize_name(full_name), normalize_name(employer)


def derived_person_id(full_name: object, employer: object) -> str:
    name, org = fallback_key(full_name, employer)
    return f"{DERIVED_PERSON}{name}|{org}"


def derived_job_id(title: object, company: object) -> str:
    return f"{DERIVED_JOB}{normalize_name(title)}|{normalize_name(company)}"


def adapt_person(row: dict) -> dict:
    """Normalise one legacy row into the public directory shape."""
    full_name = str(pick(row, "full_name", "name", "person_name")).strip()
    display_name = str(pick(row, "display_name", "displayName", default=full_name)).strip()
    if not full_name:
        full_name = display_name
    legacy_id = str(pick(row, "legacy_id", "source_id", "uuid", "id")).strip()
    person = {
        "legacy_id": legacy_id,
        "full_name": full_name,
        "display_name": display_name,
        "mobile": str(pick(row, "mobile", "phone", "telephone", "cellphone")).strip(),
        "email": str(pick(row, "email", "e-mail", "primary_email")).strip().casefold(),
        "status": str(pick(row, "status", "state", default="active")).strip(),
        "location": str(pick(row, "location", "city", "office")).strip(),
        "employer": str(pick(row, "employer", "company", "org_name", "organization")).strip(),
        "role": str(pick(row, "role", "job_title", "position")).strip(),
        "seniority": str(pick(row, "seniority", "level")).strip(),
        "linkedin": str(pick(row, "linkedin", "linkedin_url")).strip(),
        "source": str(pick(row, "source", "source_system", default="legacy-xrm")).strip(),
    }
    if not person["legacy_id"]:
        person["legacy_id"] = derived_person_id(person["full_name"], person["employer"])
    return person


def adapt_private(row: dict) -> dict:
    """Normalise restricted fields; an empty mapping means no private row."""
    private = {
        "cpf": str(pick(row, "cpf", "tax_id")).strip(),
        "bank": str(pick(row, "bank", "bank_name")).strip(),
        "agency": str(pick(row, "agency", "branch")).strip(),
        "account": str(pick(row, "account", "account_number")).strip(),
        "account_type": str(pick(row, "account_type", "accountType")).strip(),
        "pix": str(pick(row, "pix", "pix_key")).strip(),
        "birth_date": str(pick(row, "birth_date", "birthdate", "dob")).strip(),
        "address": str(pick(row, "address", "full_address")).strip(),
    }
    return {field: value for field, value in private.items() if value}


def adapt_job(row: dict, default_company: str) -> dict:
    """Normalise one legacy job posting into the recruitment shape."""
    legacy_id = str(pick(row, "legacy_id", "job_id", "id")).strip()
    job = {
        "legacy_id": legacy_id,
        "title": str(pick(row, "title", "name", "role")).strip(),
        "description": str(pick(row, "description", "summary")).strip(),
        "skills": json.dumps(parse_skills(pick(row, "skills", "tags")), ensure_ascii=True),
        "wage": str(pick(row, "wage", "salary", "compensation")).strip(),
        "company": str(pick(row, "company", "employer", "org_name", default=default_company)).strip(),
        "status": str(pick(row, "status", "state", default="open")).strip(),
    }
    if not job["legacy_id"]:
        job["legacy_id"] = derived_job_id(job["title"], job["company"])
    return job


class Store:
    """SQLite target with an in-memory index so a dry run writes no file."""

    def __init__(self, path: Path, dry_run: bool) -> None:
        self.path = path
        self.dry_run = dry_run
        self.conn = None
        self.rows = {table: [] for table in COLUMNS}
        self.people_by_key: dict[str, dict] = {}
        self.people_by_fallback: dict[tuple[str, str], dict] = {}
        self.private_by_key: dict[str, dict] = {}
        self.jobs_by_key: dict[str, dict] = {}
        self._open()

    def _open(self) -> None:
        if not self.path.exists():
            if self.dry_run:
                return
            self.path.parent.mkdir(parents=True, exist_ok=True)
        target = f"file:{self.path}?mode=ro" if self.dry_run else str(self.path)
        self.conn = sqlite3.connect(target, uri=self.dry_run)
        self.conn.row_factory = sqlite3.Row
        if not self.dry_run:
            self._create_schema()
        self._load()

    def _create_schema(self) -> None:
        for statement in SCHEMA:
            self.conn.execute(statement)
        self.conn.commit()

    def _load(self) -> None:
        if self.conn is None:
            return
        for table in COLUMNS:
            try:
                cursor = self.conn.execute(f"SELECT * FROM {table}")
            except sqlite3.OperationalError:
                continue
            for record in cursor.fetchall():
                row = {column: record[column] for column in COLUMNS[table]}
                self.rows[table].append(row)
                if table == "people":
                    self._index_person(row)
                elif table == "people_private":
                    self.private_by_key[row["person_legacy_id"]] = row
                else:
                    self.jobs_by_key[row["legacy_id"]] = row

    def _index_person(self, row: dict) -> None:
        self.people_by_key[row["legacy_id"]] = row
        self.people_by_fallback[fallback_key(row["full_name"], row["employer"])] = row

    def _unindex_person(self, row: dict) -> None:
        if self.people_by_key.get(row["legacy_id"]) is row:
            del self.people_by_key[row["legacy_id"]]
        key = fallback_key(row["full_name"], row["employer"])
        if self.people_by_fallback.get(key) is row:
            del self.people_by_fallback[key]

    def _write(self, table: str, row: dict, drop_key: str | None = None) -> None:
        columns = COLUMNS[table]
        key = PRIMARY_KEYS[table]
        if not self.dry_run and self.conn is not None:
            if drop_key and drop_key != row[key]:
                self.conn.execute(f"DELETE FROM {table} WHERE {key} = ?", (drop_key,))
            placeholders = ", ".join("?" for _ in columns)
            self.conn.execute(
                f"INSERT OR REPLACE INTO {table} ({', '.join(columns)}) VALUES ({placeholders})",
                [row[column] for column in columns],
            )
            self.conn.commit()
        self.rows[table] = [
            item for item in self.rows[table] if item[key] not in {row[key], drop_key}
        ]
        self.rows[table].append(row)

    def upsert_person(self, incoming: dict) -> tuple[str, dict]:
        """Store a person; return ``(status, stored_row)``."""
        row = dict(incoming)
        existing = self.people_by_key.get(row["legacy_id"])
        matched_by = "legacy_id"
        if existing is None:
            existing = self.people_by_fallback.get(fallback_key(row["full_name"], row["employer"]))
            matched_by = "name_employer"
        if existing is None:
            self._write("people", row)
            self._index_person(row)
            return "insert", row

        merged = dict(existing)
        merged.update(row)
        merged["legacy_id"] = existing["legacy_id"]
        if matched_by == "name_employer":
            incoming_is_real = not row["legacy_id"].startswith(DERIVED_PERSON)
            existing_is_derived = existing["legacy_id"].startswith(DERIVED_PERSON)
            if incoming_is_real and existing_is_derived:
                merged["legacy_id"] = row["legacy_id"]
            elif incoming_is_real and existing["legacy_id"] != row["legacy_id"]:
                return "duplicate", existing
        if all(str(merged.get(c, "")) == str(existing.get(c, "")) for c in PEOPLE_COLUMNS):
            return "skip", existing
        self._unindex_person(existing)
        self._write("people", merged, drop_key=existing["legacy_id"])
        self._index_person(merged)
        return "update", merged

    def upsert_private(self, person_legacy_id: str, values: dict) -> tuple[str, dict]:
        row = {"person_legacy_id": person_legacy_id}
        row.update({field: values.get(field, "") for field in PRIVATE_FIELDS})
        existing = self.private_by_key.get(person_legacy_id)
        if existing is not None and all(str(row[c]) == str(existing[c]) for c in PRIVATE_COLUMNS):
            return "skip", existing
        self._write("people_private", row)
        self.private_by_key[person_legacy_id] = row
        return ("update" if existing is not None else "insert"), row

    def upsert_job(self, incoming: dict) -> tuple[str, dict]:
        row = dict(incoming)
        existing = self.jobs_by_key.get(row["legacy_id"])
        if existing is not None and all(str(row[c]) == str(existing[c]) for c in JOB_COLUMNS):
            return "skip", existing
        self._write("jobs", row)
        self.jobs_by_key[row["legacy_id"]] = row
        return ("update" if existing is not None else "insert"), row

    def counts(self) -> dict[str, int]:
        return {table: len(self.rows[table]) for table in COLUMNS}

    def close(self) -> None:
        if self.conn is not None:
            self.conn.close()
            self.conn = None


def load_source(source: Path) -> list[dict]:
    if not source.exists():
        raise FileNotFoundError(f"source fixture not found: {source}")
    suffix = source.suffix.casefold()
    if suffix in {".jsonl", ".ndjson"}:
        rows: list[dict] = []
        with source.open("r", encoding="utf-8") as handle:
            for line in handle:
                if not line.strip():
                    continue
                parsed = json.loads(line)
                if not isinstance(parsed, dict):
                    raise ValueError(f"{source}: every JSONL line must be an object")
                rows.append(parsed)
        return rows
    if suffix == ".json":
        parsed = json.loads(source.read_text(encoding="utf-8"))
        if not isinstance(parsed, list) or not all(isinstance(row, dict) for row in parsed):
            raise ValueError(f"{source}: JSON source must be a list of objects")
        return parsed
    raise ValueError(f"unsupported fixture extension: {source.suffix}")


def empty_counts() -> dict[str, dict[str, int]]:
    return {table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0} for table in COLUMNS}


def run(rows: list[dict], source_meta: dict, target: Path, dry_run: bool) -> dict:
    store = Store(target, dry_run)
    counts = empty_counts()
    warnings: list[dict] = []

    for raw in rows:
        person = adapt_person(raw)
        if not person["full_name"]:
            warnings.append({"code": "person_missing_name", "note": "row skipped"})
            continue
        status, stored = store.upsert_person(person)
        counts["people"][status] += 1
        if status == "duplicate":
            warnings.append(
                {
                    "code": "identity_conflict",
                    "table": "people",
                    "legacy_id": person["legacy_id"],
                    "existing_legacy_id": stored["legacy_id"],
                    "note": "name+employer matched a row with a different legacy_id; skipped",
                }
            )

        private = adapt_private(raw)
        if private and status != "duplicate":
            private_status, _ = store.upsert_private(stored["legacy_id"], private)
            counts["people_private"][private_status] += 1

        jobs = raw.get("jobs", [])
        if not isinstance(jobs, list):
            warnings.append({"code": "invalid_jobs", "legacy_id": person["legacy_id"]})
            jobs = []
        for job_raw in jobs:
            if not isinstance(job_raw, dict):
                warnings.append({"code": "invalid_job", "legacy_id": person["legacy_id"]})
                continue
            job = adapt_job(job_raw, person["employer"])
            if not job["title"]:
                counts["jobs"]["skip"] += 1
                warnings.append({"code": "job_missing_title", "legacy_id": job["legacy_id"]})
                continue
            job_status, _ = store.upsert_job(job)
            counts["jobs"][job_status] += 1

    totals = {
        key: sum(counts[table][key] for table in counts)
        for key in ("insert", "update", "skip", "duplicate")
    }
    report = {
        "dry_run": dry_run,
        "source": source_meta,
        "target": {"path": str(target), "written": not dry_run},
        "counts": counts,
        "totals": totals,
        "entities": store.counts(),
        "private": {
            "fields": list(PRIVATE_FIELDS),
            "acl": "target concern: self/manager/hr/admin; not enforced by this SQLite fixture",
        },
        "warnings": warnings,
    }
    store.close()
    return report


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Import legacy XRM people and jobs into GB.")
    parser.add_argument("--source", type=Path, required=True, help="JSONL/JSON fixture to read")
    parser.add_argument(
        "--target",
        type=Path,
        default=Path(os.environ.get("XRM_PEOPLE_DB", "xrm_people.db")),
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only, write nothing (default)")
    mode.add_argument("--apply", action="store_true", help="persist to the target")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        rows = load_source(args.source)
        report = run(
            rows,
            {"type": args.source.suffix.lstrip(".").casefold() or "jsonl", "path": str(args.source), "rows": len(rows)},
            args.target,
            dry_run=not args.apply,
        )
    except (OSError, ValueError) as exc:
        print(f"xrm-people-import: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2))
        return 0

    mode = "DRY RUN" if report["dry_run"] else "APPLY"
    print(f"xrm-people-import {mode}: {report['source']['rows']} source rows from {report['source']['type']}")
    for table in COLUMNS:
        row = report["counts"][table]
        print(
            f"  {table:13s} insert={row['insert']:3d} update={row['update']:3d} "
            f"skip={row['skip']:3d} duplicate={row['duplicate']:3d} total={report['entities'][table]}"
        )
    print(
        f"  totals        insert={report['totals']['insert']:3d} update={report['totals']['update']:3d} "
        f"skip={report['totals']['skip']:3d} duplicate={report['totals']['duplicate']:3d}"
    )
    print(f"  private       stored fields: {', '.join(PRIVATE_FIELDS)} (values never printed)")
    if report["warnings"]:
        print(f"  warnings      {len(report['warnings'])}")
    if report["dry_run"]:
        print("  target not written (use --apply to persist)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
