use super::*;

/// Org slugs a Drive tenant may already own, in reuse order: the signup naming
/// (`{slug}`) first, then the legacy `drive_monitor` naming (`{slug}-org`).
/// Both must resolve to the SAME org/branch so a bucket → signup → workspace
/// does not produce a duplicated `cloud_workspaces` row (issue #779).
fn org_slug_candidates(tenant_slug: &str) -> [String; 2] {
    [tenant_slug.to_string(), format!("{tenant_slug}-org")]
}

pub(super) fn ensure_tenant_and_org(
    pool: &botcore::shared::utils::DbPool,
    tenant_slug: &str,
) -> Result<(Uuid, Uuid), String> {
    use diesel::sql_query;
    let mut conn = pool.get().map_err(|e| e.to_string())?;

    // Upsert tenant
    let tenant_id = Uuid::new_v4();
    sql_query(format!(
        "INSERT INTO tenants (id, name, slug, created_at) \
         VALUES ('{tid}', '{slug}', '{slug}', NOW()) \
         ON CONFLICT (slug) DO UPDATE SET name = '{slug}'",
        tid = tenant_id,
        slug = tenant_slug
    ))
    .execute(&mut conn)
    .map_err(|e| format!("Failed to upsert tenant '{}': {}", tenant_slug, e))?;

    // Get tenant_id
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct TenantId {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let tid: Uuid = diesel::sql_query("SELECT id FROM tenants WHERE slug = $1 LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(tenant_slug)
        .get_result::<TenantId>(&mut conn)
        .map_err(|e| format!("Failed to get tenant_id: {}", e))?
        .id;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        tenant_id: Option<Uuid>,
    }

    // Reuse an existing org matching this tenant: signup creates organizations
    // with slug = {name}, drive_monitor's legacy naming appends "-org". Both
    // must resolve to the SAME org/branch so a bucket -> signup -> workspace
    // does not produce a duplicated cloud_workspaces row (issue #779).
    let reuse_ids = org_slug_candidates(tenant_slug);
    let mut reusable: Option<OrgRow> = None;
    for slug in &reuse_ids {
        match diesel::sql_query(
            "SELECT org_id, tenant_id FROM organizations WHERE slug = $1 LIMIT 1",
        )
        .bind::<diesel::sql_types::Text, _>(slug.as_str())
        .get_result::<OrgRow>(&mut conn)
        {
            Ok(row) => {
                reusable = Some(row);
                break;
            }
            Err(_) => continue,
        }
    }

    let resolved_org_id: Uuid;
    let effective_tenant_id: Uuid = match reusable {
        // Reuse the org as-is, keeping ITS tenant so branch/workspace scopes
        // stay consistent with whatever created it (signup or default tenant).
        Some(OrgRow {
            org_id,
            tenant_id: Some(org_tenant),
        }) => {
            resolved_org_id = org_id;
            org_tenant
        }
        Some(OrgRow {
            org_id,
            tenant_id: None,
        }) => {
            resolved_org_id = org_id;
            tid
        }
        None => {
            // No existing org — create the legacy "{slug}-org" naming.
            let org_id = Uuid::new_v4();
            let org_slug = format!("{tenant_slug}-org");
            if let Err(e) = sql_query(format!(
                "INSERT INTO organizations (org_id, tenant_id, name, slug, created_at) \
                 VALUES ('{oid}', '{tid}', '{slug}', '{orgslug}', NOW()) \
                 ON CONFLICT (slug) DO NOTHING",
                oid = org_id,
                tid = tid,
                slug = tenant_slug,
                orgslug = org_slug
            ))
            .execute(&mut conn)
            {
                log::debug!("organization insert failed: {e}");
            }

            let row: OrgRow = diesel::sql_query(
                "SELECT org_id, tenant_id FROM organizations WHERE tenant_id = $1 AND slug = $2 LIMIT 1"
            )
            .bind::<diesel::sql_types::Uuid, _>(tid)
            .bind::<diesel::sql_types::Text, _>(format!("{}-org", tenant_slug))
            .get_result::<OrgRow>(&mut conn)
            .map_err(|e| format!("Failed to get org_id: {}", e))?;
            resolved_org_id = row.org_id;
            tid
        }
    };

    Ok((effective_tenant_id, resolved_org_id))
}
pub(super) fn ensure_branch_exists(
    pool: &botcore::shared::utils::DbPool,
    branch_slug: &str,
    org_id: Uuid,
    tenant_id: Uuid,
) -> Result<Uuid, String> {
    use diesel::sql_query;
    let mut conn = pool.get().map_err(|e| e.to_string())?;

    let branch_id = Uuid::new_v4();
    sql_query(format!(
        "INSERT INTO branches (id, org_id, tenant_id, slug, name, created_at) \
         VALUES ('{bid}', '{oid}', '{tid}', '{slug}', '{slug}', NOW()) \
         ON CONFLICT (org_id, slug) DO NOTHING",
        bid = branch_id,
        oid = org_id,
        tid = tenant_id,
        slug = branch_slug
    ))
    .execute(&mut conn)
    .map_err(|e| format!("Failed to upsert branch '{}': {}", branch_slug, e))?;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BranchId {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let resolved_bid: Uuid =
        diesel::sql_query("SELECT id FROM branches WHERE org_id = $1 AND slug = $2 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Text, _>(branch_slug)
            .get_result::<BranchId>(&mut conn)
            .map_err(|e| format!("Failed to get branch_id: {}", e))?
            .id;

    Ok(resolved_bid)
}
pub(super) fn create_bot_from_drive(
    _state: &Arc<botcore::shared::state::AppState>,
    pool: &botcore::shared::utils::DbPool,
    bot_name: &str,
    org_info: Option<(Uuid, Uuid, String)>, // (tenant_id, org_id, branch_slug)
    is_default: Option<bool>,
) -> Result<(), String> {
    use diesel::sql_query;
    use diesel::OptionalExtension;

    let mut conn = pool.get().map_err(|e| e.to_string())?;

    let (tenant_id, org_id, branch_slug) = match org_info {
        Some((tid, oid, bs)) => (tid, oid, bs),
        None => {
            // Legacy mode: resolve actual default tenant/org from database
            #[derive(diesel::QueryableByName)]
            #[diesel(check_for_backend(diesel::pg::Pg))]
            struct OrgId {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                org_id: Uuid,
            }

            #[derive(diesel::QueryableByName)]
            #[diesel(check_for_backend(diesel::pg::Pg))]
            struct TenantId {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                id: Uuid,
            }

            let actual_tenant_id: Uuid =
                diesel::sql_query("SELECT id FROM tenants WHERE slug = 'default' LIMIT 1")
                    .get_result::<TenantId>(&mut conn)
                    .map(|r| r.id)
                    .unwrap_or(DEFAULT_TENANT_ID);

            let actual_org_id: Uuid = diesel::sql_query(
                "SELECT org_id FROM organizations WHERE slug = 'default' LIMIT 1",
            )
            .get_result::<OrgId>(&mut conn)
            .map(|r| r.org_id)
            .unwrap_or(DEFAULT_ORG_ID);

            let bs = bot_name.to_string();
            (actual_tenant_id, actual_org_id, bs)
        }
    };

    let branch_id = ensure_branch_exists(pool, &branch_slug, org_id, tenant_id)?;
    let bot_id = Uuid::new_v4();
    let is_default = is_default.unwrap_or(true);

    // Drive bucket names keep their original case, so a bot already recorded
    // from Drive can hold a mixed-case slug (`PragmatismoGB`). The INSERT below
    // only dedups on an exact `slug` match, so without this lookup a bucket
    // scanned after a side rewrote the slug's case would insert a *second* bot
    // instead of updating the existing row. Resolve case-insensitively first and
    // update that row in place, preserving its id and `database_name`.
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct ExistingBotId {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }

    let existing: Option<Uuid> = sql_query(
        "SELECT id FROM bots \
         WHERE (lower(slug) = lower($1) OR lower(name) = lower($1)) \
           AND org_id = $2 AND branch_id = $3 \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(bot_name)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<ExistingBotId>(&mut conn)
    .optional()
    .map_err(|error| format!("Failed to find bot '{bot_name}': {error}"))?
    .map(|r| r.id);

    if let Some(existing_id) = existing {
        #[cfg(feature = "billing")]
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct ActiveBot {
            #[diesel(sql_type = diesel::sql_types::Bool)]
            is_active: bool,
        }

        #[cfg(feature = "billing")]
        {
            use diesel::Connection;
            conn.transaction::<(), botbilling::entitlements::EntitlementError, _>(|tx| {
                botbilling::entitlements::lock_org_entitlement_tx(
                    tx,
                    org_id,
                    botbilling::entitlements::EntitlementResource::Bots,
                )?;
                let active = sql_query(
                    "SELECT COALESCE(is_active, true) AS is_active FROM bots \
                     WHERE id = $1 AND org_id = $2 AND branch_id = $3 FOR UPDATE",
                )
                .bind::<diesel::sql_types::Uuid, _>(existing_id)
                .bind::<diesel::sql_types::Uuid, _>(org_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .get_result::<ActiveBot>(tx)
                .map_err(botbilling::entitlements::EntitlementError::from)?
                .is_active;
                if !active {
                    botbilling::entitlements::assert_org_entitlement_tx(
                        tx,
                        org_id,
                        Some(branch_id),
                        botbilling::entitlements::EntitlementResource::Bots,
                    )?;
                }
                sql_query(
                    "UPDATE bots SET is_active = true, is_default_for_branch = $4, updated_at = NOW() \
                     WHERE id = $1 AND org_id = $2 AND branch_id = $3",
                )
                .bind::<diesel::sql_types::Uuid, _>(existing_id)
                .bind::<diesel::sql_types::Uuid, _>(org_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Bool, _>(is_default)
                .execute(tx)
                .map_err(botbilling::entitlements::EntitlementError::from)?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
        }
        #[cfg(not(feature = "billing"))]
        {
            use diesel::Connection;
            conn.transaction::<(), diesel::result::Error, _>(|tx| {
                sql_query(
                    "UPDATE bots SET is_active = true, is_default_for_branch = $4, updated_at = NOW() \
                     WHERE id = $1 AND org_id = $2 AND branch_id = $3",
                )
                .bind::<diesel::sql_types::Uuid, _>(existing_id)
                .bind::<diesel::sql_types::Uuid, _>(org_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Bool, _>(is_default)
                .execute(tx)?;
                Ok(())
            })
            .map_err(|error| format!("Failed to update existing bot '{bot_name}': {error}"))?;
        }
        info!("create_bot_from_drive: adopted existing bot {existing_id} for '{bot_name}'");
        return Ok(());
    }

    let insert_or_update = |tx: &mut diesel::PgConnection| -> Result<(), diesel::result::Error> {
        let inserted = sql_query(
            "INSERT INTO bots (id, name, slug, org_id, branch_id, is_default_for_branch, \
                              is_active, created_at, updated_at, llm_provider, llm_config, \
                              context_provider, context_config, is_public) \
             VALUES ($1, $2, $2, $3, $4, $5, \
                     true, NOW(), NOW(), 'kilo', '{}'::jsonb, 'openai', '{}'::jsonb, false) \
             ON CONFLICT (slug) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Text, _>(bot_name)
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Bool, _>(is_default)
        .execute(tx)?;

        if inserted == 0 {
            let updated = sql_query(
                "UPDATE bots SET is_active = true, is_default_for_branch = $4, updated_at = NOW() \
                 WHERE slug = $1 AND org_id = $2 AND branch_id = $3",
            )
            .bind::<diesel::sql_types::Text, _>(bot_name)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Bool, _>(is_default)
            .execute(tx)?;
            if updated == 0 {
                return Err(diesel::result::Error::NotFound);
            }
        }
        Ok(())
    };

    #[cfg(feature = "billing")]
    {
        use diesel::Connection;
        conn.transaction::<(), botbilling::entitlements::EntitlementError, _>(|tx| {
            botbilling::entitlements::assert_org_entitlement_tx(
                tx,
                org_id,
                Some(branch_id),
                botbilling::entitlements::EntitlementResource::Bots,
            )?;
            insert_or_update(tx).map_err(botbilling::entitlements::EntitlementError::from)
        })
        .map_err(|error| error.to_string())?;
    }
    #[cfg(not(feature = "billing"))]
    {
        use diesel::Connection;
        conn.transaction::<(), diesel::result::Error, _>(|tx| insert_or_update(tx))
            .map_err(|error| format!("Failed to insert bot '{}': {}", bot_name, error))?;
    }

    let db_name = format!("bot_{}", bot_name.replace('-', "_"));
    if let Err(e) = sql_query(format!(
        "DO $$ BEGIN IF NOT EXISTS (SELECT FROM pg_database WHERE datname = '{db}') THEN EXECUTE 'CREATE DATABASE {db}'; END IF; END $$;",
        db = db_name
    ))
    .execute(&mut conn)
    {
        log::debug!("project database creation failed: {e}");
    }

    info!(
        "Bot '{}' created (org: {}, branch: {})",
        bot_name, org_id, branch_id
    );
    Ok(())
}
pub(crate) async fn start_drive_compiler(app_state: Arc<AppState>) {
    use crate::drive::drive_compiler::DriveCompiler;
    let compiler = DriveCompiler::new(app_state.clone());
    if let Err(e) = compiler.start_compiling().await {
        error!("Failed to start DriveCompiler: {}", e);
    } else {
        trace!("DriveCompiler started - compiling .bas files from drive_files");
    }
}

#[cfg(test)]
#[path = "ensure_tenant_and_org_tests.rs"]
mod tests;
