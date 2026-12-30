use super::{seed_billing, Scopes};
use diesel::{connection::SimpleConnection, prelude::*, sql_query, sql_types::BigInt};
use uuid::Uuid;

#[test]
#[ignore = "requires SAMPLE_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn billing_replay_preserves_existing_branch_skus_and_invoice_owner(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = PgConnection::establish(&std::env::var("SAMPLE_TEST_DATABASE_URL")?)?;
    db.batch_execute(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE products (LIKE public.products INCLUDING ALL);
        CREATE TEMP TABLE branches (id uuid PRIMARY KEY);
        CREATE TEMP TABLE billing_invoices (LIKE public.billing_invoices INCLUDING ALL,
            FOREIGN KEY (org_id) REFERENCES branches(id),
            FOREIGN KEY (branch_id) REFERENCES branches(id));",
    )?;
    let org_id = Uuid::new_v4();
    let bot_id = Uuid::new_v4();
    let user_id = Uuid::new_v4();
    let scope = || {
        let branch_id = Uuid::new_v4();
        Scopes {
            branch_id,
            org_id,
            bot_id,
            user_id,
            branch_str: branch_id.to_string(),
            org_str: org_id.to_string(),
            bot_str: bot_id.to_string(),
            user_str: user_id.to_string(),
        }
    };
    let a = scope();
    let b = scope();
    sql_query("INSERT INTO branches (id) VALUES ($1),($2)")
        .bind::<diesel::sql_types::Uuid, _>(a.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(b.branch_id)
        .execute(&mut db)?;
    seed_billing(&mut db, &a)?;
    db.batch_execute("UPDATE products SET name='edited', org_id=NULL WHERE sku='vps-small'")?;
    seed_billing(&mut db, &a)?;
    seed_billing(&mut db, &b)?;
    #[derive(QueryableByName)]
    struct Count {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    for (query, expected) in [
        ("SELECT count(*) AS n FROM products", 8),
        ("SELECT count(*) AS n FROM products WHERE name='edited'", 1),
        ("SELECT count(*) AS n FROM billing_invoices", 2),
    ] {
        assert_eq!(sql_query(query).get_result::<Count>(&mut db)?.n, expected);
    }
    let invoice =
        sql_query("SELECT count(*) AS n FROM billing_invoices WHERE org_id=branch_id AND branch_id IN ($1, $2)")
            .bind::<diesel::sql_types::Uuid, _>(b.branch_id)
            .bind::<diesel::sql_types::Uuid, _>(a.branch_id)
            .get_result::<Count>(&mut db)?;
    assert_eq!(invoice.n, 2);
    Ok(())
}
