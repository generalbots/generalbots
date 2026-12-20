use super::*;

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
    let key_re = regex(r"(?m)^([a-z0-9-]+)\s*=");
    let mut entries = read_dir_entries(dir);
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("ftl") {
            continue;
        }
        let text = read_to_string_or_fail(&path);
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
    let mut catalog_names: Vec<_> = read_dir_entries(&catalog_dir)
        .into_iter()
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
    let key_re = regex(r#""([a-z0-9-]+)""#);
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for path in &catalog_names {
        let text = read_to_string_or_fail(path);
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
    let mut entries = read_dir_entries(dir);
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
    let attr_re = regex(
        r#"data-i18n(?:-html|-placeholder|-title|-aria-label|-value)?="([a-z0-9-]+)""#,
    );
    let call_re = regex(r#"(?:i18n\.t|i18n\.tOr|gbT|tr)\(\s*["']([a-z0-9-]+)["']"#);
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
    let key_re = regex(r#""([a-z0-9-]+)""#);
    let mut catalog: BTreeSet<String> = BTreeSet::new();
    let mut catalog_files: Vec<_> = read_dir_entries(&catalog_dir)
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("translation_") && name.ends_with(".rs"))
        })
        .collect();
    catalog_files.sort();
    for file in catalog_files {
        let text = read_to_string_or_fail(&file);
        for captures in key_re.captures_iter(&text) {
            if let Some(key) = captures.get(1) {
                catalog.insert(key.as_str().to_string());
            }
        }
    }

    let english_dir = root.join("botlib/locales/en");
    let ftl_re = regex(r"(?m)^([a-z0-9-]+)\s*=");
    let mut english: BTreeSet<String> = BTreeSet::new();
    let mut english_files: Vec<_> = read_dir_entries(&english_dir)
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ftl"))
        .collect();
    english_files.sort();
    for file in english_files {
        let text = read_to_string_or_fail(&file);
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
        let text = read_to_string_or_fail(&file);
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
        let text = read_to_string_or_fail(file);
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
