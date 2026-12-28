use super::*;

pub(super) fn products(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, "products", "category-coffee");
    sql_query(
        "INSERT INTO product_categories \
         (id, org_id, bot_id, branch_id, name, description, slug, sort_order, is_active, created_at) \
         VALUES ($1, $2, $3, $4, 'Sample Coffee', 'Sample product category', 'sample-coffee', 0, true, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|error| format!("product category: {error}"))?;
    record(conn, run, scope.branch_id, "products", "product_categories", id)?;
    Ok(1)
}

pub(super) fn people(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    crate::db::seed_xrm_fixture(
        conn,
        scope.org_id,
        scope.branch_id,
        scope.bot_id,
        scope.user_id,
    )?;

    for (table, key) in [
        ("xrm_accounts", "account-1"),
        ("xrm_accounts", "account-2"),
        ("xrm_contacts", "contact-1"),
        ("xrm_contacts", "contact-2"),
        ("xrm_pipelines", "pipeline-business"),
        ("xrm_pipeline_stages", "stage-new"),
        ("xrm_pipeline_stages", "stage-qualified"),
        ("xrm_pipeline_stages", "stage-proposal"),
        ("xrm_pipeline_stages", "stage-negotiation"),
        ("xrm_pipeline_stages", "stage-won"),
        ("xrm_pipeline_stages", "stage-lost"),
        ("xrm_leads", "lead-1"),
        ("xrm_leads", "lead-2"),
        ("xrm_deals", "deal-open"),
        ("xrm_deals", "deal-won"),
        ("xrm_deals", "deal-lost"),
        ("xrm_activities", "activity-lead"),
        ("xrm_activities", "activity-deal"),
        ("xrm_notes", "note-account"),
        ("xrm_notes", "note-deal"),
        ("xrm_tasks", "task-follow-up"),
        ("xrm_attachments", "attachment-proposal"),
    ] {
        record(
            conn,
            run,
            scope.branch_id,
            "people",
            table,
            row_id(scope.branch_id, "xrm", key),
        )?;
    }

    let lead_id = insert_xrm_lead(
        conn,
        scope,
        run,
        "people",
        "lead-1",
        "Sample expansion lead",
    )?;

    let activity_id = row_id(scope.branch_id, "people", "activity-1");
    sql_query(
        "INSERT INTO xrm_activities \
         (id, org_id, bot_id, branch_id, lead_id, activity_type, subject, description, due_date, \
          owner_id, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'task', 'Sample follow-up', 'Call the sample lead', \
                 NOW() + INTERVAL '1 day', $6, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(activity_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(lead_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("xrm activity: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "people",
        "xrm_activities",
        activity_id,
    )?;
    Ok(24)
}

fn insert_xrm_lead(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
    title: &str,
) -> Result<Uuid, String> {
    let lead_id = row_id(scope.branch_id, module, key);
    sql_query(
        "INSERT INTO xrm_leads \
         (id, org_id, bot_id, branch_id, title, description, currency, stage, probability, source, \
          owner_id, tags, custom_fields, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample pipeline lead', 'BRL', \
                 'qualified', 40, 'sample', $6, ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(lead_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(title)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("xrm lead {key}: {error}"))?;
    record(conn, run, scope.branch_id, module, "xrm_leads", lead_id)?;
    Ok(lead_id)
}

pub(crate) fn seed_business_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_xrm_lead(
        conn,
        scope,
        run,
        module,
        key,
        "Overlay business review lead",
    )?;
    Ok(1)
}

pub(super) fn calendar(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let resource_id = row_id(scope.branch_id, "calendar", "resource-1");
    sql_query(
        "INSERT INTO calendar_resources \
         (id, bot_id, resource_type, name, description, capacity, is_active, created_at) \
         VALUES ($1, $2, 'room', 'Sample Meeting Room', 'Sample bookable room', 8, true, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(resource_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(conn)
    .map_err(|error| format!("calendar resource: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "calendar",
        "calendar_resources",
        resource_id,
    )?;

    let attendee_id = row_id(scope.branch_id, "calendar", "attendee-1");
    let event_id = row_id(scope.branch_id, "calendar", "event-1");
    sql_query(
        "INSERT INTO calendar_event_attendees \
         (id, event_id, email, name, status, role, created_at) \
         VALUES ($1, $2, 'sample.attendee@example.com', 'Sample Attendee', 'accepted', \
                 'required', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(attendee_id)
    .bind::<SqlUuid, _>(event_id)
    .execute(conn)
    .map_err(|error| format!("calendar attendee: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "calendar",
        "calendar_event_attendees",
        attendee_id,
    )?;
    let mut rows = 2usize;
    rows += collab::seed_calendar_fixture(conn, scope, run)?;
    Ok(rows)
}

pub(super) fn billing(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let suffix = branch_suffix(scope.branch_id);
    let quote_id = row_id(scope.branch_id, "billing", "quote-1");
    sql_query(
        "INSERT INTO billing_quotes \
         (id, org_id, bot_id, branch_id, quote_number, customer_name, customer_email, status, \
          issue_date, valid_until, subtotal, tax_rate, tax_amount, discount_percent, \
          discount_amount, total, currency, notes, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample Customer', 'customer@example.com', 'draft', \
                 CURRENT_DATE, CURRENT_DATE + 30, 12.25, 0, 0, 0, 0, 12.25, 'BRL', \
                 'Sample quote: no payment is recorded', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(format!("SAMPLE-QUO-{suffix}"))
    .execute(conn)
    .map_err(|error| format!("billing quote: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "billing",
        "billing_quotes",
        quote_id,
    )?;

    let item_id = row_id(scope.branch_id, "billing", "quote-1-item-1");
    sql_query(
        "INSERT INTO billing_quote_items \
         (id, quote_id, product_id, description, quantity, unit_price, discount_percent, tax_rate, \
          amount, sort_order, created_at) \
         VALUES ($1, $2, NULL, 'Sample Latte', 2, 4.50, 0, 0, 9.00, 0, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(quote_id)
    .execute(conn)
    .map_err(|error| format!("billing quote item: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "billing",
        "billing_quote_items",
        item_id,
    )?;
    Ok(2)
}
