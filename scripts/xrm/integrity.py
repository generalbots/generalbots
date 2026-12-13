"""Pure rules for the XRM portfolio mirror.

The legacy importer copies relationship records into three tables
(``accounts``, ``contacts`` and ``leads``).  This module validates the part of
that migration the XRM *portfolios* rely on:

* the stored ``category`` is one of the canonical taxonomy slugs and agrees
  with the legacy ``kind``/``contact_type`` provenance;
* a lead lives only in the ``leads`` table and a non-lead never does;
* ``normalized_name`` is the normalised display name;
* ``do_not_contact`` is a 0/1 flag and ``tags`` is a JSON array.

It is pure Python (no I/O) so the importer, the repair CLI and the tests share
exactly one definition.  A plan is a list of column-level changes; the caller
decides whether to write them (dry run writes nothing).
"""

from __future__ import annotations

import json
from typing import Any

from xrm.categories import (
    CANONICAL_CATEGORIES,
    is_canonical,
    map_category,
    normalize_name,
)

# The four portfolios the GB Desktop XRM screen renders
# (``botui/ui/suite/xrm/xrm-relationships.js``).
PORTFOLIO_CATEGORIES = (
    "investor_fund",
    "investor_angel",
    "partner",
    "customer",
)

LEAD_CATEGORY = "lead"

NAME_FIELD = {"accounts": "name", "contacts": "full_name", "leads": "title"}

# Every unrepairable issue the caller must show to a human.
MANUAL_CODES = frozenset(
    {
        "contact_without_account",
        "duplicate_default_pipeline",
        "empty_pipeline",
        "unknown_category",
    }
)


def as_flag(value: object) -> int:
    """Return a 0/1 SQLite flag from any legacy boolean spelling."""
    if isinstance(value, bool):
        return int(value)
    if isinstance(value, (int, float)):
        return int(bool(value))
    return int(str(value or "").strip().casefold() in {"1", "true", "yes", "y", "sim", "dnc"})


def normalize_tags(value: object) -> str:
    """Return a canonical JSON array string for a tags column."""
    items: list[str] = []
    if isinstance(value, (list, tuple, set)):
        items = [str(item).strip() for item in value]
    else:
        text = str(value or "").strip()
        if text.startswith("["):
            try:
                parsed = json.loads(text)
            except json.JSONDecodeError:
                parsed = None
            if isinstance(parsed, list):
                items = [str(item).strip() for item in parsed]
        if not items:
            items = [part.strip() for part in text.replace(";", ",").split(",")]
    seen: list[str] = []
    for item in items:
        if item and item not in seen:
            seen.append(item)
    return json.dumps(seen, ensure_ascii=True)


def _display(table: str, row: dict[str, Any]) -> str:
    return str(row.get(NAME_FIELD[table]) or "").strip()


def expected_category(table: str, row: dict[str, Any]) -> str:
    """Resolve the category a migrated row must carry.

    ``leads`` is a one-way table: every row is a lead.  Accounts and contacts
    keep a canonical category; when legacy provenance exists it must match the
    same mapping the importer used.  An unmappable legacy lead cannot stay in a
    portfolio table, so it is parked in ``other`` instead of being silently
    dropped.
    """
    stored = str(row.get("category") or "").strip()
    if table == "leads":
        return LEAD_CATEGORY
    if is_canonical(stored) and stored != LEAD_CATEGORY:
        return stored
    legacy_kind = str(row.get("legacy_kind") or "").strip()
    legacy_type = str(row.get("legacy_contact_type") or "").strip()
    mapped = map_category(legacy_kind, legacy_type)
    if mapped == LEAD_CATEGORY:
        return "other"
    return mapped


def plan_row(table: str, row: dict[str, Any]) -> tuple[dict[str, Any], list[str]]:
    """Return the repaired column values and the codes that changed."""
    values: dict[str, Any] = {}
    codes: list[str] = []

    category = str(row.get("category") or "").strip()
    wanted = expected_category(table, row)
    if category != wanted:
        values["category"] = wanted
        codes.append("category_mismatch")

    name = _display(table, row)
    if name:
        normalized = normalize_name(name)
        if str(row.get("normalized_name") or "") != normalized:
            values["normalized_name"] = normalized
            codes.append("normalized_name")

    dnc = as_flag(row.get("do_not_contact"))
    if str(row.get("do_not_contact")) != str(dnc):
        values["do_not_contact"] = dnc
        codes.append("do_not_contact")

    if "tags" in row:
        tags = normalize_tags(row.get("tags"))
        if str(row.get("tags") or "") != tags:
            values["tags"] = tags
            codes.append("tags")

    return values, codes


def portfolio_counts(rows_by_table: dict[str, list[dict[str, Any]]]) -> dict[str, dict[str, int]]:
    """Category distribution across the three mirror tables."""
    counts = {slug: {table: 0 for table in NAME_FIELD} for slug in CANONICAL_CATEGORIES}
    for table, rows in rows_by_table.items():
        for row in rows:
            category = str(row.get("category") or "")
            if category in counts:
                counts[category][table] += 1
    return counts


def portfolio_summary(rows_by_table: dict[str, list[dict[str, Any]]]) -> dict[str, int]:
    """Row and portfolio coverage totals used by the report header."""
    summary = {f"{table}": len(rows) for table, rows in rows_by_table.items()}
    summary["portfolio_rows"] = sum(
        1
        for rows in rows_by_table.values()
        for row in rows
        if str(row.get("category") or "") in PORTFOLIO_CATEGORIES
    )
    summary["categories_used"] = len(
        {
            str(row.get("category") or "")
            for rows in rows_by_table.values()
            for row in rows
            if str(row.get("category") or "")
        }
    )
    return summary


def unrepaired_contact_links(
    contacts: list[dict[str, Any]], account_ids: set[str]
) -> list[dict[str, str]]:
    """Contacts that point at an account missing from the target.

    The repair would have to invent a link, so these stay manual: the caller
    reports them instead of clearing a possibly real relationship.
    """
    issues: list[dict[str, str]] = []
    for contact in contacts:
        account_id = str(contact.get("account_id") or "")
        if account_id and account_id not in account_ids:
            issues.append(
                {
                    "code": "contact_without_account",
                    "table": "contacts",
                    "id": str(contact.get("id") or ""),
                    "detail": f"account_id {account_id} is not in accounts",
                }
            )
    return issues
