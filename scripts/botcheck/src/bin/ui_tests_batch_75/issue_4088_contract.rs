use crate::project_fixture::{options_for, row_on, Fixture, MONDAY, NEXT_MONDAY, TUESDAY};
use crate::project_simulation::simulate;
use crate::project_types::{Assignment, Model, Preview};
use crate::project_view::{render_load_table, render_preview, render_stale, Panel};
use crate::support::{regex_matches, suite, Checks, LOCALES};
use regex::Regex;

pub fn check_contracts(
    fx: &Fixture,
    model: &Model,
    flexible: Option<&Preview>,
    critical: Option<&Preview>,
    checks: &mut Checks,
) {
    let html = render_load_table(model);
    checks.contains(&html, "project-load-row is-over", "table marks overloaded row");
    checks.contains(&html, "Workload by person and day", "table caption");
    checks.check(
        html.contains("6h") && html.contains("4h"),
        "table renders assigned and available hours",
    );
    checks.contains(&html, "project-load-over is-over", "table marks over cell");
    checks.check(
        html.contains(">Design") && html.contains(">Review"),
        "table renders task names",
    );
    checks.absent(&html, r">project-load-[a-z-]+<", "no raw catalogue key leaks into table");

    let mut unknown_assignments = fx.assignments.clone();
    unknown_assignments.push(Assignment {
        id: "unknown".to_string(),
        task_id: fx.launch.clone(),
        resource_id: fx.ana.clone(),
        units: 0.0,
        work_hours: 0.0,
        start_date: MONDAY.to_string(),
        end_date: MONDAY.to_string(),
    });
    let unknown_model = simulate(&fx.tasks, &fx.resources, &unknown_assignments, &options_for(fx));
    let unknown_html = render_load_table(&unknown_model);
    checks.contains(&unknown_html, "Missing estimate", "unknown table shows missing estimate");
    let mut holiday_opts = options_for(fx);
    holiday_opts.holidays = vec![MONDAY.to_string()];
    let holiday_model = simulate(&fx.tasks, &fx.resources, &fx.assignments, &holiday_opts);
    let holiday_html = render_load_table(&holiday_model);
    checks.contains(&holiday_html, ">Holiday<", "holiday table shows holiday badge");

    let preview_html = render_preview(flexible);
    checks.contains(&preview_html, "data-status=\"feasible\"", "preview renders feasible status");
    checks.contains(&preview_html, "Feasible", "preview renders feasible label");
    checks.check(
        preview_html.contains("Milestone") && preview_html.contains(NEXT_MONDAY),
        "preview renders milestone and date",
    );
    checks.check(
        preview_html.contains("Impacted tasks") && preview_html.contains("Review"),
        "preview renders impacted tasks",
    );
    checks.contains(&preview_html, "Total float", "preview renders total float");
    checks.absent(&preview_html, r">project-load-[a-z-]+<", "no raw catalogue key leaks into preview");

    let delay_html = render_preview(critical);
    checks.contains(&delay_html, "data-status=\"delay\"", "delay preview renders delay status");
    checks.contains(&delay_html, "Delays the milestone", "delay preview explains milestone delay");

    let stale_html = render_stale();
    checks.contains(
        &stale_html,
        "discarded because the project changed",
        "stale preview explains discard",
    );
    checks.check(!stale_html.contains("2026-"), "stale preview shows no dates");

    let mut panel = Panel::mount(
        fx.tasks.clone(),
        fx.resources.clone(),
        fx.assignments.clone(),
        options_for(fx),
        model,
        "rev-1".to_string(),
    );
    checks.check(panel.section_count == 1, "panel mounts once");
    checks.check(panel.row_count == 1, "panel renders one load row");
    checks.check(panel.over_row_count == 1, "panel renders one overloaded row");
    panel.candidate = fx.review.clone();
    panel.target = TUESDAY.to_string();
    panel.preview_click();
    checks.check(panel.preview_html.contains("Feasible"), "panel preview renders Feasible");
    checks.check(panel.preview_html.contains(NEXT_MONDAY), "panel preview renders milestone date");
    panel.discard_click();
    checks.check(panel.preview_html.is_empty(), "panel discard clears preview");

    for file in ["project-simulation.js", "project-simulation-preview.js"] {
        let source = suite(&format!("project/{file}"));
        checks.absent(&source, r"\bfetch\s*\(", &format!("{file} stays pure (fetch)"));
        checks.absent(&source, "XMLHttpRequest", &format!("{file} stays pure (xhr)"));
        checks.absent(&source, r"method\s*:", &format!("{file} stays pure (method)"));
    }
    let view_source = suite("project/project-simulation-view.js");
    checks.absent(
        &view_source,
        r#"method\s*:\s*["'](POST|PUT|PATCH|DELETE)"#,
        "view must not write",
    );
    checks.matches(&view_source, r#"fetchJson\("/api/tasks/"#, "view reads assignments per task");
    let page = suite("project/project.html");
    let state_at = page.find("project-state_a.js");
    for needle in [
        "project-simulation.js",
        "project-simulation-preview.js",
        "project-simulation-view.js",
    ] {
        let loaded_at = page.find(needle);
        checks.check(
            match (state_at, loaded_at) {
                (Some(state), Some(loaded)) => loaded > state,
                _ => false,
            },
            format!("{needle} loads after state module"),
        );
    }
    checks.contains(&page, "project-simulation.css", "stylesheet is linked");

    let css_raw = suite("project/project-simulation.css");
    let css = match Regex::new(r"/\*[\s\S]*?\*/") {
        Ok(pattern) => pattern.replace_all(&css_raw, "").into_owned(),
        Err(_) => css_raw,
    };
    checks.contains(
        &css,
        "repeat(auto-fit, minmax(min(100%, 18rem), 1fr))",
        "responsive grid uses auto-fit",
    );
    checks.contains(&css, "min-height: 44px", "controls use 44px height");
    checks.contains(&css, "overflow-x: auto", "table scrolls horizontally");
    checks.absent(&css, r"#[0-9a-fA-F]{3,6}\b", "no hardcoded colors in css");
    checks.contains(&css, "var(--id-focus)", "css uses focus identity token");

    let load_keys = [
        "project-load-title", "project-load-hint", "project-load-total-over",
        "project-load-over-days", "project-load-missing", "project-load-hours",
        "project-load-resource", "project-load-day", "project-load-assigned",
        "project-load-available", "project-load-over", "project-load-tasks",
        "project-load-empty", "project-load-table-caption", "project-load-reason-holiday",
        "project-load-reason-time-off", "project-load-reason-weekend",
        "project-load-candidate", "project-load-target", "project-load-preview-action",
        "project-load-discard", "project-load-select-empty", "project-load-status-feasible",
        "project-load-status-overload", "project-load-status-blocked", "project-load-status-delay",
        "project-load-status-unknown", "project-load-status-cycle", "project-load-status-invalid",
        "project-load-preview-title", "project-load-milestone", "project-load-load-line",
        "project-load-violation", "project-load-snapped", "project-load-critical-changed",
        "project-load-impacted", "project-load-task", "project-load-before",
        "project-load-after", "project-load-stale",
    ];
    for locale in LOCALES {
        let catalog = crate::support::read(&format!(
            "botlib/locales/{locale}/ui-apps-runtime.ftl"
        ));
        for key in load_keys {
            checks.matches(
                &catalog,
                &format!("(?m)^{key} = "),
                format!("{locale} misses {key}"),
            );
        }
    }
    let english = crate::support::read("botlib/locales/en/ui-apps-runtime.ftl");
    let portuguese = crate::support::read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    checks.contains(
        &english,
        "project-load-hint = Temporary preview — nothing is saved",
        "English hint keeps long label",
    );
    checks.contains(
        &portuguese,
        "project-load-hint = Prévia temporária — nada é salvo",
        "pt-BR hint keeps long label",
    );
    for text in [english.as_str(), portuguese.as_str()] {
        for token in ["$task", "$requested", "$predecessor", "$required"] {
            checks.check(
                text.contains(&format!("{{ {token} }}")),
                format!("catalogue carries {{ {token} }}"),
            );
        }
        checks.contains(text, "project-load-hours = { $hours }", "catalogue carries $hours");
    }
    let _ = row_on;
    let _ = regex_matches;
}
