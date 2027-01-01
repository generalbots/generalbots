//! Exercise actual module and ledger writes in connection-local temporary tables.
use super::{preview_scope, seed::seed_module, SAMPLE_BRANCH_ID};
use diesel::{connection::SimpleConnection, prelude::*, sql_types::BigInt};

#[derive(QueryableByName)]
struct Counts {
    #[diesel(sql_type = BigInt)]
    records: i64,
    #[diesel(sql_type = BigInt)]
    entries: i64,
}

fn counts(conn: &mut PgConnection) -> (i64, i64) {
    let row = diesel::sql_query(
        "SELECT (SELECT count(*) FROM pos_products) + (SELECT count(*) FROM pos_orders) AS records,
         (SELECT count(*) FROM sample_data_objects) AS entries",
    )
    .get_result::<Counts>(conn)
    .expect("count fixtures");
    (row.records, row.entries)
}

#[test]
#[ignore = "requires SAMPLE_TEST_DATABASE_URL for temporary PostgreSQL tables"]
fn failed_order_rolls_back_products_and_ledger_then_retry_converges() {
    let url = std::env::var("SAMPLE_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
    let mut conn = PgConnection::establish(&url).expect("connect to test database");
    conn.batch_execute(
        "BEGIN; SET search_path TO pg_temp;
         CREATE TEMP TABLE pos_products(id uuid PRIMARY KEY, sku text, name text, price float8,
             stock bigint, category text, active boolean, created_at timestamp, branch_id uuid);
         CREATE TEMP TABLE pos_orders(id uuid PRIMARY KEY, items jsonb, total numeric,
             status text, payment_method text, created_at timestamp, branch_id uuid,
             CONSTRAINT interrupt_return CHECK (total > 0));
         CREATE TEMP TABLE sample_data_objects(marker text, seed_run uuid, branch_id uuid,
             module text, table_name text, row_id uuid, row_hash text, UNIQUE(table_name,row_id));
         COMMIT;",
    )
    .expect("create isolated sample tables");
    let scope = preview_scope(&mut conn, SAMPLE_BRANCH_ID).expect("preview sample scope");
    let run = super::run_id(scope.branch_id);
    let err = seed_module(&mut conn, &scope, run, "pos").expect_err("reject sample return");
    assert!(err.contains("interrupt_return"), "{err}");
    assert_eq!(counts(&mut conn), (0, 0));
    conn.batch_execute("ALTER TABLE pos_orders DROP CONSTRAINT interrupt_return")
        .expect("allow sample returns");
    for _ in 0..2 {
        assert_eq!(seed_module(&mut conn, &scope, run, "pos"), Ok(5));
        assert_eq!(counts(&mut conn), (5, 5));
    }
}

#[test]
#[ignore = "requires SAMPLE_TEST_DATABASE_URL for temporary PostgreSQL tables"]
fn office_retry_keeps_personal_keys_sizes_and_ledger_consistent() {
    let url = std::env::var("SAMPLE_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
    let mut conn = PgConnection::establish(&url).expect("connect to test database");
    conn.batch_execute(
        "SET search_path TO pg_temp;
         CREATE TEMP TABLE drive_files(id uuid PRIMARY KEY, file_path text UNIQUE, file_type text,
             etag text, last_modified timestamp, file_size bigint, indexed boolean, fail_count int,
             created_at timestamp, updated_at timestamp, user_id uuid, scope text, branch_id uuid,
             path text, name text, mime_type varchar(50));
         CREATE TEMP TABLE drive_shares(id uuid PRIMARY KEY, owner_id text, recipient_id text,
             bucket text, path text, permissions text, created_at timestamp);
         CREATE TEMP TABLE drive_starred(id uuid PRIMARY KEY, user_id uuid,
             bucket text, path text, created_at timestamp);
         CREATE TEMP TABLE sample_data_objects(marker text, seed_run uuid, branch_id uuid,
             module text, table_name text, row_id uuid, row_hash text, UNIQUE(table_name,row_id));",
    )
    .expect("create isolated Office tables");
    let scope = preview_scope(&mut conn, SAMPLE_BRANCH_ID).expect("preview sample scope");
    let run = super::run_id(scope.branch_id);
    for _ in 0..2 {
        assert_eq!(seed_module(&mut conn, &scope, run, "office"), Ok(16));
        let counts = diesel::sql_query(
            "SELECT (SELECT count(*) FROM drive_files
                WHERE file_path = 'users/' || user_id::text || path
                AND file_size > 0 AND file_size <> 2048)
              + (SELECT count(*) FROM drive_shares s JOIN drive_files f ON s.path = f.file_path
                WHERE s.bucket = 'user-' || f.user_id::text)
              + (SELECT count(*) FROM drive_starred s JOIN drive_files f ON s.path = f.file_path
                WHERE s.bucket = 'user-' || f.user_id::text) AS records,
              (SELECT count(*) FROM sample_data_objects WHERE module = 'office') AS entries",
        )
        .get_result::<Counts>(&mut conn)
        .expect("count usable Office records");
        assert_eq!((counts.records, counts.entries), (16, 16));
    }
}
