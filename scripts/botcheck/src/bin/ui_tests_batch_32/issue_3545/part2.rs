use super::*;

pub fn issue_3545_job_envelope_ingest() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    ensure(state.rows.len() == 4, "rows were not unwrapped from the job envelope")?;
    ensure(state.version == Some(4), "map version")?;
    ensure(state.scope_target == "target.example", "scope target")?;
    ensure(state.scope_source == "microsoft-365", "scope source")?;
    Ok(())
}

pub fn issue_3545_change_summary() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.rows[0].target = "a2@target.example".to_string();
    state.rows[0].action = "map".to_string();
    state.rows[1].target.clear();
    state.rows[1].action = "map".to_string();
    state.rows[2].target = "c@target.example".to_string();
    state.rows[2].action = "map".to_string();
    state.rows[3].target.clear();
    state.rows[3].action = "skip".to_string();
    state.rows[3].reason = "former staff".to_string();
    let summary = state.changes();
    ensure(summary.added == 1, "new mapping not counted")?;
    ensure(summary.changed == 1, "changed mapping not counted")?;
    ensure(summary.cleared == 2, "cleared mappings not counted")?;
    ensure(summary.skipped == 1, "skip not counted")?;
    ensure(summary.unresolved == 1, "unresolved row not counted")?;
    ensure(
        summary.total == 4,
        format!("total is unique changed rows: {}", summary.total),
    )?;
    ensure(
        state.rows[3].is_dirty(),
        "action/reason change must read as dirty",
    )?;
    ensure(
        !state.rows[3].is_unmatched(),
        "a skip is complete",
    )?;
    Ok(())
}

pub fn issue_3545_mark_dirty_invalidates_dry_run() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.mark_dirty("map");
    ensure(state.dirty, "dirty flag")?;
    ensure(
        state.invalidations.len() == 1 && state.invalidations[0] == "map",
        format!(
            "dry run was not invalidated by the edit: {}",
            state.invalidations.join(",")
        ),
    )?;
    Ok(())
}

pub fn issue_3545_plan_review_render() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.snapshot_id = Some("snap-7".to_string());
    state.totals_items = Some(12);
    state.surfaces_count = 2;
    state.dry_run_status = "stale".to_string();
    ensure(
        state.source_text().contains("snap-7"),
        "source snapshot",
    )?;
    let html = read_suite("migration/migration.html")?;
    ensure(
        html.contains("data-plan-revision"),
        "plan revision node",
    )?;
    ensure(
        state.scope_text().contains("target.example"),
        "scope text",
    )?;
    ensure(
        state.validation().0 == "stale",
        "stale dry run validation",
    )?;
    Ok(())
}

pub fn issue_3545_contextual_chat_scope() -> Result<(), String> {
    let state = MappingState::new();
    let config = state.open_explain("dryrun", "blocking");
    ensure(
        config.recheck,
        "access must be rechecked at handoff",
    )?;
    ensure(
        config.title == "Explain this mapping warning",
        "the chat panel title explains the warning",
    )?;
    ensure(
        config.id == "migration-dryrun",
        "the chat panel id names the step",
    )?;
    ensure(config.context.contains("Dry run"), "step label")?;
    ensure(config.context.contains("Blocking"), "validation category")?;
    ensure(
        !config.context.contains("a@example.com"),
        "no record may travel in context",
    )?;
    ensure(
        !config.context.contains("/mail"),
        "no path may travel in context",
    )?;
    ensure(
        config.question.contains("Explain this mapping warning"),
        "editable question seed",
    )?;
    Ok(())
}

pub fn issue_3545_mapping_panel_html() -> Result<(), String> {
    let html = read_suite("migration/migration.html")?;
    for needle in [
        "data-plan-review",
        "data-plan-source",
        "data-plan-mapping",
        "data-plan-changes",
        "data-plan-validation",
        "data-action=\"review-changes\"",
        "data-action=\"plan-explain\"",
        "aria-keyshortcuts=\"R\"",
        "04c_mapping_review.js",
    ] {
        ensure(html.contains(needle), format!("migration.html carries {needle}"))?;
    }
    Ok(())
}

pub fn issue_3545_dry_run_execution_labels() -> Result<(), String> {
    let html = read_suite("migration/migration.html")?;
    ensure(html.contains("data-dryrun-mode"), "dry-run mode chip")?;
    let exec = read_suite("migration/modules/07d_exec_render.js")?;
    for needle in [
        "migration-exec-mode-verified",
        "migration-exec-mode-dry-run",
        "migration-exec-mode-preview",
    ] {
        ensure(exec.contains(needle), format!("execution label {needle}"))?;
    }
    let state = read_suite("migration/modules/07b_exec_state.js")?;
    ensure(state.contains("classifyRun"), "one run-mode classifier")?;
    let stream = read_suite("migration/modules/07c_exec_stream.js")?;
    ensure(
        !stream.contains("execApi.start"),
        "reconnect must never resubmit the job",
    )?;
    ensure(
        stream.contains("Last-Event-ID"),
        "reconnect resumes the same stream",
    )?;
    Ok(())
}

pub fn issue_3545_preview_blocks_writes() -> Result<(), String> {
    let events = read_suite("migration/modules/06_events.js")?;
    for needle in [
        "applyPreviewState",
        "data-preview-blocked",
        "save-map",
        "import-map",
        "migration-preview-panel",
    ] {
        ensure(events.contains(needle), format!("events module carries {needle}"))?;
    }
    let review = read_suite("migration/modules/04c_mapping_review.js")?;
    ensure(review.contains("GBEntityChat"), "shared chat handoff")?;
    ensure(review.contains("recheck"), "access is rechecked")?;
    let dryrun = read_suite("migration/modules/05_dryrun.js")?;
    ensure(dryrun.contains("explainButton"), "warning explains through chat")?;
    Ok(())
}

pub fn issue_3545_locale_keys() -> Result<(), String> {
    let keys = [
        "migration-plan-review-title",
        "migration-plan-source",
        "migration-plan-changes",
        "migration-plan-validation-stale",
        "migration-review-changes",
        "migration-preview-panel",
        "migration-preview-write-blocked",
        "migration-chat-explain",
        "migration-chat-context",
        "migration-dryrun-mode",
        "migration-exec-mode-verified",
        "migration-exec-mode-dry-run",
    ];
    for locale in LOCALES {
        let text = locale_text(locale, "migration.ftl")?;
        for key in keys {
            let pattern = format!(r"(^|\n){} = ", regex::escape(key));
            ensure(
                re_match(&pattern, &text)?,
                format!("{locale} missing {key}"),
            )?;
        }
    }
    Ok(())
}
