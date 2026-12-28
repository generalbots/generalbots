use super::*;

pub(super) fn seed_people(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;
    let user = s.user_id;

    for (dept, code) in [("Engineering", "ENG"), ("Marketing", "MKT")] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM people_departments WHERE org_id::text = $1 AND code = $2",
            &[&s.org_str, code],
        )?;
        if n == 0 {
            sql_query("INSERT INTO people_departments (id, org_id, bot_id, name, description, code, is_active, created_at, updated_at, branch_id)
                       VALUES ($1, $2, $3, $4, $4 || ' dept', $5, true, NOW(), NOW(), $6)")
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(dept)
                .bind::<Text, _>(code)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    let people: &[(&str, &str, &str, &str, &str)] = &[
        (
            "Alice",
            "Sample",
            "alice@sample.com",
            "Software Engineer",
            "Engineering",
        ),
        (
            "Bruno",
            "Demo",
            "bruno@sample.com",
            "Product Manager",
            "Marketing",
        ),
        (
            "Carla",
            "Test",
            "carla@sample.com",
            "Designer",
            "Engineering",
        ),
    ];
    for (first, last, email, title, dept) in people {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM people WHERE org_id::text = $1 AND email = $2",
            &[&s.org_str, email],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO people (id, org_id, bot_id, user_id, first_name, last_name, email, phone, job_title, department, office_location, hire_date, timezone, locale, skills, social_links, custom_fields, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, '+1 555 0100', $8, $9, 'Remote', '2024-03-01', 'UTC', 'en-US', ARRAY['rust'], '{}', '{}', NOW(), NOW(), $10)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<Nullable<SqlUuid>, _>(Some(user))
                .bind::<Text, _>(first)
                .bind::<Text, _>(last)
                .bind::<Text, _>(email)
                .bind::<Text, _>(title)
                .bind::<Text, _>(dept)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    let n = count(
        conn,
        "SELECT count(*) AS n FROM people_skills WHERE org_id::text = $1 AND name = 'Rust'",
        &[&s.org_str],
    )?;
    if n == 0 {
        sql_query("INSERT INTO people_skills (id, org_id, bot_id, name, category, description, is_active, created_at, branch_id)
                   VALUES ($1, $2, $3, 'Rust', 'Engineering', 'Systems programming', true, NOW(), $4)")
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(bot)
            .bind::<SqlUuid, _>(branch)
            .execute(conn)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub(super) fn seed_crm(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    // Keep the boot-time sample tenant aligned with the branch-pack contract:
    // every XRM row is deterministic, branch-scoped and safe to re-run. The
    // natural-key probes retain the two historical sample accounts/contacts
    // when an older boot has already created them with random UUIDs.
    let account_one = ensure_xrm_account(
        conn,
        s,
        "account-1",
        "Sample1 Company",
        "Technology",
        "https://sample1.example.com",
        "+1 555 1000",
    )?;
    let account_two = ensure_xrm_account(
        conn,
        s,
        "account-2",
        "Sample2 Company",
        "Retail",
        "https://sample2.example.com",
        "+1 555 2000",
    )?;
    let contact_one = ensure_xrm_contact(
        conn,
        s,
        "contact-1",
        "John",
        "Doe",
        "john.doe@sample1.example.com",
        "Sample1 Company",
        "CTO",
        "+1 555 1100",
        "web",
    )?;
    let contact_two = ensure_xrm_contact(
        conn,
        s,
        "contact-2",
        "Jane",
        "Roe",
        "jane.roe@sample2.example.com",
        "Sample2 Company",
        "Head of Ops",
        "+1 555 2100",
        "referral",
    )?;

    let pipeline_id = ensure_xrm_pipeline(conn, s)?;
    let stages = ensure_xrm_stages(conn, s, pipeline_id)?;

    let lead_one = ensure_xrm_lead(
        conn,
        s,
        "lead-1",
        "Sample1 expansion lead",
        contact_one,
        account_one,
        stages[1],
        "qualified",
        40,
    )?;
    let lead_two = ensure_xrm_lead(
        conn,
        s,
        "lead-2",
        "Sample2 operations lead",
        contact_two,
        account_two,
        stages[0],
        "new",
        10,
    )?;

    let open_deal = ensure_xrm_deal(
        conn,
        s,
        "deal-open",
        "Sample1 Company expansion",
        contact_one,
        account_one,
        Some(lead_one),
        stages[2],
        "proposal",
        45_000.0,
        60,
        None,
        None,
    )?;
    let won_deal = ensure_xrm_deal(
        conn,
        s,
        "deal-won",
        "Sample2 Company renewal",
        contact_two,
        account_two,
        Some(lead_two),
        stages[4],
        "won",
        12_000.0,
        100,
        Some(true),
        None,
    )?;
    let lost_deal = ensure_xrm_deal(
        conn,
        s,
        "deal-lost",
        "Sample1 Company pilot",
        contact_one,
        account_one,
        None,
        stages[5],
        "lost",
        8_000.0,
        0,
        Some(false),
        Some("Budget moved to next quarter"),
    )?;

    ensure_xrm_activity(conn, s, "activity-lead", Some(contact_one), Some(lead_one), Some(account_one), "call", "Sample lead follow-up", "Review the expansion requirements")?;
    ensure_xrm_activity(conn, s, "activity-deal", Some(contact_two), None, Some(account_two), "meeting", "Sample renewal review", "Confirm the renewal timeline")?;
    ensure_xrm_note(conn, s, "note-account", Some(account_one), Some(lead_one), "Sample account note: technical validation is complete.")?;
    ensure_xrm_note(conn, s, "note-deal", Some(account_two), None, "Sample account note: renewal owner confirmed.")?;
    ensure_xrm_task(conn, s, "task-follow-up", open_deal, lead_one)?;
    ensure_xrm_attachment(conn, s, open_deal)?;
    // Keep the terminal records referenced by the fixture explicit so future
    // edits cannot accidentally collapse the won/lost/open acceptance case.
    let _ = (won_deal, lost_deal);
    Ok(())
}

/// Seed the deterministic XRM fixture for a branch-pack scope.
///
/// The boot-time sample tenant and Settings → Sample workday packs must use
/// the same account/contact/pipeline/deal fixture.  Keeping the construction
/// in one place prevents the browser UAT tenant from drifting from the boot
/// tenant while the caller remains responsible for recording branch-ledger
/// rows.
pub(crate) fn seed_xrm_fixture(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
) -> Result<(), String> {
    let s = Scopes {
        org_id,
        branch_id,
        bot_id,
        user_id,
        org_str: org_id.to_string(),
        branch_str: branch_id.to_string(),
        bot_str: bot_id.to_string(),
        user_str: user_id.to_string(),
    };
    seed_crm(conn, &s)
}

fn xrm_fixture_id(s: &Scopes, key: &str) -> Uuid {
    crate::branch::row_id(s.branch_id, "xrm", key)
}

fn existing_xrm_id(
    conn: &mut diesel::PgConnection,
    sql: &str,
    branch: Uuid,
    value: &str,
) -> Option<Uuid> {
    sql_query(sql)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(value)
        .get_result::<UuidRowNamed>(conn)
        .ok()
        .map(|row| row.id)
}

fn ensure_xrm_account(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    name: &str,
    industry: &str,
    website: &str,
    phone: &str,
) -> Result<Uuid, String> {
    if let Some(id) = existing_xrm_id(
        conn,
        "SELECT id FROM xrm_accounts WHERE branch_id = $1 AND name = $2 LIMIT 1",
        s.branch_id,
        name,
    ) {
        return Ok(id);
    }
    let id = xrm_fixture_id(s, key);
    sql_query(
        "INSERT INTO xrm_accounts (id, org_id, bot_id, name, industry, website, phone, tags, custom_fields, created_at, updated_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW(), $8)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(industry)
    .bind::<Text, _>(website)
    .bind::<Text, _>(phone)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm account {name}: {e}"))?;
    Ok(id)
}

fn ensure_xrm_contact(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    first_name: &str,
    last_name: &str,
    email: &str,
    company: &str,
    job_title: &str,
    phone: &str,
    source: &str,
) -> Result<Uuid, String> {
    if let Some(id) = existing_xrm_id(
        conn,
        "SELECT id FROM xrm_contacts WHERE branch_id = $1 AND lower(email) = lower($2) LIMIT 1",
        s.branch_id,
        email,
    ) {
        return Ok(id);
    }
    let id = xrm_fixture_id(s, key);
    sql_query(
        "INSERT INTO xrm_contacts (id, org_id, bot_id, first_name, last_name, email, phone, company, job_title, source, status, tags, custom_fields, owner_id, created_at, updated_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'active', ARRAY['gb-sample'], '{}'::jsonb, $11, NOW(), NOW(), $12)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Text, _>(first_name)
    .bind::<Text, _>(last_name)
    .bind::<Text, _>(email)
    .bind::<Text, _>(phone)
    .bind::<Text, _>(company)
    .bind::<Text, _>(job_title)
    .bind::<Text, _>(source)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm contact {email}: {e}"))?;
    Ok(id)
}

fn ensure_xrm_pipeline(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<Uuid, String> {
    let name = "Sample business pipeline";
    if let Some(id) = existing_xrm_id(
        conn,
        "SELECT id FROM xrm_pipelines WHERE branch_id = $1 AND name = $2 LIMIT 1",
        s.branch_id,
        name,
    ) {
        return Ok(id);
    }
    let id = xrm_fixture_id(s, "pipeline-business");
    sql_query(
        "INSERT INTO xrm_pipelines (id, org_id, branch_id, category_slug, name, entity_type, is_default, metadata, created_at, updated_at)
         VALUES ($1, $2, $3, 'customer', $4, 'deal', true, '{\"synthetic\":true}'::jsonb, NOW(), NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(name)
    .execute(conn)
    .map_err(|e| format!("xrm pipeline: {e}"))?;
    Ok(id)
}

fn ensure_xrm_stages(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    pipeline_id: Uuid,
) -> Result<[Uuid; 6], String> {
    let definitions = [
        ("new", "New", 1, 10, false, false, "#94a3b8"),
        ("qualified", "Qualified", 2, 25, false, false, "#3b82f6"),
        ("proposal", "Proposal", 3, 50, false, false, "#8b5cf6"),
        ("negotiation", "Negotiation", 4, 75, false, false, "#f59e0b"),
        ("won", "Won", 5, 100, true, false, "#22c55e"),
        ("lost", "Lost", 6, 0, false, true, "#ef4444"),
    ];
    let mut ids = [Uuid::nil(); 6];
    for (index, (key, label, order, probability, is_won, is_lost, color)) in
        definitions.into_iter().enumerate()
    {
        let id = xrm_fixture_id(s, &format!("stage-{key}"));
        let existing: Option<Uuid> = sql_query(
            "SELECT id FROM xrm_pipeline_stages WHERE branch_id = $1 AND pipeline_id = $2 AND key = $3 LIMIT 1",
        )
        .bind::<SqlUuid, _>(s.branch_id)
        .bind::<SqlUuid, _>(pipeline_id)
        .bind::<Text, _>(key)
        .get_result::<UuidRowNamed>(conn)
        .ok()
        .map(|row| row.id);
        let stage_id = existing.unwrap_or(id);
        sql_query(
            "INSERT INTO xrm_pipeline_stages (id, org_id, bot_id, name, stage_order, probability, is_won, is_lost, color, created_at, branch_id, pipeline_id, key, label, required_fields, metadata)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), $10, $11, $12, $13, '[]'::jsonb, '{}'::jsonb)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(stage_id)
        .bind::<SqlUuid, _>(s.org_id)
        .bind::<SqlUuid, _>(s.bot_id)
        .bind::<Text, _>(key)
        .bind::<Integer, _>(order)
        .bind::<Integer, _>(probability)
        .bind::<diesel::sql_types::Bool, _>(is_won)
        .bind::<diesel::sql_types::Bool, _>(is_lost)
        .bind::<Text, _>(color)
        .bind::<SqlUuid, _>(s.branch_id)
        .bind::<SqlUuid, _>(pipeline_id)
        .bind::<Text, _>(key)
        .bind::<Text, _>(label)
        .execute(conn)
        .map_err(|e| format!("xrm stage {key}: {e}"))?;
        ids[index] = stage_id;
    }
    Ok(ids)
}

fn ensure_xrm_lead(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    title: &str,
    contact_id: Uuid,
    account_id: Uuid,
    stage_id: Uuid,
    stage: &str,
    probability: i32,
) -> Result<Uuid, String> {
    if let Some(id) = existing_xrm_id(
        conn,
        "SELECT id FROM xrm_leads WHERE branch_id = $1 AND title = $2 LIMIT 1",
        s.branch_id,
        title,
    ) {
        return Ok(id);
    }
    let id = xrm_fixture_id(s, key);
    sql_query(
        "INSERT INTO xrm_leads (id, org_id, bot_id, contact_id, account_id, title, description, value, currency, stage_id, stage, probability, source, owner_id, tags, custom_fields, created_at, updated_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, 'Synthetic MVP lead', 15000, 'USD', $7, $8, $9, 'sample', $10, ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW(), $11)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Nullable<SqlUuid>, _>(Some(contact_id))
    .bind::<Nullable<SqlUuid>, _>(Some(account_id))
    .bind::<Text, _>(title)
    .bind::<Nullable<SqlUuid>, _>(Some(stage_id))
    .bind::<Text, _>(stage)
    .bind::<Integer, _>(probability)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm lead {title}: {e}"))?;
    Ok(id)
}

fn ensure_xrm_deal(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    title: &str,
    contact_id: Uuid,
    account_id: Uuid,
    _lead_id: Option<Uuid>,
    stage_id: Uuid,
    stage: &str,
    value: f64,
    probability: i32,
    won: Option<bool>,
    lost_reason: Option<&str>,
) -> Result<Uuid, String> {
    if let Some(id) = existing_xrm_id(
        conn,
        "SELECT id FROM xrm_deals WHERE branch_id = $1 AND title = $2 LIMIT 1",
        s.branch_id,
        title,
    ) {
        return Ok(id);
    }
    let id = xrm_fixture_id(s, key);
    let closed = won.is_some();
    sql_query(
        "INSERT INTO xrm_deals (id, org_id, bot_id, contact_id, account_id, owner_id, lead_id, title, name, description, value, currency, stage_id, stage, probability, won, source, expected_close_date, actual_close_date, closed_at, notes, tags, custom_fields, created_at, updated_at, lost_reason, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, 'Synthetic XRM MVP deal', $9, 'USD', $10, $11, $12, $13, 'sample', CURRENT_DATE + 30, CASE WHEN $14 THEN CURRENT_DATE ELSE NULL END, CASE WHEN $14 THEN NOW() ELSE NULL END, 'Synthetic fixture record', ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW(), $15, $16)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Nullable<SqlUuid>, _>(Some(contact_id))
    .bind::<Nullable<SqlUuid>, _>(Some(account_id))
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    // Current migrations make xrm_deals.lead_id a self-referencing deal
    // pointer.  The synthetic lead rows live in xrm_leads, so retaining that
    // UUID here violates the database contract.  The lead/deal relationship
    // remains visible through the fixture's titles and task payload.
    .bind::<Nullable<SqlUuid>, _>(None::<Uuid>)
    .bind::<Text, _>(title)
    .bind::<diesel::sql_types::Double, _>(value)
    .bind::<Nullable<SqlUuid>, _>(Some(stage_id))
    .bind::<Text, _>(stage)
    .bind::<Integer, _>(probability)
    .bind::<Nullable<diesel::sql_types::Bool>, _>(won)
    .bind::<diesel::sql_types::Bool, _>(closed)
    .bind::<Nullable<Text>, _>(lost_reason)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm deal {title}: {e}"))?;
    Ok(id)
}

fn ensure_xrm_activity(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    contact_id: Option<Uuid>,
    lead_id: Option<Uuid>,
    account_id: Option<Uuid>,
    activity_type: &str,
    subject: &str,
    description: &str,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO xrm_activities (id, org_id, bot_id, contact_id, lead_id, account_id, activity_type, subject, description, due_date, owner_id, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW() + INTERVAL '1 day', $10, NOW(), $11)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(xrm_fixture_id(s, key))
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Nullable<SqlUuid>, _>(contact_id)
    .bind::<Nullable<SqlUuid>, _>(lead_id)
    .bind::<Nullable<SqlUuid>, _>(account_id)
    .bind::<Text, _>(activity_type)
    .bind::<Text, _>(subject)
    .bind::<Text, _>(description)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm activity {key}: {e}"))?;
    Ok(())
}

fn ensure_xrm_note(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    account_id: Option<Uuid>,
    lead_id: Option<Uuid>,
    content: &str,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO xrm_notes (id, org_id, lead_id, account_id, content, author_id, created_at, updated_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW(), $7)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(xrm_fixture_id(s, key))
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<Nullable<SqlUuid>, _>(lead_id)
    .bind::<Nullable<SqlUuid>, _>(account_id)
    .bind::<Text, _>(content)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|e| format!("xrm note {key}: {e}"))?;
    Ok(())
}

fn ensure_xrm_task(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key: &str,
    deal_id: Uuid,
    lead_id: Uuid,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO xrm_tasks (id, org_id, branch_id, task_key, task_type, title, lane, priority, status, owner_id, payload, evidence, due_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, 'human_review', 'Review the sample expansion', 'sales', 10, 'open', $5, jsonb_build_object('deal_id', $6::text, 'lead_id', $7::text), '{\"synthetic\":true}'::jsonb, NOW() + INTERVAL '2 days', NOW(), NOW())
         ON CONFLICT (org_id, branch_id, task_key) DO NOTHING",
    )
    .bind::<SqlUuid, _>(xrm_fixture_id(s, key))
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(key)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(lead_id)
    .execute(conn)
    .map_err(|e| format!("xrm task {key}: {e}"))?;
    Ok(())
}

fn ensure_xrm_attachment(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    deal_id: Uuid,
) -> Result<(), String> {
    let name = "sample-proposal.pdf";
    let object_key = format!("xrm/{deal_id}/sample-proposal.pdf");
    sql_query(
        "INSERT INTO xrm_attachments (id, opportunity_id, branch_id, name, bucket, object_key, mime, size, uploaded_by, created_at)
         VALUES ($1, $2, $3, $4, '', $5, 'application/pdf', 2048, $6, NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(xrm_fixture_id(s, "attachment-proposal"))
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(&object_key)
    .bind::<Text, _>(&s.user_str)
    .execute(conn)
    .map_err(|e| format!("xrm attachment: {e}"))?;
    Ok(())
}
pub(super) fn seed_tickets(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;
    let user = s.user_id;

    for (cat, color, icon) in [
        ("Incident", "#ef4444", "alert"),
        ("Request", "#22c55e", "hand"),
    ] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM ticket_categories WHERE org_id::text = $1 AND name = $2",
            &[&s.org_str, cat],
        )?;
        if n == 0 {
            sql_query("INSERT INTO ticket_categories (id, org_id, bot_id, name, description, color, icon, sort_order, is_active, created_at, branch_id)
                       VALUES ($1, $2, $3, $4, $4 || ' category', $5, $6, 1, true, NOW(), $7)")
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(cat)
                .bind::<Text, _>(color)
                .bind::<Text, _>(icon)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    let tickets: &[(&str, &str, &str, &str, &str, &str)] = &[
        (
            "TK-1001",
            "Cannot access dashboard",
            "Dashboard returns 502 after login",
            "open",
            "high",
            "alice@sample.com",
        ),
        (
            "TK-1002",
            "New hire onboarding",
            "Please provision access for new hire",
            "in_progress",
            "medium",
            "bruno@sample.com",
        ),
        (
            "TK-1003",
            "Export report missing columns",
            "Monthly export is missing created_at",
            "resolved",
            "low",
            "carla@sample.com",
        ),
    ];
    for (num, subject, desc, status, priority, requester) in tickets {
        let n = count(conn, "SELECT count(*) AS n FROM support_tickets WHERE org_id::text = $1 AND ticket_number = $2", &[&s.org_str, num])?;
        if n == 0 {
            sql_query(
                "INSERT INTO support_tickets (id, org_id, bot_id, ticket_number, subject, description, status, priority, category, source, requester_id, requester_email, requester_name, assignee_id, tags, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'Incident', 'web', $9, $10, 'Sample User', $9, ARRAY['sample'], NOW(), NOW(), $11)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(num)
                .bind::<Text, _>(subject)
                .bind::<Text, _>(desc)
                .bind::<Text, _>(status)
                .bind::<Text, _>(priority)
                .bind::<Nullable<SqlUuid>, _>(Some(user))
                .bind::<Text, _>(requester)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub(super) fn seed_billing(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;

    let products: &[(&str, &str, &str, f64, &str)] = &[
        (
            "vps-small",
            "VPS Small",
            "4 vCPU / 8 GB RAM / 100 GB NVMe",
            9.99,
            "infrastructure",
        ),
        (
            "gpu-basic",
            "GPU Basic",
            "RTX 3060 12 GB VRAM",
            39.99,
            "infrastructure",
        ),
        (
            "domain-com",
            "Domain .com",
            "Annual .com domain",
            21.99,
            "communication",
        ),
        (
            "print-pla-100g",
            "PLA Filament 1kg",
            "PLA filament 1.75mm black",
            19.99,
            "print3d",
        ),
    ];
    for (sku, name, desc, price, category) in products {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM products WHERE org_id::text = $1 AND sku = $2",
            &[&s.org_str, sku],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO products (id, org_id, bot_id, sku, name, description, category, product_type, price, cost, currency, tax_rate, unit, stock_quantity, low_stock_threshold, is_active, attributes, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 'service', $8, $8 * 0.4, 'USD', 0, 'unit', -1, 0, true, '{}'::jsonb, NOW(), NOW(), $9)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(sku)
                .bind::<Text, _>(name)
                .bind::<Text, _>(desc)
                .bind::<Text, _>(category)
                .bind::<diesel::sql_types::Double, _>(price)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    let n = count(conn, "SELECT count(*) AS n FROM billing_invoices WHERE org_id::text = $1 AND invoice_number = 'INV-2026-0001'", &[&s.branch_str])?;
    if n == 0 {
        sql_query(
            "INSERT INTO billing_invoices (id, org_id, bot_id, invoice_number, customer_id, customer_name, customer_email, status, issue_date, due_date, subtotal, tax_rate, tax_amount, total, amount_paid, amount_due, currency, notes, created_at, updated_at, branch_id)
             VALUES ($1, $2, $3, 'INV-2026-0001', NULL, 'Sample1 Company', 'billing@sample1.example.com', 'paid', '2026-07-01', '2026-07-31', 2500, 0, 0, 2500, 2500, 0, 'USD', 'Sample paid invoice', NOW(), NOW(), $2)",
        )
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(branch)
            .bind::<SqlUuid, _>(bot)
            .execute(conn)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub(super) fn seed_tasks(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let branch = s.branch_id;
    let user = s.user_id;

    let tasks: &[(&str, &str, &str)] = &[
        (
            "Design onboarding flow",
            "UX flow for new user onboarding",
            "in_progress",
        ),
        (
            "Fix login token refresh",
            "Token refresh loop after idle",
            "todo",
        ),
    ];
    for (title, desc, status) in tasks {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM tasks WHERE branch_id::text = $1 AND title = $2",
            &[&s.branch_str, title],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO tasks (id, title, description, status, priority, assignee_id, reporter_id, due_date, tags, estimated_hours, actual_hours, progress, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, 'high', $5, $5, '2026-08-20', ARRAY['demo'], 12, 6, 50, NOW(), NOW(), $6)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<Text, _>(title)
                .bind::<Text, _>(desc)
                .bind::<Text, _>(status)
                .bind::<Nullable<SqlUuid>, _>(Some(user))
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
