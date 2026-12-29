use super::*;

pub(super) fn seed_hr(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let holiday_id = row_id(branch, "hr", "holiday");
    sql_query(
        "INSERT INTO hr_holidays \
         (id, bot_id, name, holiday_date, is_recurring, region, created_at) \
         VALUES ($1, $2, 'Sample Holiday', CURRENT_DATE + 30, false, 'sample', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(holiday_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(conn)
    .map_err(|error| format!("hr holiday: {error}"))?;
    record(conn, run, branch, "hr", "hr_holidays", holiday_id)?;

    let clock_id = row_id(branch, "hr", "clock");
    sql_query(
        "INSERT INTO hr_clock_entries \
         (id, bot_id, person_id, entry_type, timestamp, notes, created_at) \
         VALUES ($1, $2, $3, 'in', NOW(), 'Sample attendance', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(clock_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("hr clock: {error}"))?;
    record(conn, run, branch, "hr", "hr_clock_entries", clock_id)?;
    Ok(2)
}

pub(super) fn seed_learn(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    super::super::learn::seed(conn, scope.branch_id, scope.user_id, Some(run))
}

pub(super) fn seed_lists(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let list_id = row_id(branch, "lists", "list");
    sql_query(
        "INSERT INTO marketing_lists \
         (id, org_id, bot_id, branch_id, name, list_type, description, contact_count, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Newsletter', 'static', 'Sample list', 1, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(list_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("marketing list: {error}"))?;
    record(conn, run, branch, "lists", "marketing_lists", list_id)?;

    let contact_id = row_id(branch, "lists", "contact");
    sql_query(
        "INSERT INTO marketing_contacts \
         (id, branch_id, list_id, email, name, phone, metadata, subscribed, created_at, updated_at) \
         VALUES ($1, $2, $3, 'list.contact@example.com', 'Sample Contact', NULL, \
                 '{}'::jsonb, true, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(contact_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(list_id)
    .execute(conn)
    .map_err(|error| format!("marketing contact: {error}"))?;
    record(conn, run, branch, "lists", "marketing_contacts", contact_id)?;
    Ok(2)
}

pub(super) fn seed_banking(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let account_id = row_id(branch, "banking", "account");
    sql_query(
        "INSERT INTO banking_feed_accounts \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, environment, \
          external_account_id, masked_label, currency, account_type, available_balance, \
          booked_balance, balance_as_of, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'sample', 'sandbox', 'sample-account', 'Sample ****1', \
                 'BRL', 'checking', 1000.00, 1000.00, NOW(), NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(account_id)
    .bind::<SqlUuid, _>(row_id(branch, "banking", "connection"))
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("banking account: {error}"))?;
    record(
        conn,
        run,
        branch,
        "banking",
        "banking_feed_accounts",
        account_id,
    )?;

    let tx_id = row_id(branch, "banking", "transaction");
    sql_query(
        "INSERT INTO bank_transactions \
         (id, bot_id, branch_id, bank, account, transaction_date, description, amount, balance, \
          category, reconciled, created_at) \
         VALUES ($1, $2, $3, 'Sample Bank', 'Sample ****1', CURRENT_DATE, 'Sample deposit', \
                 250.00, 1000.00, 'sales', false, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(tx_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("bank transaction: {error}"))?;
    record(
        conn,
        run,
        branch,
        "banking",
        "bank_transactions",
        tx_id,
    )?;
    Ok(2)
}

pub(super) fn seed_tax(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let inserted = crate::tax_fixture::seed_tax_rows(conn, scope.branch_id)?;
    for (table, id) in crate::tax_fixture::fixture_objects(scope.branch_id) {
        record(conn, run, scope.branch_id, "tax", table, id)?;
    }
    Ok(inserted)
}
