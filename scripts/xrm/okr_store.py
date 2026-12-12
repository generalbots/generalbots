"""SQLite target store for the XRM OKR/knowledge/product/work-item importer.

The store keeps every table indexed by ``legacy_id`` in memory so a dry run can
report the exact insert/update/skip plan without creating or writing a file.
``legacy_id`` is the primary key of every table, which makes a second import of
the same source a no-op.
"""

from __future__ import annotations

import sqlite3
from pathlib import Path

TABLES = (
    "objectives",
    "key_results",
    "initiatives",
    "risks",
    "decision_gates",
    "business_plans",
    "knowledge_pages",
    "knowledge_entries",
    "products",
    "product_features",
    "product_plugins",
    "tasks",
    "items",
)

COLUMNS = {
    "objectives": ("legacy_id", "code", "title", "year", "owner", "status"),
    "key_results": (
        "legacy_id", "objective_code", "code", "metric", "baseline", "target",
        "owner", "score",
    ),
    "initiatives": ("legacy_id", "code", "title", "owner", "status"),
    "risks": ("legacy_id", "code", "title", "status"),
    "decision_gates": ("legacy_id", "code", "title", "status"),
    "business_plans": (
        "legacy_id", "version", "language", "title", "body", "is_current",
    ),
    "knowledge_pages": ("legacy_id", "source_path", "title", "body"),
    "knowledge_entries": (
        "legacy_id", "question", "answer", "subjects",
    ),
    "products": ("legacy_id", "key", "name", "status"),
    "product_features": (
        "legacy_id", "product_key", "key", "name", "status",
    ),
    "product_plugins": (
        "legacy_id", "product_key", "key", "name", "enabled",
    ),
    "tasks": (
        "legacy_id", "task_key", "title", "status", "owner", "priority", "due",
    ),
    "items": (
        "legacy_id", "item_type", "title", "status", "owner", "priority", "due",
    ),
}

INTEGER_COLUMNS = {"year", "is_current", "enabled"}
REAL_COLUMNS = {"baseline", "target", "score"}

SCHEMA = (
    """CREATE TABLE IF NOT EXISTS objectives (
        legacy_id TEXT PRIMARY KEY,
        code TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        year INTEGER,
        owner TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS key_results (
        legacy_id TEXT PRIMARY KEY,
        objective_code TEXT NOT NULL DEFAULT '',
        code TEXT NOT NULL DEFAULT '',
        metric TEXT NOT NULL DEFAULT '',
        baseline REAL,
        target REAL,
        owner TEXT NOT NULL DEFAULT '',
        score REAL
    )""",
    """CREATE TABLE IF NOT EXISTS initiatives (
        legacy_id TEXT PRIMARY KEY,
        code TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        owner TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS risks (
        legacy_id TEXT PRIMARY KEY,
        code TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS decision_gates (
        legacy_id TEXT PRIMARY KEY,
        code TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS business_plans (
        legacy_id TEXT PRIMARY KEY,
        version TEXT NOT NULL DEFAULT '',
        language TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        body TEXT NOT NULL DEFAULT '',
        is_current INTEGER NOT NULL DEFAULT 0
    )""",
    """CREATE TABLE IF NOT EXISTS knowledge_pages (
        legacy_id TEXT PRIMARY KEY,
        source_path TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        body TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS knowledge_entries (
        legacy_id TEXT PRIMARY KEY,
        question TEXT NOT NULL DEFAULT '',
        answer TEXT NOT NULL DEFAULT '',
        subjects TEXT NOT NULL DEFAULT '[]'
    )""",
    """CREATE TABLE IF NOT EXISTS products (
        legacy_id TEXT PRIMARY KEY,
        key TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS product_features (
        legacy_id TEXT PRIMARY KEY,
        product_key TEXT NOT NULL DEFAULT '',
        key TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS product_plugins (
        legacy_id TEXT PRIMARY KEY,
        product_key TEXT NOT NULL DEFAULT '',
        key TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL DEFAULT '',
        enabled INTEGER NOT NULL DEFAULT 1
    )""",
    """CREATE TABLE IF NOT EXISTS tasks (
        legacy_id TEXT PRIMARY KEY,
        task_key TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT '',
        owner TEXT NOT NULL DEFAULT '',
        priority TEXT NOT NULL DEFAULT '',
        due TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE TABLE IF NOT EXISTS items (
        legacy_id TEXT PRIMARY KEY,
        item_type TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT '',
        owner TEXT NOT NULL DEFAULT '',
        priority TEXT NOT NULL DEFAULT '',
        due TEXT NOT NULL DEFAULT ''
    )""",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_business_plans_current "
    "ON business_plans(is_current) WHERE is_current = 1",
)


def _normalize(column: str, value: object) -> object:
    if value is None or value == "":
        return None if column in REAL_COLUMNS or column in INTEGER_COLUMNS else ""
    if column in INTEGER_COLUMNS:
        return int(value)
    if column in REAL_COLUMNS:
        return float(value)
    return str(value)


def _same(table: str, left: dict, right: dict) -> bool:
    return all(
        _normalize(column, left.get(column))
        == _normalize(column, right.get(column))
        for column in COLUMNS[table]
    )


class Store:
    """SQLite target with an in-memory index so a dry run writes nothing."""

    def __init__(self, path: Path, dry_run: bool):
        self.path = Path(path)
        self.dry_run = dry_run
        self.conn: sqlite3.Connection | None = None
        self.rows: dict[str, dict[str, dict]] = {table: {} for table in TABLES}
        self._open()

    def _open(self) -> None:
        if self.path.exists():
            if self.dry_run:
                self.conn = sqlite3.connect(f"file:{self.path}?mode=ro", uri=True)
            else:
                self.conn = sqlite3.connect(self.path)
                self._create_schema()
            self.conn.row_factory = sqlite3.Row
            self._load()
        elif not self.dry_run:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.conn = sqlite3.connect(self.path)
            self.conn.row_factory = sqlite3.Row
            self._create_schema()

    def _create_schema(self) -> None:
        if self.conn is None:
            return
        for statement in SCHEMA:
            self.conn.execute(statement)
        self.conn.commit()

    def _load(self) -> None:
        if self.conn is None:
            return
        for table in TABLES:
            try:
                cursor = self.conn.execute(f"SELECT * FROM {table}")
            except sqlite3.OperationalError:
                continue
            for record in cursor.fetchall():
                row = dict(record)
                self.rows[table][row["legacy_id"]] = row

    def match(self, table: str, legacy_id: str) -> dict | None:
        return self.rows[table].get(legacy_id)

    def upsert(self, table: str, incoming: dict) -> tuple[str, dict]:
        """Return ``(status, stored_row)`` with status insert/update/skip."""
        row = {column: incoming.get(column) for column in COLUMNS[table]}
        existing = self.match(table, row["legacy_id"])
        if existing is None:
            self._write(table, row, is_update=False)
            return "insert", row
        if _same(table, existing, row):
            return "skip", existing
        self._write(table, row, is_update=True)
        return "update", row

    def _write(self, table: str, row: dict, is_update: bool) -> None:
        columns = COLUMNS[table]
        values = [row.get(column) for column in columns]
        if not self.dry_run and self.conn is not None:
            if is_update:
                assignments = ", ".join(
                    f"{column} = ?" for column in columns if column != "legacy_id"
                )
                update_values = [
                    row.get(column) for column in columns if column != "legacy_id"
                ]
                self.conn.execute(
                    f"UPDATE {table} SET {assignments} WHERE legacy_id = ?",
                    [*update_values, row["legacy_id"]],
                )
            else:
                placeholders = ", ".join("?" for _ in columns)
                self.conn.execute(
                    f"INSERT INTO {table} ({', '.join(columns)}) "
                    f"VALUES ({placeholders})",
                    values,
                )
            self.conn.commit()
        self.rows[table][row["legacy_id"]] = row

    def ensure_single_current(self, legacy_id: str) -> None:
        """Clear the current flag on every plan except ``legacy_id``."""
        if not legacy_id:
            return
        for other_id, row in list(self.rows["business_plans"].items()):
            if other_id == legacy_id or not row.get("is_current"):
                continue
            row["is_current"] = 0
            if not self.dry_run and self.conn is not None:
                self.conn.execute(
                    "UPDATE business_plans SET is_current = 0 WHERE legacy_id = ?",
                    (other_id,),
                )
                self.conn.commit()

    def counts(self) -> dict[str, int]:
        return {table: len(self.rows[table]) for table in TABLES}

    def close(self) -> None:
        if self.conn is not None:
            self.conn.close()
            self.conn = None
