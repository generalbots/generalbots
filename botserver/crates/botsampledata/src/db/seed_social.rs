use super::*;

fn is_kb_document_type(file_type: &str) -> bool {
    matches!(file_type.trim().to_ascii_lowercase().as_str(), "kb" | "gbkb")
}

fn with_seeded_drive_file_entitlement(
    conn: &mut diesel::PgConnection,
    scopes: &Scopes,
    file_type: &str,
    body: impl FnOnce(&mut diesel::PgConnection) -> Result<(), String>,
) -> Result<(), String> {
    if !is_kb_document_type(file_type) {
        return body(conn);
    }
    botbilling::entitlements::with_org_entitlement(
        conn,
        scopes.org_id,
        Some(scopes.branch_id),
        botbilling::entitlements::EntitlementResource::KbDocuments,
        |tx| {
            body(tx).map_err(botbilling::entitlements::EntitlementError::Database)
        },
    )
    .map_err(|error| error.to_string())
}

pub(super) fn seed_social(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;
    let user = s.user_id;

    let community_scope_count = count(
        conn,
        "SELECT count(*) AS n FROM social_communities WHERE org_id::text = $1 AND bot_id::text = $2 AND branch_id::text = $3 AND owner_id::text = $4 AND slug = 'company-announcements'",
        &[&s.org_str, &s.bot_str, &s.branch_str, &s.user_str],
    )?;
    let community_id = if community_scope_count == 0 {
        sql_query(
            "INSERT INTO social_communities (id, org_id, bot_id, name, slug, description, visibility, join_policy, owner_id, member_count, post_count, is_official, is_featured, settings, created_at, updated_at, branch_id)
             VALUES ($1, $2, $3, 'Company Announcements', 'company-announcements', 'Internal announcements', 'public', 'open', $4, 3, 2, true, false, '{}', NOW(), NOW(), $5) RETURNING id",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(bot)
        .bind::<SqlUuid, _>(user)
        .bind::<SqlUuid, _>(branch)
        .get_result::<UuidRowNamed>(conn)
        .map(|r| r.id)
        .map_err(|e| e.to_string())?
    } else {
        sql_query("SELECT id FROM social_communities WHERE org_id = $1 AND bot_id = $2 AND branch_id = $3 AND owner_id = $4 AND slug = 'company-announcements' LIMIT 1")
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(bot)
            .bind::<SqlUuid, _>(branch)
            .bind::<SqlUuid, _>(user)
            .get_result::<UuidRowNamed>(conn)
            .map(|r| r.id)
            .map_err(|e| e.to_string())?
    };

    for content in [
        "Welcome to the new platform! 🎉",
        "v1.0 is shipping this quarter",
    ] {
        let community_id_str = community_id.to_string();
        let n = count(
            conn,
            "SELECT count(*) AS n FROM social_posts WHERE org_id::text = $1 AND bot_id::text = $2 AND branch_id::text = $3 AND author_id::text = $4 AND community_id::text = $5 AND content = $6",
            &[&s.org_str, &s.bot_str, &s.branch_str, &s.user_str, &community_id_str, content],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO social_posts (id, org_id, bot_id, author_id, community_id, content, content_type, hashtags, visibility, comment_count, reaction_counts, created_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, 'text', ARRAY['demo'], 'public', 1, '{\"like\":1}', NOW(), $7)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<SqlUuid, _>(user)
                .bind::<Nullable<SqlUuid>, _>(Some(community_id))
                .bind::<Text, _>(content)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn seed_marketing(
    conn: &mut diesel::PgConnection,
    scopes: &Scopes,
) -> Result<(), String> {
    let branch = scopes.branch_id;
    let branch_str = &scopes.branch_str;

    let campaigns: &[(&str, &str)] = &[
        ("Q3 Launch Campaign", "email"),
        ("WhatsApp Promo", "whatsapp"),
    ];
    for (name, ctype) in campaigns {
        let n = count(conn, "SELECT count(*) AS n FROM marketing_campaigns WHERE branch_id::text = $1 AND name = $2", &[branch_str, name])?;
        if n == 0 {
            sql_query(
                "INSERT INTO marketing_campaigns (id, branch_id, name, campaign_type, status, starts_at, ends_at, budget, metrics, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, 'draft', NOW(), NOW() + INTERVAL '14 days', 500, '{}', NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(branch)
                .bind::<Text, _>(name)
                .bind::<Text, _>(ctype)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    // #2016 — channel message templates. `marketing_templates` had read/write
    // code but no seeding, so the Templates app opened empty on a fresh
    // install. One row per channel the UI filters by (email, WhatsApp, social,
    // bot, notification); guarded on (branch_id, name) so re-running is safe.
    let templates: &[(&str, &str, Option<&str>, &str)] = &[
        (
            "Welcome email",
            "email",
            Some("Welcome, {{first_name}}"),
            "Hi {{first_name}},\n\nThanks for signing up to {{company}}. Your account is ready — reply to this message if you need anything.\n\nThe {{company}} team",
        ),
        (
            "Follow-up (no reply)",
            "email",
            Some("Still interested, {{first_name}}?"),
            "Hi {{first_name}},\n\nI wanted to follow up on my previous message. Would a 15-minute call this week work for you?\n\nBest,\n{{sender_name}}",
        ),
        (
            "WhatsApp greeting",
            "whatsapp",
            None,
            "Hello {{first_name}}! Here at {{company}} — how can we help you today?",
        ),
        (
            "Order confirmation",
            "email",
            Some("Your order {{order_id}} is confirmed"),
            "Hi {{first_name}},\n\nOrder {{order_id}} is confirmed. Total: {{order_total}}. We will let you know as soon as it ships.\n\nThanks,\n{{company}}",
        ),
        (
            "Launch announcement",
            "social",
            None,
            "We just shipped {{product}} — here is what changed and how to try it. #{{hashtag}}",
        ),
        (
            "Bot handoff notice",
            "bot",
            None,
            "I'm handing this conversation to a human teammate, {{first_name}}. They will pick it up shortly.",
        ),
        (
            "Appointment reminder",
            "notification",
            None,
            "Reminder: your appointment with {{company}} is on {{appointment_date}} at {{appointment_time}}.",
        ),
    ];

    for (name, channel, subject, body) in templates {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM marketing_templates WHERE branch_id::text = $1 AND name = $2",
            &[branch_str, name],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO marketing_templates (id, org_id, bot_id, branch_id, name, channel, subject, body, approved, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true, NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(scopes.org_id)
                .bind::<SqlUuid, _>(scopes.bot_id)
                .bind::<SqlUuid, _>(branch)
                .bind::<Text, _>(*name)
                .bind::<Text, _>(*channel)
                .bind::<Nullable<Text>, _>(*subject)
                .bind::<Text, _>(*body)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

pub(super) fn seed_m365(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let bot = s.bot_id;
    let org = s.org_id;

    for (site, list, title) in [
        ("site-engineering", "list-docs", "Engineering Docs"),
        ("site-marketing", "list-assets", "Marketing Assets"),
    ] {
        let n = count(conn, "SELECT count(*) AS n FROM m365_sharepoint_items WHERE site_id = $1 AND list_id::text = $2", &[site, list])?;
        if n == 0 {
            sql_query(
                "INSERT INTO m365_sharepoint_items (id, bot_id, organization_id, site_id, list_id, item_id, title, fields, author, modified_at, synced_at)
                 VALUES ($1, $2, $3, $4, $5, 'item-1', $6, '{\"doc_count\": 10}', 'Sample User', NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(bot)
                .bind::<SqlUuid, _>(org)
                .bind::<Text, _>(site)
                .bind::<Text, _>(list)
                .bind::<Text, _>(title)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn seed_drive(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let branch = s.branch_id;
    let user = s.user_id;

    for (path, ftype, name, mime) in [
        (
            "/reports/q3-summary.pdf",
            "pdf",
            "q3-summary.pdf",
            "application/pdf",
        ),
        ("/exports/customers.csv", "csv", "customers.csv", "text/csv"),
    ] {
        let n = count(conn, "SELECT count(*) AS n FROM drive_files WHERE branch_id::text = $1 AND user_id::text = $2 AND file_path = $3", &[&s.branch_str, &s.user_str, path])?;
        if n == 0 {
            with_seeded_drive_file_entitlement(conn, s, ftype, |tx| {
                sql_query(
                    "INSERT INTO drive_files (id, file_path, file_type, last_modified, file_size, indexed, user_id, scope, branch_id, path, name, mime_type, created_at, updated_at)
                     VALUES ($1, $2, $3, NOW(), 245760, true, $4, 'user', $5, $6, $7, $8, NOW(), NOW())",
                )
                    .bind::<SqlUuid, _>(Uuid::new_v4())
                    .bind::<Text, _>(path)
                    .bind::<Text, _>(ftype)
                    .bind::<SqlUuid, _>(user)
                    .bind::<SqlUuid, _>(branch)
                    .bind::<Text, _>(path.rsplit('/').next().map(|p| format!("/{}", p)).unwrap_or_else(String::new))
                    .bind::<Text, _>(name)
                    .bind::<Text, _>(mime)
                    .execute(tx)
                    .map_err(|e| e.to_string())?;
                Ok(())
            })?;
        }
    }

    Ok(())
}

// Keep Photos independent of the reports and exports fixtures. A failure in
// either domain must not leave the sample user's gallery without metadata.
pub(super) fn seed_photos(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    for photo in crate::photos::PHOTO_FIXTURES {
        sql_query(
            "INSERT INTO drive_files (id, file_path, file_type, last_modified, file_size, indexed,
                                     user_id, scope, branch_id, path, name, mime_type, created_at, updated_at)
             VALUES ($1, $2, 'png', NOW(), $3, true, $4, 'user', $5, $2, $6, $7, NOW(), NOW())
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(crate::photos::row_id(s.branch_id, photo.key))
        .bind::<Text, _>(photo.path)
        .bind::<diesel::sql_types::BigInt, _>(photo.bytes.len() as i64)
        .bind::<SqlUuid, _>(s.user_id)
        .bind::<SqlUuid, _>(s.branch_id)
        .bind::<Text, _>(photo.name)
        .bind::<Text, _>(photo.mime)
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Seeds fiscal test data for issues #722/#723/#724:
///   * `billing_tax_rates` rows (existing fiscal model) so the tax engine
///     resolves branch-scoped rates instead of defaults;
///   * `bot_configuration` overrides (`tax-*` keys) so the per-bot config
///     path of the tax engine is exercisable;
///   * `drive_files` index rows mirroring the invoice/finance objects that
///     `drive::seed_drive_objects` writes to OtterIO.
pub(super) fn seed_fiscal(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let branch = s.branch_id;
    let bot = s.bot_id;

    let rates: &[(&str, f64, &str)] = &[
        ("IRPJ", 4.80, "IRPJ over presumed profit (32% x 15%)"),
        ("CSLL", 2.88, "CSLL over presumed profit (32% x 9%)"),
        ("PIS/COFINS", 3.65, "PIS/COFINS cumulativo"),
        ("ISS", 5.00, "ISS sobre servicos"),
    ];
    for (name, rate, description) in rates {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM billing_tax_rates WHERE branch_id::text = $1 AND name = $2",
            &[&s.branch_str, name],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO billing_tax_rates (id, org_id, branch_id, bot_id, name, rate, description, region, is_default, is_active, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 'BR', true, true, NOW())",
            )
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(branch)
            .bind::<SqlUuid, _>(bot)
            .bind::<Text, _>(name)
            .bind::<diesel::sql_types::Double, _>(rate)
            .bind::<Text, _>(description)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }

    for (key, value) in [
        ("tax-irpj", "4.80"),
        ("tax-csll", "2.88"),
        ("tax-pis-cofins", "3.65"),
        ("tax-iss", "5.00"),
    ] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM bot_configuration WHERE bot_id::text = $1 AND config_key = $2",
            &[&s.bot_str, key],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO bot_configuration (id, bot_id, branch_id, config_key, config_value, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, NOW(), NOW())",
            )
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(bot)
            .bind::<SqlUuid, _>(branch)
            .bind::<Text, _>(key)
            .bind::<Text, _>(value)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }

    // Sample service in the registry so the service-tax flow (issue #722)
    // can run live: fixed-price consulting at R$ 10,000.00. tax_rate = 0
    // means the composite rates come from billing_tax_rates (16.33% total).
    // Seeded in the sample scope (dedicated demo tenant).
    {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM services WHERE branch_id::text = $1 AND name = $2",
            &[&s.branch_str, "IT Consulting"],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO services (id, org_id, bot_id, branch_id, name, description, category, service_type, fixed_price, hourly_rate, currency, duration_minutes, is_active, tax_rate, attributes, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, 'IT Consulting', 'Consulting and software development services', 'Services', 'fixed', 10000.00, NULL, 'BRL', 60, true, 0, '{}'::jsonb, NOW(), NOW())",
            )
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(bot)
            .bind::<SqlUuid, _>(branch)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }

    let now = chrono::Utc::now();
    let current_month = now.format("%Y-%m").to_string();
    let prev_month = now
        .checked_sub_months(chrono::Months::new(1))
        .map(|d| d.format("%Y-%m").to_string())
        .unwrap_or_else(|| "2026-07".to_string());
    let invoice_name = format!("telefonia-{current_month}.pdf");
    let finance_name = format!("fluxo-caixa-{current_month}.csv");
    let prev_finance_name = format!("fluxo-caixa-{prev_month}.csv");

    for (path, ftype, name, mime) in [
        (
            format!("/faturas/{invoice_name}"),
            "pdf",
            invoice_name.as_str(),
            "application/pdf",
        ),
        (
            format!("/financeiro/{finance_name}"),
            "csv",
            finance_name.as_str(),
            "text/csv",
        ),
        (
            format!("/financeiro/{prev_finance_name}"),
            "csv",
            prev_finance_name.as_str(),
            "text/csv",
        ),
    ] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM drive_files WHERE branch_id::text = $1 AND file_path = $2",
            &[&s.branch_str, path.as_str()],
        )?;
        if n == 0 {
            with_seeded_drive_file_entitlement(conn, s, ftype, |tx| {
                sql_query(
                    "INSERT INTO drive_files (id, file_path, file_type, last_modified, file_size, indexed, user_id, scope, branch_id, path, name, mime_type, created_at, updated_at)
                     VALUES ($1, $2, $3, NOW(), 245760, true, $4, 'user', $5, $6, $7, $8, NOW(), NOW())",
                )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<Text, _>(path.clone())
                .bind::<Text, _>(ftype)
                .bind::<SqlUuid, _>(s.user_id)
                .bind::<SqlUuid, _>(branch)
                .bind::<Text, _>(path.rsplit('/').next().map(|p| format!("/{}", p)).unwrap_or_else(String::new))
                .bind::<Text, _>(name)
                .bind::<Text, _>(mime)
                .execute(tx)
                .map_err(|e| e.to_string())?;
                Ok(())
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_kb_document_type;

    #[test]
    fn kb_document_types_are_classified_case_insensitively() {
        for value in ["kb", "KB", " gbkb ", "GbKb"] {
            assert!(is_kb_document_type(value), "{value:?}");
        }
        for value in ["pdf", "csv", "gbdrive", "knowledge", ""] {
            assert!(!is_kb_document_type(value), "{value:?}");
        }
    }
}
