//! #4514, #4342: exercise the production run upsert and both history queries.
//! The botvibe unit-test build substitutes an in-memory run store.
use std::io::Write;
use std::process::{Command, Stdio};

const STORE: &str = include_str!("../../../../../botserver/crates/botvibe/src/run_store.rs");
const HISTORY: &str =
    include_str!("../../../../../botserver/crates/botvibe/src/projects_api/workspace_serve.rs");
const SCHEMA: &str = include_str!("../../../../../botserver/crates/botvibe/src/types/schema.rs");

fn sql(source: &str, start: &str) -> String {
    let (_, body) = source.split_once(start).expect("SQL statement start");
    let (query, _) = body.split_once('"').expect("SQL statement end");
    query.replace("\\\n", " ")
}

#[test]
fn run_insert_has_one_binding_per_column() {
    let insert = sql(STORE, "\"INSERT INTO vibe_runs ");
    let (columns, values) = insert.split_once("VALUES").unwrap();
    let values = values.split_once("ON CONFLICT").unwrap().0;
    let bindings = STORE
        .split_once("\"INSERT INTO vibe_runs ")
        .unwrap()
        .1
        .split_once(".execute(")
        .unwrap()
        .0
        .matches(".bind::<")
        .count();
    assert_eq!(columns.matches(',').count() + 1, bindings);
    let placeholders: Vec<_> = values
        .split('$')
        .skip(1)
        .map(|s| {
            s.split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect();
    assert_eq!(placeholders, (1..=bindings).collect::<Vec<_>>());
}

#[test]
#[ignore = "requires psql and PGHOST, PGPORT, PGUSER, PGDATABASE for a disposable PostgreSQL database"]
fn postgres_history_includes_zero_event_runs_across_detail_limit() {
    for name in ["PGHOST", "PGPORT", "PGUSER", "PGDATABASE"] {
        assert!(
            !std::env::var(name).unwrap_or_default().is_empty(),
            "set {name}"
        );
    }
    let mut script = String::from("BEGIN; SET LOCAL search_path = pg_temp;\n");
    for table in ["vibe_runs", "vibe_telemetry"] {
        let start = format!("CREATE TABLE IF NOT EXISTS {table} ");
        let ddl = SCHEMA
            .split_once(&start)
            .unwrap()
            .1
            .split_once(';')
            .unwrap()
            .0;
        script.push_str(&format!("CREATE TEMP TABLE {table} {ddl};\n"));
    }
    let upsert = sql(STORE, "\"INSERT INTO vibe_runs ");
    let totals =
        sql(HISTORY, "const PROJECT_HISTORY_TOTALS_SQL: &str = \"").replace("$1", "'fixture'");
    let runs = sql(HISTORY, "const PROJECT_HISTORY_RUNS_SQL: &str = \"").replace("$1", "'fixture'");
    script.push_str(&format!(
        "PREPARE save AS INSERT INTO vibe_runs {upsert};\n"
    ));
    let mut expected = Vec::new();
    let mut previous = 0;
    for n in [0, 199, 200, 201, 425] {
        for i in previous..=n {
            // Re-save the last run at each boundary to exercise ON CONFLICT.
            let project = if i == 0 { "other" } else { "fixture" };
            script.push_str(&format!(r#"EXECUTE save('{i:032x}',gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),
                'failed','software_development','{{"project_id":"{project}"}}','fixture','[]','["test/run"]',now(),now(),now(),'fixture');
"#));
            if i == 1 || (i == previous && n != 0) {
                continue;
            }
            script.push_str(&format!(r#"INSERT INTO vibe_telemetry(event_id, run_id, event_type, use_case, tokens_used, metadata)
                SELECT gen_random_uuid(),'{i:032x}','tool_call_completed','software_development',5,
                '{{"input_tokens":3,"output_tokens":2}}' FROM generate_series(1,2);
"#));
        }
        script.push_str(&format!("{totals}; SELECT string_agg(replace(run_id::text,'-',''),',') FROM ({runs}) details;\n"));
        let used = (n - 1).max(0);
        expected.push(format!("{n}|{}|{}|{}", used * 10, used * 6, used * 4));
        expected.push(
            (1..=n)
                .rev()
                .take(200)
                .map(|i| format!("{i:032x}"))
                .collect::<Vec<_>>()
                .join(","),
        );
        previous = n;
    }
    script.push_str("ROLLBACK;\n");
    let mut child = Command::new("psql")
        .args(["-XqAtw", "-v", "ON_ERROR_STOP=1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start psql");
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || input.write_all(script.as_bytes()));
    let output = child.wait_with_output().unwrap();
    let written = writer.join().unwrap();
    assert!(output.status.success());
    written.unwrap();
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        expected
    );
}
