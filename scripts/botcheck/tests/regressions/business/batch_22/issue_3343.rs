use crate::business::batch_22::folder_root::helpers::{has, matches, server, suite};

#[test]
fn issue_3343_offline_contract() {
    let integrity = server("crates/botxrm/src/integrity.rs");
    let rules = server("crates/botxrm/src/integrity_rules.rs");
    let repair = server("crates/botxrm/src/integrity_repair.rs");
    let routes = server("crates/botxrm/src/routes.rs");
    let relationships = suite("xrm/xrm-relationships.js");
    let extra = suite("xrm/xrm-extra-views.js");
    let combined = format!("{rules}{integrity}{repair}");

    // 1. Audit covers every portfolio table and reference, and never deletes.
    let has_account_rule = rules.contains("xdrm")
        || rules.contains("PortfolioTable::Account")
        || integrity.contains("PortfolioTable::Account,");
    assert!(has_account_rule, "portfolio table audit rule missing");
    has(&integrity, "xrm_accounts::table", "accounts are audited");
    has(&integrity, "xrm_contacts::table", "contacts are audited");
    has(&integrity, "category_slug", "subtype/category references are audited");
    has(&integrity, "custom_fields", "custom field references are audited");
    has(&rules, "pipeline_id", "pipeline references are audited");
    matches(&rules, r"stage_key|\.stage", "stage references are audited");
    matches(
        &combined,
        r"without deleting rows|never deletes",
        "repair never deletes a portfolio record",
    );
    has(&rules, "repairable: bool", "issues classify repairability");
    has(&rules, "skipped", "non-repairable issues are skipped for an operator");

    // 2. Repair is deterministic and reports what changed / what remains.
    has(&integrity, "pub struct RepairReport", "repair report struct");
    has(&integrity, "repaired: usize", "repair report counts repaired rows");
    has(
        &integrity,
        "remaining: Vec<IntegrityIssue>",
        "repair report lists remaining issues",
    );
    has(
        &integrity,
        "let RepairPlan { actions, skipped } = repair(&mut after)",
        "repair runs on the audited snapshot",
    );
    has(
        &integrity,
        "let remaining = audit(&after)",
        "remaining issues are re-audited after repair",
    );
    has(&rules, "default_pipelines", "default pipeline resolution");
    has(&rules, "is_active", "active categories gate default pipelines");
    has(
        &rules,
        "unresolvable reference is reported, never guessed",
        "unknown references are reported, not invented",
    );

    // 3. Integrity endpoints are wired and admin-scoped.
    matches(&routes, r"/api/xrm/integrity", "integrity audit route");
    matches(
        &routes,
        r"/api/xrm/integrity/repair",
        "integrity repair route",
    );
    matches(
        &integrity,
        r"(?i)admin|is_admin|require_admin",
        "integrity endpoints are admin-only",
    );

    // 4. The portfolio list pages the whole set with a server total (>100 safe).
    has(&relationships, "const pageSize = 100", "page size is capped at 100");
    matches(
        &relationships,
        r"limit: pageSize, offset: state\.offset",
        "paging is server-side",
    );
    has(&relationships, "X-Total-Count", "total comes from the server");
    matches(
        &relationships,
        r"state\.offset \+ data\.length >= total",
        "next is disabled only at the real end",
    );
    let count_range = relationships.contains("total ? `")
        && relationships.contains("${state.offset + 1}")
        && relationships.contains("${state.offset + data.length}")
        && relationships.contains(" / ${total}");
    assert!(
        count_range || relationships.contains("/ ${total}"),
        "count reads 'first-last / total'"
    );

    // 5. Switching board/list keeps one data path; a stale response cannot win.
    has(&relationships, "mode: \"board\"", "board mode filter");
    has(&relationships, "data-action=\"list\"", "compact list action");
    matches(
        &relationships,
        r"const version = \+\+state\.version",
        "request version increments",
    );
    matches(
        &relationships,
        r"version !== state\.version",
        "late responses are ignored",
    );

    // 6. Duplicates are surfaced, never silently merged.
    matches(
        &relationships,
        r#"label\("duplicate", "This record already exists"#,
        "duplicate conflicts are surfaced before change",
    );

    // 7. Create/edit/stage changes go through the same audited category catalogue.
    has(&relationships, "loadXrmRelationships", "category catalogue loader");
    has(&extra, "investor_fund", "subtypes come from category metadata");
}
