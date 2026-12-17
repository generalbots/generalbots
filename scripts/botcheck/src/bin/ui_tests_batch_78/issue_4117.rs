use super::rollback_impact_model::{assess, AssessOptions, Impact};
use super::rollback_impact_render::{render, ActionsModel};
use super::support::{parse_ftl, read, regex, suite, Checks, LOCALES};
use std::collections::BTreeSet;

const OBSERVATION: &str = "00000000-0000-4000-8000-000000000117";
const NOW: i64 = 1_800_000_000_000;

fn options(current: Option<&str>, stale: bool) -> AssessOptions {
    AssessOptions {
        now: NOW,
        current_revision: current.map(str::to_string),
        stale,
    }
}

#[test]
fn rollback_impact_reconciles_counts_and_freshness() -> Result<(), String> {
    let mut checks = Checks::new();
    let model = assess(&Impact::complete(NOW), &options(None, false));
    checks.same(model.status.as_str(), "complete", "complete assessment status");
    checks.same(model.total, Some(9), "nine records in the report");
    let group = |id: &str| model.groups.iter().find(|entry| entry.id == id);
    checks.same(group("destination_only").map(|g| g.count), Some(2), "destination-only count");
    checks.same(group("conflicts").map(|g| g.count), Some(3), "conflict count");
    checks.same(group("unchanged").map(|g| g.count), Some(4), "unchanged count");
    checks.same(group("source_only").map(|g| g.count), Some(0), "source-only count");
    checks.ok(!model.obsolete, "fresh revision is not obsolete");
    checks.ok(model.fresh, "recent assessment is fresh");

    let obsolete = assess(&Impact::complete(NOW), &options(Some("rev-2"), false));
    checks.ok(obsolete.obsolete, "changed revision marks the report obsolete");
    checks.ok(!obsolete.fresh || obsolete.obsolete, "obsolete assessment is flagged");

    let old = Impact {
        assessed_at_ms: Some(NOW - 6 * 60000),
        ..Impact::complete(NOW)
    };
    checks.ok(
        !assess(&old, &options(None, false)).fresh,
        "assessment older than five minutes asks for refresh",
    );
    let recent_options = AssessOptions {
        now: NOW - 4 * 60000,
        current_revision: None,
        stale: false,
    };
    checks.ok(
        assess(&old, &recent_options).fresh,
        "assessment within five minutes is fresh",
    );
    checks.finish("4117_assess")
}

#[test]
fn rollback_impact_renders_complete_unknown_and_obsolete_states() -> Result<(), String> {
    let mut checks = Checks::new();
    let impact = Impact::complete(NOW);
    let future = NOW + 48 * 3600000;
    let root = render(&impact, Some(future), &options(None, false));
    checks.same(root.attr_value("data-impact-state"), Some("complete"), "complete render state");
    checks.ok(root.by_attr("data-impact-readonly", None).is_some(), "read-only statement");
    checks.ok(root.by_attr("data-impact-no-reversal", None).is_some(), "no automatic reversal statement");
    checks.ok(root.by_attr("data-impact-partial", None).is_none(), "complete report has no partial warning");
    let routing = root.by_attr("data-impact-group", Some("routing"));
    checks.ok(routing.is_some(), "routing is its own group");
    if let Some(routing) = routing {
        checks.same(routing.attr_value("data-impact-count"), Some("2"), "routing surface count");
        checks.ok(routing.text_content().contains("mail"), "routing names switched surfaces");
    }
    let count = |id: &str| {
        root.by_attr("data-impact-group", Some(id))
            .and_then(|node| node.attr_value("data-impact-count"))
            .map(str::to_string)
    };
    checks.same(count("destination_only"), Some("2".to_string()), "rendered destination-only count");
    checks.same(count("conflicts"), Some("3".to_string()), "rendered conflict count");
    checks.same(count("unchanged"), Some("4".to_string()), "rendered unchanged count");
    checks.same(count("source_only"), Some("0".to_string()), "rendered source-only count");
    checks.ok(root.by_attr("data-impact-group", Some("unknown")).is_none(), "complete coverage has no unknown group");

    let dest = root.by_attr("data-impact-group", Some("destination_only"));
    let dest_owner = dest.and_then(|node| node.by_attr("data-impact-owner", None));
    checks.same(
        dest_owner.and_then(|node| node.attr_value("data-impact-owner")),
        Some("files-owner@example.com"),
        "destination owner attribute",
    );
    checks.same(
        dest_owner.and_then(|node| node.attr_value("data-impact-review")),
        Some("in_progress"),
        "destination review state",
    );
    if let Some(owner) = dest_owner {
        let text = owner.text_content();
        checks.ok(text.contains("files-owner@example.com"), "owner text names the address");
        checks.ok(text.contains("In review"), "in-progress review is labelled");
    }
    let conflicts = root.by_attr("data-impact-group", Some("conflicts"));
    let conflict_owner = conflicts.and_then(|node| node.by_attr("data-impact-owner", None));
    checks.same(
        conflict_owner.and_then(|node| node.attr_value("data-impact-owner")),
        Some("data-steward@example.com"),
        "conflict owner attribute",
    );
    checks.same(
        conflict_owner.and_then(|node| node.attr_value("data-impact-review")),
        Some("open"),
        "conflict review state",
    );
    checks.same(root.all_by_attr("data-impact-owner").len(), 2, "only unresolved groups carry an owner");

    let mut no_review = Impact::complete(NOW);
    no_review.review = None;
    let fallback_root = render(&no_review, Some(future), &options(None, false));
    let fallback_owner = fallback_root
        .by_attr("data-impact-group", Some("destination_only"))
        .and_then(|node| node.by_attr("data-impact-owner", None));
    checks.same(
        fallback_owner.and_then(|node| node.attr_value("data-impact-owner")),
        Some("default"),
        "missing review metadata falls back to default owner",
    );
    checks.ok(
        match fallback_owner {
            Some(node) => node.text_content().contains("Migration administrator"),
            None => false,
        },
        "default owner is named Migration administrator",
    );
    checks.same(
        fallback_owner.and_then(|node| node.attr_value("data-impact-review")),
        Some("open"),
        "missing review metadata defaults to open",
    );

    let unknown = assess(
        &Impact {
            coverage: "unknown".to_string(),
            surfaces: vec!["mail".to_string()],
            ..Impact::default()
        },
        &options(None, false),
    );
    checks.same(unknown.status.as_str(), "unknown", "unknown coverage status");
    checks.ok(!unknown.complete, "unknown coverage is incomplete");
    checks.same(unknown.total, None, "unknown coverage reports no total");
    checks.ok(unknown.groups.is_empty(), "unknown coverage invents no groups");

    let mut partial_counts = std::collections::BTreeMap::new();
    partial_counts.insert("destination_only".to_string(), 2);
    partial_counts.insert("conflicts".to_string(), 0);
    partial_counts.insert("unchanged".to_string(), 0);
    let partial = assess(
        &Impact {
            coverage: "partial".to_string(),
            counts: Some(partial_counts),
            surfaces: vec!["mail".to_string()],
            ..Impact::default()
        },
        &options(None, false),
    );
    checks.same(partial.status.as_str(), "partial", "partial coverage status");
    checks.ok(!partial.complete, "partial coverage is incomplete");
    checks.ok(partial.groups.is_empty(), "partial counts are not presented as complete");
    checks.same(partial.total, None, "partial coverage reports no total");

    let mut incomplete_counts = std::collections::BTreeMap::new();
    incomplete_counts.insert("destination_only".to_string(), 2);
    let incomplete = assess(
        &Impact {
            coverage: "complete".to_string(),
            counts: Some(incomplete_counts),
            surfaces: vec!["mail".to_string()],
            ..Impact::default()
        },
        &options(None, false),
    );
    checks.same(incomplete.status.as_str(), "partial", "complete claim without every group is partial");
    checks.ok(incomplete.groups.is_empty(), "incomplete complete claim lists no groups");

    let unknown_impact = Impact {
        coverage: "unknown".to_string(),
        surfaces: vec!["mail".to_string()],
        assessed_at_ms: Some(NOW),
        ..Impact::default()
    };
    let unknown_root = render(&unknown_impact, Some(future), &options(None, false));
    checks.same(unknown_root.attr_value("data-impact-state"), Some("unknown"), "unknown render state");
    checks.ok(unknown_root.by_attr("data-impact-partial", None).is_some(), "partial warning is visible");
    for id in ["destination_only", "conflicts", "unchanged"] {
        checks.ok(unknown_root.by_attr("data-impact-group", Some(id)).is_none(), format!("unknown coverage hides {id}"));
    }
    let unknown_row = unknown_root.by_attr("data-impact-group", Some("unknown"));
    checks.ok(unknown_row.is_some(), "unknown scope is its own group");
    if let Some(row) = unknown_row {
        checks.same(row.attr_value("data-impact-count"), None, "unknown group invents no count");
        checks.same(row.attr_value("data-impact-unresolved"), Some("true"), "unknown group is unresolved");
    }

    let mut stale_impact = Impact::complete(NOW);
    stale_impact.review = None;
    let obsolete_root = render(&stale_impact, Some(future), &options(None, true));
    checks.same(obsolete_root.attr_value("data-impact-state"), Some("obsolete"), "stale smoke renders obsolete");
    checks.ok(obsolete_root.by_attr("data-impact-obsolete", None).is_some(), "obsolete notice is visible");
    checks.ok(obsolete_root.by_attr("data-impact-stale", None).is_none(), "obsolete wins over age");

    let expired_root = render(&impact, Some(NOW - 3600000), &options(None, false));
    checks.ok(expired_root.by_attr("data-impact-expired", None).is_some(), "expired deadline is visible");
    let future_root = render(&impact, Some(future), &options(None, false));
    checks.ok(future_root.by_attr("data-impact-expired", None).is_none(), "future deadline is not expired");

    let old = Impact {
        assessed_at_ms: Some(NOW - 6 * 60000),
        ..Impact::complete(NOW)
    };
    let old_root = render(&old, Some(future), &options(None, false));
    checks.ok(old_root.by_attr("data-impact-stale", None).is_some(), "stale report is marked");

    let scope = match root.by_attr("data-impact-scope", None) {
        Some(node) => node.text_content(),
        None => String::new(),
    };
    checks.ok(scope.contains("2 surfaces"), "scope states surface count");
    checks.ok(scope.contains("9 records"), "scope states record count");
    checks.ok(scope.contains("complete"), "scope states coverage");
    checks.ok(
        match root.by_attr("data-impact-assessed", None) {
            Some(node) => node.text_content().contains("Read-only report generated"),
            None => false,
        },
        "panel states report timestamp",
    );
    checks.ok(
        match root.by_attr("data-impact-readonly", None) {
            Some(node) => node.text_content().contains("never changes routing or data"),
            None => false,
        },
        "read-only panel states its contract",
    );
    checks.finish("4117_render")
}

#[test]
fn rollback_impact_actions_block_stale_and_refresh_reads_only() -> Result<(), String> {
    let mut checks = Checks::new();
    let impact = Impact::complete(NOW);
    let mut actions = ActionsModel {
        job_id: "job-1".to_string(),
        impact_job_id: "job-1".to_string(),
        impact_stale: true,
        rollback_reason: "routing regressed".to_string(),
        confirm_value: "ROLLBACK".to_string(),
        ..ActionsModel::default()
    };
    let blocked = actions.rollback(&impact);
    checks.ok(!blocked, "rollback is refused while impact is obsolete");
    checks.same(actions.rollback_calls.len(), 0, "no write request is sent while obsolete");
    checks.ok(actions.status_text.to_lowercase().contains("obsolete"), "refusal explains the stale report");

    actions.impact_stale = false;
    let allowed = actions.rollback(&impact);
    checks.ok(allowed, "rollback is allowed after refresh");
    checks.same(actions.rollback_calls.len(), 1, "one rollback request is sent");
    if let Some(body) = actions.rollback_calls.first() {
        checks.same(body.reason.as_str(), "routing regressed", "rollback carries the reason");
        checks.same(body.impact_revision.as_deref(), Some("rev-1"), "rollback carries impact revision");
        checks.same(body.impact_observation.as_deref(), Some(OBSERVATION), "rollback carries impact observation");
    }
    checks.finish("4117_actions")
}

#[test]
fn rollback_impact_refresh_never_writes_and_source_is_read_only() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut actions = ActionsModel {
        job_id: "job-1".to_string(),
        impact_job_id: "job-1".to_string(),
        impact_stale: true,
        ..ActionsModel::default()
    };
    let refreshed = actions.refresh_impact();
    checks.ok(refreshed, "refresh-impact returns true");
    checks.same(actions.load_calls, 1, "refresh reads the document once");
    checks.same(actions.rollback_calls.len(), 0, "refresh does not roll back");
    checks.ok(!actions.impact_stale, "successful refresh clears the stale flag");
    checks.same(actions.impact_job_id.as_str(), "job-1", "refresh binds the report to the current job");

    let impact_source = suite("migration/modules/08f2_cutover_impact.js")?;
    let action_source = suite("migration/modules/08g2_cutover_actions.js")?;
    checks.rejects(
        &impact_source,
        r"localStorage|sessionStorage|indexedDB|fetch\(|XMLHttpRequest",
        "report module stores and requests nothing itself",
    );
    checks.rejects(
        &impact_source,
        r"cutoverApi|cutoverActions|writeText|POST",
        "report module owns no write path",
    );
    checks.contains(&impact_source, "M.cutoverImpact = { assess: assess, render: render", "impact API is exported");
    checks.contains(&action_source, "if (state.cutover.impactStale)", "rollback action checks stale flag");
    checks.finish("4117_readonly")
}

#[test]
fn rollback_impact_catalogues_and_layout_contracts() -> Result<(), String> {
    let mut checks = Checks::new();
    let impact_source = suite("migration/modules/08f2_cutover_impact.js")?;
    let key_re = regex(r"migration-[a-z0-9-]+")?;
    let mut referenced: BTreeSet<String> = key_re
        .find_iter(&impact_source)
        .map(|found| found.as_str().to_string())
        .collect();
    for state in ["open", "in-progress", "resolved"] {
        referenced.insert(format!("migration-rollback-impact-review-{state}"));
    }
    checks.ok(referenced.len() >= 25, format!("module references its keys ({})", referenced.len()));

    let mut catalogs: Vec<(&str, Vec<(String, String)>)> = Vec::new();
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/migration.ftl");
        if let Some(source) = read(&relative).ok() {
            match parse_ftl(&source) {
                Ok(entries) => catalogs.push((locale, entries)),
                Err(error) => checks.ok(false, format!("{locale} catalogue parse: {error}")),
            }
        } else {
            checks.ok(false, format!("{locale} missing migration.ftl"));
        }
    }
    checks.same(catalogs.len(), 10, "ten supported catalogs");
    for (locale, entries) in &catalogs {
        for key in &referenced {
            let value = super::support::ftl_value(entries, key);
            checks.ok(value.is_some(), format!("{locale} is missing {key}"));
            if let Some(value) = value {
                checks.ok(!value.trim().is_empty(), format!("{locale} leaves {key} empty"));
            }
        }
    }
    let value_of = |locale: &str, key: &str| -> String {
        let entries = catalogs
            .iter()
            .find(|entry| entry.0 == locale)
            .map(|entry| &entry.1);
        match entries.and_then(|entries| super::support::ftl_value(entries, key)) {
            Some(value) => value.to_string(),
            None => String::new(),
        }
    };
    checks.ok(
        value_of("en", "migration-rollback-impact-readonly").len() > 80,
        "English read-only label is explicit",
    );
    checks.ok(
        value_of("pt-BR", "migration-rollback-impact-readonly").len() > 80,
        "pt-BR read-only label is long",
    );
    checks.ok(
        value_of("pt-BR", "migration-rollback-impact-partial")
            .find("risco")
            .map_or(false, |at| at > 0),
        "pt-BR partial report keeps its full warning",
    );

    let template = suite("migration/modules/08c_cutover_template.js")?;
    checks.contains(
        &template,
        "data-cutover-rollback-impact role=\"status\" aria-live=\"polite\"",
        "impact region is a live region",
    );
    let html = suite("migration/migration.html")?;
    let impact_at = html.find("08f2_cutover_impact.js");
    let safety_at = html.find("08f_cutover_render_safety.js");
    checks.ok(
        impact_at.is_some() && safety_at.is_some() && impact_at < safety_at,
        "assessment module loads before safety renderer",
    );
    let css = suite("migration/migration-cutover.css")?;
    checks.matches(
        &css,
        r"\.gb-mig-impact-group \.gb-mig-impact-owner[\s\S]*?grid-column: 1 / -1",
        "owner line spans the row",
    );
    checks.contains(&css, "min-block-size: 44px", "disclosure and refresh keep 44 px targets");
    checks.contains(&css, "overflow-wrap: anywhere", "long labels wrap instead of scrolling");
    checks.finish("4117_catalogs_layout")
}
