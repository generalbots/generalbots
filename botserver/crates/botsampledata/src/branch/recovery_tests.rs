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
