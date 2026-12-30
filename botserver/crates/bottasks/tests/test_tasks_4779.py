"""Exercise the Tasks SQL offline using SQLite and adapted migration DDL."""
import re
import sqlite3
from pathlib import Path

here = Path(__file__).parent
db = sqlite3.connect(":memory:")
db.executescript("""
CREATE TABLE branches(id, org_id, tenant_id, is_active);
CREATE TABLE bots(id, org_id, branch_id, tenant_id);
CREATE TABLE user_organizations(user_id, org_id);
CREATE TABLE okr_objectives(id, org_id, branch_id, bot_id, owner_id, title, archived_at);
""")
for migration, tables in [
    ("6.1.9-01-tasks", ["tasks", "task_time_entries"]),
    ("6.0.0-01-core", ["auto_tasks", "task_approvals"]),
    ("6.10.2-tasks-deadlines", ["task_reminder_policies"]),
    ("6.5.62-collab-layer", ["collab_comments"]),
    ("6.9.15-entity-links", ["entity_links"]),
]:
    source = (here.parents[2] / "migrations" / migration / "up.sql").read_text()
    for table in tables:
        ddl = re.search(r"CREATE TABLE IF NOT EXISTS " + table + r" \(.*?\n\);", source, re.S)[0]
        db.execute(ddl.replace(" DEFAULT gen_random_uuid()", "").replace("NOW()", "CURRENT_TIMESTAMP")
                   .replace("::jsonb", "").replace("[] DEFAULT", " DEFAULT"))
for col in ["branch_id", "parent_id", "due_timezone"]:
    db.execute(f"ALTER TABLE tasks ADD COLUMN {col}")
db.execute("ALTER TABLE auto_tasks ADD COLUMN branch_id")
sql = (here / "tasks_4779.sql").read_text().replace("::text", "").replace("ARRAY[d.id]", "d.id")
sql = re.sub(r"CURRENT_TIMESTAMP ([+-]) INTERVAL '([^']+)'", r"datetime('now','\1\2')", sql)
tenant, org, branch, bot, user = [f"70000000-0000-0000-0000-{i:012x}" for i in (1,2,3,4,16)]
db.execute("INSERT INTO branches VALUES (?,?,?,1)", (branch, org, tenant))
db.execute("INSERT INTO bots VALUES (?,?,?,?)", (bot, org, branch, tenant))
db.execute("INSERT INTO user_organizations VALUES (?,?)", (user, "other"))
db.executescript(sql)
assert not db.execute("SELECT * FROM tasks").fetchall()
assert not db.execute("SELECT * FROM auto_tasks").fetchall()
db.execute("INSERT INTO user_organizations VALUES (?,?)", (user, org))
for key, scope in [("a", "other"), ("b", branch)]:
    db.execute("INSERT INTO okr_objectives VALUES (?,?,?,?,?,?,NULL)", (key,org,scope,bot,user,"Goal"))
db.executescript(sql)
db.execute("UPDATE tasks SET title='Edited' WHERE status='in_progress'")
db.executescript(sql)
for table in ["collab_comments","task_time_entries","task_reminder_policies","entity_links","task_approvals"]:
    assert db.execute(f"SELECT count(*) FROM {table}").fetchone() == (1,), table
assert db.execute("SELECT count(*) FROM tasks").fetchone() == (3,)
assert db.execute("""SELECT p.title,p.actual_hours FROM tasks t JOIN tasks p ON t.parent_id=p.id
 JOIN tasks d ON t.dependencies=d.id WHERE d.status='completed' AND t.due_date<CURRENT_TIMESTAMP
 AND p.due_date>CURRENT_TIMESTAMP AND p.branch_id=?""",(branch,)).fetchall() == [("Edited",1.5)]
assert db.execute("SELECT target_id FROM entity_links").fetchone() == ("b",)
assert db.execute("SELECT status FROM task_reminder_policies").fetchone() == ("paused",)
assert db.execute("""SELECT a.status,p.status FROM auto_tasks a LEFT JOIN task_approvals p ON p.task_id=a.id
 WHERE a.bot_id=? AND a.branch_id=? AND a.basic_program IS NULL ORDER BY a.status""",(bot,branch)).fetchall() == [
    ("failed",None), ("waiting_approval","pending")]
print("Tasks #4779 sample scope and replay passed")

# Exercise the handler statements with the same fixture and foreign control rows.
handlers = (here.parents[1] / "botautotask/src/handlers/into_json.rs").read_text()
queries = re.findall(r'sql_query\(\s*"([^"]+)"', handlers)
db.create_function("NOW", 0, lambda: "2026-12-01")
db.executescript("""
ALTER TABLE bots ADD COLUMN is_default_for_branch DEFAULT 1;
ALTER TABLE user_organizations ADD COLUMN role DEFAULT 'owner';
CREATE TABLE task_decisions(task_id, bot_id, status);
INSERT INTO branches VALUES ('second', '70000000-0000-0000-0000-000000000002', 'tenant',1);
INSERT INTO auto_tasks(id,branch_id,bot_id,title,intent,status)
 SELECT 'foreign', 'second',bot_id,title,intent,status FROM auto_tasks LIMIT 1;
INSERT INTO auto_tasks(id,branch_id,bot_id,title,intent,status)
 SELECT 'different',branch_id,'other',title,intent,status FROM auto_tasks LIMIT 1;
""")

def execute(prefix, *args):
    sql = next(q for q in queries if q.startswith(prefix))
    return db.execute(re.sub(r"\\\s+", " ", sql), {str(i): v for i,v in enumerate(args,1)})

binding = "SELECT DISTINCT b.id"
assert execute(binding,org,branch,user,bot,True).fetchall() == [(bot,1)]
assert not execute(binding,org,branch,user,bot,False).fetchall()
assert not execute(binding,org,branch,"stranger",bot,True).fetchall()
assert not execute(binding,org,branch,user,"other",True).fetchall()
stats = "SELECT COUNT(*) AS total"
assert execute(stats,bot,branch).fetchone() == (2,0,0,0,1,0,1,0)
assert len(execute("SELECT id, bot_id", bot, branch).fetchall()) == 2
run = db.execute("SELECT task_id FROM task_approvals").fetchone()[0]
update = "UPDATE auto_tasks"
assert execute(update,run,"other",branch,"ready").rowcount == 0
assert execute(update,run,bot,"second","cancelled").rowcount == 0
db.execute("UPDATE task_approvals SET expires_at='2020-01-01'")
assert execute(update,run,bot,branch,"ready").rowcount == 0
db.execute("UPDATE task_approvals SET expires_at=NULL")
db.commit()
try:
    with db:
        assert execute(update,run,bot,branch,"ready").rowcount == 1
        execute("UPDATE task_approvals",run,bot,"invalid","approve",user)
except sqlite3.IntegrityError:
    pass
assert execute(update,run,bot,branch,"ready").rowcount == 1
assert execute("UPDATE task_approvals",run,bot,"approved","approve",user).rowcount == 1
assert execute(update,run,bot,branch,"ready").rowcount == 0
db.execute("INSERT INTO task_decisions VALUES (?,?,'pending')",(run,bot))
assert execute(update,run,bot,branch,"cancelled").rowcount == 1
assert execute("UPDATE task_decisions",run,bot).rowcount == 1
assert execute(update,run,bot,branch,"cancelled").rowcount == 0
assert execute(stats,bot,branch).fetchone() == (2,0,0,0,1,1,0,0)
print("Tasks #4779 scoped queries and transitions passed")
