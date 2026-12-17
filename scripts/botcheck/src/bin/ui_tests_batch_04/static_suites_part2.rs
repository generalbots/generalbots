use super::*;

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
    let theme_js = read_rel(root, "botui/ui/suite/js/base/02_theme.js");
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

    let taskbar_rules = regex(r"/\*[\s\S]*?\*/")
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
    let mut partial_paths: Vec<_> = read_dir_entries(&partials_dir)
        .into_iter()
        .map(|entry| entry.path())
        .collect();
    partial_paths.sort();
    let settings_partials = partial_paths
        .iter()
        .map(|path| fs::read_to_string(path).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    let settings_all = format!("{settings_html}\n{settings_partials}");
    let nav_re = regex(r##"<a href="#([a-z-]+)"[^>]*class="nav-item"##);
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
        re_match(r"window\.setTheme = function", &theme_js),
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

