use super::*;
use diesel::sql_query;
use diesel::sql_types::Text;
use diesel::Connection;

fn connect() -> Option<diesel::PgConnection> {
    let url = match std::env::var("DATABASE_URL") {
        Ok(value) if !value.trim().is_empty() => value,
        _ => return None,
    };
    match diesel::PgConnection::establish(&url) {
        Ok(connection) => Some(connection),
        Err(error) => {
            eprintln!("Skipping #4420 row update database regression: {error}");
            None
        }
    }
}

fn map(entries: &[(&str, serde_json::Value)]) -> serde_json::Map<String, serde_json::Value> {
    let mut values = serde_json::Map::new();
    for (key, value) in entries {
        values.insert((*key).to_string(), value.clone());
    }
    values
}

#[derive(diesel::QueryableByName)]
struct TextValue {
    #[diesel(sql_type = Text)]
    value: String,
}

fn read_text_values(
    conn: &mut diesel::PgConnection,
    sql: &str,
) -> Vec<String> {
    match sql_query(sql).get_results::<TextValue>(conn) {
        Ok(rows) => rows.into_iter().map(|row| row.value).collect(),
        Err(error) => panic!("read fixture rows: {error}"),
    }
}

#[test]
fn composite_key_edit_is_refused_before_writing_and_leaves_both_rows_unchanged() {
    let Some(mut conn) = connect() else {
        return;
    };
    let setup = sql_query(
        "CREATE TEMP TABLE issue_4420_composite (
            tenant_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL,
            label TEXT NOT NULL,
            PRIMARY KEY (tenant_id, item_id)
         )",
    )
    .execute(&mut conn);
    assert!(setup.is_ok(), "create composite fixture: {setup:?}");
    let inserted = sql_query(
        "INSERT INTO issue_4420_composite (tenant_id, item_id, label)
         VALUES (1, 1, 'first'), (1, 2, 'second')",
    )
    .execute(&mut conn);
    assert!(inserted.is_ok(), "seed composite fixture: {inserted:?}");

    let data = map(&[("label", serde_json::json!("changed"))]);
    let expected = serde_json::json!({ "label": "first" });
    let outcome = apply_row_update(
        &mut conn,
        "issue_4420_composite",
        "1",
        &data,
        Some(&expected),
    );
    match outcome {
        Err(RowUpdateError::Conflict("composite_key_unsupported", _)) => {}
        _ => panic!("composite key edit must be refused before any write"),
    }

    let labels = read_text_values(
        &mut conn,
        "SELECT label AS value FROM issue_4420_composite ORDER BY item_id",
    );
    assert_eq!(labels, vec!["first".to_string(), "second".to_string()]);

    let (status, body) =
        RowUpdateError::Conflict("composite_key_unsupported", "refused".to_string()).into_http();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body.0["code"].as_str(), Some("composite_key_unsupported"));
}

#[test]
fn stale_edit_conflicts_without_overwriting_the_committed_or_unrelated_fields() {
    let Some(mut conn) = connect() else {
        return;
    };
    let setup = sql_query(
        "CREATE TEMP TABLE issue_4420_conflict (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            note TEXT NOT NULL
         )",
    )
    .execute(&mut conn);
    assert!(setup.is_ok(), "create conflict fixture: {setup:?}");
    let inserted = sql_query(
        "INSERT INTO issue_4420_conflict (id, name, note)
         VALUES (1, 'alpha', 'old-note')",
    )
    .execute(&mut conn);
    assert!(inserted.is_ok(), "seed conflict fixture: {inserted:?}");

    let first_data = map(&[("name", serde_json::json!("first-editor"))]);
    let first_expected = serde_json::json!({ "name": "alpha" });
    let first = apply_row_update(
        &mut conn,
        "issue_4420_conflict",
        "1",
        &first_data,
        Some(&first_expected),
    );
    assert!(first.is_ok(), "first editor commits: {first:?}");

    let note_data = map(&[("note", serde_json::json!("concurrent-note"))]);
    let note_expected = serde_json::json!({ "note": "old-note" });
    let unrelated = apply_row_update(
        &mut conn,
        "issue_4420_conflict",
        "1",
        &note_data,
        Some(&note_expected),
    );
    assert!(unrelated.is_ok(), "unrelated field update commits: {unrelated:?}");

    let stale_data = map(&[("name", serde_json::json!("second-draft"))]);
    let stale_expected = serde_json::json!({ "name": "alpha" });
    let stale = apply_row_update(
        &mut conn,
        "issue_4420_conflict",
        "1",
        &stale_data,
        Some(&stale_expected),
    );
    match stale {
        Err(RowUpdateError::Conflict("stale_row", _)) => {}
        _ => panic!("stale draft must return a recoverable stale_row conflict"),
    }

    let values = read_text_values(
        &mut conn,
        "SELECT name || '|' || note AS value FROM issue_4420_conflict WHERE id = 1",
    );
    assert_eq!(values, vec!["first-editor|concurrent-note".to_string()]);

    let missing_data = map(&[("name", serde_json::json!("ghost"))]);
    let missing_expected = serde_json::json!({ "name": "ghost" });
    let missing = apply_row_update(
        &mut conn,
        "issue_4420_conflict",
        "999",
        &missing_data,
        Some(&missing_expected),
    );
    match missing {
        Err(RowUpdateError::Conflict("row_missing", _)) => {}
        _ => panic!("missing row must return a recoverable row_missing conflict"),
    }
}

#[test]
fn single_key_edit_updates_one_row_and_survives_a_reload() {
    let Some(mut conn) = connect() else {
        return;
    };
    let setup = sql_query(
        "CREATE TEMP TABLE issue_4420_single (
            id INTEGER PRIMARY KEY,
            status TEXT NOT NULL,
            amount INTEGER NOT NULL
         )",
    )
    .execute(&mut conn);
    assert!(setup.is_ok(), "create single-key fixture: {setup:?}");
    let inserted = sql_query(
        "INSERT INTO issue_4420_single (id, status, amount)
         VALUES (7, 'open', 10), (8, 'open', 5)",
    )
    .execute(&mut conn);
    assert!(inserted.is_ok(), "seed single-key fixture: {inserted:?}");

    let data = map(&[("status", serde_json::json!("closed"))]);
    let expected = serde_json::json!({ "status": "open" });
    let updated = apply_row_update(
        &mut conn,
        "issue_4420_single",
        "7",
        &data,
        Some(&expected),
    );
    assert!(updated.is_ok(), "single-key edit commits: {updated:?}");

    let rows = read_text_values(
        &mut conn,
        "SELECT id || '|' || status || '|' || amount AS value
         FROM issue_4420_single ORDER BY id",
    );
    assert_eq!(
        rows,
        vec!["7|closed|10".to_string(), "8|open|5".to_string()]
    );

    let key_data = map(&[("id", serde_json::json!(99))]);
    let key_expected = serde_json::json!({ "id": 7 });
    let key_change = apply_row_update(
        &mut conn,
        "issue_4420_single",
        "7",
        &key_data,
        Some(&key_expected),
    );
    match key_change {
        Err(RowUpdateError::BadRequest("primary_key_read_only", _)) => {}
        _ => panic!("primary key columns stay read-only"),
    }
}
