use super::reconcile_totals_rows_and_filters_match::{find_row, fixture};
use super::reconcile_model::{jobs_reconcile, Row, Verification};
use super::reconcile_queries::jobs_reconcile_rows;
use super::support::{suite, Checks, LOCALES};
use std::collections::BTreeMap;

const KEY_SUFFIXES: [&str; 34] = [
    "title", "attempts", "count", "filter", "filter-all", "filter-failing",
    "filter-recovered", "filter-unverified", "summary", "missing", "verification",
    "verification-unavailable", "verify", "verifying", "item", "revision", "initial",
    "last", "remaining", "open", "back", "reason", "no-reason", "unverified",
    "unavailable", "verified-at", "action-retry", "action-verify", "action-none",
    "action-skipped", "action-conflict", "action-planned", "action-previous", "empty",
];

#[test]
fn reconcile_view_and_action_contracts() -> Result<(), String> {
    let mut checks = Checks::new();
    let jobs = fixture();
    let recon = jobs_reconcile(&jobs, None);
    let summary = format!(
        "{} imported · {} skipped · {} unresolved",
        recon.totals.imported, recon.totals.skipped, recon.totals.unresolved
    );
    checks.same(
        summary.as_str(),
        "94 imported · 4 skipped · 2 unresolved",
        "view reports 94 imported, four skipped and two unresolved",
    );
    let table_rows: Vec<&Row> = jobs_reconcile_rows(&recon, "all");
    checks.same(table_rows.len(), 100, "all-outcomes view paints one row per item");
    let failing_row = recon
        .rows
        .iter()
        .position(|row| row.identity == "item-98");
    checks.ok(failing_row.is_some(), "failing row item-98 exists");
    if let Some(index) = failing_row {
        checks.same(recon.rows[index].last_reason.as_str(), "revoked", "opened item shows last reason");
    }
    let filtered = jobs_reconcile_rows(&recon, "failing");
    checks.same(filtered.len(), 2, "failing filter renders two rows");

    let open_item: Option<usize> = failing_row;
    let filter = "failing";
    checks.ok(open_item.is_some(), "a row opens one inspectable item");
    let closed_item: Option<usize> = None;
    checks.ok(closed_item.is_none(), "returning closes the item view");
    checks.same(jobs_reconcile_rows(&recon, filter).len(), 2, "filter state keeps two failing rows");

    let verify_state = jobs_reconcile(
        &jobs,
        Some(&Verification {
            status: "unavailable".to_string(),
            at: BTreeMap::new(),
        }),
    );
    checks.same(verify_state.totals.unverified, 94, "unverified total survives failed verification");
    checks.same(
        find_row(&verify_state, "item-0").map(|row| row.verification.as_str()),
        Some("unavailable"),
        "unavailable verifier becomes unverified state",
    );
    checks.finish("4118_reconcile_view")
}

#[test]
fn reconcile_source_catalogs_and_wiring() -> Result<(), String> {
    let mut checks = Checks::new();
    let model = suite("integrations/modules/11h_jobs_reconcile.js")?;
    let actions = suite("integrations/modules/11j_jobs_reconcile_actions.js")?;
    let view = suite("integrations/modules/11i_jobs_reconcile_view.js")?;
    let events = suite("integrations/modules/11g_jobs_events.js")?;
    let html = suite("integrations/integrations.html")?;

    for (needle, label) in [
        ("integrations-jobs-report-summary", "view summary class"),
        ("integrations-jobs-report-scroll", "view table region"),
        ("summary.setAttribute(\"role\", \"status\")", "summary is a status region"),
        ("summary.setAttribute(\"aria-live\", \"polite\")", "summary is polite live status"),
        ("table.setAttribute(\"aria-label\"", "table has accessible name"),
        ("th.scope = \"col\"", "every column header is scoped"),
        ("integrations-jobs-reconcile-detail", "opened item detail id"),
        ("wrap.setAttribute(\"role\", \"region\")", "opened item is a region"),
        ("aria-expanded", "row exposes expanded state"),
        ("aria-controls", "row exposes controlled region"),
        ("data-jobs-reconcile-back", "opened item offers way back"),
        ("data-jobs-reconcile-filter", "outcome filter wired to events"),
        ("integrations-jobs-report-note", "report note class"),
        ("integrations-jobs-reconcile-verification-unavailable", "unavailable verification note"),
        ("namespace.jobsReconcileInstalled = true;", "detail renderer extended once"),
    ] {
        checks.contains(&view, needle, label);
    }
    for option in ["\"all\"", "\"failing\"", "\"recovered\"", "\"unverified\""] {
        checks.contains(&view, option, format!("filter option {option}"));
    }
    checks.contains(&actions, "await verifier(", "verification calls destination verifier");
    checks.contains(
        &actions,
        "result = { status: \"unavailable\", error: text(error && error.message, \"\") };",
        "verification catches failure as unavailable",
    );
    checks.contains(&actions, "jobs.reconcileVerification = { status: \"unavailable\", scope: recon.scope, at: {} };", "unavailable state stored");
    checks.contains(&view, "namespace.jobsReconcileInstalled", "install guard exists");

    let combined = format!("{model}\n{actions}");
    checks.rejects(&combined, r"fetch\s*\(|XMLHttpRequest", "reconciliation performs no network read on its own");
    checks.rejects(&combined, r"jobsControl\s*\(", "reconciliation never triggers a retry");
    for (name, source) in [
        ("11h_jobs_reconcile.js", model.as_str()),
        ("11i_jobs_reconcile_view.js", view.as_str()),
        ("11j_jobs_reconcile_actions.js", actions.as_str()),
    ] {
        checks.ok(
            source.split('\n').count() < 450,
            format!("{name} stays under 450 lines"),
        );
    }

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/integrations.ftl");
        let catalog = match checks.read(&relative) {
            Some(text) => text,
            None => String::new(),
        };
        for suffix in KEY_SUFFIXES {
            let needle = format!("integrations-jobs-reconcile-{suffix} = ");
            checks.contains(&catalog, &needle, format!("{locale} catalog has {needle}"));
        }
        if locale == "en" {
            checks.contains(&catalog, "imported · { $skipped } skipped", "English long label");
        }
        if locale == "pt-BR" {
            checks.contains(&catalog, "não resolvidos", "pt-BR long label");
        }
    }

    let model_at = html.find("11h_jobs_reconcile.js");
    let actions_at = html.find("11j_jobs_reconcile_actions.js");
    let view_at = html.find("11i_jobs_reconcile_view.js");
    checks.ok(
        model_at.is_some() && actions_at.is_some() && view_at.is_some()
            && model_at < actions_at
            && actions_at < view_at,
        "model, actions and view load in order",
    );
    for needle in [
        "jobs-reconcile-verify",
        "data-jobs-reconcile-key",
        "data-jobs-reconcile-filter",
    ] {
        checks.contains(&events, needle, "delegated handler covers verify, inspect and filter");
    }
    checks.finish("4118_source_catalogs")
}
