"""Legacy XRM field aliases and row mapping for the OKR importer.

Pure Python (no I/O): every legacy field alias, converter and target-table
mapping lives here so the CLI and tests stay small and deterministic.
"""

from __future__ import annotations

import json
import re
import unicodedata
import uuid

NAMESPACE = uuid.uuid5(uuid.NAMESPACE_URL, "general-bots/xrm/okr-import")

AREAS = {
    "okr": (
        "objectives", "key_results", "initiatives", "risks",
        "decision_gates", "business_plans",
    ),
    "knowledge": ("knowledge_pages", "knowledge_entries"),
    "products": ("products", "product_features", "product_plugins"),
    "work_items": ("tasks", "items"),
}

KIND_TO_TABLE = {
    "objective": "objectives", "objectives": "objectives", "okr": "objectives",
    "key_result": "key_results", "key_results": "key_results", "kr": "key_results",
    "initiative": "initiatives", "initiatives": "initiatives",
    "risk": "risks", "risks": "risks",
    "decision_gate": "decision_gates", "decision_gates": "decision_gates",
    "gate": "decision_gates",
    "business_plan": "business_plans", "business_plans": "business_plans",
    "plan": "business_plans",
    "knowledge_page": "knowledge_pages", "knowledge_pages": "knowledge_pages",
    "page": "knowledge_pages",
    "knowledge_entry": "knowledge_entries", "knowledge_entries": "knowledge_entries",
    "entry": "knowledge_entries",
    "product": "products", "products": "products",
    "product_feature": "product_features", "product_features": "product_features",
    "feature": "product_features",
    "product_plugin": "product_plugins", "product_plugins": "product_plugins",
    "plugin": "product_plugins",
    "task": "tasks", "tasks": "tasks",
    "item": "items", "items": "items", "issue": "items", "issues": "items",
}


def slug(value: object) -> str:
    text = unicodedata.normalize("NFKD", str(value or ""))
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    return re.sub(r"_+", "_", re.sub(r"[^a-z0-9]+", "_", text.casefold())).strip("_")


def pick(row: dict, *names: str, default: object = "") -> object:
    """Return the first non-empty value among legacy field aliases."""
    for name in names:
        value = row.get(name)
        if value is not None and value != "":
            return value
    return default


def as_text(value: object) -> str:
    return "" if value is None else str(value).strip()


def as_int(value: object) -> int | None:
    text = as_text(value)
    if not text:
        return None
    try:
        return int(float(text))
    except ValueError:
        return None


def as_float(value: object) -> float | None:
    text = as_text(value)
    if not text:
        return None
    try:
        return float(text)
    except ValueError:
        return None


def as_bool(value: object, default: bool = False) -> bool:
    if value is None or value == "":
        return default
    if isinstance(value, bool):
        return value
    return as_text(value).casefold() in {"1", "true", "yes", "y", "on", "current"}


def as_subjects(value: object) -> str:
    if value is None:
        items: list[str] = []
    elif isinstance(value, (list, tuple, set)):
        items = [as_text(item) for item in value]
    else:
        text = as_text(value)
        if text.startswith("["):
            try:
                parsed = json.loads(text)
            except json.JSONDecodeError:
                parsed = None
            items = [as_text(item) for item in parsed] if isinstance(parsed, list) else []
        else:
            items = re.split(r"[,;]", text)
    unique = sorted({item for item in items if item})
    return json.dumps(unique, ensure_ascii=True)


def version_key(version: object) -> tuple:
    parts = re.findall(r"\d+|[a-z]+", as_text(version).casefold())
    return tuple((0, int(part)) if part.isdigit() else (1, part) for part in parts)


def table_for_kind(kind: object) -> str | None:
    return KIND_TO_TABLE.get(slug(kind))


def area_for_table(table: str) -> str:
    for area, tables in AREAS.items():
        if table in tables:
            return area
    return ""


def derive_legacy_id(table: str, row: dict, basis: str) -> str:
    legacy_id = as_text(pick(row, "legacy_id", "source_id", "uuid", "id"))
    if legacy_id:
        return legacy_id
    if not basis:
        return ""
    return str(uuid.uuid5(NAMESPACE, f"{table}:{basis}"))


def adapt_row(row: dict) -> tuple[str, dict] | None:
    """Map one legacy row to ``(target_table, entity)`` or ``None``."""
    table = table_for_kind(pick(row, "kind", "type", "entity", "table"))
    if table is None:
        return None
    if table == "objectives":
        entity = {
            "legacy_id": derive_legacy_id(table, row, as_text(pick(row, "code", "objective_code"))),
            "code": as_text(pick(row, "code", "objective_code", "obj_code")),
            "title": as_text(pick(row, "title", "name", "objective")),
            "year": as_int(pick(row, "year", "fy", "fiscal_year")),
            "owner": as_text(pick(row, "owner", "owner_id", "responsible")),
            "status": as_text(pick(row, "status", "state", default="active")),
        }
    elif table == "key_results":
        entity = {
            "legacy_id": derive_legacy_id(
                table, row,
                f"{as_text(pick(row, 'objective_code', 'objective'))}:{as_text(pick(row, 'code'))}",
            ),
            "objective_code": as_text(pick(row, "objective_code", "objective", "objective_id")),
            "code": as_text(pick(row, "code", "kr_code", "key_result_code")),
            "metric": as_text(pick(row, "metric", "measure", "name")),
            "baseline": as_float(pick(row, "baseline", "start")),
            "target": as_float(pick(row, "target", "goal")),
            "owner": as_text(pick(row, "owner", "owner_id", "responsible")),
            "score": as_float(pick(row, "score", "current", "value")),
        }
    elif table == "initiatives":
        entity = {
            "legacy_id": derive_legacy_id(table, row, as_text(pick(row, "code"))),
            "code": as_text(pick(row, "code", "initiative_code")),
            "title": as_text(pick(row, "title", "name", "initiative")),
            "owner": as_text(pick(row, "owner", "owner_id", "responsible")),
            "status": as_text(pick(row, "status", "state", default="planned")),
        }
    elif table in {"risks", "decision_gates"}:
        entity = {
            "legacy_id": derive_legacy_id(table, row, as_text(pick(row, "code"))),
            "code": as_text(pick(row, "code", "risk_code", "gate_code")),
            "title": as_text(pick(row, "title", "name", "risk", "gate")),
            "status": as_text(pick(row, "status", "state", default="open")),
        }
    elif table == "business_plans":
        entity = {
            "legacy_id": derive_legacy_id(
                table, row,
                f"{as_text(pick(row, 'version'))}:{as_text(pick(row, 'language', 'lang', default='en'))}",
            ),
            "version": as_text(pick(row, "version", "plan_version")),
            "language": as_text(pick(row, "language", "lang", default="en")),
            "title": as_text(pick(row, "title", "name")),
            "body": as_text(pick(row, "body", "content", "text", "plan")),
            "is_current": 0,
        }
        entity["_current"] = as_bool(pick(row, "current", "is_current", "active"))
    elif table == "knowledge_pages":
        source_path = as_text(pick(row, "source_path", "path", "source", "url"))
        entity = {
            "legacy_id": derive_legacy_id(table, row, source_path),
            "source_path": source_path,
            "title": as_text(pick(row, "title", "name")),
            "body": as_text(pick(row, "body", "content", "text", "markdown")),
        }
    elif table == "knowledge_entries":
        entity = {
            "legacy_id": derive_legacy_id(
                table, row, as_text(pick(row, "question", "q", "prompt")),
            ),
            "question": as_text(pick(row, "question", "q", "prompt")),
            "answer": as_text(pick(row, "answer", "a", "response")),
            "subjects": as_subjects(pick(row, "subjects", "topics", "tags")),
        }
    elif table == "products":
        entity = {
            "legacy_id": derive_legacy_id(table, row, as_text(pick(row, "key", "product_key", "sku"))),
            "key": as_text(pick(row, "key", "product_key", "sku")),
            "name": as_text(pick(row, "name", "title", "product")),
            "status": as_text(pick(row, "status", "state", default="active")),
        }
    elif table == "product_features":
        product_key = as_text(pick(row, "product_key", "product", "product_id"))
        entity = {
            "legacy_id": derive_legacy_id(
                table, row, f"{product_key}:{as_text(pick(row, 'key', 'feature_key', 'code'))}",
            ),
            "product_key": product_key,
            "key": as_text(pick(row, "key", "feature_key", "code")),
            "name": as_text(pick(row, "name", "title", "feature")),
            "status": as_text(pick(row, "status", "state", default="active")),
        }
    elif table == "product_plugins":
        product_key = as_text(pick(row, "product_key", "product", "product_id"))
        entity = {
            "legacy_id": derive_legacy_id(
                table, row, f"{product_key}:{as_text(pick(row, 'key', 'plugin_key', 'code'))}",
            ),
            "product_key": product_key,
            "key": as_text(pick(row, "key", "plugin_key", "code")),
            "name": as_text(pick(row, "name", "title", "plugin")),
            "enabled": int(as_bool(pick(row, "enabled", "active"), default=True)),
        }
    elif table == "tasks":
        entity = {
            "legacy_id": derive_legacy_id(table, row, as_text(pick(row, "task_key", "key", "code"))),
            "task_key": as_text(pick(row, "task_key", "key", "code")),
            "title": as_text(pick(row, "title", "name", "task")),
            "status": as_text(pick(row, "status", "state", default="open")),
            "owner": as_text(pick(row, "owner", "owner_id", "assignee")),
            "priority": as_text(pick(row, "priority", "prio", default="normal")),
            "due": as_text(pick(row, "due", "due_date", "deadline")),
        }
    else:  # items
        entity = {
            "legacy_id": derive_legacy_id(
                table, row, as_text(pick(row, "item_key", "title", "name")),
            ),
            "item_type": as_text(pick(row, "item_type", "issue_type", "type", default="issue")),
            "title": as_text(pick(row, "title", "name", "item")),
            "status": as_text(pick(row, "status", "state", default="open")),
            "owner": as_text(pick(row, "owner", "owner_id", "assignee")),
            "priority": as_text(pick(row, "priority", "prio", default="normal")),
            "due": as_text(pick(row, "due", "due_date", "deadline")),
        }
    if not entity["legacy_id"]:
        return None
    return table, entity
