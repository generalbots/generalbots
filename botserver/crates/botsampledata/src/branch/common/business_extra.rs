use super::*;

pub(super) fn seed_kyc(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let profile_id = row_id(branch, "kyc", "profile");
    sql_query(
        "INSERT INTO identity_profiles \
         (id, bot_id, branch_id, person_id, legal_name, tax_id, nationality, email, risk_score, \
          kyc_status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Profile', '000.000.000-00', 'BR', \
                 'sample.kyc@example.com', 10, 'pending', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(profile_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("kyc profile: {error}"))?;
    record(conn, run, branch, "kyc", "identity_profiles", profile_id)?;

    let workflow_id = row_id(branch, "kyc", "workflow");
    sql_query(
        "INSERT INTO identity_kyc_workflows \
         (id, bot_id, branch_id, profile_id, workflow_name, current_step, steps_completed, \
          total_steps, status, started_at) \
         VALUES ($1, $2, $3, $4, 'Sample Onboarding', 'document_upload', '[]'::jsonb, 3, \
                 'in_progress', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(workflow_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(profile_id)
    .execute(conn)
    .map_err(|error| format!("kyc workflow: {error}"))?;
    record(
        conn,
        run,
        branch,
        "kyc",
        "identity_kyc_workflows",
        workflow_id,
    )?;

    let decision_id = row_id(branch, "kyc", "decision");
    sql_query(
        "INSERT INTO identity_kyc_decisions \
         (id, case_id, branch_id, actor, from_status, to_status, reason, risk_score, decided_at) \
         VALUES ($1, $2, $3, 'sample', 'pending', 'in_review', 'Sample review', 10, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(decision_id)
    .bind::<SqlUuid, _>(workflow_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("kyc decision: {error}"))?;
    record(
        conn,
        run,
        branch,
        "kyc",
        "identity_kyc_decisions",
        decision_id,
    )?;
    Ok(3)
}

pub(super) fn seed_fraud(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let rule_id = row_id(branch, "fraud", "rule");
    sql_query(
        "INSERT INTO fraud_rules \
         (id, bot_id, branch_id, name, description, rule_type, condition_json, action, severity, \
          is_active, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample velocity rule', 'Sample fraud rule', 'threshold', \
                 '{\"threshold\":10}'::jsonb, 'flag', 'medium', true, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(rule_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("fraud rule: {error}"))?;
    record(conn, run, branch, "fraud", "fraud_rules", rule_id)?;

    let event_id = row_id(branch, "fraud", "event");
    sql_query(
        "INSERT INTO fraud_events \
         (id, bot_id, branch_id, event_type, entity_type, entity_id, risk_score, risk_level, \
          triggered_rules, action_taken, details, created_at) \
         VALUES ($1, $2, $3, 'sample_review', 'transaction', $4, 82, 'high', '[]'::jsonb, \
                 'flag', '{}'::jsonb, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(event_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(row_id(branch, "fraud", "entity"))
    .execute(conn)
    .map_err(|error| format!("fraud event: {error}"))?;
    record(conn, run, branch, "fraud", "fraud_events", event_id)?;
    Ok(2)
}

pub(super) fn seed_retail(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let store_id = row_id(branch, "retail", "branch");
    sql_query(
        "INSERT INTO retail_branches \
         (id, branch_id, code, name, address, manager, stock_value, status, pricing_rules, \
          created_at) \
         VALUES ($1, $2, 'SAMPLE-01', 'Sample Retail Store', 'Sample Street 1', 'Sample Manager', \
                 1000.00, 'active', '[]'::jsonb, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(store_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("retail branch: {error}"))?;
    record(conn, run, branch, "retail", "retail_branches", store_id)?;

    let promo_id = row_id(branch, "retail", "promotion");
    sql_query(
        "INSERT INTO retail_promotions \
         (id, branch_id, name, type, discount, valid_from, valid_to, status, created_at) \
         VALUES ($1, $2, 'Sample Promotion', 'percent', '10', CURRENT_DATE, CURRENT_DATE + 30, \
                 'active', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(promo_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("retail promotion: {error}"))?;
    record(
        conn,
        run,
        branch,
        "retail",
        "retail_promotions",
        promo_id,
    )?;

    // The branch pack owns the complete Retail read model as well as the
    // branch/promotion header rows.  Keep these IDs branch-derived so the
    // disposable UAT workspace never receives the fixed demo-tenant fixture.
    let mall_id = row_id(branch, "retail", "branch-mall");
    sql_query(
        "INSERT INTO retail_branches \
         (id, branch_id, code, name, address, manager, stock_value, status, pricing_rules, created_at) \
         VALUES ($1, $2, 'SAMPLE-02', 'Sample Mall Store', 'Sample Avenue 2', 'Sample Manager', \
                 720.00, 'active', '[]'::jsonb, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(mall_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("retail mall branch: {error}"))?;
    record(conn, run, branch, "retail", "retail_branches", mall_id)?;

    let supplier_id = row_id(branch, "retail", "supplier");
    sql_query(
        "INSERT INTO retail_suppliers \
         (id, branch_id, cnpj, name, contact, email, lead_time_days, rating, created_at) \
         VALUES ($1, $2, '00000000000191', 'Sample Supplier', 'Sample Contact', \
                 'supplier@sample.invalid', 5, 4.50, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(supplier_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("retail supplier: {error}"))?;
    record(conn, run, branch, "retail", "retail_suppliers", supplier_id)?;

    let stock_rows = [
        ("stock-tshirt-downtown", store_id, "SKU-TSHIRT", "Sample T-Shirt", "apparel", 40_i64, 5_i64, 10_i64, "49.90"),
        ("stock-mug-downtown", store_id, "SKU-MUG", "Sample Ceramic Mug", "home", 3_i64, 0_i64, 5_i64, "24.90"),
        ("stock-tshirt-mall", mall_id, "SKU-TSHIRT", "Sample T-Shirt", "apparel", 22_i64, 2_i64, 8_i64, "49.90"),
        ("stock-mug-mall", mall_id, "SKU-MUG", "Sample Ceramic Mug", "home", 12_i64, 0_i64, 5_i64, "24.90"),
    ];
    for (key, store, sku, product, category, on_hand, reserved, min_stock, price) in stock_rows {
        let id = row_id(branch, "retail", key);
        sql_query(
            "INSERT INTO retail_product_stock \
             (id, branch_id, store_id, sku, product, category, price, on_hand, reserved, min_stock, active) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::numeric, $8, $9, $10, true) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(store)
        .bind::<Text, _>(sku)
        .bind::<Text, _>(product)
        .bind::<Text, _>(category)
        .bind::<Text, _>(price)
        .bind::<diesel::sql_types::BigInt, _>(on_hand)
        .bind::<diesel::sql_types::BigInt, _>(reserved)
        .bind::<diesel::sql_types::BigInt, _>(min_stock)
        .execute(conn)
        .map_err(|error| format!("retail stock {key}: {error}"))?;
        record(conn, run, branch, "retail", "retail_product_stock", id)?;
    }

    let price_rows = [
        ("price-tshirt-retail", store_id, "SKU-TSHIRT", "Sample T-Shirt", "Retail", "49.90", 1_i32),
        ("price-tshirt-wholesale", store_id, "SKU-TSHIRT", "Sample T-Shirt", "Wholesale", "42.00", 10_i32),
        ("price-mug-retail", mall_id, "SKU-MUG", "Sample Ceramic Mug", "Retail", "24.90", 1_i32),
    ];
    for (key, store, sku, product, tier, price, min_qty) in price_rows {
        let id = row_id(branch, "retail", key);
        sql_query(
            "INSERT INTO retail_product_prices \
             (id, branch_id, store_id, sku, product, tier, price, min_qty, currency, effective_from) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::numeric, $8, 'BRL', CURRENT_DATE - 30) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(store)
        .bind::<Text, _>(sku)
        .bind::<Text, _>(product)
        .bind::<Text, _>(tier)
        .bind::<Text, _>(price)
        .bind::<Integer, _>(min_qty)
        .execute(conn)
        .map_err(|error| format!("retail price {key}: {error}"))?;
        record(conn, run, branch, "retail", "retail_product_prices", id)?;
    }

    let movement_rows = [
        ("movement-inbound", "Inbound", 45_i64, "Purchase order received", "PO-SAMPLE-001"),
        ("movement-outbound", "Outbound", -5_i64, "Sample sale", "SALE-SAMPLE-001"),
    ];
    for (key, kind, delta, reason, reference) in movement_rows {
        let id = row_id(branch, "retail", key);
        sql_query(
            "INSERT INTO retail_stock_movements \
             (id, branch_id, store_id, sku, product, kind, delta, reason, reference, created_at) \
             VALUES ($1, $2, $3, 'SKU-TSHIRT', 'Sample T-Shirt', $4, $5, $6, $7, NOW() - INTERVAL '2 days') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(store_id)
        .bind::<Text, _>(kind)
        .bind::<diesel::sql_types::BigInt, _>(delta)
        .bind::<Text, _>(reason)
        .bind::<Text, _>(reference)
        .execute(conn)
        .map_err(|error| format!("retail movement {key}: {error}"))?;
        record(conn, run, branch, "retail", "retail_stock_movements", id)?;
    }

    let reorder_id = row_id(branch, "retail", "reorder-low-stock");
    sql_query(
        "INSERT INTO retail_reorders \
         (id, branch_id, store_id, supplier_id, sku, product, quantity, status) \
         VALUES ($1, $2, $3, $4, 'SKU-MUG', 'Sample Ceramic Mug', 24, 'planned') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(reorder_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(store_id)
    .bind::<diesel::sql_types::Nullable<SqlUuid>, _>(Some(supplier_id))
    .execute(conn)
    .map_err(|error| format!("retail reorder: {error}"))?;
    record(conn, run, branch, "retail", "retail_reorders", reorder_id)?;

    Ok(2 + 2 + stock_rows.len() + price_rows.len() + movement_rows.len() + 1)
}

pub(super) fn seed_integrations(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, "integrations", "disabled-connector");
    let vault_path = format!("sample://disabled/{}/connector", scope.branch_id);
    sql_query(
        "INSERT INTO integration_connections \
         (id, org_id, branch_id, bot_id, owner_user_id, provider_slug, display_name, auth_kind, \
          status, vault_path, granted_scopes, configuration, credential_version, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'sample', 'Sample disabled connector', 'none', 'disabled', \
                 $6, '[]'::jsonb, '{}'::jsonb, 1, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(&vault_path)
    .execute(conn)
    .map_err(|error| format!("integration connector: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "integrations",
        "integration_connections",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_research(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let project_id = row_id(branch, "research", "project");
    sql_query(
        "INSERT INTO research_projects \
         (id, org_id, bot_id, branch_id, name, description, status, owner_id, tags, settings, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Research Project', 'Sample research brief', 'active', \
                 $5, ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(project_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("research project: {error}"))?;
    record(
        conn,
        run,
        branch,
        "research",
        "research_projects",
        project_id,
    )?;

    insert_research_finding(
        conn,
        scope,
        run,
        "research",
        "finding",
        project_id,
        "Sample finding",
    )?;
    Ok(2)
}

fn insert_research_finding(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
    project_id: Uuid,
    title: &str,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, module, key);
    sql_query(
        "INSERT INTO research_findings \
         (id, project_id, title, content, finding_type, confidence_level, supporting_sources, \
          related_findings, status, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample research finding', 'insight', 'medium', '[]'::jsonb, \
                 '[]'::jsonb, 'draft', $4, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(project_id)
    .bind::<Text, _>(title)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("research finding {key}: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        module,
        "research_findings",
        id,
    )?;
    Ok(1)
}

pub(crate) fn seed_research_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    let project_id = row_id(scope.branch_id, "research", "project");
    insert_research_finding(
        conn,
        scope,
        run,
        module,
        key,
        project_id,
        "Overlay research finding",
    )
}
