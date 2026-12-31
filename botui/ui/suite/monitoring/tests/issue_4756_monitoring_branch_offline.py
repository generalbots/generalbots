"""Exercise the actual fallback and branch validation SQL without a server."""
from pathlib import Path
import re
import sqlite3
import unittest

SERVER = Path(__file__).resolve().parents[5] / "botserver"


def query(file, function, prefix):
    source = (SERVER / file).read_text().split("fn " + function + "(", 1)[1]
    statement = next(sql for sql in re.findall(r'"(SELECT [^"]+)"', source)
                     if sql.startswith(prefix))
    return statement.replace("\\\n", " ")


FALLBACK = query("crates/botsecurity-core/src/tenant.rs", "branch_from_request",
                 "SELECT id FROM branches")
CHECK = query("src/main_module/routes/feature_merge_platform/governance.rs",
              "fixture_branch", "SELECT EXISTS")


class MonitoringBranch(unittest.TestCase):
    def test_live_resources_and_sample_action_permission(self):
        features = (SERVER / "Cargo.toml").read_text().split("monitoring = [", 1)[1].split("]", 1)[0]
        self.assertIn('"botmonitoring/monitoring"', features)
        rules = (SERVER / "crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs").read_text()
        route = '"/api/monitoring/live/fixture/alerts/{id}/action", "POST"'
        self.assertIn(route, rules)
        roles = rules.split(route, 1)[1].split("vec![", 1)[1].split("]", 1)[0]
        self.assertEqual(re.findall(r'"([^"]+)"', roles), ["Admin", "SuperAdmin"])

    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript("""
            CREATE TABLE branches(id TEXT, org_id TEXT, is_active BOOLEAN, created_at INTEGER);
            INSERT INTO branches VALUES
              ('foreign', 'b', true, 1), ('disabled', 'a', false, 2),
              ('second', 'a', true, 4), ('first', 'a', true, 3);
        """)

    def test_missing_claim_uses_earliest_active_branch_in_organization(self):
        self.assertEqual(self.db.execute(FALLBACK, {"1": "a"}).fetchone(), ("first",))
        self.assertIsNone(self.db.execute(FALLBACK, {"1": "unknown"}).fetchone())

    def test_explicit_and_fallback_branches_require_active_organization_binding(self):
        for branch in ("first", "second", "foreign", "disabled", "missing", None):
            with self.subTest(branch=branch):
                allowed, = self.db.execute(CHECK, {"1": branch, "2": "a"}).fetchone()
                self.assertEqual(bool(allowed), branch in ("first", "second"))


if __name__ == "__main__":
    unittest.main()
