//! Offline source contracts for issue #4294: a growth request lands in one
//! editable Goals plan, typed operations open the draft, contextual Chat
//! suggestions stay available and every locale catalog is complete.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn read_repo(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_default()
}

fn read_suite(relative: &str) -> String {
    read_repo(&format!("botui/ui/suite/{relative}"))
}

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

#[test]
fn typed_growth_plan_commands_are_registered_and_bound() -> Result<(), String> {
    let commands = read_repo(
        "botserver/src/apps/commands/app_commands_extra/table/system_store_and_media.rs",
    );
    ensure(
        commands.contains("\"goals.plan.draft\""),
        "goals.plan.draft is registered in the command catalog",
    )?;
    ensure(
        commands.contains("\"goals.plan.revenue.query\""),
        "goals.plan.revenue.query is registered in the command catalog",
    )?;
    ensure(
        commands.contains("app://goals?tab=growth-plan&plan_id={draft_id}"),
        "goals.plan.draft deep-links to the scoped draft",
    )?;
    ensure(
        commands.contains("zero committed objectives, projects, assignments, messages or active AutoTasks"),
        "goals.plan.draft advertises the zero-live-records preview contract",
    )?;

    let endpoints = read_repo(
        "botserver/src/apps/commands/verb_endpoints/table/browser_media_endpoints.rs",
    );
    ensure(
        endpoints.contains("\"goals.plan.draft\"")
            && endpoints.contains("\"/api/goals/growth-plan/draft\""),
        "goals.plan.draft binds the registered growth-plan draft route",
    )?;
    ensure(
        endpoints.contains("\"goals.plan.revenue.query\"")
            && endpoints.contains("\"/api/goals/growth-plan/revenue/query\""),
        "goals.plan.revenue.query binds the read-only revenue route",
    )?;
    ensure(
        endpoints.contains("&[(\"query\", \"question\")]"),
        "the read-only query verb maps query to the handler's question field",
    )?;
    Ok(())
}

#[test]
fn goals_hints_and_deep_link_cover_growth_plan_state() -> Result<(), String> {
    let hints = read_repo("botserver/src/apps/commands/deep_link_params_for_app.rs");
    ensure(
        hints.contains("Plan from a goal (goals.plan.draft)")
            && hints.contains("goals.plan.revenue.query")
            && hints.contains("never simulate a chain of form submissions")
            && hints.contains("New Objective"),
        "Goals UI hint teaches typed operations and keeps simple objective creation",
    )?;
    for key in ["plan_id", "revision", "period", "branch_id", "detail_unit", "mode"] {
        ensure(
            hints.contains(&format!("key: \"{key}\"")),
            &format!("goals deep link declares {key}"),
        )?;
    }
    Ok(())
}

#[test]
fn goals_ui_has_localized_plan_entry_and_typed_preview() -> Result<(), String> {
    let html = read_repo("botui/ui/suite/goals/goals.html");
    ensure(
        html.lines().count() <= 450,
        "goals.html stays under the 450-line limit",
    )?;
    ensure(
        html.contains("id=\"goals-plan-from-goal-btn\"")
            && html.contains("data-i18n=\"goals-plan-from-goal\""),
        "Goals has a localized Plan from a goal entry",
    )?;
    ensure(
        !html.contains("hx-post=\"/api/goals/ai/suggest\""),
        "the AI Suggestions button no longer swaps raw JSON through HTMX",
    )?;
    ensure(
        html.contains("modules/19b_ai_suggest.js")
            && html.contains("modules/20_growth_plan.js")
            && html.contains("modules/20b_growth_plan_view.js")
            && html.contains("modules/20c_growth_plan_draft.js")
            && html.contains("modules/20d_growth_plan_actions.js")
            && html.contains("goals-growth-plan.css"),
        "Goals loads the split growth-plan and AI-suggestion modules",
    )?;
    for module in [
        "20_growth_plan.js",
        "20b_growth_plan_view.js",
        "20c_growth_plan_draft.js",
        "20d_growth_plan_actions.js",
        "19b_ai_suggest.js",
    ] {
        ensure(
            read_suite(&format!("goals/modules/{module}")).lines().count() <= 450,
            &format!("{module} stays under the 450-line limit"),
        )?;
    }

    let shell = read_suite("goals/modules/02_shell.js");
    ensure(
        shell.contains("view !== \"growth-plan\"")
            && shell.contains("app.loadGrowthPlanDraft()"),
        "growth-plan view renders from JSON instead of the generic HTMX fragment",
    )?;

    let mut plan = read_suite("goals/modules/20_growth_plan.js");
    plan.push_str(&read_suite("goals/modules/20b_growth_plan_view.js"));
    plan.push_str(&read_suite("goals/modules/20c_growth_plan_draft.js"));
    plan.push_str(&read_suite("goals/modules/20d_growth_plan_actions.js"));
    for needle in [
        "/api/goals/growth-plan/draft",
        "/api/goals/growth-plan/revenue/query",
        "method: \"PUT\"",
        "plan_id: G.currentDraft.draft_id",
        "sessionStorage",
        "goals-plan-provisional",
        "goals-plan-no-live-records",
        "goals-plan-unresolved",
        "goals-plan-manual-action",
        "growth_plan_forbidden",
        "growth_plan_conflict",
        "detail_unit",
        "branch_id",
    ] {
        ensure(plan.contains(needle), &format!("growth-plan UI includes {needle}"))?;
    }
    ensure(
        plan.contains("escapeHtml") && !plan.contains("JSON.stringify(draft"),
        "the preview renders typed fields safely, not raw JSON",
    )?;
    Ok(())
}

#[test]
fn ai_suggestion_button_handles_the_typed_json_response() -> Result<(), String> {
    let script = read_suite("goals/modules/19b_ai_suggest.js");
    for needle in [
        "/api/goals/ai/suggest",
        "response.json()",
        "payload.dry_run !== true",
        "ai_not_configured",
        "goals-ai-error-not-configured",
        "goals-ai-title",
        "goals-ai-manual",
    ] {
        ensure(script.contains(needle), &format!("AI suggestion UI handles {needle}"))?;
    }
    ensure(
        script.contains("escapeHtml"),
        "AI suggestion drafts render escaped typed fields",
    )?;
    Ok(())
}

#[test]
fn contextual_chat_has_localized_goal_suggestions() -> Result<(), String> {
    let chat = read_suite("js/entity-chat.js");
    for key in [
        "entity-chat-goals-breakdown",
        "entity-chat-goals-initiatives",
        "entity-chat-goals-assign",
        "entity-chat-goals-objective",
        "entity-chat-goals-revenue",
    ] {
        ensure(chat.contains(key), &format!("Chat contextual catalog includes {key}"))?;
    }
    ensure(
        chat.contains("goals: [") && chat.contains("Break down this goal into projects and tasks"),
        "Goals activation exposes contextual Chat suggestions",
    )?;
    Ok(())
}

#[test]
fn growth_plan_backend_routes_and_interpretation_stay_connected() -> Result<(), String> {
    let routes = read_repo("botserver/crates/botanalytics/src/goals/growth_plan/mod.rs");
    ensure(
        routes.contains("/api/goals/growth-plan/draft")
            && routes.contains("/api/goals/growth-plan/revenue/query"),
        "growth-plan draft and read-only revenue routes exist",
    )?;
    let intent = read_repo("botserver/crates/botanalytics/src/goals/growth_plan/intent.rs");
    for needle in [
        "detalhe apenas ",
        "quanto faturamos",
        "aument",
        "increase",
        "detail only ",
        "ReadOnlyRevenueQuery",
        "RequestKind::DetailOnly",
    ] {
        ensure(intent.contains(needle), &format!("intent parser covers {needle}"))?;
    }
    let handlers = read_repo("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    ensure(
        handlers.contains("apply_detail_filter(&mut updated")
            && handlers.contains("RequestKind::Cancel")
            && handlers.contains("RequestKind::ReadOnlyRevenueQuery"),
        "same-draft detail, cancellation and read-only routing stay handled",
    )?;
    Ok(())
}

#[test]
fn all_locale_catalogs_include_goals_growth_plan_keys() -> Result<(), String> {
    let goals_keys = [
        "goals-plan-from-goal",
        "goals-plan-title",
        "goals-plan-hint",
        "goals-plan-tab",
        "goals-plan-intent",
        "goals-plan-intent-placeholder",
        "goals-plan-create",
        "goals-plan-open-chat",
        "goals-plan-refine-placeholder",
        "goals-plan-refine",
        "goals-plan-cancel",
        "goals-plan-save",
        "goals-plan-saved",
        "goals-plan-created",
        "goals-plan-loading",
        "goals-plan-no-live-records",
        "goals-plan-provisional",
        "goals-plan-metric",
        "goals-plan-change",
        "goals-plan-comparison-period",
        "goals-plan-target-period",
        "goals-plan-scope",
        "goals-plan-baseline",
        "goals-plan-baseline-missing",
        "goals-plan-target",
        "goals-plan-branch",
        "goals-plan-revision",
        "goals-plan-not-provided",
        "goals-plan-unresolved",
        "goals-plan-contributions",
        "goals-plan-empty-contributions",
        "goals-plan-amount",
        "goals-plan-rationale",
        "goals-plan-initiatives",
        "goals-plan-empty-initiatives",
        "goals-plan-work-items",
        "goals-plan-empty-work",
        "goals-plan-work-title",
        "goals-plan-unassigned",
        "goals-plan-read-only-title",
        "goals-plan-read-only-hint",
        "goals-plan-cancelled",
        "goals-plan-manual-title",
        "goals-plan-manual-hint",
        "goals-plan-manual-action",
        "goals-plan-error-intent",
        "goals-plan-error-forbidden",
        "goals-plan-error-not-found",
        "goals-plan-error-conflict",
        "goals-plan-error-invalid",
        "goals-plan-error-generic",
        "goals-plan-error-unavailable",
        "goals-plan-ai-unavailable",
        "goals-plan-automation-disabled",
        "goals-plan-insufficient-permissions",
        "goals-ai-manual",
        "goals-ai-confidence",
        "goals-ai-key-results",
        "goals-ai-target",
    ];
    let chat_keys = [
        "entity-chat-goals-breakdown",
        "entity-chat-goals-initiatives",
        "entity-chat-goals-assign",
        "entity-chat-goals-objective",
        "entity-chat-goals-revenue",
    ];
    for locale in LOCALES {
        let goals = read_repo(&format!("botlib/locales/{locale}/goals.ftl"));
        for key in goals_keys {
            ensure(
                goals.contains(&format!("\n{key} = ")) || goals.starts_with(&format!("{key} = ")),
                &format!("{locale} goals.ftl is missing {key}"),
            )?;
        }
        let chat = read_repo(&format!("botlib/locales/{locale}/entity-chat.ftl"));
        for key in chat_keys {
            ensure(
                chat.contains(&format!("\n{key} = ")) || chat.starts_with(&format!("{key} = ")),
                &format!("{locale} entity-chat.ftl is missing {key}"),
            )?;
        }
    }
    Ok(())
}
