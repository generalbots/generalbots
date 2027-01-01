"""Run with Python 3 and PGBIN or the local web stack. Never use a running DB."""
import argparse
import os
import re
import subprocess
import tempfile
import uuid
from pathlib import Path

TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parents[3]
COMMON = TESTS.parent / "src/branch/common"
BIN = Path(os.environ.get("PGBIN", ROOT / ".local/web-stack/bin/tables/bin"))
ENV = {k: v for k, v in os.environ.items() if not k.startswith("PG")}
BRANCH = str(uuid.UUID(int=4))
BOT, USER, RUN = [str(uuid.UUID(int=i)) for i in range(1, 4)]


def row(key):
    return str(uuid.uuid5(uuid.NAMESPACE_OID, f"gb-sample:{BRANCH}:attendant:{key}"))


def migration(name):
    return (ROOT / "botserver/migrations" / name / "up.sql").read_text()


def schema():
    core = migration("6.0.0-01-core")
    tables = [re.search(rf"CREATE TABLE public\.{name} \(.*?\n\);", core, re.S)[0]
              for name in ("user_sessions", "message_history")]
    return f"""
        CREATE TABLE branches(id uuid PRIMARY KEY, tenant_id uuid);
        CREATE TABLE bots(id uuid PRIMARY KEY, branch_id uuid REFERENCES branches);
        CREATE TABLE users(id uuid PRIMARY KEY);
        {tables[0]}
        {tables[1]}
        ALTER TABLE user_sessions ADD COLUMN branch_id uuid NOT NULL REFERENCES branches;
        ALTER TABLE user_sessions ADD COLUMN tenant_id uuid;
        {migration("6.5.30-user-sessions-schema-fix")}
        {migration("6.3.3-01-handoff")}
        ALTER TABLE handoff_queue ADD COLUMN branch_id uuid NOT NULL REFERENCES branches;
        {migration("6.9.42-sample-data-registry")}
        INSERT INTO branches VALUES ('{BRANCH}', gen_random_uuid());
        INSERT INTO users VALUES ('{USER}');
        INSERT INTO sample_data_runs(id, marker, branch_id) VALUES ('{RUN}','gb-sample','{BRANCH}');
        INSERT INTO handoff_queue(id,bot_id,branch_id,user_id,session_id,topic,status)
        VALUES ('{row("handoff")}','{BOT}','{BRANCH}','{USER}','{row("handoff-session")}',
                'Sample handoff','accepted');
        INSERT INTO sample_data_objects(marker,seed_run,branch_id,module,table_name,row_id)
        VALUES ('gb-sample','{RUN}','{BRANCH}','attendant','handoff_queue','{row("handoff")}');
    """


def exercise(socket, repair_file):
    def sql(statement="", *, repair=False, error=None):
        args = [BIN / "psql", "-XqAt", "-v", "ON_ERROR_STOP=1", "-h", socket,
                "-p", "54745", "-d", "postgres"]
        if repair:
            if repair_file:
                args.extend(["-f", repair_file])
            else:
                statement = f"""
                    BEGIN;
                    SET LOCAL gb.handoff_branch = '{BRANCH}';
                    SET LOCAL gb.handoff_queue = '{row("handoff")}';
                    SET LOCAL gb.handoff_session = '{row("handoff-session")}';
                    {(COMMON / "handoff_session.sql").read_text()}
                    COMMIT;
                """
        result = subprocess.run(args, input=statement, text=True, capture_output=True, env=ENV)
        if error:
            assert result.returncode and error in result.stderr, result
        elif result.returncode:
            raise AssertionError(result.stderr)
        return result.stdout.strip()

    sql(schema())
    sid = row("handoff-session")
    reply = """INSERT INTO message_history(session_id,user_id,role,content_encrypted,message_index)
               SELECT session_id,user_id,2,'synthetic-test-only',0 FROM handoff_queue;"""
    sql(reply, error="message_history_session_id_fkey")
    sql(repair=True, error="query returned no rows")
    stub = f"""INSERT INTO user_sessions(id,user_id,bot_id,branch_id,title,context_data)
               VALUES ('{sid}','{USER}','{BOT}','{BRANCH}','unrelated','{{}}');"""
    sql(stub, error="user_sessions_bot_id_fkey")
    sql(f"INSERT INTO bots VALUES ('{BOT}', NULL);")
    sql(repair=True, error="query returned no rows")
    sql(f"UPDATE bots SET branch_id='{BRANCH}';" + stub)
    sql(repair=True, error="belongs to another conversation")
    assert sql("SELECT title FROM user_sessions") == "unrelated"
    sql("DELETE FROM user_sessions;")
    for _ in range(2):
        sql(repair=True)
        assert sql("SELECT status FROM handoff_queue") == "accepted"
    assert sql("""SELECT count(*) FROM user_sessions s JOIN sample_data_objects o
                  ON o.row_id=s.id AND o.table_name='user_sessions'
                  JOIN branches b ON b.id=s.branch_id JOIN handoff_queue q ON q.session_id=s.id
                  WHERE s.user_id=q.user_id::text AND s.bot_id=q.bot_id
                  AND s.tenant_id=b.tenant_id AND o.row_hash=md5(to_jsonb(s)::text)""") == "1"
    delete = (COMMON / "handoff_session_delete.sql").read_text()
    purge = f"PREPARE purge(uuid) AS {delete}; EXECUTE purge('{sid}');"
    sql(purge)
    assert sql("SELECT count(*) FROM user_sessions") == "1"
    sql(reply)
    sql("DELETE FROM handoff_queue;" + purge)
    assert sql("SELECT count(*) FROM message_history") == "1"
    sql("DELETE FROM message_history;" + purge)
    assert sql("SELECT count(*) FROM user_sessions") == "0"
    sql("DELETE FROM sample_data_objects;")
    # Exercise a fresh queued case with the same transaction-local settings and
    # positional UUID parameters used by work::seed_attendant.
    work = (COMMON / "work.rs").read_text().split("fn seed_attendant(", 1)[1]
    statements = re.findall(r'sql_query\(\s*"([^"]+)"', work)
    queue, config, event = [re.sub(r"\\\s+", " ", query) for query in statements[1:4]]
    sql(f"""
        BEGIN;
        PREPARE make_queue(uuid,uuid,uuid,uuid,uuid) AS {queue};
        EXECUTE make_queue('{row("handoff")}','{BOT}','{BRANCH}','{sid}','{USER}');
        INSERT INTO sample_data_objects(marker,seed_run,branch_id,module,table_name,row_id)
        VALUES ('gb-sample','{RUN}','{BRANCH}','attendant','handoff_queue','{row("handoff")}');
        PREPARE scope(uuid,uuid,uuid) AS {config};
        EXECUTE scope('{BRANCH}','{row("handoff")}','{sid}');
        {(COMMON / "handoff_session.sql").read_text()}
        PREPARE make_event(uuid,uuid,uuid) AS {event};
        EXECUTE make_event('{row("handoff-event")}','{row("handoff")}','{USER}');
        COMMIT;
    """)
    assert sql("""SELECT count(*) FROM handoff_queue q
                  JOIN user_sessions s ON q.session_id=s.id
                  JOIN handoff_events e ON e.handoff_id=q.id
                  WHERE q.status='queued' AND e.kind='queued'""") == "1"
    sql("DELETE FROM handoff_events; DELETE FROM handoff_queue;" + purge)
    assert sql("SELECT count(*) FROM user_sessions") == "0"
    print("PASS #4745 fresh seed, missing session, bot FK, branch guard, collision, replay, reply and cleanup")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--repair-file", type=Path)
    parser.add_argument("--branch", type=uuid.UUID)
    opts = parser.parse_args()
    if opts.branch:
        BRANCH = str(opts.branch)
    with tempfile.TemporaryDirectory(prefix="handoff4745-") as temp:
        db = Path(temp) / "db"
        subprocess.run([BIN / "initdb", "-D", db, "--no-sync", "--no-locale",
                        "--auth-local=trust", "--auth-host=reject"], check=True,
                       env=ENV, stdout=subprocess.DEVNULL)
        ctl = [BIN / "pg_ctl", "-D", db]
        subprocess.run(ctl + ["-l", Path(temp) / "log", "-o",
                       f"-k {temp} -p 54745 -c listen_addresses=''", "start"],
                       check=True, env=ENV)
        try:
            exercise(temp, opts.repair_file)
        finally:
            subprocess.run(ctl + ["stop"], check=True, env=ENV)
