#!/usr/bin/env python3
"""Offline, deterministic legacy-XRM finance importer.

Reads customer billing records and ledger entries from a JSONL fixture and
writes two SQLite tables: ``customers`` (legacy_id, name, invoice_emails JSON,
cc_emails JSON, mobile, status) and ``finance_ledger`` (legacy_id, account,
entry_date, description, amount REAL, currency, category, person, source).
``legacy_id`` is the primary key of both tables; a re-import updates in place
and never duplicates a ledger row.  Customers also fall back to a normalised
name.  Rows with no identifier get a deterministic derived id.  Currency and
per-month totals are always reported.

The default mode is a dry run: an existing target is read read-only and
nothing is written.  ``--apply`` persists.  No network, credentials,
external packages or production data are used.
"""

from __future__ import annotations

import argparse, hashlib, json, math, os, re, sqlite3, sys
from datetime import datetime
from pathlib import Path
if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from xrm.categories import normalize_name  # noqa: E402

CUSTOMER_COLUMNS = ("legacy_id", "name", "invoice_emails", "cc_emails", "mobile", "status")
LEDGER_COLUMNS = ("legacy_id", "account", "entry_date", "description", "amount",
                  "currency", "category", "person", "source")
TABLES = {"customers": CUSTOMER_COLUMNS, "finance_ledger": LEDGER_COLUMNS}
NAME_ID_PREFIX = "name:"
LEDGER_ID_PREFIX = "ledger:"
DATE_FORMATS = ("%Y-%m-%d", "%Y/%m/%d", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%Y%m%d")
CURRENCY_SYMBOLS = {"$": "USD", "€": "EUR", "£": "GBP", "R$": "BRL"}
NUMBER_CHARS = re.compile(r"[^0-9.,\-]")

SCHEMA = (
    """CREATE TABLE IF NOT EXISTS customers (legacy_id TEXT PRIMARY KEY, name TEXT NOT NULL,
        invoice_emails TEXT NOT NULL DEFAULT '[]', cc_emails TEXT NOT NULL DEFAULT '[]',
        mobile TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')""",
    """CREATE TABLE IF NOT EXISTS finance_ledger (legacy_id TEXT PRIMARY KEY,
        account TEXT NOT NULL DEFAULT '', entry_date TEXT NOT NULL DEFAULT '',
        description TEXT NOT NULL DEFAULT '', amount REAL NOT NULL DEFAULT 0,
        currency TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '',
        person TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '')""",
)

def pick(row: dict, *names: str, default: object = "") -> object:
    for name in names:
        if row.get(name) not in (None, ""):
            return row[name]
    return default

def parse_date(value: object) -> str:
    text = str(value or "").strip()
    if not text:
        raise ValueError("entry_date is empty")
    candidate = text.replace("T", " ").split(" ", 1)[0]
    for fmt in DATE_FORMATS:
        try:
            return datetime.strptime(candidate, fmt).date().isoformat()
        except ValueError:
            continue
    raise ValueError(f"unrecognised date: {text!r}")

def parse_amount(value: object) -> float:
    if isinstance(value, bool):
        raise ValueError("amount must be a number")
    if isinstance(value, (int, float)):
        amount = float(value)
    else:
        text = str(value or "").strip()
        if not text:
            raise ValueError("amount is empty")
        negative = text.startswith("(") and text.endswith(")")
        if negative:
            text = text[1:-1]
        text = NUMBER_CHARS.sub("", text.replace("\u00a0", "").replace(" ", "").replace("−", "-"))
        if not text or text in {"-", ".", "-."}:
            raise ValueError(f"unrecognised amount: {value!r}")
        if "." in text and "," in text:
            if text.rfind(",") > text.rfind("."):
                text = text.replace(".", "").replace(",", ".")
            else:
                text = text.replace(",", "")
        elif "," in text:
            head, _, tail = text.rpartition(",")
            thousands = len(tail) == 3 and bool(head) and head.lstrip("-").isdigit()
            text = text.replace(",", "") if thousands else text.replace(",", ".")
        try:
            amount = float(text)
        except ValueError as exc:
            raise ValueError(f"unrecognised amount: {value!r}") from exc
        if negative:
            amount = -abs(amount)
    if not math.isfinite(amount):
        raise ValueError(f"non-finite amount: {value!r}")
    return round(amount, 2)

def normalize_currency(value: object) -> str:
    text = str(value or "").strip()
    if not text:
        return "UNSPECIFIED"
    upper = text.upper().replace(" ", "")
    if upper in CURRENCY_SYMBOLS:
        return CURRENCY_SYMBOLS[upper]
    if re.fullmatch(r"[A-Z]{3}", upper):
        return upper
    return re.sub(r"[^A-Z0-9]+", "_", upper).strip("_") or "UNSPECIFIED"

def parse_email_list(value: object) -> list[str]:
    if value is None:
        return []
    if isinstance(value, (list, tuple, set)):
        items = [str(item) for item in value]
    else:
        text = str(value).strip()
        if not text:
            return []
        parsed = None
        if text.startswith("["):
            try:
                parsed = json.loads(text)
            except json.JSONDecodeError:
                parsed = None
        items = [str(item) for item in parsed] if isinstance(parsed, list) else re.split(r"[,;]", text)
    addresses: list[str] = []
    for item in items:
        address = item.strip().casefold()
        if address and address not in addresses:
            addresses.append(address)
    return addresses

def classify(row: dict) -> str:
    record = str(pick(row, "record_type", "type")).strip().casefold()
    if record.startswith(("customer", "client", "billing")):
        return "customers"
    if record.startswith(("ledger", "entry", "transaction", "finance")):
        return "finance_ledger"
    return "finance_ledger" if any(key in row for key in ("entry_date", "date", "amount", "value")) else "customers"

def adapt_customer(row: dict) -> dict:
    name = str(pick(row, "name", "customer_name", "company", "display_name")).strip()
    if not normalize_name(name):
        return {}
    legacy_id = str(pick(row, "legacy_id", "customer_id", "uuid", "id")).strip()
    if not legacy_id:
        legacy_id = NAME_ID_PREFIX + normalize_name(name)
    return {
        "legacy_id": legacy_id, "name": name,
        "invoice_emails": json.dumps(parse_email_list(pick(row, "invoice_emails", "invoice_email", "billing_emails")), ensure_ascii=True),
        "cc_emails": json.dumps(parse_email_list(pick(row, "cc_emails", "cc_email", "cc")), ensure_ascii=True),
        "mobile": str(pick(row, "mobile", "phone", "telephone")).strip(),
        "status": str(pick(row, "status", default="active")).strip().casefold() or "active",
    }

def adapt_ledger(row: dict) -> dict:
    entry_date = parse_date(pick(row, "entry_date", "date", "posted_at", "entry_at"))
    amount = parse_amount(pick(row, "amount", "value", "total", "debit_credit"))
    currency = normalize_currency(pick(row, "currency", "currency_code", "ccy"))
    account = str(pick(row, "account", "account_name", "ledger_account", default="general")).strip() or "general"
    description = str(pick(row, "description", "memo", "details", "narrative")).strip()
    category = str(pick(row, "category", "bucket", default="uncategorized")).strip().casefold() or "uncategorized"
    person = str(pick(row, "person", "person_name", "contact", "counterparty")).strip()
    source = str(pick(row, "source", "source_system", default="legacy-xrm")).strip() or "legacy-xrm"
    legacy_id = str(pick(row, "legacy_id", "entry_id", "transaction_id", "id")).strip()
    if not legacy_id:
        basis = "|".join((account, entry_date, description, f"{amount:.2f}", currency, person))
        legacy_id = LEDGER_ID_PREFIX + hashlib.sha1(basis.encode("utf-8")).hexdigest()[:16]
    return {
        "legacy_id": legacy_id, "account": account, "entry_date": entry_date,
        "description": description, "amount": amount, "currency": currency,
        "category": category, "person": person, "source": source,
    }

def adapt(row: dict) -> tuple[str, dict]:
    table = classify(row)
    return table, adapt_customer(row) if table == "customers" else adapt_ledger(row)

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

def load_source(source: Path) -> tuple[list[dict], dict]:
    if not source.exists():
        raise FileNotFoundError(f"source fixture not found: {source}")
    if source.suffix.casefold() not in {".jsonl", ".ndjson", ".json"}:
        raise ValueError(f"unsupported fixture extension: {source.suffix}")
    rows = load_jsonl(source)
    return rows, {"type": "jsonl", "path": str(source), "rows": len(rows)}

class FinanceStore:
    """SQLite target with an in-memory index so dry runs write nothing."""

    def __init__(self, path: Path, dry_run: bool):
        self.path, self.dry_run, self.conn = path, dry_run, None
        self.customers: dict[str, dict] = {}
        self.ledger: dict[str, dict] = {}
        self.by_customer_name: dict[str, dict] = {}
        self._open()

    def _open(self) -> None:
        if self.path.exists():
            if self.dry_run:
                self.conn = sqlite3.connect(f"file:{self.path}?mode=ro", uri=True)
            else:
                self.conn = sqlite3.connect(self.path)
                self._create()
            self.conn.row_factory = sqlite3.Row
            self._load()
        elif not self.dry_run:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.conn = sqlite3.connect(self.path)
            self.conn.row_factory = sqlite3.Row
            self._create()

    def _create(self) -> None:
        if self.conn is not None:
            for statement in SCHEMA:
                self.conn.execute(statement)
            self.conn.commit()

    def _load(self) -> None:
        if self.conn is None:
            return
        for table, index in (("customers", self.customers), ("finance_ledger", self.ledger)):
            try:
                cursor = self.conn.execute(f"SELECT * FROM {table}")
            except sqlite3.OperationalError:
                continue
            for record in cursor.fetchall():
                row = dict(record)
                index[row["legacy_id"]] = row
                if table == "customers":
                    self.by_customer_name[normalize_name(row["name"])] = row

    def _write(self, table: str, row: dict) -> None:
        columns = TABLES[table]
        if not self.dry_run and self.conn is not None:
            placeholders = ", ".join("?" for _ in columns)
            self.conn.execute(
                f"INSERT OR REPLACE INTO {table} ({', '.join(columns)}) VALUES ({placeholders})",
                [row.get(column) for column in columns],
            )
            self.conn.commit()
        index = self.customers if table == "customers" else self.ledger
        index[row["legacy_id"]] = row
        if table == "customers":
            self.by_customer_name[normalize_name(row["name"])] = row

    def _same(self, table: str, existing: dict, incoming: dict) -> bool:
        for column in TABLES[table]:
            if column == "amount":
                if round(float(existing.get(column) or 0), 2) != round(float(incoming.get(column) or 0), 2):
                    return False
            elif str(existing.get(column, "")) != str(incoming.get(column, "")):
                return False
        return True

    def upsert_customer(self, incoming: dict) -> tuple[str, dict, str]:
        row = dict(incoming)
        existing = self.customers.get(row["legacy_id"])
        matched_by = "legacy_id" if existing else ""
        if existing is None:
            existing = self.by_customer_name.get(normalize_name(row["name"]))
            matched_by = "name" if existing else ""
        if existing is None:
            self._write("customers", row)
            return "insert", row, ""
        target_id = existing["legacy_id"]
        if matched_by == "name":
            incoming_real = not row["legacy_id"].startswith(NAME_ID_PREFIX)
            existing_real = not target_id.startswith(NAME_ID_PREFIX)
            if incoming_real and existing_real and row["legacy_id"] != target_id:
                return "duplicate", existing, matched_by
            if existing_real:
                target_id = existing["legacy_id"]
            elif incoming_real:
                target_id = row["legacy_id"]
        merged = dict(existing)
        merged.update(row)
        merged["legacy_id"] = target_id
        if self._same("customers", existing, merged):
            return "skip", existing, matched_by
        self.customers.pop(existing["legacy_id"], None)
        self.by_customer_name.pop(normalize_name(existing["name"]), None)
        self._write("customers", merged)
        return "update", merged, matched_by

    def upsert_ledger(self, incoming: dict) -> tuple[str, dict]:
        existing = self.ledger.get(incoming["legacy_id"])
        if existing is None:
            self._write("finance_ledger", incoming)
            return "insert", incoming
        if self._same("finance_ledger", existing, incoming):
            return "skip", existing
        self._write("finance_ledger", incoming)
        return "update", incoming

    def close(self) -> None:
        if self.conn is not None:
            self.conn.close()
            self.conn = None

def parse_filters(args: argparse.Namespace) -> dict:
    filters = {
        "from_date": parse_date(args.from_date) if args.from_date else "",
        "to_date": parse_date(args.to_date) if args.to_date else "",
        "account": (args.account or "").strip().casefold(), "category": (args.category or "").strip().casefold(),
        "person": (args.person or "").strip().casefold(), "currency": normalize_currency(args.currency) if args.currency else "",
    }
    if filters["from_date"] and filters["to_date"] and filters["from_date"] > filters["to_date"]:
        raise ValueError("--from-date must not be after --to-date")
    return {key: value for key, value in filters.items() if value}

def matches_filter(row: dict, filters: dict) -> bool:
    if filters.get("from_date") and row["entry_date"] < str(filters["from_date"]):
        return False
    if filters.get("to_date") and row["entry_date"] > str(filters["to_date"]):
        return False
    for field in ("account", "category", "person"):
        wanted = str(filters.get(field) or "").strip().casefold()
        if wanted and row[field].casefold() != wanted:
            return False
    wanted_currency = str(filters.get("currency") or "").strip().upper()
    return not wanted_currency or row["currency"] == wanted_currency

def empty_counts() -> dict[str, dict[str, int]]:
    return {table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0} for table in TABLES}

def _add_total(groups: dict, key: str, amount: float) -> None:
    bucket = groups.setdefault(key, {"count": 0, "amount": 0.0})
    bucket["count"] += 1
    bucket["amount"] += amount

def _finalize(groups: dict) -> dict:
    return {key: {"count": value["count"], "amount": round(value["amount"], 2)} for key, value in sorted(groups.items())}

def summarize(rows: list[dict]) -> dict:
    by_currency: dict[str, dict] = {}
    by_period: dict[str, dict] = {}
    for row in rows:
        _add_total(by_currency, row["currency"], row["amount"])
        _add_total(by_period.setdefault(row["entry_date"][:7], {}), row["currency"], row["amount"])
    return {"rows": len(rows), "by_currency": _finalize(by_currency),
            "by_period": {key: _finalize(value) for key, value in sorted(by_period.items())}}

def run(rows: list[dict], source_meta: dict, target: Path, dry_run: bool = True,
        filters: dict | None = None) -> dict:
    store = FinanceStore(target, dry_run)
    active_filters = filters or {}
    counts = empty_counts()
    warnings: list[dict] = []
    ledger_rows: list[dict] = []
    skipped_by_filter = 0
    for raw in rows:
        table, row = adapt(raw)
        if not row:
            counts[table]["skip"] += 1
            warnings.append({"code": "empty_row", "table": table})
            continue
        if table == "finance_ledger":
            if not matches_filter(row, active_filters):
                skipped_by_filter += 1
                continue
            ledger_rows.append(row)
            status, _ = store.upsert_ledger(row)
            counts[table][status] += 1
            if row["legacy_id"].startswith(LEDGER_ID_PREFIX):
                warnings.append({"code": "derived_legacy_id", "table": table, "legacy_id": row["legacy_id"],
                                 "note": "no ledger id in source; derived from entry fields"})
            continue
        status, stored, matched_by = store.upsert_customer(row)
        counts[table][status] += 1
        if status == "duplicate":
            warnings.append({"code": "customer_identity_conflict", "table": table, "legacy_id": row["legacy_id"],
                             "existing_legacy_id": stored.get("legacy_id"), "matched_by": matched_by,
                             "note": "normalised name matched a customer with a different legacy id; skipped"})
        if row["legacy_id"].startswith(NAME_ID_PREFIX):
            warnings.append({"code": "derived_legacy_id", "table": table, "legacy_id": row["legacy_id"],
                             "note": "no customer id in source; derived from normalised name"})
    totals = {key: sum(counts[table][key] for table in counts)
              for key in ("insert", "update", "skip", "duplicate")}
    report = {
        "dry_run": dry_run, "source": dict(source_meta),
        "target": {"path": str(target), "written": not dry_run},
        "filters": active_filters, "skipped_by_filter": skipped_by_filter,
        "counts": counts, "totals": totals, "ledger_totals": summarize(ledger_rows),
        "warnings": warnings,
    }
    store.close()
    return report

def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Import legacy XRM finance records into SQLite.")
    parser.add_argument("--source", type=Path, default=os.environ.get("XRM_FINANCE_SOURCE") or None)
    parser.add_argument("--target", type=Path, default=Path(os.environ.get("XRM_FINANCE_TARGET_DB", "xrm_finance_target.db")))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only, write nothing (default)")
    mode.add_argument("--apply", action="store_true", help="persist to the target")
    for flag, text in (("--from-date", "on or after"), ("--to-date", "on or before")):
        parser.add_argument(flag, help=f"include ledger entries {text} this date")
    for flag in ("account", "category", "person", "currency"):
        parser.add_argument(f"--{flag}", help=f"filter ledger entries by {flag}")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    return parser.parse_args(argv)

def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        if args.source is None:
            raise ValueError("provide --source FILE")
        rows, source_meta = load_source(args.source)
        report = run(rows, source_meta, args.target, dry_run=not args.apply, filters=parse_filters(args))
    except (OSError, ValueError, RuntimeError) as exc:
        print(f"xrm-finance-import: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2))
        return 0
    mode = "DRY RUN" if report["dry_run"] else "APPLY"
    print(f"xrm-finance-import {mode}: {report['source']['rows']} source rows from {report['source']['type']}")
    for table in TABLES:
        row = report["counts"][table]
        print(f"  {table:14s} insert={row['insert']:3d} update={row['update']:3d} "
              f"skip={row['skip']:3d} duplicate={row['duplicate']:3d}")
    print(f"  totals         insert={report['totals']['insert']:3d} update={report['totals']['update']:3d} "
          f"skip={report['totals']['skip']:3d} duplicate={report['totals']['duplicate']:3d}")
    for currency, bucket in report["ledger_totals"]["by_currency"].items():
        print(f"  {currency:14s} count={bucket['count']:3d} amount={bucket['amount']:.2f}")
    if report["skipped_by_filter"]:
        print(f"  filtered out   {report['skipped_by_filter']} ledger rows")
    if report["warnings"]:
        print(f"  warnings       {len(report['warnings'])}")
    if report["dry_run"]:
        print("  target not written (use --apply to persist)")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
