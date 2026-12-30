"""Offline checks for the People sample hook and its migration-backed SQL."""
from pathlib import Path
import re
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
SERVER = ROOT.parents[1]
INIT = (SERVER / "src/main_module/init.rs").read_text()
HOOK = (SERVER / "src/main_module/init/sample_boot.rs").read_text()
FIXTURE = (ROOT / "src/fixture.rs").read_text()
ROWS = (ROOT / "src/fixture_rows.rs").read_text().replace("\\\n", "")
MIGRATIONS = SERVER / "migrations"
SCOPE = ("tenant", "org", "branch", "bot", "user")


def database():
    db = sqlite3.connect(":memory:")
    db.execute("PRAGMA foreign_keys=ON")
    db.executescript("""
        CREATE TABLE organizations(org_id TEXT PRIMARY KEY, tenant_id TEXT);
        CREATE TABLE branches(id TEXT PRIMARY KEY, org_id TEXT, tenant_id TEXT);
        CREATE TABLE bots(id TEXT PRIMARY KEY, org_id TEXT, branch_id TEXT, tenant_id TEXT);
        CREATE TABLE users(id TEXT PRIMARY KEY);
        CREATE TABLE user_organizations(user_id TEXT, org_id TEXT);
        INSERT INTO organizations VALUES ('org','tenant');
        INSERT INTO branches VALUES ('branch','org','tenant');
        INSERT INTO bots VALUES ('bot','org','branch','tenant');
        INSERT INTO users VALUES ('user');
        INSERT INTO user_organizations VALUES ('user','org');
        CREATE TABLE xrm_leads(id TEXT PRIMARY KEY);
        CREATE TABLE xrm_opportunities(id TEXT PRIMARY KEY);
        CREATE TABLE xrm_accounts(id TEXT PRIMARY KEY);
    """)
    people = (MIGRATIONS / "6.0.11-01-people/up.sql").read_text()
    xrm = (MIGRATIONS / "6.0.7-01-people/up.sql").read_text()
    cleanup = (MIGRATIONS / "6.5.23-branch-scope-cleanup/up.sql").read_text()
    for table in re.findall(r"INSERT INTO (\w+)", ROWS):
        ddl = re.search(rf"CREATE TABLE (?:IF NOT EXISTS )?{table} \(.*?\n\);", people + xrm, re.S)[0]
        db.execute(ddl.replace(" DEFAULT gen_random_uuid()", "").replace("DEFAULT NOW()", "DEFAULT CURRENT_TIMESTAMP"))
        if f"ALTER TABLE {table} ALTER COLUMN branch_id SET NOT NULL" in cleanup:
            db.execute(f"ALTER TABLE {table} ADD COLUMN branch_id TEXT NOT NULL REFERENCES branches(id)")
    return db


def execute(db, sql, params):
    sql = re.sub(r"\$(\d+)", r"?\1", sql)
    sql = re.sub(r"ARRAY\['[^']+'\]::text\[\]", "'{}'", sql)
    sql = re.sub(r"::(?:jsonb|timestamptz)|(?:DATE|TIMESTAMPTZ) (?=')", "", sql)
    return db.execute(sql.replace("NOW()", "CURRENT_TIMESTAMP"), params)


def insert(db, table, *params):
    sql = re.search(rf'"(INSERT INTO {table} \([^"]+)"', ROWS)[1]
    execute(db, sql, params)


def seed(db):
    scope = ("org", "bot")
    for person in ("alice", "carla"):
        insert(db, "people", person, *scope, "branch", "user", person, "Sample",
               person + "@example.invalid", "Engineer", "Engineering", None)
    insert(db, "people_departments", "dept", *scope, "Engineering", "Sample", "ENG", "alice", "branch")
    insert(db, "people_teams", "team", *scope, "Platform", "Sample", "alice", "#2563EB", "branch")
    insert(db, "people_team_members", "membership", "team", "carla", "Member", True)
    insert(db, "people_org_chart", "chart", *scope, "carla", "alice", "Designer", 2, 1, "branch")
    insert(db, "people_skills", "skill", *scope, "Rust", "Engineering", "Sample", "branch")
    insert(db, "people_person_skills", "link", "carla", "skill")
    insert(db, "people_time_off", "leave", *scope, "carla", "approved", "alice", "branch")
    insert(db, "xrm_contacts", "john", *scope, "John", "Doe", "john@example.invalid",
           "Sample", "CTO", "user", "branch")
    insert(db, "xrm_activities", "call", *scope, "john", "call", "Discovery call",
           "Sample", "user", "branch", None, "2026-08-05T10:00:00Z", "Interested")


class PeopleBoot(unittest.TestCase):
    def test_boot_guards_and_order(self):
        self.assertIn('#[cfg(feature = "sampledata")]\nmod sample_boot;', INIT)
        self.assertLess(INIT.index("run_diesel_migrations(&mut conn)"), INIT.index("sample_boot::seed(&pool)"))
        self.assertRegex(HOOK, r'if botlib::dev_env_present!\("GB_ALLOW_SAMPLEDATA"\) \{\s+botsampledata::seed_all\(pool\);')
        self.assertIn("botsampledata::sample::SampleScope::build()", HOOK)
        self.assertRegex(HOOK, r'if !check.ready \{\s+return Ok\(None\);\s+\}\s+seed\(&mut conn, &sample\)')
        demo = HOOK.split("botsampledata::seed_all(pool);", 1)[1].split("} else {", 1)[0]
        for app in ("people", "settings"):
            self.assertIn(f'#[cfg(feature = "{app}")]\n        match with_sample_scope(pool, |conn, sample|', demo)
        self.assertRegex(demo, r'botpeople::seed_people_fixture\(\s+conn,\s+sample.org_id,\s+sample.bot_id,\s+sample.branch_id,\s+sample.user_id,')
        self.assertIn("botsettings::sample_fixture::seed_sample_fixture(conn, &scope)", demo)
        self.assertIn("conn.transaction::<", FIXTURE)
        self.assertIn('"carla-vacation", carla, "approved", Some(alice)', FIXTURE)
        self.assertNotIn("botsampledata", (ROOT / "Cargo.toml").read_text())

    def test_missing_and_mismatched_scope(self):
        sql = re.search(r'"(SELECT EXISTS .*? AS ready)"', HOOK, re.S)[1]
        db = database()
        self.assertEqual(execute(db, sql, SCOPE).fetchone(), (1,))
        for i in range(len(SCOPE)):
            other = list(SCOPE)
            other[i] = "other"
            self.assertEqual(execute(db, sql, other).fetchone(), (0,))
        db.execute("DELETE FROM user_organizations")
        self.assertEqual(execute(db, sql, SCOPE).fetchone(), (0,))
        db.close()

    def test_common_seed_reuse(self):
        db = database()
        seed(db)
        match = re.search(r'"(SELECT id FROM xrm_contacts [^"]+)"', ROWS)[1]
        self.assertEqual(execute(db, match, ("branch", "JOHN@example.invalid")).fetchone(), ("john",))
        self.assertIsNone(execute(db, match, ("other", "john@example.invalid")).fetchone())
        updates = re.findall(r'"(UPDATE people[^"]+)"', ROWS)
        self.assertEqual(len(updates), 3)
        db.execute("UPDATE people_departments SET head_id=NULL")
        db.execute("UPDATE people_teams SET leader_id=NULL")
        for sql, key in zip(updates, ("carla", "dept", "team")):
            self.assertEqual(execute(db, sql, (key, "other", "alice")).rowcount, 0)
            self.assertEqual(execute(db, sql, (key, "branch", "alice")).rowcount, 1)
            self.assertEqual(execute(db, sql, (key, "branch", "carla")).rowcount, 0)
        db.close()

    def test_relations_and_rerun(self):
        db = database()
        count = re.search(r'"(SELECT \(SELECT count\(\*\).*? AS id)"', FIXTURE, re.S)[1]
        seed(db)
        self.assertEqual(execute(db, count, ("branch",)).fetchone(), (11,))
        changes = db.total_changes
        seed(db)
        self.assertEqual(changes, db.total_changes)
        self.assertEqual(execute(db, count, ("other",)).fetchone(), (0,))
        self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
        self.assertEqual(db.execute("""
            SELECT t.name, s.name, c.reports_to_id, l.approved_by FROM people_teams t
            JOIN people_team_members m ON m.team_id=t.id
            JOIN people_org_chart c ON c.person_id=m.person_id
            JOIN people_person_skills ps ON ps.person_id=m.person_id
            JOIN people_skills s ON s.id=ps.skill_id
            JOIN people_time_off l ON l.person_id=m.person_id
        """).fetchall(), [("Platform", "Rust", "alice", "alice")])
        self.assertEqual(db.execute("""
            SELECT c.first_name, a.subject FROM xrm_activities a
            JOIN xrm_contacts c ON c.id=a.contact_id AND c.branch_id=a.branch_id
        """).fetchall(), [("John", "Discovery call")])
        with self.assertRaises(sqlite3.IntegrityError):
            insert(db, "people_time_off", "bad", "org", "bot", "carla", "approved", "user", "branch")
        db.close()


if __name__ == "__main__":
    unittest.main()
