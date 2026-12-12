"""SQLite target store for the legacy XRM importer.

The store keeps an in-memory index alongside SQLite so a dry run can compute
the exact insert/update/skip plan without creating or writing a file.
"""

from __future__ import annotations

import sqlite3
from pathlib import Path

from xrm.categories import identity_key, normalize_name

NAME_FIELD = {"accounts": "name", "contacts": "full_name", "leads": "title"}

COLUMNS = {
    "accounts": (
        "id", "legacy_id", "category", "legacy_kind", "legacy_contact_type",
        "name", "normalized_name", "email", "phone", "website", "domain",
        "source", "status", "tags", "owner", "do_not_contact",
    ),
    "contacts": (
        "id", "legacy_id", "account_id", "category", "legacy_kind",
        "legacy_contact_type", "first_name", "last_name", "full_name",
        "normalized_name", "email", "phone", "role", "domain", "source",
        "status", "tags", "owner", "do_not_contact",
    ),
    "leads": (
        "id", "legacy_id", "category", "legacy_kind", "legacy_contact_type",
        "title", "normalized_name", "email", "phone", "domain", "source",
        "status", "tags", "owner", "do_not_contact",
    ),
}

SCHEMA = (
    """CREATE TABLE IF NOT EXISTS accounts (
        id TEXT PRIMARY KEY,
        legacy_id TEXT,
        category TEXT NOT NULL,
        legacy_kind TEXT NOT NULL DEFAULT '',
        legacy_contact_type TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL,
        normalized_name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        phone TEXT NOT NULL DEFAULT '',
        website TEXT NOT NULL DEFAULT '',
        domain TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT '',
        tags TEXT NOT NULL DEFAULT '[]',
        owner TEXT NOT NULL DEFAULT '',
        do_not_contact INTEGER NOT NULL DEFAULT 0,
        UNIQUE(normalized_name, category)
    )""",
    """CREATE TABLE IF NOT EXISTS contacts (
        id TEXT PRIMARY KEY,
        legacy_id TEXT,
        account_id TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL,
        legacy_kind TEXT NOT NULL DEFAULT '',
        legacy_contact_type TEXT NOT NULL DEFAULT '',
        first_name TEXT NOT NULL DEFAULT '',
        last_name TEXT NOT NULL DEFAULT '',
        full_name TEXT NOT NULL,
        normalized_name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        phone TEXT NOT NULL DEFAULT '',
        role TEXT NOT NULL DEFAULT '',
        domain TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT '',
        tags TEXT NOT NULL DEFAULT '[]',
        owner TEXT NOT NULL DEFAULT '',
        do_not_contact INTEGER NOT NULL DEFAULT 0,
        UNIQUE(normalized_name, category)
    )""",
    """CREATE TABLE IF NOT EXISTS leads (
        id TEXT PRIMARY KEY,
        legacy_id TEXT,
        category TEXT NOT NULL,
        legacy_kind TEXT NOT NULL DEFAULT '',
        legacy_contact_type TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL,
        normalized_name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        phone TEXT NOT NULL DEFAULT '',
        domain TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT '',
        tags TEXT NOT NULL DEFAULT '[]',
        owner TEXT NOT NULL DEFAULT '',
        do_not_contact INTEGER NOT NULL DEFAULT 0,
        UNIQUE(normalized_name, category)
    )""",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_accounts_legacy ON accounts(legacy_id) WHERE legacy_id IS NOT NULL",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_contacts_legacy ON contacts(legacy_id) WHERE legacy_id IS NOT NULL",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_leads_legacy ON leads(legacy_id) WHERE legacy_id IS NOT NULL",
)


class Store:
    """SQLite target with an in-memory index so dry runs write nothing."""

    def __init__(self, path: Path, dry_run: bool):
        self.path = path
        self.dry_run = dry_run
        self.conn: sqlite3.Connection | None = None
        self.rows = {table: [] for table in COLUMNS}
        self.by_legacy: dict[str, dict[str, dict]] = {table: {} for table in COLUMNS}
        self.by_identity: dict[str, dict[str, dict]] = {table: {} for table in COLUMNS}
        self.aliases: dict[str, set[tuple[str, str]]] = {}
        self._open()

    def _open(self) -> None:
        if self.path.exists():
            if self.dry_run:
                self.conn = sqlite3.connect(f"file:{self.path}?mode=ro", uri=True)
                self.conn.row_factory = sqlite3.Row
            else:
                self.conn = sqlite3.connect(self.path)
                self.conn.row_factory = sqlite3.Row
                for statement in SCHEMA:
                    self.conn.execute(statement)
                self.conn.commit()
            self._load()
        elif not self.dry_run:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.conn = sqlite3.connect(self.path)
            self.conn.row_factory = sqlite3.Row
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
                row = dict(record)
                self.rows[table].append(row)
                self._index(table, row)
                if row.get("email"):
                    self.aliases.setdefault(row["email"], set()).add((table, row["id"]))

    def _index(self, table: str, row: dict) -> None:
        if row.get("legacy_id"):
            self.by_legacy[table][row["legacy_id"]] = row
        self.by_identity[table][f"{row['normalized_name']}|{row['category']}"] = row

    def _unindex(self, table: str, row: dict) -> None:
        if row.get("legacy_id") and self.by_legacy[table].get(row["legacy_id"]) is row:
            del self.by_legacy[table][row["legacy_id"]]
        key = f"{row['normalized_name']}|{row['category']}"
        if self.by_identity[table].get(key) is row:
            del self.by_identity[table][key]
        if row.get("email"):
            self.aliases.get(row["email"], set()).discard((table, row["id"]))

    def match(self, table: str, legacy_id: str, name: str, category: str) -> tuple[dict | None, str]:
        if legacy_id and legacy_id in self.by_legacy[table]:
            return self.by_legacy[table][legacy_id], "legacy_id"
        row = self.by_identity[table].get(identity_key(name, category))
        if row is not None:
            return row, "name_category"
        return None, ""

    def upsert(self, table: str, incoming: dict) -> tuple[str, dict, str]:
        """Return ``(status, stored_row, matched_by)``."""
        row = dict(incoming)
        name = row[NAME_FIELD[table]]
        row["normalized_name"] = normalize_name(name)
        existing, matched_by = self.match(table, row.get("legacy_id") or "", name, row["category"])

        if existing is None:
            self._write(table, row)
            return "insert", row, ""

        merged = dict(existing)
        merged.update(row)
        merged["id"] = existing["id"]

        if matched_by == "name_category" and existing.get("legacy_id") and row.get("legacy_id"):
            if existing["legacy_id"] != row["legacy_id"]:
                return "duplicate", existing, matched_by
        if matched_by == "name_category" and not existing.get("legacy_id"):
            merged["legacy_id"] = row.get("legacy_id")

        if all(str(merged.get(column, "")) == str(existing.get(column, "")) for column in COLUMNS[table]):
            return "skip", existing, matched_by

        self._unindex(table, existing)
        self._write(table, merged)
        return "update", merged, matched_by

    def _write(self, table: str, row: dict) -> None:
        columns = COLUMNS[table]
        values = [row.get(column) for column in columns]
        if not self.dry_run and self.conn is not None:
            placeholders = ", ".join("?" for _ in columns)
            self.conn.execute(
                f"INSERT OR REPLACE INTO {table} ({', '.join(columns)}) VALUES ({placeholders})",
                values,
            )
            self.conn.commit()
        self.rows[table] = [item for item in self.rows[table] if item.get("id") != row.get("id")]
        self.rows[table].append(row)
        self._index(table, row)

    def add_alias(self, email: str, table: str, entity_id: str) -> dict | None:
        email = (email or "").strip().casefold()
        if not email:
            return None
        owners = self.aliases.setdefault(email, set())
        collision = bool(owners) and (table, entity_id) not in owners
        owners.add((table, entity_id))
        if collision:
            return {
                "code": "email_alias_collision",
                "email": email,
                "entity": f"{table}:{entity_id}",
                "note": "e-mail is an alias only; entities were not merged or skipped",
            }
        return None

    def counts(self) -> dict[str, int]:
        return {table: len(self.rows[table]) for table in COLUMNS}

    def close(self) -> None:
        if self.conn is not None:
            self.conn.close()
            self.conn = None
