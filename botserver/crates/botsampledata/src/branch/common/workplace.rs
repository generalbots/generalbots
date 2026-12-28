use super::*;

pub(super) fn seed_workspace(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let workspace_id = row_id(branch, "workspace", "workspace");
    sql_query(
        "INSERT INTO workspaces \
         (id, org_id, branch_id, name, description, icon_type, icon_value, cover_image, settings, \
          created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Workspace', 'Sample workspace', 'emoji', 'home', NULL, \
                 '{}'::jsonb, $4, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(workspace_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("workspace: {error}"))?;
    record(conn, run, branch, "workspace", "workspaces", workspace_id)?;

    let page_id = row_id(branch, "workspace", "home-page");
    sql_query(
        "INSERT INTO workspace_pages \
         (id, workspace_id, parent_id, title, icon_type, icon_value, cover_image, content, \
          properties, is_template, template_id, is_public, public_edit, position, created_by, \
          last_edited_by, created_at, updated_at) \
         VALUES ($1, $2, NULL, 'Sample Home', 'emoji', 'page', NULL, \
                 '{\"blocks\":[{\"type\":\"paragraph\",\"text\":\"Sample page\"}]}'::jsonb, \
                 '{}'::jsonb, false, NULL, false, false, 0, $3, $3, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(page_id)
    .bind::<SqlUuid, _>(workspace_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("workspace page: {error}"))?;
    record(
        conn,
        run,
        branch,
        "workspace",
        "workspace_pages",
        page_id,
    )?;
    Ok(2)
}

pub(super) fn seed_translation(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let glossary_id = row_id(branch, "translation", "glossary");
    sql_query(
        "INSERT INTO translation_glossaries \
         (id, owner_id, name, description, term_count, created_at, updated_at) \
         VALUES ($1, $2, 'Sample Glossary', 'Invoice and ledger terminology', 2, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(glossary_id)
    .bind::<Text, _>(&scope.user_str)
    .execute(conn)
    .map_err(|error| format!("translation glossary: {error}"))?;
    record(
        conn,
        run,
        branch,
        "translation",
        "translation_glossaries",
        glossary_id,
    )?;

    for (key, source, target) in [
        ("term-invoice", "invoice", "fatura"),
        ("term-ledger", "ledger", "livro razão"),
    ] {
        let term_id = row_id(branch, "translation", key);
        sql_query(
            "INSERT INTO translation_terms \
             (id, glossary_id, source_text, target_text, note, case_sensitive) \
             VALUES ($1, $2, $3, $4, 'Sample glossary term', false) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(term_id)
        .bind::<SqlUuid, _>(glossary_id)
        .bind::<Text, _>(source)
        .bind::<Text, _>(target)
        .execute(conn)
        .map_err(|error| format!("translation term {source}: {error}"))?;
        record(
            conn,
            run,
            branch,
            "translation",
            "translation_terms",
            term_id,
        )?;
    }

    let job_id = row_id(branch, "translation", "job");
    sql_query(
        "INSERT INTO translation_jobs \
         (id, owner_id, bot_id, title, source_language, target_language, strategy, status, \
          glossary_ids, current_version, cost_micro, state, mode, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Translation Draft', 'en', 'pt-BR', 'direct', 'approved', $4, 1, 0, \
                 'done', 'faithful', \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(job_id)
    .bind::<Text, _>(&scope.user_str)
    .bind::<Text, _>(&scope.bot_str)
    .bind::<Text, _>(glossary_id.to_string())
    .execute(conn)
    .map_err(|error| format!("translation job: {error}"))?;
    record(
        conn,
        run,
        branch,
        "translation",
        "translation_jobs",
        job_id,
    )?;

    let segments = [
        (
            "segment-0",
            0,
            "Quarterly invoice report.",
            "Relatório trimestral da fatura.",
            "translated",
            "invoice",
        ),
        (
            "segment-1",
            1,
            "The invoice is overdue.",
            "O pagamento está atrasado.",
            "edited",
            "",
        ),
        (
            "segment-2",
            2,
            "Please confirm the ledger.",
            "Confirme o Livro Razão.",
            "translated",
            "ledger",
        ),
    ];
    for (key, position, source, target, status, hits) in segments {
        let segment_id = row_id(branch, "translation", key);
        sql_query(
            "INSERT INTO translation_segments \
             (id, job_id, position, source_text, target_text, status, glossary_hits, created_at, \
              updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(segment_id)
        .bind::<SqlUuid, _>(job_id)
        .bind::<Integer, _>(position)
        .bind::<Text, _>(source)
        .bind::<Text, _>(target)
        .bind::<Text, _>(status)
        .bind::<Text, _>(hits)
        .execute(conn)
        .map_err(|error| format!("translation segment {position}: {error}"))?;
        record(
            conn,
            run,
            branch,
            "translation",
            "translation_segments",
            segment_id,
        )?;
    }

    let version_id = row_id(branch, "translation", "version-1");
    sql_query(
        "INSERT INTO translation_versions \
         (id, job_id, version, note, created_by, restored_from, created_at) \
         VALUES ($1, $2, 1, 'Seeded approved version', $3, NULL, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(version_id)
    .bind::<SqlUuid, _>(job_id)
    .bind::<Text, _>(&scope.user_str)
    .execute(conn)
    .map_err(|error| format!("translation version: {error}"))?;
    record(
        conn,
        run,
        branch,
        "translation",
        "translation_versions",
        version_id,
    )?;

    for (key, position, source, target, status, hits) in segments {
        let version_segment_id = row_id(branch, "translation", &format!("version-segment-{position}"));
        sql_query(
            "INSERT INTO translation_version_segments \
             (id, version_id, position, source_text, target_text, status, glossary_hits) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(version_segment_id)
        .bind::<SqlUuid, _>(version_id)
        .bind::<Integer, _>(position)
        .bind::<Text, _>(source)
        .bind::<Text, _>(target)
        .bind::<Text, _>(status)
        .bind::<Text, _>(hits)
        .execute(conn)
        .map_err(|error| format!("translation version segment {key}: {error}"))?;
        record(
            conn,
            run,
            branch,
            "translation",
            "translation_version_segments",
            version_segment_id,
        )?;
    }

    sql_query(
        "INSERT INTO translation_spend (owner_id, day, spent_micro) \
         VALUES ($1, CURRENT_DATE, 0) \
         ON CONFLICT (owner_id, day) DO NOTHING",
    )
    .bind::<Text, _>(&scope.user_str)
    .execute(conn)
    .map_err(|error| format!("translation spend: {error}"))?;

    Ok(12)
}

pub(super) fn seed_notes(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, "notes", "note");
    sql_query(
        "INSERT INTO app_notes \
         (id, owner_id, owner_name, body, color, pos_x, pos_y, created_at, updated_at) \
         VALUES ($1, $2, 'Sample User', 'Sample note', '#fef3c7', 24, 24, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(&scope.user_str)
    .execute(conn)
    .map_err(|error| format!("note: {error}"))?;
    record(conn, run, scope.branch_id, "notes", "app_notes", id)?;
    let rows = 1 + collab::seed_note_fixture(conn, scope, run)?;
    Ok(rows)
}

pub(super) fn seed_goals(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let objective_id = row_id(branch, "goals", "objective");
    sql_query(
        "INSERT INTO okr_objectives \
         (id, org_id, bot_id, branch_id, owner_id, title, description, period, period_start, \
          period_end, status, progress, visibility, weight, tags, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample objective', 'Sample objective description', \
                 'Q1', CURRENT_DATE, CURRENT_DATE + 90, 'on_track', 0, 'team', 1.0, \
                 ARRAY['gb-sample'], NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(objective_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("goal objective: {error}"))?;
    record(
        conn,
        run,
        branch,
        "goals",
        "okr_objectives",
        objective_id,
    )?;

    let kr_id = row_id(branch, "goals", "key-result");
    sql_query(
        "INSERT INTO okr_key_results \
         (id, org_id, bot_id, branch_id, objective_id, owner_id, title, description, metric_type, \
          start_value, target_value, current_value, unit, weight, status, due_date, \
          scoring_type, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'Sample key result', 'Sample key result description', \
                 'number', 0, 10, 0, 'items', 1.0, 'on_track', CURRENT_DATE + 90, 'linear', \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(kr_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(objective_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("goal key result: {error}"))?;
    record(conn, run, branch, "goals", "okr_key_results", kr_id)?;
    let rows = 2 + collab::seed_goal_fixture(conn, scope, run)?;
    Ok(rows)
}
