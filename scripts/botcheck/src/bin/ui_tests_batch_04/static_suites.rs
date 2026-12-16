//! Static repository checks ported from batch 04 of the botui offline tests.

#![allow(dead_code)]

use super::{between, ordered, read_rel, Checks};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn re_match(pattern: &str, text: &str) -> bool {
    Regex::new(pattern)
        .unwrap_or_else(|error| panic!("invalid regex {pattern}: {error}"))
        .is_match(text)
}

fn product_value<'a>(text: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or("")
}

fn csv_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn read_under(root: &Path, prefix: &str, files: &[&str]) -> String {
    files
        .iter()
        .map(|file| read_rel(root, &format!("{prefix}{file}")))
        .collect::<Vec<_>>()
        .join("\n")
}

// ── botui/tests/delayed_work_authorization.test.js ──────────────────────────

pub fn delayed_work_authorization_checks(root: &Path) -> Checks {
    const DECISION: &str = "botserver/crates/botautomation/src/delayed_authorization.rs";
    const SCHEDULER: &str = "botserver/crates/botautomation/src/scheduler.rs";
    const QUEUE_TEST: &str = "botserver/crates/botautomation/tests/delayed_work_queue.rs";
    const QUEUE_SUPPORT: &str = "botserver/crates/botautomation/tests/support/mod.rs";

    let mut checks = Checks::new();
    let decision = read_rel(root, DECISION);
    let scheduler = read_rel(root, SCHEDULER);
    let queue = format!(
        "{}\n{}",
        read_rel(root, QUEUE_SUPPORT),
        read_rel(root, QUEUE_TEST)
    );

    // The persisted scope and the fail-closed decision.
    checks.check(
        decision.contains("pub struct DelayedWorkScope"),
        "the persisted delayed-work scope is a typed struct",
    );
    for field in ["owner_user_id", "org_id", "branch_id"] {
        checks.check(
            decision.contains(field),
            format!("DelayedWorkScope carries {field}"),
        );
    }
    checks.check(
        decision.contains("pub enum Refusal"),
        "refusals are typed, not strings",
    );
    for refusal in [
        "Disabled",
        "MissingOwner",
        "MissingOrg",
        "BotMissing",
        "OrgChanged",
        "BranchChanged",
    ] {
        checks.check(
            decision.contains(refusal),
            format!("Refusal has {refusal}"),
        );
    }
    checks.check(
        decision.contains("pub fn delayed_work_is_authorized("),
        "the delayed-work decision is a pure function",
    );

    let auth = between(
        &decision,
        "pub fn delayed_work_is_authorized(",
        "#[cfg(test)]",
    );
    ordered(
        &mut checks,
        auth,
        &[
            "if !enabled {",
            "return Err(Refusal::Disabled);",
            "if scope.owner_user_id.is_nil() {",
            "return Err(Refusal::MissingOwner);",
            "let Some(schedule_org) = scope.org_id else {",
            "return Err(Refusal::MissingOrg);",
            "let Some((bot_org, bot_branch)) = bot_scope else {",
            "return Err(Refusal::BotMissing);",
            "if bot_org != schedule_org {",
            "return Err(Refusal::OrgChanged);",
            "if scope.branch_id.is_some_and(|branch| branch != bot_branch) {",
            "return Err(Refusal::BranchChanged);",
            "Ok(())",
        ],
        "delayed decision",
    );

    checks.check(
        !Regex::new(r"\bunwrap\(").unwrap().is_match(auth),
        "the delayed decision never unwraps a missing scope",
    );

    // Refusal codes are safe for logs: stable, prefixed and free of ids.
    let codes = between(
        &decision,
        "pub fn code(self) -> &'static str {",
        "/// Decides whether a due schedule may still run.",
    );
    checks.check(
        codes.contains("\"schedule-"),
        "refusal codes share a stable prefix",
    );
    checks.check(
        !codes.contains("to_string()"),
        "refusal codes cannot interpolate ids",
    );

    // Focused Rust unit tests present even though they cannot run here.
    for test in [
        "fn an_unchanged_owned_scope_may_fire()",
        "fn a_disabled_or_orphaned_row_never_fires()",
        "fn a_deleted_bot_blocks_the_run()",
        "fn moving_the_bot_or_the_owner_to_another_tenant_revokes_the_schedule()",
        "fn a_legacy_row_without_a_branch_is_gated_by_org_and_owner()",
        "fn refusal_codes_are_stable_and_do_not_carry_ids()",
    ] {
        checks.check(
            decision.contains(test),
            format!("focused unit test exists: {test}"),
        );
    }

    // The scheduler reads the bot scope at fire time.
    checks.check(
        scheduler.contains("fn bot_scope_for_schedule("),
        "the bot scope is read at execution time",
    );
    checks.check(
        scheduler.contains("b::bots")
            && scheduler.contains(".select((b::org_id, b::branch_id))"),
        "the live bot row supplies org and branch, not the stored schedule row",
    );

    let fire = between(&scheduler, "fn fire_schedule(", "pub fn spawn_scheduler(");
    ordered(
        &mut checks,
        fire,
        &[
            "let scope = DelayedWorkScope::new(schedule.owner_user_id, schedule.org_id, schedule.branch_id);",
            "let bot_scope = match bot_scope_for_schedule(state, schedule.bot_id) {",
            "skipping due schedule",
            "if let Err(refusal) = delayed_work_is_authorized(schedule.enabled, scope, bot_scope) {",
            "disable_schedule(&mut *conn, schedule.id);",
            "let new_run = NewAgentRun {",
            "diesel::insert_into(agent_runs::dsl::agent_runs)",
            "tokio::spawn(crate::engine::execute_run(state.clone(), run_id));",
        ],
        "fire_schedule",
    );

    checks.check(
        fire.contains("if let Err(e) = diesel::insert_into(agent_runs::dsl::agent_runs)"),
        "a run is inserted only in the authorized branch",
    );
    let fire_auth = fire.find("delayed_work_is_authorized").map(|i| i as isize).unwrap_or(-1);
    let fire_insert = fire
        .find("diesel::insert_into(agent_runs::dsl::agent_runs)")
        .map(|i| i as isize)
        .unwrap_or(-1);
    checks.check(
        fire_auth < fire_insert,
        "authorization precedes the queued run",
    );
    checks.check(
        fire.find("execute_run").map(|i| i as isize).unwrap_or(-1)
            > fire
                .find("insert_into(agent_runs")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "execution starts only after the queued run is committed",
    );

    let due = between(&scheduler, "fn due_schedules(", "fn fire_schedule(");
    checks.check(
        due.contains("agent_schedules::dsl::enabled.eq(true)"),
        "disabled rows are never selected",
    );
    checks.check(
        due.contains("agent_schedules::dsl::next_run_at.le(now)"),
        "only due rows fire",
    );
    checks.check(due.contains("limit(25)"), "a tick processes a bounded batch");

    // DB-free approved-job queue evidence (#3573 acceptance).
    checks.check(
        queue.contains("struct JobBinding"),
        "a job binds a reviewed action, revision and destination",
    );
    for field in ["action", "input_revision", "destination"] {
        checks.check(
            queue.contains(&format!("{field}: String")),
            format!("JobBinding carries {field}"),
        );
    }
    checks.check(
        queue.contains("enum ApprovalState"),
        "approval cancellation is a typed state",
    );
    for approval in ["Approved", "Missing", "Canceled"] {
        checks.check(
            queue.contains(approval),
            format!("ApprovalState has {approval}"),
        );
    }
    checks.check(queue.contains("enum JobState"), "job states are typed");
    for state in ["Blocked", "ReapprovalNeeded", "Canceled", "Completed"] {
        checks.check(queue.contains(state), format!("JobState has {state}"));
    }
    checks.check(
        queue.contains("struct FakeQueue"),
        "a fake queue persists jobs without a database",
    );
    for store in [
        "jobs: HashMap",
        "results: HashMap",
        "writes: Vec",
        "deliveries: Vec",
        "audit: Vec",
    ] {
        checks.check(
            queue.contains(store),
            format!("the fake queue keeps {store}"),
        );
    }

    let authorize = between(&queue, "fn authorize(", "fn execute(");
    ordered(
        &mut checks,
        authorize,
        &[
            "delayed_work_is_authorized(job.enabled, job.scope, at.bot_scope)",
            "ApprovalState::Missing",
            "ApprovalState::Canceled",
            "if at.permission_revoked {",
            "if at.binding != job.binding {",
            "Decision::Run",
        ],
        "job authorization",
    );

    let execute = between(&queue, "fn execute(", "fn idempotency_key(");
    ordered(
        &mut checks,
        execute,
        &[
            "Transition::Claimed",
            "let at_claim = Self::authorize(&job, claim);",
            "Transition::Authorized",
            "let before_write = Self::authorize(&job, before_effect);",
            "idempotency_key(&job)",
            "self.results.get(&key)",
            "self.writes.push(result.clone())",
            "Transition::Completed",
        ],
        "fake queue execution",
    );
    checks.check(
        execute
            .find("let at_claim = Self::authorize")
            .map(|i| i as isize)
            .unwrap_or(-1)
            < execute
                .find("self.writes.push")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "authorization precedes the write",
    );
    checks.check(
        execute
            .find("let before_write = Self::authorize")
            .map(|i| i as isize)
            .unwrap_or(-1)
            < execute
                .find("self.writes.push")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "a second check precedes the consequential side effect",
    );

    let audit = between(&queue, "struct AuditEvent", "enum Decision");
    ordered(
        &mut checks,
        audit,
        &[
            "struct AuditEvent",
            "transition: Transition,",
            "reason: &'static str,",
            "fn code(&self) -> &'static str",
        ],
        "audit event",
    );
    checks.check(
        queue.contains("self.audit.push"),
        "each transition appends exactly one audit event",
    );

    for test in [
        "fn a_job_binds_the_approved_action_revision_and_destination()",
        "fn an_unchanged_approved_job_runs_once()",
        "fn a_changed_scope_blocks_the_run_and_writes_nothing()",
        "fn a_revoked_permission_blocks_before_the_side_effect()",
        "fn a_canceled_approval_never_runs()",
        "fn a_changed_binding_requires_reapproval()",
        "fn a_retry_commits_exactly_one_result()",
        "fn every_transition_appends_one_audit_event()",
    ] {
        checks.check(
            queue.contains(test),
            format!("DB-free queue test exists: {test}"),
        );
    }

    // Honest acceptance tracker.
    let mut missing: Vec<&str> = Vec::new();
    if !queue.contains("input_revision") {
        missing.push("immutable input revision binding");
    }
    if !queue.contains("destination") {
        missing.push("destination binding");
    }
    if !queue.contains("ApprovalState::Canceled") {
        missing.push("approval cancellation state");
    }
    if !queue.contains("DuplicateSuppressed") {
        missing.push("retry de-duplication");
    }
    if !queue.contains("struct AuditEvent") {
        missing.push("per-transition audit event");
    }
    checks.check_with(
        missing.is_empty(),
        "every #3573 acceptance item has DB-free evidence",
        missing.join(", "),
    );
    println!(
        "delayed_work_authorization gaps: {}",
        if missing.is_empty() {
            "none".to_string()
        } else {
            missing.join(", ")
        }
    );

    checks
}

// ── botui/tests/desktop_surfaces.test.js ────────────────────────────────────

pub fn desktop_surfaces_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();

    let product = read_rel(root, "botserver/.product.desktop-local");
    let default_product = read_rel(root, "botserver/.product");
    let chat_partial = read_rel(root, "botui/ui/suite/partials/chat.html");
    let settings_html = read_rel(root, "botui/ui/suite/settings/index.html");
    let settings_js = read_under(
        root,
        "botui/ui/suite/settings/",
        &[
            "main/01_state.js",
            "main/02_edition.js",
            "main/03_oauth.js",
            "main/04_current_user.js",
            "main/05_ui_bindings.js",
            "main/06_users_groups.js",
            "main/07_appearance.js",
            "main/08_preview.js",
            "main/99_init.js",
        ],
    );
    let catalog_types = read_rel(root, "botserver/src/apps/integration_catalog/types.rs");
    let llm_providers = read_rel(root, "botserver/src/apps/integration_catalog/providers/llm.rs");
    let cargo_toml = read_rel(root, "botserver/Cargo.toml");
    let pipeline_exec = read_under(
        root,
        "botserver/src/core/bot/pipeline/exec/",
        &["mod.rs", "context.rs", "finish.rs"],
    );
    let desktop = read_rel(root, "botui/ui/suite/desktop.html");
    let taskbar_css = read_rel(root, "botui/ui/suite/css/desktop/taskbar.css");
    let base_js = read_rel(root, "botui/ui/suite/js/base/01_product_config.js");
    let composer_css = read_rel(root, "botui/ui/suite/chat/chat-composer.css");
    let window_manager = read_under(
        root,
        "botui/ui/suite/js/window-manager/",
        &[
            "01_registry.js",
            "02_class_core.js",
            "03_window_chrome.js",
            "04_window_state.js",
            "05_start_menu.js",
            "06_deeplinks.js",
            "07_status_a_core.js",
            "07_status_b_render.js",
            "07_status_c_events.js",
            "99_init.js",
        ],
    );
    let sidebar_sections = read_rel(root, "botui/ui/suite/js/sidebar-sections.js");

    let product_apps = csv_list(product_value(&product, "apps"));
    let expected_always = [
        "chat",
        "drive",
        "browser",
        "clock",
        "jukebox",
        "player",
        "calculator",
        "notes",
        "notepad",
        "photos",
        "timer",
        "weather",
        "integrations",
        "docs",
        "sheet",
        "slides",
        "paper",
        "xrm",
        "billing",
        "products",
        "tasks",
        "calendar",
        "mail",
        "translation",
    ];
    checks.check(
        expected_always
            .iter()
            .all(|app| product_apps.iter().any(|candidate| candidate.as_str() == *app))
            && product_apps
                .iter()
                .all(|app| expected_always.iter().any(|candidate| *candidate == app.as_str())),
        "desktop profile always list matches the #1811 split",
    );
    checks.check(
        re_match(r"(?m)^hidden_apps=research,sources\s*$", &product),
        "desktop profile hides Research and the sources surface",
    );
    let product_preview = csv_list(product_value(&product, "preview_apps"));
    checks.check(
        ["analytics", "canvas", "automations", "goals", "people", "vibe"]
            .iter()
            .all(|app| {
                product_preview
                    .iter()
                    .any(|candidate| candidate.as_str() == *app)
            }),
        "desktop profile moves non-essential apps to Preview mode",
    );
    checks.check(
        !product_preview.iter().any(|app| app.as_str() == "sheet"),
        "sheet stays always visible, not preview",
    );
    checks.check(
        base_js.contains("function isAppHidden"),
        "hidden_apps has a client helper",
    );
    checks.check(
        re_match(r"!isAppHidden\(a\)", &base_js),
        "enabled apps are filtered through hidden_apps",
    );
    checks.check(
        re_match(r"isAppHidden\(appName\)", &base_js),
        "nav items are filtered through hidden_apps",
    );
    checks.check(
        re_match(
            r"if \(!Array\.isArray\(window\.productConfig\.apps\)\)",
            &base_js,
        ),
        "a declared product app set is authoritative (no forced editor/sheet)",
    );
    checks.check(
        !base_js.contains("coreApps"),
        "the client never injects apps the product file did not list",
    );
    checks.check(
        re_match(r"window\.isAppHidden\(id\)", &window_manager),
        "the window manager refuses to open a hidden app",
    );
    checks.check(
        window_manager.contains("This application is not part of this edition"),
        "hidden app shows a clear not-available message",
    );

    checks.check(
        !re_match(r#"label:\s*"Vibe",\s*\n\s*run:"#, &sidebar_sections),
        "no unconditional Vibe quick action remains",
    );
    checks.check(
        re_match(r#"label:\s*tr\("chat-new-conversation""#, &sidebar_sections),
        "the sidebar keeps its chat quick action",
    );

    checks.check(
        re_match(r#"data-i18n-placeholder="taskbar-search""#, &desktop),
        "search placeholder is locale-driven through taskbar-search",
    );
    checks.check(
        !desktop.contains("Search apps, people, products"),
        "old placeholder is gone",
    );
    checks.check(
        re_match(r"search_enabled === false", &read_rel(root, "botui/ui/suite/desktop-inline/06_taskbar_search.js"))
            && desktop.contains("taskbarSearchWrap"),
        "search field is removed when search is disabled",
    );

    let tray_section = between(&desktop, r#"class="taskbar-tray""#, "</footer>");
    checks.check(
        !tray_section.contains("trayControlCenter"),
        "Control Center tray button is gone",
    );
    checks.check(
        !tray_section.contains("trayMissionControl"),
        "Mission Control tray button is gone",
    );
    checks.check(
        !tray_section.contains("trayVirtualDesktops"),
        "Virtual Desktops tray button is gone",
    );
    checks.check(
        tray_section.contains("trayNotifications"),
        "notifications button remains",
    );
    checks.check(
        tray_section.contains("trayLock")
            || read_rel(root, "botui/ui/suite/desktop-inline/08c_os_lock.js").contains("trayLock"),
        "lock button remains (injected by 08c_os_lock.js)",
    );

    let taskbar_rules = Regex::new(r"/\*[\s\S]*?\*/")
        .unwrap()
        .replace_all(&taskbar_css, "")
        .into_owned();
    checks.check(desktop.contains("taskbar-shell"), "taskbar has a real content wrapper");
    checks.check(
        !re_match(r"min-width:\s*420px", &taskbar_rules),
        "no 420px reserved dock width",
    );
    checks.check(
        re_match(r"\.toolbar-v15 \.taskbar-shell", &taskbar_rules),
        "dock wrapper has its own rule",
    );

    checks.check(
        !re_match(r"toggleControlCenter|toggleMissionControl|toggleVirtualDesktops", &desktop),
        "no handlers reference the removed tray buttons",
    );

    let default_preview = product_value(&default_product, "preview_apps");
    checks.check(
        !default_preview
            .split(',')
            .map(str::trim)
            .any(|app| app == "research"),
        "default product does not advertise Research, even in Preview mode",
    );

    checks.check(
        !chat_partial.contains("publicSignupCta"),
        "chat no longer renders a signup CTA",
    );
    checks.check(
        !re_match(r"(?i)free account", &chat_partial),
        "chat has no create-a-free-account copy",
    );

    checks.check(
        chat_partial.contains("chat-composer.css"),
        "chat loads the composer stylesheet",
    );
    checks.check(
        re_match(r"border-radius:\s*(999px|var\(--id-radius-pill\))", &composer_css),
        "composer is a rounded capsule",
    );
    checks.check(
        re_match(
            r"scroll-snap-type:\s*x proximity",
            &read_rel(root, "botui/ui/suite/chat/chat-composer-toggle.css"),
        ),
        "suggestion chips scroll horizontally",
    );
    checks.check(
        re_match(r"@media \(max-width: 640px\)", &composer_css),
        "composer has a narrow-screen layout",
    );

    checks.check(
        !settings_html.contains("llm-providers-list"),
        "settings no longer duplicates the LLM provider list",
    );
    checks.check(
        re_match(r"Category::Llm", &llm_providers),
        "LLM seeds use the dedicated LLM category",
    );
    checks.check(
        re_match(r#"Llm => "LLM Providers""#, &catalog_types),
        "the catalog exposes an LLM Providers category",
    );
    checks.check(
        re_match(
            r#"categoryOrder = \[[\s\S]*?"llm""#,
            &read_rel(root, "botui/ui/suite/integrations/modules/01_state.js"),
        ),
        "integrations renders the LLM category first",
    );

    checks.check(
        re_match(r"function applyEditionVisibility", &settings_js),
        "settings has an edition visibility filter",
    );
    checks.check(
        re_match(
            r#"\["billing", "vibe"\]\.forEach\(hideSettingsSection\)"#,
            &settings_js,
        ),
        "billing and vibe are hidden in the slim edition",
    );
    checks.check(
        !re_match(r#"\["billing", "vibe", "integrations"\]\.forEach"#, &settings_js),
        "integrations stays visible for MCP management (#1675)",
    );
    checks.check(
        re_match(r"data-admin-only", &settings_js),
        "administration entries are hidden in the slim edition",
    );

    let partials_dir = root.join("botui/ui/suite/settings/partials");
    let mut partial_paths: Vec<_> = fs::read_dir(&partials_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", partials_dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    partial_paths.sort();
    let settings_partials = partial_paths
        .iter()
        .map(|path| fs::read_to_string(path).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    let settings_all = format!("{settings_html}\n{settings_partials}");
    let nav_re = Regex::new(r##"<a href="#([a-z-]+)"[^>]*class="nav-item"##).unwrap();
    let nav_ids: Vec<String> = nav_re
        .captures_iter(&settings_all)
        .filter_map(|captures| captures.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let missing_sections: Vec<&str> = nav_ids
        .iter()
        .map(String::as_str)
        .filter(|id| *id != "integrations" && *id != "about")
        .filter(|id| !settings_all.contains(&format!("id=\"{id}-section\"")))
        .collect();
    checks.check(nav_ids.len() > 5, "settings has a navigation rail");
    checks.check_with(
        missing_sections.is_empty(),
        format!(
            "every settings nav item targets a rendered section{}",
            if missing_sections.is_empty() {
                String::new()
            } else {
                format!(": {}", missing_sections.join(", "))
            }
        ),
        "",
    );
    checks.check(
        re_match(r"window\.selectLanguage = function", &settings_js),
        "language switch is wired",
    );
    checks.check(
        re_match(r"window\.setTheme = function", &settings_js),
        "theme switch is wired",
    );
    checks.check(
        re_match(r"function bindToggles", &settings_js)
            && re_match(r"function loadSavedSettings", &settings_js),
        "preference toggles load and persist",
    );

    checks.check(
        re_match(r"web-search = \[[^\]]*dep:botresearch", &cargo_toml),
        "web-search feature compiles botresearch",
    );
    checks.check(
        re_match(r#"desktop-local = \[[\s\S]*?"all-apps""#, &cargo_toml),
        "desktop-local compiles every app",
    );
    checks.check(
        re_match(
            r#"any\(feature = "research", feature = "web-search"\)"#,
            &pipeline_exec,
        ),
        "pipeline honours web-search without the Research app",
    );

    checks.check(
        re_match(
            r#"pane\.setAttribute\("role", "region"\)"#,
            &read_rel(root, "botui/ui/suite/js/widget-registry.js"),
        ),
        "widget pane has a region role for its aria-label",
    );
    let tabs_js = read_rel(root, "botui/ui/suite/chat/modules/20_tabs.js");
    let tab_css = format!(
        "{}{}",
        read_rel(root, "botui/ui/suite/chat/chat-workspace-tabs.css"),
        read_rel(
            root,
            "botui/ui/suite/chat/chat-workspace-tabs-partials/01_gb-tab-strip.css"
        )
    );
    checks.check(
        tabs_js.contains(r#"role="tablist""#),
        "tabs render inside a tablist",
    );
    checks.check(
        !re_match(r#"strip\.setAttribute\("role", "tablist"\)"#, &tabs_js),
        "the strip itself is not the tablist (buttons would be illegal children)",
    );
    checks.check(
        re_match(
            r"\.gb-tab-close\s*\{[^}]*min-width:\s*24px[^}]*min-height:\s*24px",
            &tab_css,
        ),
        "tab close target is at least 24x24 px",
    );

    let assistant_shell_switch =
        read_rel(root, "botui/ui/suite/assistant/modules/09d_settings_shell.js");
    let settings_preview = read_rel(root, "botui/ui/suite/settings/main/08_preview.js");
    checks.check(
        re_match(r"preview=all", &assistant_shell_switch),
        "assistant Preview opens the windowed suite with all apps",
    );
    checks.check(
        re_match(r#"gb-preview-mode",\s*"1""#, &assistant_shell_switch),
        "assistant Preview turns Preview mode on before switching shells",
    );
    checks.check(
        re_match(r"WM\.previewAll = readPreviewAllFlag\(\)", &window_manager),
        "window manager reads the preview=all flag",
    );
    checks.check(
        re_match(r"if \(!previewAll && a\.hidden === true\) return", &window_manager),
        "preview=all bypasses the product hidden_apps list",
    );
    checks.check(
        re_match(r#"gb-shell-override",\s*"assistant""#, &settings_preview),
        "suite Settings can still switch back to the assistant shell",
    );
    checks.check(
        re_match(r#"gb-shell-override",\s*"desktop""#, &assistant_shell_switch),
        "assistant Settings can still switch back to the windowed suite",
    );

    checks
}

// ── botui/tests/fragment_escaping_regression.test.js ────────────────────────

pub fn fragment_escaping_regression_checks(root: &Path) -> Checks {
    const GUARDS: &[(&str, &[&str])] = &[
        (
            "crates/botsettings/src/settings_oauth/oauth_accounts_list.rs",
            &[
                "html_escape(display)",
                "html_escape(email)",
                "html_escape(provider)",
            ],
        ),
        (
            "crates/botemail/src/handlers/htmx/search_emails_htmx.rs",
            &[
                "html_escape(query)",
                "html_escape(&row.from_address)",
                "html_escape(&row.subject)",
            ],
        ),
        (
            "crates/botattendant/src/ui/sessions.rs",
            &[
                "html_escape(&customer_name)",
                "html_escape(&subject_text)",
                "html_escape(&message_text)",
                "html_escape(&name)",
            ],
        ),
        (
            "crates/botanalytics/src/goals_ui.rs",
            &["html_escape(title)", "html_escape(status)", "html_escape(&note_text)"],
        ),
        (
            "crates/botanalytics/src/reports/billing_payments.rs",
            &[
                "html_escape(&p.payer)",
                "html_escape(&p.method)",
                "html_escape(&r.label)",
            ],
        ),
        (
            "crates/botsettings/src/admin_dashboard/bots.rs",
            &["html_escape(&bot.name)", "html_escape(&desc)"],
        ),
        (
            "crates/botsettings/src/admin_dashboard/audit.rs",
            &["html_escape(&actor)", "html_escape(&detail_display)"],
        ),
        (
            "crates/botsettings/src/admin_dashboard/teams.rs",
            &[
                "html_escape(&user.name)",
                "html_escape(&bot.name)",
                "let desc = html_escape",
            ],
        ),
        (
            "crates/botsettings/src/admin_dashboard/activity.rs",
            &["html_escape(&row.title)", "html_escape(&detail)"],
        ),
        (
            "crates/botsettings/src/admin_dashboard/invitations.rs",
            &["html_escape(&invite.email)", "html_escape(&invite.role)"],
        ),
        (
            "crates/botcompliance/src/code_scanner/to_html.rs",
            &[
                "html_escape(&issue.file_path)",
                "html_escape(&issue.description)",
            ],
        ),
        (
            "crates/botmonitoring/src/health_panel.rs",
            &["html_escape(&alert.rule_name)", "html_escape(&dep.name)"],
        ),
        (
            "crates/botsettings/src/settings_billing.rs",
            &["html_escape(&p.plan)", "html_escape(&r.number)"],
        ),
        (
            "crates/botdesigner/src/workflow_canvas.rs",
            &["html_escape(&code)", "escAnalysis(a.metadata.name)"],
        ),
    ];

    let mut checks = Checks::new();
    for &(relative, needles) in GUARDS {
        let text = read_rel(root, &format!("botserver/{relative}"));
        for &needle in needles {
            checks.check(
                text.contains(needle),
                format!("{relative} keeps {needle}"),
            );
        }
    }
    checks
}

// ── botui/tests/i18n_catalog.test.js ────────────────────────────────────────

fn load_ftl_keys(dir: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let key_re = Regex::new(r"(?m)^([a-z0-9-]+)\s*=").unwrap();
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.display()))
        .filter_map(|entry| entry.ok())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("ftl") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        for captures in key_re.captures_iter(&text) {
            if let Some(key) = captures.get(1) {
                keys.insert(key.as_str().to_string());
            }
        }
    }
    keys
}

pub fn i18n_catalog_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();
    let catalog_dir = root.join("botserver/crates/botcore/src/i18n/translations");
    let mut catalog_names: Vec<_> = fs::read_dir(&catalog_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", catalog_dir.display()))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("translation_") && name.ends_with(".rs"))
        })
        .collect();
    catalog_names.sort();
    checks.check(
        !catalog_names.is_empty(),
        "translation catalogue files are present",
    );
    let key_re = Regex::new(r#""([a-z0-9-]+)""#).unwrap();
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for path in &catalog_names {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        for captures in key_re.captures_iter(&text) {
            if let Some(key) = captures.get(1) {
                keys.insert(key.as_str().to_string());
            }
        }
    }
    checks.check(
        keys.len() > 300,
        format!("catalogue declares the translation keys ({})", keys.len()),
    );

    let en = load_ftl_keys(&root.join("botlib/locales/en"));
    let missing_en: Vec<&String> = keys.iter().filter(|key| !en.contains(*key)).collect();
    checks.check_with(
        missing_en.is_empty(),
        format!(
            "English defines every catalog key{}",
            if missing_en.is_empty() {
                String::new()
            } else {
                format!(
                    ": {}",
                    missing_en
                        .iter()
                        .take(8)
                        .map(|key| key.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ),
        "",
    );

    for locale in ["pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"] {
        let dict = load_ftl_keys(&root.join("botlib/locales").join(locale));
        let uncovered = keys
            .iter()
            .filter(|key| !dict.contains(*key) && !en.contains(*key))
            .count();
        checks.check(uncovered == 0, format!("{locale} has no uncovered key"));
    }

    let chat_keys = [
        "chat-format",
        "chat-attach",
        "chat-web-on",
        "chat-web-off",
        "chat-private-signin",
    ];
    for locale in [
        "en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
    ] {
        let dict = load_ftl_keys(&root.join("botlib/locales").join(locale));
        let missing = chat_keys.iter().filter(|key| !dict.contains(**key)).count();
        checks.check(
            missing == 0,
            format!("{locale} translates the chat composer keys"),
        );
    }

    checks
}

// ── botui/tests/i18n_ui_audit.test.js ───────────────────────────────────────

fn walk_suite(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.display()));
    let mut entries: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "vendor" || name == "node_modules" {
            continue;
        }
        let full = entry.path();
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            walk_suite(&full, out);
        } else if name.ends_with(".html") || name.ends_with(".js") {
            out.push(full);
        }
    }
}

fn ui_keys_in(text: &str) -> BTreeSet<String> {
    let attr_re = Regex::new(
        r#"data-i18n(?:-html|-placeholder|-title|-aria-label|-value)?="([a-z0-9-]+)""#,
    )
    .unwrap();
    let call_re =
        Regex::new(r#"(?:i18n\.t|i18n\.tOr|gbT|tr)\(\s*["']([a-z0-9-]+)["']"#).unwrap();
    let mut keys = BTreeSet::new();
    for captures in attr_re.captures_iter(text) {
        if let Some(key) = captures.get(1) {
            keys.insert(key.as_str().to_string());
        }
    }
    for captures in call_re.captures_iter(text) {
        if let Some(key) = captures.get(1) {
            if !key.as_str().ends_with('-') {
                keys.insert(key.as_str().to_string());
            }
        }
    }
    keys
}

pub fn i18n_ui_audit_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();
    let suite = root.join("botui/ui/suite");
    const PROTECTED: &[&str] = &[
        "desktop.html",
        "js/window-manager/02_class_core.js",
        "js/window-manager/03_window_chrome.js",
        "js/window-manager/05_start_menu.js",
        "js/sidebar-apps.js",
        "js/spotlight.js",
        "js/command-palette.js",
        "js/gb-toasts.js",
        "settings/main/07_appearance.js",
        "settings/partials/02_language.html",
        "settings/partials/03_appearance_storage.html",
    ];

    let catalog_dir = root.join("botserver/crates/botcore/src/i18n/translations");
    let key_re = Regex::new(r#""([a-z0-9-]+)""#).unwrap();
    let mut catalog: BTreeSet<String> = BTreeSet::new();
    let mut catalog_files: Vec<_> = fs::read_dir(&catalog_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", catalog_dir.display()))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("translation_") && name.ends_with(".rs"))
        })
        .collect();
    catalog_files.sort();
    for file in catalog_files {
        let text = fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", file.display()));
        for captures in key_re.captures_iter(&text) {
            if let Some(key) = captures.get(1) {
                catalog.insert(key.as_str().to_string());
            }
        }
    }

    let english_dir = root.join("botlib/locales/en");
    let ftl_re = Regex::new(r"(?m)^([a-z0-9-]+)\s*=").unwrap();
    let mut english: BTreeSet<String> = BTreeSet::new();
    let mut english_files: Vec<_> = fs::read_dir(&english_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", english_dir.display()))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ftl"))
        .collect();
    english_files.sort();
    for file in english_files {
        let text = fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", file.display()));
        for captures in ftl_re.captures_iter(&text) {
            if let Some(key) = captures.get(1) {
                english.insert(key.as_str().to_string());
            }
        }
    }

    for &relative in PROTECTED {
        let file = suite.join(relative);
        let exists = file.exists();
        checks.check(exists, format!("protected file exists: {relative}"));
        if !exists {
            continue;
        }
        let text = fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", file.display()));
        let keys = ui_keys_in(&text);
        for key in keys {
            checks.check(
                catalog.contains(&key) || english.contains(&key),
                format!("{relative}: catalog exposes {key}"),
            );
            checks.check(
                english.contains(&key),
                format!("{relative}: English translates {key}"),
            );
        }
    }

    let mut files = Vec::new();
    walk_suite(&suite, &mut files);
    let mut all: BTreeSet<String> = BTreeSet::new();
    for file in &files {
        let text = fs::read_to_string(file)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", file.display()));
        all.extend(ui_keys_in(&text));
    }
    let missing: Vec<&String> = all.iter().filter(|key| !english.contains(*key)).collect();
    let mut served = catalog.clone();
    served.extend(english.iter().cloned());
    let unserved: Vec<&String> = all.iter().filter(|key| !served.contains(*key)).collect();
    println!(
        "i18n_ui_audit: {} UI keys, {} without English text, {} not served by the i18n API",
        all.len(),
        missing.len(),
        unserved.len()
    );
    if !missing.is_empty() {
        println!(
            "  backlog (English): {}",
            missing
                .iter()
                .take(12)
                .map(|key| key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !unserved.is_empty() {
        println!(
            "  backlog (unserved): {}",
            unserved
                .iter()
                .take(12)
                .map(|key| key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    checks
}
