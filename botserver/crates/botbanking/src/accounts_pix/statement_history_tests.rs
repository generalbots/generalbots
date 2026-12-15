use super::*;
use crate::accounts_pix::default_statement_format::{
    create_from_history, load_statement, statement_text, CreateError,
};
use diesel::connection::SimpleConnection;
use rust_decimal_macros::dec;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn timestamp(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value).expect("fixture timestamp").with_timezone(&Utc)
}

fn month(period: &str) -> StatementPeriod {
    StatementPeriod::closed(period, timestamp("2026-11-01T00:00:00Z"))
        .expect("closed fixture month")
}

fn entry(reference: &str, timestamp_text: &str, amount: Decimal) -> PostedEntry {
    PostedEntry {
        reference: reference.to_owned(),
        booked_at: timestamp(timestamp_text),
        amount,
    }
}

fn upload(period: &str, opening: Decimal, closing: Decimal) -> StatementHistoryUpload {
    StatementHistoryUpload {
        account_id: Uuid::from_u128(42),
        period: period.to_owned(),
        currency: "BRL".to_owned(),
        source_reference: format!("synthetic-bank-export-{period}"),
        opening,
        closing,
        posted_entries: Vec::new(),
    }
}

fn august() -> StatementHistoryUpload {
    let mut evidence = upload("2026-08", dec!(100.00), dec!(125.00));
    evidence.posted_entries = vec![
        entry("start", "2026-08-01T00:00:00Z", dec!(50.0000)),
        entry("reversal", "2026-08-12T10:00:00-03:00", dec!(-25.0000)),
    ];
    evidence
}

#[test]
fn period_is_a_closed_utc_calendar_month() {
    let leap = month("2024-02");
    assert_eq!(leap.start, timestamp("2024-02-01T00:00:00Z"));
    assert_eq!(leap.end, timestamp("2024-03-01T00:00:00Z"));
    let cutover = month("2025-12");
    assert_eq!(cutover.end, timestamp("2026-01-01T00:00:00Z"));
    let now = timestamp("2026-09-01T00:00:00Z");
    assert!(StatementPeriod::closed("2026-08", now).is_ok());
    for period in ["", " 2026-08", "2026-8", "2026-13", "2026-09", "0000-08", "🍊-8"] {
        assert_eq!(StatementPeriod::closed(period, now), Err(INVALID_PERIOD));
    }
}

#[test]
fn evidence_requires_complete_reconciled_movements_within_the_statement_month() {
    let period = month("2026-08");
    let mut evidence = august();
    assert_eq!(evidence.validate(&period), Ok(()));
    evidence.opening = dec!(125.00);
    assert_eq!(evidence.validate(&period), Err(INVALID_EVIDENCE));

    let mut outside = august();
    outside.posted_entries[0].booked_at = period.end;
    assert_eq!(outside.validate(&period), Err(INVALID_EVIDENCE));
    outside.posted_entries[0].booked_at = timestamp("2026-07-31T23:59:59.999999Z");
    assert_eq!(outside.validate(&period), Err(INVALID_EVIDENCE));

    let mut duplicate = august();
    duplicate.posted_entries[1].reference = " start ".to_owned();
    assert_eq!(duplicate.validate(&period), Err(INVALID_EVIDENCE));

    let mut unchanged = upload("2026-08", dec!(100.0075), dec!(100.0075));
    assert_eq!(unchanged.validate(&period), Ok(()));
    unchanged.opening = dec!(100.00755);
    unchanged.closing = unchanged.opening;
    assert_eq!(unchanged.validate(&period), Err(INVALID_EVIDENCE));
}

fn ingest(
    conn: &mut PgConnection,
    branch: Uuid,
    mut upload: StatementHistoryUpload,
) -> Result<Option<Uuid>, Box<dyn std::error::Error>> {
    let period = month(&upload.period);
    upload.validate(&period).map_err(|(_, message)| message)?;
    let evidence = serde_json::to_value(&upload.posted_entries)?;
    Ok(store_history(conn, branch, Uuid::from_u128(1), &period, upload, evidence)?)
}

fn create(
    conn: &mut PgConnection,
    branch: Uuid,
    period: &str,
) -> Result<Statement, CreateError> {
    let request = NewStatement {
        account_id: Uuid::from_u128(42),
        period: period.to_owned(),
        format: "txt".to_owned(),
    };
    create_from_history(conn, branch, &request, &month(period))
}

/// Set BANKING_TEST_DATABASE_URL to an isolated PostgreSQL fixture instance.
/// All tables in this test are temporary and private to the test connection.
#[test]
fn service_persists_and_downloads_only_attested_historical_balances() -> TestResult {
    let Ok(database_url) = std::env::var("BANKING_TEST_DATABASE_URL") else {
        return Ok(());
    };
    let mut conn = PgConnection::establish(&database_url)?;
    conn.batch_execute(
        "CREATE TEMP TABLE banking_accounts (
            id uuid PRIMARY KEY, branch_id uuid NOT NULL, bank text NOT NULL,
            account_number text NOT NULL, balance numeric(18,4) NOT NULL, currency text NOT NULL
         );
         CREATE TEMP TABLE banking_statements (
            id uuid PRIMARY KEY, branch_id uuid NOT NULL, account_label text NOT NULL,
            period text NOT NULL, opening numeric(18,4) NOT NULL, closing numeric(18,4) NOT NULL,
            generated_at timestamptz NOT NULL DEFAULT now(), format text NOT NULL
         );",
    )?;
    conn.batch_execute(&include_str!("../../../../migrations/6.9.71-banking-statement-history/up.sql")
        .replace("CREATE TABLE ", "CREATE TEMP TABLE "))?;
    let branch = Uuid::from_u128(16);
    let other = Uuid::from_u128(32);
    assert!(matches!(create(&mut conn, branch, "2026-08"), Err(CreateError::AccountMissing)));
    diesel::sql_query(
        "INSERT INTO banking_accounts VALUES ($1, $2, 'Fixture Bank', '1234', 125, 'BRL')",
    )
    .bind::<SqlUuid, _>(Uuid::from_u128(42))
    .bind::<SqlUuid, _>(branch)
    .execute(&mut conn)?;
    assert!(matches!(create(&mut conn, branch, "2026-08"), Err(CreateError::HistoryMissing)));
    let history = ingest(&mut conn, branch, august())?;
    assert!(history.is_some());
    assert_eq!(ingest(&mut conn, branch, august())?, history);
    let mut conflicting = august();
    conflicting.source_reference = "a-different-export".to_owned();
    assert_eq!(ingest(&mut conn, branch, conflicting)?, None);
    let august_statement = create(&mut conn, branch, "2026-08").expect("reconciled statement");

    let mut september = upload("2026-09", dec!(125.00), dec!(200.00));
    september.posted_entries.push(entry("later", "2026-09-01T00:00:00Z", dec!(75.00)));
    assert!(ingest(&mut conn, branch, september)?.is_some());
    diesel::sql_query("UPDATE banking_accounts SET balance = 200").execute(&mut conn)?;
    let regenerated = create(&mut conn, branch, "2026-08").expect("historical regeneration");
    let read = load_statement(&mut conn, branch, august_statement.id)?.expect("persisted row");
    for statement in [&august_statement, &regenerated, &read] {
        assert_eq!(statement.opening.parse::<Decimal>()?, dec!(100.00));
        assert_eq!(statement.closing.parse::<Decimal>()?, dec!(125.00));
        assert_eq!(statement.kind, StatementKind::Reconciled);
        assert_eq!(statement.account_id, Some(Uuid::from_u128(42)));
        assert_eq!(statement.source_reference.as_deref(), Some("synthetic-bank-export-2026-08"));
    }
    let body = statement_text(&read, str::to_owned);
    assert!(body.contains(&format!("banking-statement-opening: {} BRL", read.opening)));
    assert!(body.contains(&format!("banking-statement-closing: {} BRL", read.closing)));

    let unchanged = upload("2026-10", dec!(200.00), dec!(200.00));
    assert!(ingest(&mut conn, branch, unchanged)?.is_some());
    let october = create(&mut conn, branch, "2026-10").expect("known unchanged month");
    assert_eq!(october.opening, october.closing);
    assert_eq!(october.opening.parse::<Decimal>()?, dec!(200.00));
    assert!(load_statement(&mut conn, other, read.id)?.is_none());
    assert!(matches!(create(&mut conn, other, "2026-08"), Err(CreateError::AccountMissing)));

    let legacy = Uuid::from_u128(777);
    diesel::sql_query(
        "INSERT INTO banking_statements (id, branch_id, account_label, period, opening, closing, format)
         VALUES ($1, $2, 'Fixture Bank 1234', '2026-08', 200, 200, 'pdf')",
    )
    .bind::<SqlUuid, _>(legacy)
    .bind::<SqlUuid, _>(branch)
    .execute(&mut conn)?;
    let legacy_row = load_statement(&mut conn, branch, legacy)?.expect("legacy record");
    assert_eq!(legacy_row.kind, StatementKind::LegacySnapshot);
    assert_eq!(legacy_row.currency, None);
    assert!(statement_text(&legacy_row, str::to_owned).contains("banking-statement-legacy-snapshot"));
    Ok(())
}
