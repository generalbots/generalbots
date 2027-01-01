use super::*;

#[test]
fn paid_amount_and_currency_must_match_the_local_invoice() {
    let total = BigDecimal::from(100);
    for (currency, minor) in [("USD", 10000), ("JPY", 100), ("KWD", 100000)] {
        let paid = from_minor_units(minor, currency).expect("supported currency");
        assert!(matches_settlement(
            &paid,
            &currency.to_lowercase(),
            &total,
            currency
        ));
        assert!(!matches_settlement(&paid, currency, &total, "EUR"));
        for mismatch in [0, minor - 1, minor + 1] {
            let partial = from_minor_units(mismatch, currency).expect("supported currency");
            assert!(!matches_settlement(&partial, currency, &total, currency));
        }
    }
}

#[test]
fn delayed_events_must_not_undo_refunds_or_voids() {
    for status in ["refunded", "partially_refunded", "void", "voided"] {
        assert!(closed_to_settlement(status));
    }
    assert!(!closed_to_settlement("overdue"));
}

#[test]
#[ignore = "requires CLOUD_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn settlement_lookup_finds_old_invoices_and_rejects_ambiguous_bindings(
) -> Result<(), Box<dyn std::error::Error>> {
    use super::super::processor_mapping::{encode_invoice_marker, InvoiceMarker};
    use super::super::reconciliation::ProcessorIdentity;
    use diesel::sql_types::{Text, Uuid as SqlUuid};
    use diesel::{connection::SimpleConnection, prelude::*};
    let mut db = PgConnection::establish(&std::env::var("CLOUD_TEST_DATABASE_URL")?)?;
    db.batch_execute(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE billing_invoices (LIKE public.billing_invoices INCLUDING ALL)",
    )?;
    let branch = uuid::Uuid::new_v4();
    let processor = ProcessorIdentity::new("stripe", "test", "merchant");
    let marker = encode_invoice_marker(&InvoiceMarker {
        processor: processor.clone(),
        local_subscription_id: uuid::Uuid::new_v4(),
        external_invoice_id: "in_old".to_string(),
        external_payment_id: None,
    })?;
    let insert = |db: &mut PgConnection, number: &str| {
        diesel::sql_query("INSERT INTO billing_invoices
            (org_id,branch_id,bot_id,invoice_number,customer_name,issue_date,due_date,notes,created_at)
            VALUES ($1,$1,$1,$2,'Synthetic',CURRENT_DATE,CURRENT_DATE,$3,NOW()-interval '1 year')")
        .bind::<SqlUuid,_>(branch).bind::<Text,_>(number).bind::<Text,_>(&marker).execute(db)
    };
    insert(&mut db, "old")?;
    diesel::sql_query(
        "INSERT INTO billing_invoices
        (org_id,branch_id,bot_id,invoice_number,customer_name,issue_date,due_date,notes)
        SELECT $1,$1,$1,'other-'||n,'Synthetic',CURRENT_DATE,CURRENT_DATE,'[gb-invoice]'||n
        FROM generate_series(1,501) AS n",
    )
    .bind::<SqlUuid, _>(branch)
    .execute(&mut db)?;
    let found = find_invoice_by_external_id(&mut db, &processor, branch, "in_old")?;
    assert_eq!(found.map(|i| i.invoice_number).as_deref(), Some("old"));
    let other = ProcessorIdentity::new("stripe", "test", "other");
    assert!(find_invoice_by_external_id(&mut db, &other, branch, "in_old")?.is_none());
    insert(&mut db, "duplicate")?;
    assert!(matches!(
        find_invoice_by_external_id(&mut db, &processor, branch, "in_old"),
        Err(diesel::result::Error::RollbackTransaction)
    ));
    Ok(())
}
