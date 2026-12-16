use super::common::{read_repo, regex, root, Checks};
use super::registry::{parse_registry, CommandEntry};
use super::registry_files::{command_tags, locale_keys, walk_js};
use std::collections::BTreeMap;
use std::fs;

const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn check() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/js/command-registry.js")?;
    let mut checks = Checks::new();
    for needle in [
        "window.GBCommands = {",
        "command: get,",
        "commands: COMMANDS,",
        "shared: SHARED,",
    ] {
        checks.check(
            source.contains(needle),
            format!("command-registry.js missing export: {needle}"),
        );
    }
    let registry = parse_registry(&source)?;
    let commands = &registry.entries;
    let shared_names = &registry.shared_names;
    checks.check(
        shared_names.len() >= 15,
        format!(
            "shared catalogue declares the common actions ({})",
            shared_names.len()
        ),
    );

    let apps = ["docs", "slides", "sheet"];
    let mut by_name: BTreeMap<String, Vec<(String, CommandEntry)>> = BTreeMap::new();
    for (id, entry) in commands {
        let app = id.split('.').next().unwrap_or("");
        if !apps.contains(&app) {
            continue;
        }
        let app_dot = format!("{app}.");
        let name = id
            .strip_prefix(app_dot.as_str())
            .unwrap_or(id.as_str())
            .to_string();
        if !entry.label_key.starts_with("command-") {
            continue;
        }
        checks.check(
            entry.label_key == format!("command-{name}"),
            format!("{id} uses the shared command key"),
        );
        checks.check(
            !entry.fallback.is_empty(),
            format!("{id} has an English fallback"),
        );
        checks.check(
            !entry.tooltip.is_empty(),
            format!("{id} has an English tooltip"),
        );
        by_name.entry(name).or_default().push((id.clone(), entry.clone()));
    }
    checks.check(
        by_name.len() >= 15,
        format!(
            "the three app toolbars share the common commands ({})",
            by_name.len()
        ),
    );
    for (name, list) in &by_name {
        let first = match list.first() {
            Some((_, entry)) => entry,
            None => continue,
        };
        for (_, entry) in list.iter().skip(1) {
            checks.check(
                entry.label_key == first.label_key,
                format!("{name} keeps one key across apps"),
            );
            checks.check(
                entry.fallback == first.fallback,
                format!("{name} keeps one fallback across apps"),
            );
            checks.check(
                entry.tooltip == first.tooltip,
                format!("{name} keeps one tooltip across apps"),
            );
            checks.check(
                entry.shortcut == first.shortcut,
                format!("{name} keeps one shortcut across apps"),
            );
        }
    }

    let app_files = [
        ("docs", "botui/ui/suite/docs/docs.html"),
        ("slides", "botui/ui/suite/slides/slides.html"),
        ("sheet", "botui/ui/suite/sheet/sheet.html"),
    ];
    let foreign_i18n = regex(r#"data-i18n[a-z-]*="(paper|goals|campaign)-[^"]*""#)?;
    for (app, relative) in app_files {
        let path = root().join(relative);
        checks.check(path.is_file(), format!("toolbar exists: {relative}"));
        if !path.is_file() {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let tags = command_tags(&text)?;
        checks.check(
            tags.len() >= 8,
            format!("{relative} decorates its shared commands ({})", tags.len()),
        );
        for attrs in &tags {
            let id = match attrs.get("data-gb-command") {
                Some(value) => value.as_str(),
                None => continue,
            };
            let entry = match commands.get(id) {
                Some(value) => value,
                None => {
                    checks.check(false, format!("{relative} references a registered command: {id}"));
                    continue;
                }
            };
            checks.check(
                id.split('.').next().unwrap_or("") == app,
                format!("{relative} uses only its own app prefix: {id}"),
            );
            if !entry.label_key.starts_with("command-") {
                continue;
            }
            checks.check(
                attrs.get("data-i18n-title").map(String::as_str)
                    == Some(entry.tooltip_key.as_str()),
                format!("{relative} {id} titles from {}", entry.tooltip_key),
            );
            checks.check(
                attrs.get("data-i18n-aria-label").map(String::as_str)
                    == Some(entry.label_key.as_str()),
                format!("{relative} {id} names from {}", entry.label_key),
            );
            checks.check(
                !attrs.contains_key("title"),
                format!("{relative} {id} has no hardcoded title (registry supplies it)"),
            );
            checks.check(
                !attrs.contains_key("aria-label"),
                format!("{relative} {id} has no hardcoded aria-label (registry supplies it)"),
            );
            checks.check(
                attrs.get("aria-keyshortcuts").map(String::as_str).unwrap_or("")
                    == entry.shortcut.as_str(),
                format!("{relative} {id} advertises its shortcut"),
            );
        }
        for found in foreign_i18n.captures_iter(&text) {
            let app_name = found
                .get(1)
                .map(|value| value.as_str())
                .unwrap_or("foreign");
            checks.check(
                false,
                format!("{relative} does not borrow another app's key: {app_name}"),
            );
        }
    }

    let dynamic_command =
        regex(r#"["']data-gb-command["']\s*,\s*["']([^"']+)["']"#)?;
    let foreign_command = regex(
        r#"["'](paper|goals|campaign)-(bold|italic|underline|align-[a-z]+|toggle-sidebar)["']"#,
    )?;
    for app in apps {
        let directory = root().join("botui").join("ui").join("suite").join(app);
        for file in walk_js(&directory)? {
            let relative = file
                .strip_prefix(root())
                .map(|value| value.display().to_string())
                .unwrap_or_else(|_| file.display().to_string());
            let text = fs::read_to_string(&file)
                .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
            for caps in dynamic_command.captures_iter(&text) {
                let id = match caps.get(1) {
                    Some(value) => value.as_str(),
                    None => continue,
                };
                checks.check(
                    commands.contains_key(id),
                    format!("{relative} registers dynamic command {id}"),
                );
            }
            for found in foreign_command.find_iter(&text) {
                checks.check(
                    false,
                    format!(
                        "{relative} hardcodes a foreign command key: {}",
                        found.as_str()
                    ),
                );
            }
        }
    }

    let english = locale_keys("en")?;
    for name in by_name.keys() {
        let key = format!("command-{name}");
        checks.check(
            english.contains(&key),
            format!("English defines {key}"),
        );
    }
    for locale in LOCALES {
        let catalogue = root()
            .join("botlib")
            .join("locales")
            .join(locale)
            .join("office-commands.ftl");
        checks.check(
            catalogue.is_file(),
            format!("{locale} has the shared command catalogue"),
        );
        let keys = locale_keys(locale)?;
        let missing: Vec<String> = by_name
            .keys()
            .map(|name| format!("command-{name}"))
            .filter(|key| !keys.contains(key))
            .collect();
        checks.check(
            missing.is_empty(),
            format!(
                "{locale} defines every shared command key{}",
                if missing.is_empty() {
                    String::new()
                } else {
                    format!(": {}", missing.iter().take(6).cloned().collect::<Vec<_>>().join(", "))
                }
            ),
        );
    }

    checks.finish("issue_3675_command_catalog_parity")
}
