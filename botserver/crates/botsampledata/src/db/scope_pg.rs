//! Replaying boot packs must preserve tenant identity on parents and children.
use super::{seed_calendar, seed_goals, seed_social, Scopes};
use diesel::{connection::SimpleConnection, prelude::*, sql_query, sql_types::BigInt};
use uuid::Uuid;

#[test]
#[ignore = "requires SAMPLE_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn boot_pack_replay_keeps_distinct_org_bot_and_branch() -> Result<(), Box<dyn std::error::Error>> {
    let mut db = PgConnection::establish(&std::env::var("SAMPLE_TEST_DATABASE_URL")?)?;
    db.batch_execute("SET search_path TO pg_temp")?;
    let org_id = Uuid::new_v4();
    let branch_id = Uuid::new_v4();
    let bot_id = Uuid::new_v4();
    let user_id = Uuid::new_v4();
    let scope = Scopes {
        branch_id,
        org_id,
        bot_id,
        user_id,
        branch_str: branch_id.to_string(),
        org_str: org_id.to_string(),
        bot_str: bot_id.to_string(),
        user_str: user_id.to_string(),
    };
    let tables = [
        ("calendars", 1),
        ("calendar_events", 2),
        ("social_communities", 1),
        ("social_posts", 2),
        ("okr_objectives", 1),
        ("okr_key_results", 2),
    ];
    for (table, _) in tables {
        db.batch_execute(&format!(
            "CREATE TEMP TABLE {table} (LIKE public.{table} INCLUDING ALL,
             CHECK (org_id IS NOT DISTINCT FROM '{org_id}'::uuid AND
                    bot_id IS NOT DISTINCT FROM '{bot_id}'::uuid AND
                    branch_id IS NOT DISTINCT FROM '{branch_id}'::uuid))"
        ))?;
    }
    #[derive(QueryableByName)]
    struct Count {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    for _ in 0..2 {
        seed_calendar(&mut db, &scope)?;
        seed_goals(&mut db, &scope)?;
        seed_social(&mut db, &scope)?;
        for (table, expected) in tables {
            let query = format!("SELECT count(*) AS n FROM {table}");
            assert_eq!(
                sql_query(query).get_result::<Count>(&mut db)?.n,
                expected,
                "{table}"
            );
        }
    }
    Ok(())
}
