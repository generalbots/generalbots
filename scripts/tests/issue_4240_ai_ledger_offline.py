"""Exercise the production bucket SQL on synthetic SQLite data without services."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
import sqlite3
import tempfile
import threading
import unittest

SERVER = Path(__file__).resolve().parents[2] / "botserver"
SOURCE = SERVER / "crates/botcloud/src/ai_subscription"
SCHEMA = (SERVER / "migrations/6.9.100-ai-subscriptions/up.sql").read_text()


def query(module, prefix, contains=""):
    rust = (SOURCE / f"store_{module}.rs").read_text()
    statements = re.findall(r'diesel::sql_query\(\s*"([^"]+)"', rust)
    sql, = [s for s in statements if s.startswith(prefix) and contains in s]
    return re.sub(r"\$(\d+)", r"?\1", sql.replace("\\\n", " "))


RESERVE = query("ledger", "UPDATE ai_credit_buckets")
SETTLE = query("settlement", "UPDATE ai_credit_buckets")
EXPIRE = query("subscriptions", "UPDATE ai_credit_buckets SET status")
DUE = query("subscriptions", "SELECT jsonb_build_object", "kind != 'included'")
AUDIT = query("settlement", "INSERT INTO ai_credit_adjustments")
INSERT = query("ledger", "INSERT INTO ai_usage_ledger")
FINALIZE = query("settlement", "UPDATE ai_usage_ledger ", "SET accepted_units")


def connect(path):
    db = sqlite3.connect(path)
    db.create_function("NOW", 0, lambda: 1)
    db.create_function("btrim", 1, str.strip)
    return db


class Ledger(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "synthetic.db"
        self.db = connect(self.path)
        self.addCleanup(self.db.close)
        for table in ("credit_buckets", "usage_ledger", "usage_allocations", "credit_adjustments"):
            start = SCHEMA.index(f"CREATE TABLE IF NOT EXISTS ai_{table} ")
            ddl = SCHEMA[start:SCHEMA.index(";", start)]
            self.db.execute(ddl.replace("gen_random_uuid()", "(hex(randomblob(16)))")
                            .replace("NOW()", "CURRENT_TIMESTAMP").replace("::jsonb", ""))
        self.event = ("ledger", "op", "input", "customer", "branch", "seller", "sub",
                      "bot", "model", "class", "offer", "revision", "provider_paid",
                      "source", 1, 120, "{}", 0, 2, "USD", 0, 0)

    def grant(self, kind, units):
        self.db.execute("""INSERT INTO ai_credit_buckets
            (id,subscription_id,customer_org_id,seller_org_id,kind,total_units,
             remaining_units,period_start,period_end)
            VALUES (?, 'sub','customer','seller',?,?,?,0,2)""", (kind, kind, units, units))

    def test_duplicate_after_reopen(self):
        self.grant("included", 100)
        self.grant("prepaid", 50)
        self.assertEqual(self.db.execute(INSERT, self.event).fetchone(), ("ledger",))
        for kind, count in (("included", 100), ("prepaid", 20)):
            self.assertEqual(self.db.execute(RESERVE, (kind, count)).rowcount, 1)
            self.assertEqual(self.db.execute(SETTLE, (kind, count, count, 0)).rowcount, 1)
        self.db.execute(FINALIZE, ("ledger", 120, 0, 0))
        self.db.commit()
        self.db.close()
        other = connect(self.path)
        self.addCleanup(other.close)
        retry = ("retry", *self.event[1:])
        self.assertIsNone(other.execute(INSERT, retry).fetchone())
        self.assertEqual(other.execute("SELECT state,accepted_units,charge_micros "
                                       "FROM ai_usage_ledger").fetchall(), [("settled", 120, 0)])
        self.assertEqual(other.execute("SELECT sum(remaining_units),sum(consumed_units) "
                                       "FROM ai_credit_buckets").fetchone(), (30, 120))

    def test_rollover_expires_only_due_buckets(self):
        self.grant("included", 100)
        self.grant("prepaid", 50)
        # Exercise the same due-date predicate without PostgreSQL JSON or locking.
        due = "SELECT kind FROM ai_credit_buckets " + DUE.split("FROM ai_credit_buckets ")[1]
        due = due.removesuffix(" FOR UPDATE")
        self.assertEqual(self.db.execute(due, ("sub", 1)).fetchall(), [])
        self.assertEqual(self.db.execute(due, ("sub", 2)).fetchall(), [("included",)])
        self.db.execute(EXPIRE, ("included",))
        self.assertEqual(self.db.execute(due, ("sub", 3)).fetchall(), [])
        self.db.execute("UPDATE ai_credit_buckets SET expires_at=4 WHERE kind='prepaid'")
        self.assertEqual(self.db.execute(due, ("sub", 4)).fetchall(), [("prepaid",)])

    def test_active_partial_release_restores_only_unused_units(self):
        self.grant("included", 100)
        self.db.execute(RESERVE, ("included", 80))
        self.db.execute(SETTLE, ("included", 80, 35, 45))
        self.assertEqual(self.db.execute("""SELECT total_units,remaining_units,
            reserved_units,consumed_units FROM ai_credit_buckets""").fetchone(), (100, 65, 0, 35))

    def test_partial_and_cancelled_holds_after_expiry(self):
        self.db.execute(INSERT, self.event)
        for kind, used in (("included", 0), ("prepaid", 12)):
            self.grant(kind, 30)
            self.db.execute("""INSERT INTO ai_usage_allocations
                (id,ledger_id,bucket_id,bucket_kind,reserved_units)
                VALUES (?,'ledger',?,?,30)""", (kind, kind, kind))
            self.db.execute(RESERVE, (kind, 30))
            self.db.execute(EXPIRE, (kind,))
            self.assertEqual(self.db.execute(SETTLE, (kind, 30, used, 30-used)).rowcount, 1)
            self.db.execute(AUDIT, (kind, used-30, f"expiry:allocation:{kind}", kind))
            self.assertEqual(self.db.execute(SETTLE, (kind, 30, used, 30-used)).rowcount, 0)
            self.assertEqual(self.db.execute("""SELECT total_units,remaining_units,
                reserved_units,consumed_units FROM ai_credit_buckets WHERE id=?""",
                (kind,)).fetchone(), (used, 0, 0, used))
        self.assertEqual(self.db.execute("SELECT sum(units_delta) FROM ai_credit_adjustments "
                                         "WHERE kind='expiry' AND currency='USD'").fetchone(), (-48,))

    def test_last_unit(self):
        self.grant("included", 1)
        self.db.commit()
        ready = threading.Barrier(2)

        def reserve(_):
            db = connect(self.path)
            try:
                ready.wait(timeout=5)
                with db:
                    return db.execute(RESERVE, ("included", 1)).rowcount
            finally:
                db.close()

        with ThreadPoolExecutor(2) as pool:
            self.assertEqual(sorted(pool.map(reserve, range(2))), [0, 1])


if __name__ == "__main__":
    unittest.main()
