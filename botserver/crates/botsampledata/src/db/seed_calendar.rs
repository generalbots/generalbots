use super::*;

pub(super) fn seed_calendar(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;
    let user = s.user_id;

    let n = count(
        conn,
        "SELECT count(*) AS n FROM calendars WHERE org_id::text = $1 AND bot_id::text = $2 AND branch_id::text = $3 AND owner_id::text = $4",
        &[&s.org_str, &s.bot_str, &s.branch_str, &s.user_str],
    )?;
    let cal_id = if n == 0 {
        sql_query(
            "INSERT INTO calendars (id, org_id, bot_id, owner_id, name, description, color, timezone, is_primary, is_visible, is_shared, created_at, branch_id)
             VALUES ($1, $2, $3, $4, 'Work', 'Primary work calendar', '#3b82f6', 'UTC', true, true, false, NOW(), $5) RETURNING id",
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
        sql_query("SELECT id FROM calendars WHERE org_id = $1 AND bot_id = $2 AND branch_id = $3 AND owner_id = $4 LIMIT 1")
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(bot)
            .bind::<SqlUuid, _>(branch)
            .bind::<SqlUuid, _>(user)
            .get_result::<UuidRowNamed>(conn)
            .map(|r| r.id)
            .map_err(|e| e.to_string())?
    };

    let events: &[&str] = &["Sprint Planning", "Product Review"];
    for title in events {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM calendar_events WHERE org_id::text = $1 AND bot_id::text = $2 AND branch_id::text = $3 AND calendar_id::text = $4 AND owner_id::text = $5 AND title = $6",
            &[&s.org_str, &s.bot_str, &s.branch_str, &cal_id.to_string(), &s.user_str, title],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO calendar_events (id, org_id, bot_id, calendar_id, owner_id, title, description, location, start_time, end_time, status, visibility, busy_status, reminders, attendees, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, 'Demo event', 'Virtual', NOW() + INTERVAL '1 day', NOW() + INTERVAL '1 day' + INTERVAL '1 hour', 'confirmed', 'default', 'busy', '[]', '[]', NOW(), NOW(), $7)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(bot)
                .bind::<SqlUuid, _>(cal_id)
                .bind::<SqlUuid, _>(user)
                .bind::<Text, _>(title)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub(super) fn seed_research(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let bot = s.bot_id;
    let user = s.user_id;

    for (name, folder, count_docs) in [
        ("Market Research", "/kb/market", 12),
        ("Product Docs", "/kb/product", 24),
    ] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM kb_collections WHERE bot_id::text = $1 AND name = $2",
            &[&s.bot_str, name],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO kb_collections (id, bot_id, name, folder_path, qdrant_collection, document_count, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, 'default_demo_' || $3, $5, NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(name)
                .bind::<Text, _>(folder)
                .bind::<Integer, _>(count_docs)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    // Seed documents inside the collections so the universal search endpoint
    // has indexed knowledge-base content to return for the research app.
    let docs: &[(&str, &str, &str)] = &[
        (
            "Market Research",
            "/kb/market/enterprise-rag-2025.md",
            "Enterprise RAG adoption trends and budgets for 2025",
        ),
        (
            "Market Research",
            "/kb/market/on-prem-gpu-inference.md",
            "Cost analysis of on-premises GPU inference clusters",
        ),
        (
            "Market Research",
            "/kb/market/competitor-analysis-q2.md",
            "Competitor feature comparison for conversational AI platforms",
        ),
        (
            "Product Docs",
            "/kb/product/api-reference.md",
            "Complete REST API reference for the General Bots platform",
        ),
        (
            "Product Docs",
            "/kb/product/getting-started.md",
            "Quick start guide covering installation and first bot creation",
        ),
        (
            "Product Docs",
            "/kb/product/whatsapp-integration.md",
            "Connecting WhatsApp Business API to a bot in five steps",
        ),
    ];
    for (collection, file_path, summary) in docs {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM kb_documents WHERE bot_id::text = $1 AND file_path = $2",
            &[&s.bot_str, file_path],
        )?;
        if n == 0 {
            sql_query(
                "INSERT INTO kb_documents (id, bot_id, collection_name, file_path, file_size, file_hash, first_published_at, last_modified_at, fail_count, metadata, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, 2048, md5($4), NOW(), NOW(), 0, jsonb_build_object('summary', $5), NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(bot)
                .bind::<Text, _>(collection)
                .bind::<Text, _>(file_path)
                .bind::<Text, _>(summary)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    for query in ["enterprise rag adoption 2025", "on-prem gpu inference"] {
        let n = count(
            conn,
            "SELECT count(*) AS n FROM research_searches WHERE user_id::text = $1 AND query = $2",
            &[&s.user_str, query],
        )?;
        if n == 0 {
            sql_query("INSERT INTO research_searches (id, user_id, query, created_at) VALUES ($1, $2, $3, NOW())")
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(user)
                .bind::<Text, _>(query)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}
pub(super) fn seed_compliance(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let branch = s.branch_id;
    let user = s.user_id;

    let checks: &[(&str, &str, i32)] =
        &[("SOC2", "compliant", 94), ("ISO27001", "non_compliant", 40)];
    for (framework, status, score) in checks {
        let n = count(conn, "SELECT count(*) AS n FROM compliance_checks WHERE branch_id::text = $1 AND check_type = $2", &[&s.branch_str, framework])?;
        if n == 0 {
            sql_query(
                "INSERT INTO compliance_checks (id, branch_id, check_type, status, target_type, target_id, result, checked_at, checked_by, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, 'control', NULL, jsonb_build_object('score', $5), NOW(), $6, NOW(), NOW())",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(branch)
                .bind::<Text, _>(framework)
                .bind::<Text, _>(status)
                .bind::<Integer, _>(*score)
                .bind::<Nullable<SqlUuid>, _>(Some(user))
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub(super) fn seed_goals(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let user = s.user_id;

    let n = count(
        conn,
        "SELECT count(*) AS n FROM okr_objectives WHERE org_id::text = $1 AND bot_id::text = $2 AND branch_id::text = $3 AND owner_id::text = $4 AND title = 'Ship v1.0'",
        &[&s.org_str, &s.bot_str, &s.branch_str, &s.user_str],
    )?;
    let obj_id = if n == 0 {
        sql_query(
            "INSERT INTO okr_objectives (id, org_id, bot_id, owner_id, title, description, period, period_start, period_end, status, progress, visibility, tags, created_at, updated_at, branch_id)
             VALUES ($1, $2, $4, $3, 'Ship v1.0', 'Deliver the v1 platform', 'Q3-2026', '2026-07-01', '2026-09-30', 'active', 45, 'team', ARRAY['v1','launch'], NOW(), NOW(), $5) RETURNING id",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(user)
        .bind::<SqlUuid, _>(s.bot_id)
        .bind::<SqlUuid, _>(s.branch_id)
        .get_result::<UuidRowNamed>(conn)
        .map(|r| r.id)
        .map_err(|e| e.to_string())?
    } else {
        sql_query("SELECT id FROM okr_objectives WHERE org_id = $1 AND bot_id = $2 AND branch_id = $3 AND owner_id = $4 AND title = 'Ship v1.0' LIMIT 1")
            .bind::<SqlUuid, _>(org)
            .bind::<SqlUuid, _>(s.bot_id)
            .bind::<SqlUuid, _>(s.branch_id)
            .bind::<SqlUuid, _>(user)
            .get_result::<UuidRowNamed>(conn)
            .map(|r| r.id)
            .map_err(|e| e.to_string())?
    };

    for (title, current) in [
        ("Complete all 12 milestones", 5),
        ("Reach 95% test coverage", 72),
    ] {
        let n = count(conn, "SELECT count(*) AS n FROM okr_key_results WHERE org_id::text = $1 AND objective_id::text = $2 AND title = $3", &[&s.org_str, &obj_id.to_string(), title])?;
        if n == 0 {
            sql_query(
                "INSERT INTO okr_key_results (id, org_id, bot_id, objective_id, owner_id, title, metric_type, start_value, target_value, current_value, unit, status, due_date, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $7, $3, $4, $5, 'count', 0, 100, $6, 'units', 'in_progress', '2026-09-30', NOW(), NOW(), $8)",
            )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(obj_id)
                .bind::<SqlUuid, _>(user)
                .bind::<Text, _>(title)
                .bind::<Integer, _>(current)
                .bind::<SqlUuid, _>(s.bot_id)
                .bind::<SqlUuid, _>(s.branch_id)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
fn welcome_page_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading1", "content": "Organization Home"},
        {"type": "callout", "content": "Pinned apps, policies, knowledge search, recent XRM intelligence and quick actions in one editable Workspace page."},
        {"type": "heading2", "content": "Pinned apps"},
        {"type": "bullet", "content": "XRM — customer records, deals and historical intelligence"},
        {"type": "bullet", "content": "People, Campaigns, Products, Tasks / Projects, Docs, KB / Research, Mail, Calendar and Settings"},
        {"type": "heading2", "content": "Policies & handbook"},
        {"type": "bullet", "content": "Security policy, Privacy policy and People handbook — open in Docs / KB"},
        {"type": "heading2", "content": "Knowledge search"},
        {"type": "text", "content": "Search KB, FAQs and Research from the Workspace home with citations and permission filtering."},
        {"type": "heading2", "content": "Recent XRM intelligence"},
        {"type": "text", "content": "Recent XRM activities and deals appear only for users allowed to open XRM."},
        {"type": "heading2", "content": "Quick actions"},
        {"type": "bullet", "content": "New lead, Create campaign and Latest reports"},
        {"type": "heading2", "content": "Pinned folders"},
        {"type": "bullet", "content": "Proposals archive, Contracts, Policies and Templates — open in Drive"},
        {"type": "callout", "content": "Tip: admins can edit this page and pin the apps and policies the team opens every day."}
    ])
}

fn welcome_page_properties() -> serde_json::Value {
    serde_json::json!({
        "layout": "magazine",
        "welcome": true,
        "org_home": true,
        "show_on_desktop": true
    })
}

// Match botworkspaces::seed_id even when the optional Workspace app is disabled.
fn product_workspace_ids(branch: Uuid) -> [Uuid; 3] {
    let namespace = Uuid::from_u128(0x4790_0000_0000_4000_8000_0000_0000_0001);
    ["workspace:product", "page:product:home", "page:product:roadmap"]
        .map(|key| Uuid::new_v5(&namespace, format!("{branch}:{key}").as_bytes()))
}

fn product_owner_member_id(branch: Uuid) -> Uuid {
    let namespace = Uuid::from_u128(0x4790_0000_0000_4000_8000_0000_0000_0001);
    Uuid::new_v5(
        &namespace,
        format!("{branch}:member:product:owner").as_bytes(),
    )
}

pub(super) fn seed_workspaces(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let org = s.org_id;
    let bot = s.bot_id;
    let branch = s.branch_id;
    let user = s.user_id;

    let [product_id, home_id, roadmap_id] = product_workspace_ids(branch);
    // Reuse legacy random IDs and keep renamed deterministic rows intact.
    let existing = sql_query(
        "SELECT id FROM aiworkspaces WHERE branch_id = $1 AND (id = $2 OR name = 'Product Workspace') \
         ORDER BY (id = $2) DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(product_id)
    .get_result::<UuidRowNamed>(conn)
    .optional()
    .map_err(|e| e.to_string())?;
    let ws_id = if let Some(row) = existing {
        row.id
    } else {
        sql_query(
            "INSERT INTO aiworkspaces (id, org_id, bot_id, name, description, icon_type, icon_value, settings, created_by, created_at, updated_at, branch_id)
             VALUES ($1, $2, $3, 'Product Workspace', 'Shared product documentation and welcome home', 'emoji', '🚀', '{\"default_page_width\":\"wide\",\"default_landing\":\"organization_home\",\"default_landing_admin\":\"organization_home\"}'::jsonb, $4, NOW(), NOW(), $5) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(product_id)
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(bot)
        .bind::<SqlUuid, _>(user)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| e.to_string())?;
        product_id
    };

    // Keep existing sample workspaces aligned with the admin Organization
    // Home fixture without overwriting operator edits to either landing.
    sql_query(
        "UPDATE aiworkspaces SET settings = \
             '{\"default_landing\":\"organization_home\",\"default_landing_admin\":\"organization_home\"}'::jsonb \
             || COALESCE(settings, '{}'::jsonb), updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2 \
           AND (NOT (COALESCE(settings, '{}'::jsonb) ? 'default_landing') \
                OR NOT (COALESCE(settings, '{}'::jsonb) ? 'default_landing_admin'))",
    )
    .bind::<SqlUuid, _>(ws_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|e| e.to_string())?;

    let member_id = product_owner_member_id(branch);
    sql_query(
        "INSERT INTO aiworkspace_members \
         (id, workspace_id, user_id, role, invited_by, joined_at) \
         VALUES ($1, $2, $3, 'owner', $3, NOW()) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(member_id)
    .bind::<SqlUuid, _>(ws_id)
    .bind::<SqlUuid, _>(user)
    .execute(conn)
    .map_err(|e| e.to_string())?;

    let welcome_content = welcome_page_blocks().to_string();
    let welcome_properties = welcome_page_properties().to_string();
    let pages = [(home_id, "Home", "🏠"), (roadmap_id, "Roadmap", "🗺️")];
    for (position, (page_id, title, icon)) in pages.into_iter().enumerate() {
        let n = count(conn, "SELECT count(*) AS n FROM aiworkspace_pages WHERE workspace_id::text = $1 AND title = $2", &[&ws_id.to_string(), title])?;
        if n == 0 {
            let (content, properties) = if title == "Home" {
                (welcome_content.as_str(), welcome_properties.as_str())
            } else {
                ("[]", "{}")
            };
            sql_query(
                "INSERT INTO aiworkspace_pages (id, workspace_id, parent_id, title, icon_type, icon_value, content, properties, is_template, is_public, public_edit, position, created_by, last_edited_by, created_at, updated_at)
                 VALUES ($1, $2, NULL, $3, 'emoji', $4, $5::jsonb, $6::jsonb, false, false, false, $7, $8, $8, NOW(), NOW()) ON CONFLICT (id) DO NOTHING",
            )
                .bind::<SqlUuid, _>(page_id)
                .bind::<SqlUuid, _>(ws_id)
                .bind::<Text, _>(title)
                .bind::<Text, _>(icon)
                .bind::<Text, _>(content)
                .bind::<Text, _>(properties)
                .bind::<Integer, _>(position as i32)
                .bind::<SqlUuid, _>(user)
                .execute(conn)
                .map_err(|e| e.to_string())?;
        } else if title == "Home" {
            // Upgrade the old empty seed page without overwriting user edits.
            sql_query(
                "UPDATE aiworkspace_pages SET content = $1::jsonb, properties = $2::jsonb, updated_at = NOW() \
                 WHERE workspace_id = $3 AND title = 'Home' \
                 AND (content IS NULL OR content = '[]'::jsonb)",
            )
            .bind::<Text, _>(&welcome_content)
            .bind::<Text, _>(&welcome_properties)
            .bind::<SqlUuid, _>(ws_id)
            .execute(conn)
            .map_err(|e| e.to_string())?;
            sql_query(
                "UPDATE aiworkspace_pages SET properties = \
                     '{\"org_home\":true,\"welcome\":true,\"show_on_desktop\":true}'::jsonb \
                     || COALESCE(properties, '{}'::jsonb), updated_at = NOW() \
                 WHERE workspace_id = $1 AND title = 'Home' \
                   AND (properties IS NULL OR NOT (properties ? 'org_home'))",
            )
            .bind::<SqlUuid, _>(ws_id)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[test]
fn workspace_ids_match_the_workspace_fixture() {
    let branch = crate::sample::SAMPLE_BRANCH_ID;
    let ids = product_workspace_ids(branch);
    assert_eq!(
        ids,
        [
            Uuid::from_u128(0xa0d535d8_7451_53f5_b0b1_f6ba308b7438),
            Uuid::from_u128(0xa8840b12_6d74_58d6_936b_80385c9942cd),
            Uuid::from_u128(0x012728fa_4590_5447_97d6_562f0bf3f842),
        ]
    );
    let other = product_workspace_ids(Uuid::from_u128(42));
    assert!(ids.iter().all(|id| !other.contains(id)));
}
