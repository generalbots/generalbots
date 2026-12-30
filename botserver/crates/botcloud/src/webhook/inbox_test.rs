use super::*;
use diesel::connection::SimpleConnection;

#[test]
#[ignore = "requires CLOUD_TEST_DATABASE_URL pointing to PostgreSQL"]
fn receipt_replay_lease_recovery_and_merchant_isolation() -> Result<(), Box<dyn std::error::Error>>
{
    let mut db = PgConnection::establish(&std::env::var("CLOUD_TEST_DATABASE_URL")?)?;
    db.batch_execute("SET search_path TO pg_temp")?;
    db.batch_execute(
        &include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../migrations/7.0.9-billing-processor-inbox/up.sql"
        ))
        .replace(
            "CREATE TABLE IF NOT EXISTS",
            "CREATE TEMP TABLE IF NOT EXISTS",
        ),
    )?;
    let a = ProcessorIdentity::new("stripe", "test", "acct_a");
    let b = ProcessorIdentity::new("stripe", "test", "acct_b");
    let mut event: StripeWebhookEvent = serde_json::from_value(serde_json::json!({
        "id":"evt_123", "created":1234, "type":"invoice.paid",
        "data":{"object":{"id":"in_123","customer_email":"omitted@example.test"}}
    }))?;
    let Claim::Process(first) = claim(&mut db, a.clone(), &event)? else {
        return Err("first claim failed".into());
    };
    assert!(matches!(claim(&mut db, a.clone(), &event)?, Claim::Busy));
    first.finish(&mut db, InboxState::Retryable)?;
    let Claim::Process(retry) = claim(&mut db, a.clone(), &event)? else {
        return Err("retry failed".into());
    };
    assert!(first.finish(&mut db, InboxState::Applied).is_err());
    retry.finish(&mut db, InboxState::NeedsReview)?;
    let Claim::Process(repaired) = claim(&mut db, a.clone(), &event)? else {
        return Err("redelivery failed".into());
    };
    repaired.finish(&mut db, InboxState::Applied)?;
    assert!(matches!(claim(&mut db, a.clone(), &event)?, Claim::Applied));
    let Claim::Process(expired) = claim(&mut db, b.clone(), &event)? else {
        return Err("merchant collided".into());
    };
    db.batch_execute("UPDATE billing_processor_inbox SET updated_at=now()-interval '20 minutes' WHERE settlement_account='acct_b'")?;
    let Claim::Process(resumed) = claim(&mut db, b, &event)? else {
        return Err("lease failed".into());
    };
    assert!(expired.finish(&mut db, InboxState::Applied).is_err());
    resumed.finish(&mut db, InboxState::Applied)?;
    event.data.object["id"] = serde_json::json!("other");
    assert!(matches!(claim(&mut db, a, &event)?, Claim::Conflict));
    Ok(())
}
