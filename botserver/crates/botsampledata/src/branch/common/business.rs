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
    let branch = scope.branch_id;
    let course_id = row_id(branch, "learn", "course");
    sql_query(
        "INSERT INTO learn_courses \
         (id, organization_id, title, description, category, difficulty, duration_minutes, \
          is_mandatory, due_days, is_published, created_by, created_at, updated_at) \
         VALUES ($1, $2, 'Sample Onboarding', 'Sample course', 'Onboarding', 'beginner', 30, \
                 true, 14, true, $3, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(course_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("learn course: {error}"))?;
    record(conn, run, branch, "learn", "learn_courses", course_id)?;

    let lesson_id = row_id(branch, "learn", "lesson");
    sql_query(
        "INSERT INTO learn_lessons \
         (id, course_id, title, content, content_type, lesson_order, duration_minutes, \
          attachments, created_at, updated_at) \
         VALUES ($1, $2, 'Sample lesson', 'Sample lesson content', 'text', 1, 10, \
                 '[]'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(lesson_id)
    .bind::<SqlUuid, _>(course_id)
    .execute(conn)
    .map_err(|error| format!("learn lesson: {error}"))?;
    record(conn, run, branch, "learn", "learn_lessons", lesson_id)?;

    let progress_id = row_id(branch, "learn", "progress");
    sql_query(
        "INSERT INTO learn_user_progress \
         (id, user_id, course_id, lesson_id, status, quiz_attempts, time_spent_minutes, \
          started_at, last_accessed_at) \
         VALUES ($1, $2, $3, $4, 'in_progress', 0, 5, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(progress_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(course_id)
    .bind::<SqlUuid, _>(lesson_id)
    .execute(conn)
    .map_err(|error| format!("learn progress: {error}"))?;
    record(
        conn,
        run,
        branch,
        "learn",
        "learn_user_progress",
        progress_id,
    )?;
    Ok(3)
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
    let id = row_id(scope.branch_id, "tax", "calculation");
    sql_query(
        "INSERT INTO tax_calculations \
         (id, branch_id, service_name, service_value, total_taxes, effective_rate, rate_source, \
          created_at) \
         VALUES ($1, $2, 'Sample consulting service', 1000.00, 136.33, 0.1363, 'sample', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|error| format!("tax calculation: {error}"))?;
    record(conn, run, scope.branch_id, "tax", "tax_calculations", id)?;
    Ok(1)
}
