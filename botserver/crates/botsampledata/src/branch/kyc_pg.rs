//! Exercise the real sample ledger against connection-local copies of the migrated tables.
use super::{common, store, PackScope};
use diesel::{connection::SimpleConnection, prelude::*};
use uuid::Uuid;

#[test]
#[ignore = "requires SAMPLE_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn kyc_replay_and_disable_keep_sibling_branch() -> Result<(), Box<dyn std::error::Error>> {
    let mut db = PgConnection::establish(&std::env::var("SAMPLE_TEST_DATABASE_URL")?)?;
    db.batch_execute("SET search_path TO pg_temp")?;
    for table in [
        "sample_data_runs",
        "sample_data_objects",
        "identity_profiles",
        "identity_documents",
        "identity_faces",
        "identity_kyc_workflows",
        "identity_kyc_decisions",
        "identity_signatures",
        "identity_signed_documents",
        // The KYC writer creates identity_certificates on first use in pg_temp.
    ] {
        db.batch_execute(&format!(
            "CREATE TEMP TABLE {table} (LIKE public.{table} INCLUDING ALL)"
        ))?;
    }
    let org_id = Uuid::new_v4();
    let scope = || {
        let bot_id = Uuid::new_v4();
        let user_id = Uuid::new_v4();
        PackScope {
            branch_id: Uuid::new_v4(),
            org_id,
            bot_id,
            user_id,
            org_str: org_id.to_string(),
            bot_str: bot_id.to_string(),
            user_str: user_id.to_string(),
        }
    };
    let a = scope();
    let b = scope();
    for branch in [&a, &a, &b] {
        let run = store::ensure_run(&mut db, branch.branch_id, "test")?;
        assert_eq!(common::seed(&mut db, branch, run, "kyc")?, 16);
    }
    for (branch, expected) in [(&a, 16), (&a, 0), (&b, 16)] {
        let report = store::purge_module(&mut db, branch.branch_id, "kyc", false, "test")?;
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert_eq!(report.removed, expected);
    }
    Ok(())
}
