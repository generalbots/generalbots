use super::common::{read_repo, regex, root, Checks};
use super::registry::parse_registry;
use super::registry_files::{keys_in, locale_keys, tags_in};
use std::collections::BTreeSet;
use std::fs;

const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn check() -> Result<(), String> {
    let registry_rel = "botui/ui/suite/js/command-registry.js";
    let registry_path = root().join(registry_rel);
    let mut checks = Checks::new();
    checks.check(
        registry_path.is_file(),
        "shared command registry exists",
    );
    let source = read_repo(registry_rel)?;
    let registry = parse_registry(&source)?;
    let commands = &registry.entries;
    checks.check(
        commands.len() >= 30,
        format!(
            "registry covers the Docs and Mail toolbars ({} ids)",
            commands.len()
        ),
    );

    let in_scope = ["docs", "slides", "sheet", "mail"];
    for (id, entry) in commands {
        let app = id.split('.').next().unwrap_or("");
        let app_prefix = format!("{app}-");
        checks.check(
            in_scope.contains(&app),
            format!("registry id names an in-scope app: {id}"),
        );
        checks.check(
            entry.label_key.starts_with(app_prefix.as_str())
                || entry.label_key.starts_with("command-"),
            format!("{id} uses a shared or app label key ({})", entry.label_key),
        );
        checks.check(
            entry.tooltip_key.starts_with(app_prefix.as_str())
                || entry.tooltip_key.starts_with("command-"),
            format!(
                "{id} uses a shared or app tooltip key ({})",
                entry.tooltip_key
            ),
        );
    }

    let shared_keys: BTreeSet<&str> = ["app-service-unavailable", "status-loading"]
        .iter()
        .copied()
        .collect();
    let cross_app = regex(r"^(paper|goals|campaign|slides|sheet|chat|attendant|minutes|settings)-")?;
    let toolbars = [
        ("docs", vec!["botui/ui/suite/docs/docs.html"]),
        (
            "mail",
            vec![
                "botui/ui/suite/mail/partials/05_compose_toolbar.html",
                "botui/ui/suite/mail/mail-templates.js",
            ],
        ),
    ];
    for (app, files) in toolbars {
        for relative in files {
            let path = root().join(relative);
            checks.check(path.is_file(), format!("toolbar file exists: {relative}"));
            if !path.is_file() {
                continue;
            }
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            for key in keys_in(&text)? {
                let app_prefix = format!("{app}-");
                let owned = key.starts_with(app_prefix.as_str())
                    || key.starts_with("command-")
                    || key.starts_with("action-")
                    || key.starts_with("status-")
                    || shared_keys.contains(key.as_str());
                checks.check(
                    owned,
                    format!("{relative} does not borrow another app's key: {key}"),
                );
                if !owned {
                    checks.check(
                        !cross_app.is_match(&key),
                        format!("{relative} keeps cross-app prefixes out: {key}"),
                    );
                }
            }

            let mut tagged = 0usize;
            for attrs in tags_in(&text)? {
                let id = match attrs.get("data-gb-command") {
                    Some(value) => value.as_str(),
                    None => continue,
                };
                tagged += 1;
                let entry = match commands.get(id) {
                    Some(value) => value,
                    None => {
                        checks.check(false, format!("{relative} references a registered command: {id}"));
                        continue;
                    }
                };
                checks.check(
                    attrs.get("data-i18n-title").map(String::as_str)
                        == Some(entry.tooltip_key.as_str())
                        || attrs.get("data-i18n-aria-label").map(String::as_str)
                            == Some(entry.label_key.as_str()),
                    format!("{relative} {id} uses its registry label key"),
                );
                if !entry.shortcut.is_empty() {
                    checks.check(
                        attrs.get("aria-keyshortcuts").map(String::as_str).unwrap_or("")
                            == entry.shortcut.as_str(),
                        format!(
                            "{relative} {id} advertises {} (found {})",
                            entry.shortcut,
                            attrs
                                .get("aria-keyshortcuts")
                                .map(String::as_str)
                                .unwrap_or("none")
                        ),
                    );
                }
            }
            checks.check(
                tagged > 0,
                format!("{relative} marks its toolbar buttons with data-gb-command"),
            );
        }
    }

    let docs_html = read_repo("botui/ui/suite/docs/docs.html")?;
    for shortcut in ["Control+Z", "Control+B", "Control+I", "Control+U", "Control+Enter"] {
        let needle = format!("aria-keyshortcuts=\"{shortcut}\"");
        checks.check(
            docs_html.contains(needle.as_str()),
            format!("Docs advertises {shortcut}"),
        );
    }
    let mail_html = [
        read_repo("botui/ui/suite/mail/partials/05_compose_toolbar.html")?,
        read_repo("botui/ui/suite/mail/mail-templates.js")?,
    ]
    .join("\n");
    for shortcut in ["Control+B", "Control+I", "Control+U"] {
        let needle = format!("aria-keyshortcuts=\"{shortcut}\"");
        checks.check(
            mail_html.contains(needle.as_str()),
            format!("Mail advertises {shortcut}"),
        );
    }

    let docs_format = read_repo("botui/ui/suite/docs/modules/04_ui_b_format.js")?;
    let docs_history = read_repo("botui/ui/suite/docs/modules/11_history_server.js")?;
    let mail_compose = read_repo("botui/ui/suite/mail/modules/01_compose.js")?;
    checks.check(
        docs_format.contains("key === \"b\"") && docs_format.contains("docsFormat(command)"),
        "Docs handles Ctrl+B / Ctrl+I / Ctrl+U",
    );
    checks.check(
        docs_history.contains("key !== \"y\""),
        "Docs handles Ctrl+Y for redo",
    );
    checks.check(
        mail_compose.contains("key === \"b\"") && mail_compose.contains("formatText(command)"),
        "Mail compose handles Ctrl+B / Ctrl+I / Ctrl+U",
    );

    let english = locale_keys("en")?;
    for (id, entry) in commands {
        checks.check(
            english.contains(&entry.label_key),
            format!("English defines {}", entry.label_key),
        );
        checks.check(
            english.contains(&entry.tooltip_key),
            format!("English defines {}", entry.tooltip_key),
        );
    }
    for locale in LOCALES {
        let keys = locale_keys(locale)?;
        let mut missing = Vec::new();
        for (_, entry) in commands {
            if !keys.contains(&entry.label_key) {
                missing.push(entry.label_key.clone());
            }
            if !keys.contains(&entry.tooltip_key) {
                missing.push(entry.tooltip_key.clone());
            }
        }
        checks.check(
            missing.is_empty(),
            format!(
                "{locale} defines every command key{}",
                if missing.is_empty() {
                    String::new()
                } else {
                    format!(": {}", missing.iter().take(5).cloned().collect::<Vec<_>>().join(", "))
                }
            ),
        );
    }

    checks.finish("issue_3675_toolbar_command_registry")
}
