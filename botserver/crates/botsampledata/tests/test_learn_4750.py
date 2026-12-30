"""Run Learn fixture inserts against the migration constraints without a server."""
import json
from pathlib import Path
import re
import sqlite3
import unittest
import uuid

ROOT = Path(__file__).resolve().parents[1]
MIGRATIONS = ROOT.parents[1] / "migrations"
SOURCE = (ROOT / "src/branch/learn.rs").read_text()
BATCHES = re.findall(
    r'table: "(learn_\w+)",\s+keys: &(\[.*?\]),\s+refs: &(\[.*?\]),\s+sql: r#"(.*?)"#',
    SOURCE, re.S,
)
TABLES = re.findall(r'"(learn_\w+)"', SOURCE.split("const TABLES:")[1].split("];")[0])
BRANCH = str(uuid.UUID(int=1))
USER = str(uuid.UUID(int=2))


def database(consolidated=False):
    db = sqlite3.connect(":memory:")
    db.execute("PRAGMA foreign_keys=ON")
    base = (MIGRATIONS / "6.0.5-01-learn/up.sql").read_text()
    latest = (MIGRATIONS / "6.5.15.1-consolidated/up.sql").read_text()
    for table in TABLES:
        pattern = rf"CREATE TABLE IF NOT EXISTS {table} \(.*?\n\);"
        ddl = re.search(pattern, latest, re.S) if consolidated else None
        ddl = (ddl or re.search(pattern, base, re.S)).group()
        db.execute(ddl.replace(" DEFAULT gen_random_uuid()", "")
                   .replace("DEFAULT NOW()", "DEFAULT CURRENT_TIMESTAMP"))
    for index in re.findall(r"CREATE UNIQUE INDEX \w+\s+ON learn_.*?;", base, re.S):
        if index.split("ON ")[1].split("(")[0].strip() in TABLES:
            db.execute(index)
    return db


def seed(db, branch=BRANCH, user=USER):
    def resolve(key):
        if key in ("user", "branch"):
            return user if key == "user" else branch
        return str(uuid.uuid5(uuid.NAMESPACE_OID, f"gb-sample:{branch}:learn:{key}"))

    inserted = set()
    before = db.total_changes
    with db:
        for table, keys, refs, sql in BATCHES:
            assert sql.startswith("INSERT INTO " + table)
            args = json.loads(keys) + json.loads(refs)
            sql = re.sub(r"\$(\d+)", r"?\1", sql)
            sql = sql.replace("jsonb_build_", "json_")
            rows = db.execute(sql, [resolve(key) for key in args]).fetchall()
            expected = {resolve(key) for key in json.loads(keys)}
            assert all(row_id in expected for row_id, in rows)
            inserted.update(row_id for row_id, in rows)
    assert len(inserted) == db.total_changes - before
    return db.total_changes - before


class LearnFixture(unittest.TestCase):
    def test_seed_entry_points(self):
        boot = (ROOT / "src/seed_all_apps/count.rs").read_text()
        common = (ROOT / "src/branch/common/business.rs").read_text()
        self.assertIn("learn::seed(conn, s.branch_id, s.user_id, None)", boot)
        self.assertIn("learn::seed(conn, scope.branch_id, scope.user_id, Some(run))", common)
        self.assertIn("common::atomic(conn", SOURCE)
        self.assertIn('common::record(conn, run, branch, "learn", batch.table, row.id)', SOURCE)
        for file in ["inventory.rs", "layers.rs"]:
            self.assertIn("super::learn::TABLES", (ROOT / "src/branch" / file).read_text())

    def test_inventory_and_scopes(self):
        self.assertEqual([batch[0] for batch in BATCHES], TABLES)
        self.assertEqual(len(TABLES), 9)
        planned = int(re.search(r"PLANNED_ROWS: usize = (\d+)", SOURCE)[1])
        self.assertEqual(planned, 22)
        for consolidated in (False, True):
            db = database(consolidated)
            self.assertEqual(seed(db), planned)
            db.execute("UPDATE learn_lessons SET title='Learner edit' WHERE lesson_order=2")
            self.assertEqual(seed(db), 0)
            self.assertEqual(seed(db, str(uuid.UUID(int=3)), str(uuid.UUID(int=4))), planned)
            self.assertEqual(db.execute("SELECT count(*) FROM learn_lessons WHERE title='Learner edit'").fetchone(), (1,))
            self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
            self.assertEqual(db.execute("""
                SELECT count(*) FROM learn_paths p JOIN learn_path_courses l ON l.path_id=p.id
                JOIN learn_courses c ON c.id=l.course_id
                WHERE p.organization_id=c.organization_id AND p.created_by=c.created_by
                  AND c.is_published AND p.is_published
            """).fetchone(), (6,))
            self.assertEqual(db.execute("""
                SELECT count(*) FROM learn_user_progress p JOIN learn_courses c ON c.id=p.course_id
                WHERE c.organization_id=? AND p.user_id=?
            """, (BRANCH, USER)).fetchone(), (5,))
            db.close()

    def test_resume_complete_and_enroll(self):
        db = database()
        seed(db)
        self.assertEqual(db.execute("""
            SELECT count(*) FROM learn_quizzes q JOIN learn_lessons l
            ON q.lesson_id=l.id AND q.course_id=l.course_id WHERE l.lesson_order=3
        """).fetchone(), (1,))
        courses = db.execute("""
            SELECT e.status, count(l.id), sum(CASE WHEN p.status='completed' THEN 1 ELSE 0 END),
                   max(CASE WHEN p.status='in_progress' THEN l.lesson_order END)
            FROM learn_courses c JOIN learn_lessons l ON l.course_id=c.id
            LEFT JOIN learn_user_progress e ON e.course_id=c.id AND e.lesson_id IS NULL
            LEFT JOIN learn_user_progress p ON p.course_id=c.id AND p.lesson_id=l.id
            GROUP BY c.id
        """).fetchall()
        self.assertCountEqual(courses, [(None, 1, 0, None), ("completed", 1, 1, None), ("in_progress", 3, 1, 2)])
        self.assertEqual(db.execute("""
            SELECT count(*) FROM learn_course_assignments a JOIN learn_user_progress p
            ON a.user_id=p.user_id AND a.course_id=p.course_id AND p.lesson_id IS NULL
            WHERE p.status='in_progress' AND a.is_mandatory
        """).fetchone(), (1,))
        questions, answers = db.execute("""
            SELECT q.questions, a.answers FROM learn_quizzes q
            JOIN learn_quiz_attempts a ON q.id=a.quiz_id
            JOIN learn_certificates c ON c.course_id=q.course_id AND c.user_id=a.user_id
            JOIN learn_user_progress p ON p.user_id=c.user_id AND p.course_id=c.course_id
            WHERE p.lesson_id IS NULL AND p.status='completed' AND a.passed AND c.score=a.score
              AND a.score>=q.passing_score AND p.quiz_score=c.score AND p.quiz_attempts=1
        """).fetchone()
        question, = json.loads(questions)
        self.assertEqual(json.loads(answers)[question["id"]], question["correct_answers"])
        self.assertTrue(question["options"][question["correct_answers"][0]]["is_correct"])
        db.close()

    def test_existing_enrollment_and_failed_batch(self):
        db = database()
        seed(db)
        db.execute("""UPDATE learn_user_progress SET id='existing', time_spent_minutes=40
                    WHERE lesson_id IS NULL AND status='in_progress'""")
        self.assertEqual(seed(db), 0)
        self.assertEqual(db.execute("SELECT time_spent_minutes FROM learn_user_progress WHERE id='existing'").fetchone(), (40,))
        db.close()
        db = database()
        db.execute("DROP TABLE learn_path_courses")
        with self.assertRaises(sqlite3.OperationalError):
            seed(db)
        self.assertEqual(db.execute("SELECT count(*) FROM learn_courses").fetchone(), (0,))
        db.close()


if __name__ == "__main__":
    unittest.main()
