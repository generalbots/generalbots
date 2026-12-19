#[path = "resume_model.rs"]
mod resume_model;
use resume_model::{
    Projection, ReviewUi, Scope, Surface, DRY_RUN_STALE, STALE, UNAVAILABLE, UNVERIFIED,
};
use super::support::{locale_catalog, read, require_match, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

const REVIEW_KEYS: &[&str] = &[
    "migration-exec-review-resume",
    "migration-exec-review-checkpoint",
    "migration-exec-review-staged-retries",
    "migration-exec-review-retries-ready",
    "migration-exec-review-counts",
    "migration-exec-review-new",
    "migration-exec-review-loading",
    "migration-exec-review-ready",
    "migration-exec-review-stale",
    "migration-exec-review-unverified",
    "migration-exec-review-unavailable",
    "migration-exec-review-dry-run-stale",
];

fn catalog(locale: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let rx = match Regex::new(r"^([a-z0-9-]+) = (.*)$") {
        Ok(rx) => rx,
        Err(_) => return map,
    };
    for line in locale_catalog(locale, "migration.ftl").lines() {
        if let Some(caps) = rx.captures(line) {
            if let (Some(key), Some(value)) = (caps.get(1), caps.get(2)) {
                map.insert(key.as_str().to_string(), value.as_str().to_string());
            }
        }
    }
    map
}

fn placeholders(value: &str) -> Vec<String> {
    let rx = match Regex::new(r"\{[^}]+\}") {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    let mut tokens: Vec<String> = rx
        .find_iter(value)
        .map(|found| {
            let raw = found.as_str();
            raw.trim_matches(|ch| ch == '{' || ch == '}')
                .chars()
                .filter(|ch| *ch != '$' && !ch.is_whitespace())
                .collect()
        })
        .collect();
    tokens.sort();
    tokens
}

fn row_text(row: &resume_model::SurfaceRow) -> String {
    let retries = row.retries.clone().unwrap_or_default();
    format!("{} {} {} {}", row.surface, row.checkpoint, row.counts, retries)
}

fn projection_text(ui: &ReviewUi) -> String {
    let rows: Vec<String> = ui.rows.iter().map(row_text).collect();
    let note = ui.note.clone().unwrap_or_default();
    format!("{} {}", rows.join(" "), note)
}

#[test]
fn edge_4116_resume_review_revisions_scope_and_catalogs() {
    let module = suite("migration/modules/07e2_resume_review.js");
    let template = suite("migration/modules/07g2_exec_template.js");
    let css = suite("migration/migration-exec.css");
    let scope = Scope::initial();
    let base = Projection::initial();
    let mut ui = ReviewUi::new();

    ui.reset();
    ui.open_start(&scope);
    ui.open_resolve(Some(&base), &scope, "paused");
    assert_eq!(base.job_id, "job-4116");
    assert!(ui.generation > 0);
    assert!(!ui.panel_hidden, "review panel opens");
    assert!(ui.heading_focused, "heading receives focus");
    assert_eq!(ui.rows.len(), 2, "one row per surface");
    let files = row_text(&ui.rows[0]);
    let mail = row_text(&ui.rows[1]);
    assert!(files.contains("files") && mail.contains("mail"));
    assert!(files.contains("Last checkpoint:") && mail.contains("Last checkpoint:"));
    assert_ne!(files, mail, "checkpoint times stay independent");
    for needle in ["Confirmed 40", "Unresolved 2", "Untouched 20", "Skipped 0"] {
        assert!(files.contains(needle), "files row missing {needle}");
    }
    for needle in ["Confirmed 20", "Unresolved 3", "Untouched 15", "Queued retries: 2"] {
        assert!(mail.contains(needle), "mail row missing {needle}");
    }
    let note = ui.note.clone().unwrap_or_default();
    assert!(note.contains("New work outside the paused plan: 3"));
    assert!(!note.contains("103"), "new rows never fold into paused total");
    assert!(!ui.confirm_disabled, "verified review enables Resume");
    assert!(ui.status.contains("queued retries"));
    assert!(ui.bodies.is_empty(), "opening writes nothing");

    ui.confirm(&scope, "paused", &base, true);
    assert_eq!(ui.bodies.len(), 1, "confirmation carries revisions");
    assert_eq!(ui.bodies[0].checkpoint_revision, "checkpoint-rev-1");
    assert_eq!(ui.bodies[0].plan_revision, "plan-rev-1");
    assert!(ui.panel_hidden, "accepted continuation closes review");
    assert!(ui.rows.is_empty(), "closed review clears rows");
    assert!(ui.trigger_focused, "focus returns to Review resume");

    ui.reset();
    ui.open_start(&scope);
    ui.open_resolve(Some(&base), &scope, "paused");
    ui.close(false);
    assert!(ui.panel_hidden);
    assert_eq!(ui.preview_count, 1);
    assert!(ui.bodies.is_empty(), "viewing and leaving are read-only");

    let mutations: Vec<Box<dyn Fn(&mut Scope)>> = vec![
        Box::new(|s| s.job_id = "other".to_string()),
        Box::new(|s| s.source = "preview".to_string()),
        Box::new(|s| s.snapshot_id = "snap-8".to_string()),
        Box::new(|s| s.mapping_version = "map-4".to_string()),
        Box::new(|s| s.mapping_dirty = true),
    ];
    for mutate in mutations {
        ui.reset();
        ui.open_start(&scope);
        assert!(ui.confirm_disabled, "Resume stays disabled while reading");
        let mut changed = scope.clone();
        mutate(&mut changed);
        ui.open_resolve(Some(&base), &changed, "paused");
        assert_eq!(ui.status, STALE, "changed scope asks for refresh");
        assert!(ui.confirm_disabled);
        assert!(ui.rows.is_empty(), "no unverified cursor is painted");
    }

    ui.reset();
    ui.open_start(&scope);
    let mut changed_plan = Projection::initial();
    changed_plan.can_continue = false;
    changed_plan.plan_changed = true;
    ui.open_resolve(Some(&changed_plan), &scope, "paused");
    assert_eq!(ui.status, STALE);
    assert!(ui.confirm_disabled);
    assert!(ui.bodies.is_empty());

    ui.reset();
    ui.open_start(&scope);
    let mut dry_stale = Projection::initial();
    dry_stale.dry_run_stale = true;
    ui.open_resolve(Some(&dry_stale), &scope, "paused");
    assert_eq!(ui.status, DRY_RUN_STALE);
    assert!(ui.confirm_disabled);
    assert!(projection_text(&ui).contains("Confirmed 40"), "counts stay readable");
    ui.confirm(&scope, "paused", &dry_stale, true);
    assert!(ui.bodies.is_empty(), "stale dry run cannot resume");

    ui.reset();
    ui.open_start(&scope);
    let unavailable = Projection {
        job_id: "job-4116".to_string(),
        revision: "checkpoint-rev-1".to_string(),
        plan_revision: "plan-rev-1".to_string(),
        can_continue: false,
        plan_changed: false,
        dry_run_stale: false,
        newly_discovered: Some(0),
        surfaces: vec![Surface {
            surface: "mail".to_string(),
            checkpoint_at: None,
            confirmed: None,
            unresolved: Some(5),
            untouched: Some(35),
            skipped: Some(0),
            unknown: Some(0),
            queued_retries: Some(0),
        }],
    };
    ui.open_resolve(Some(&unavailable), &scope, "paused");
    assert_eq!(ui.status, UNVERIFIED);
    assert!(ui.confirm_disabled);
    let unknown_row = ui.rows.first().map(row_text).unwrap_or_default();
    assert!(unknown_row.contains("Last checkpoint: —"));
    assert!(unknown_row.contains("Confirmed —"));

    ui.reset();
    ui.open_start(&scope);
    ui.open_fail();
    assert_eq!(ui.status, UNAVAILABLE);
    assert!(ui.confirm_disabled);
    assert!(ui.rows.is_empty());

    ui.reset();
    ui.open_start(&scope);
    ui.open_resolve(Some(&base), &scope, "paused");
    let mut new_scope = scope.clone();
    new_scope.mapping_version = "map-9".to_string();
    ui.confirm(&new_scope, "paused", &base, true);
    assert!(ui.bodies.is_empty(), "stale review never writes");
    assert_eq!(ui.preview_count, 2, "stale review refreshes first");
    assert!(!ui.panel_hidden);
    assert!(!ui.confirm_disabled);

    ui.reset();
    ui.open_start(&scope);
    ui.open_resolve(Some(&base), &scope, "paused");
    ui.confirm(&scope, "paused", &base, false);
    assert_eq!(ui.bodies.len(), 1);
    assert_eq!(ui.preview_count, 2, "refused revision refreshes preview");
    assert!(!ui.panel_hidden, "operator keeps recovery path");
    assert!(!ui.confirm_disabled);

    let english = catalog("en");
    for key in REVIEW_KEYS {
        assert!(english.contains_key(*key), "en is missing {key}");
    }
    for locale in LOCALES {
        let messages = catalog(locale);
        for key in REVIEW_KEYS {
            let value = messages.get(*key).map(|s| s.as_str()).unwrap_or("");
            assert!(!value.is_empty(), "{locale} is missing {key}");
            assert_eq!(
                placeholders(value),
                placeholders(english.get(*key).map(|s| s.as_str()).unwrap_or("")),
                "{locale} changed placeholders of {key}"
            );
        }
    }
    for key in REVIEW_KEYS {
        if *key != "migration-exec-review-resume" {
            require_text(&module, key, "resume module uses key");
        }
    }
    require_match(&template, r"data-resume-review hidden", "panel starts hidden");
    require_match(
        &template,
        r#"data-resume-status role="status" aria-live="polite""#,
        "review status is announced",
    );
    require_match(
        &template,
        r#"id="migResumeReviewTitle"[^>]*tabindex="-1""#,
        "review heading takes focus",
    );
    require_text(&template, "data-exec-action=\"resume-refresh\"", "Refresh is offered");
    require_text(&template, "data-exec-action=\"resume-confirm\"", "Confirm is offered");
    require_text(&template, "migration-exec-review-resume", "trigger is localized");
    require_match(
        &css,
        r#"(?s)\n\[data-exec-action="resume"\],\s*\n\[data-resume-review\] \.gb-mig-btn \{\s*\n\s*min-block-size: 44px;"#,
        "resume controls stay 44px tall",
    );
    require_match(
        &css,
        r"(?s)\[data-resume-review\] \.gb-mig-cutover-list-item \{\s*\n\s*overflow-wrap: anywhere;",
        "localized counts wrap inside panel",
    );
    for name in ["07e2_resume_review.js", "07e_exec_controls.js", "07g2_exec_template.js"] {
        let source = read(&format!("botui/ui/suite/migration/modules/{name}"));
        assert!(source.lines().count() < 450, "{name} exceeds 450 lines");
    }
    let _ = ui.close_reconcile(&scope);
}
