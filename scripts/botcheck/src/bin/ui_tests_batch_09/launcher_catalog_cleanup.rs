use super::common::{read_rel, regex, root_path, Checks};
use regex::escape as escape_regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const CORE_APPS: &[&str] = &["about", "auth", "settings"];
const ADMIN_TITLE: &str = "Event stream (Admin)";
const REGISTRY_FILES: &[&str] = &[
    "botserver/src/apps/registry/entries.rs",
    "botserver/src/apps/registry/entries_extra.rs",
];

#[derive(Clone, Debug)]
struct AppEntry {
    id: String,
    title: String,
    url: String,
    launcher_visibility: String,
    launcher_default_flag: bool,
}

#[derive(Clone, Debug)]
struct Profile {
    apps: Vec<String>,
    hidden: Vec<String>,
}

#[derive(Clone, Debug)]
struct Row {
    launcher_default: bool,
    discoverable: bool,
    preview: bool,
    hidden: bool,
}

fn matching_brace(source: &str, open_index: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in source[open_index..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        } else if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(open_index + offset);
            }
        }
    }
    None
}

fn visibility_for(ctor: &str) -> String {
    match ctor {
        "app" => "preview",
        "app_always" => "always",
        "app_internal" => "internal",
        "app_admin" => "admin",
        other => other,
    }
    .to_string()
}

fn parse_registry() -> Result<Vec<AppEntry>, String> {
    let mut apps = Vec::new();
    let marker = regex(r"AppSpec\s*\{")?;
    let id_re = regex(r#"\bid:\s*"([^"]*)""#)?;
    let title_re = regex(r#"\btitle:\s*"([^"]*)""#)?;
    let url_re = regex(r#"\burl:\s*"([^"]*)""#)?;
    let ctor_re = regex(
        r#"(?:(with_launcher_default)\(\s*)?(app_admin|app_internal|app_always|app)\(\s*$"#,
    )?;
    for rel in REGISTRY_FILES {
        let source = read_rel(rel)?;
        for marker_match in marker.find_iter(&source) {
            let open = marker_match.end() - 1;
            let close = match matching_brace(&source, open) {
                Some(index) => index,
                None => continue,
            };
            let body = &source[open + 1..close];
            let id = id_re
                .captures(body)
                .and_then(|caps| caps.get(1))
                .map(|value| value.as_str().to_string());
            let title = title_re
                .captures(body)
                .and_then(|caps| caps.get(1))
                .map(|value| value.as_str().to_string());
            let url = url_re
                .captures(body)
                .and_then(|caps| caps.get(1))
                .map(|value| value.as_str().to_string())
                .unwrap_or_default();
            let mut prefix_start = marker_match.start().saturating_sub(200);
            while prefix_start < source.len() && !source.is_char_boundary(prefix_start) {
                prefix_start += 1;
            }
            let prefix = &source[prefix_start..marker_match.start()];
            let ctor = ctor_re.captures(prefix);
            let (id, title, ctor) = match (id, title, ctor) {
                (Some(id), Some(title), Some(ctor)) if !id.is_empty() && !title.is_empty() => {
                    (id, title, ctor)
                }
                _ => continue,
            };
            let has_default_flag = ctor.get(1).is_some();
            let ctor_name = ctor
                .get(2)
                .map(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            apps.push(AppEntry {
                id,
                title,
                url,
                launcher_visibility: visibility_for(&ctor_name),
                launcher_default_flag: has_default_flag,
            });
        }
    }
    Ok(apps)
}

fn profile_line(raw: &str, key: &str) -> Result<Vec<String>, String> {
    let pattern = format!(r"(?m)^{}=(.*)$", escape_regex(key));
    let re = regex(&pattern)?;
    Ok(match re.captures(raw).and_then(|caps| caps.get(1)) {
        Some(value) => value
            .as_str()
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    })
}

fn parse_profile(rel: &str) -> Result<Profile, String> {
    let raw = read_rel(rel)?;
    Ok(Profile {
        apps: profile_line(&raw, "apps")?,
        hidden: profile_line(&raw, "hidden_apps")?,
    })
}

fn build_catalog_rows(apps: &[AppEntry], profile: &Profile) -> Vec<Row> {
    let hidden: BTreeSet<String> = profile.hidden.iter().cloned().collect();
    let enabled: BTreeSet<String> = profile
        .apps
        .iter()
        .filter(|id| !hidden.contains(*id))
        .cloned()
        .collect();
    apps.iter()
        .map(|app| {
            let core = CORE_APPS.contains(&app.id.as_str());
            let always = app.launcher_visibility == "always";
            let internal_or_admin =
                app.launcher_visibility == "internal" || app.launcher_visibility == "admin";
            let is_hidden = hidden.contains(&app.id);
            let enabled_entry = enabled.contains(&app.id);
            let is_enabled = !is_hidden && (core || always || enabled_entry);
            Row {
                discoverable: !internal_or_admin,
                launcher_default: !internal_or_admin
                    && (core || always || enabled_entry || app.launcher_default_flag),
                preview: !core && !is_hidden && !is_enabled && !internal_or_admin,
                hidden: is_hidden,
            }
        })
        .collect()
}

fn squash(text: &str) -> Result<String, String> {
    let re = regex(r"\s+")?;
    Ok(re.replace_all(text, " ").into_owned())
}

fn profile_files() -> Result<Vec<String>, String> {
    let dir = root_path("botserver");
    let mut files: Vec<String> = Vec::new();
    let entries = fs::read_dir(&dir)
        .map_err(|error| format!("cannot list {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read dir entry: {error}"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".product") && name != ".product.matrix" {
            files.push(format!("botserver/{name}"));
        }
    }
    files.sort();
    Ok(files)
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    let registry_apps = parse_registry()?;

    let catalog_source = squash(&read_rel("botserver/src/apps/catalog_handler.rs")?)?;
    for (needle, label) in [
        (
            "let is_internal_or_admin = !a.is_discoverable();",
            "server catalog derives is_internal_or_admin from is_discoverable()",
        ),
        (
            "\"launcher_default\": !is_internal_or_admin && (core || always || enabled.contains(id) || a.launcher_default),",
            "server catalog gates launcher_default on is_internal_or_admin",
        ),
        (
            "\"discoverable\": a.is_discoverable(),",
            "server catalog publishes the discoverability verdict",
        ),
        (
            "\"launcher_visibility\": a.launcher_visibility,",
            "server catalog publishes the registry visibility",
        ),
        (
            "\"title\": a.title,",
            "server catalog publishes the registry title",
        ),
    ] {
        checks.check(catalog_source.contains(needle), label);
    }

    let live_probe = read_rel("botui/tests/lib/catalog_live_probe.js")?;
    checks.check(
        live_probe.contains("function runLiveProbe")
            && live_probe.contains("runLiveProbe"),
        "catalog live probe helper is present (network probe skipped offline)",
    );

    checks.check(
        registry_apps.len() >= 60,
        format!("parsed the full registry (got {})", registry_apps.len()),
    );
    let mut registry_by_id: BTreeMap<String, AppEntry> = BTreeMap::new();
    let mut duplicate_ids: Vec<String> = Vec::new();
    for app in &registry_apps {
        if registry_by_id.contains_key(&app.id) {
            duplicate_ids.push(app.id.clone());
        } else {
            registry_by_id.insert(app.id.clone(), app.clone());
        }
    }
    checks.check(
        duplicate_ids.is_empty(),
        format!("registry ids are unique: {}", duplicate_ids.join(", ")),
    );

    let clocks: Vec<&AppEntry> = registry_apps.iter().filter(|app| app.id == "clock").collect();
    checks.check(
        clocks.len() == 1,
        format!("Clock is registered exactly once (#3424) (got {})", clocks.len()),
    );
    checks.check(
        clocks.len() == 1 && clocks[0].launcher_visibility == "always",
        "Clock is an always-visible launcher app (#3424)",
    );
    checks.check(
        clocks.len() == 1 && clocks[0].url == "/suite/clock/clock.html",
        "Clock keeps the single /suite/clock route (#3424)",
    );

    let events = registry_by_id.get("events");
    checks.check(events.is_some(), "Events is registered (deep link still resolves)");
    checks.check(
        events.map(|app| app.launcher_visibility.as_str()) == Some("admin"),
        "Events is admin-only (#3436)",
    );
    checks.check(
        events.map(|app| app.title.as_str()) == Some(ADMIN_TITLE),
        format!("Events uses the truthful title \"{ADMIN_TITLE}\" (#3436)"),
    );
    checks.check(
        events.map(|app| app.launcher_visibility.as_str()) != Some("always"),
        "Events is never pinned by a launcher (#3436)",
    );

    for id in ["preview", "minutes"] {
        let app = registry_by_id.get(id);
        checks.check(app.is_some(), format!("{id} stays registered for deep links"));
        checks.check(
            app.map(|entry| entry.launcher_visibility.as_str()) == Some("internal"),
            format!("{id} is app_internal, not a launcher default (#3377/#3378)"),
        );
    }

    let profiles = profile_files()?;
    checks.check(
        profiles.len() >= 2,
        format!("found the shipped product profiles: {}", profiles.join(", ")),
    );

    for rel in &profiles {
        let profile = parse_profile(rel)?;
        let apps_set: BTreeSet<&str> = profile.apps.iter().map(String::as_str).collect();
        let rows = build_catalog_rows(&registry_apps, &profile);
        let rows_by_id: BTreeMap<String, Row> = rows
            .iter()
            .zip(&registry_apps)
            .map(|(row, app)| (app.id.clone(), row.clone()))
            .collect();
        let label = rel.rsplit('/').next().unwrap_or(rel.as_str());

        let clock_hidden = rows_by_id
            .get("clock")
            .map(|row| row.hidden)
            .unwrap_or(false);
        checks.check(
            apps_set.contains("clock") || clock_hidden,
            format!("{label} accounts for Clock (#3424)"),
        );

        for id in ["events", "preview", "minutes"] {
            let row = rows_by_id.get(id);
            let has_row = row.is_some();
            checks.check(has_row, format!("{label} catalog still resolves \"{id}\""));
            let row = match row {
                Some(row) => row,
                None => continue,
            };
            checks.check(
                !row.launcher_default,
                format!("{label} catalog does not pin \"{id}\" (launcher_default false)"),
            );
            checks.check(
                !row.discoverable,
                format!("{label} catalog marks \"{id}\" undiscoverable"),
            );
            checks.check(
                !row.preview,
                format!("{label} catalog does not expose \"{id}\" as a preview tile"),
            );
        }

        if profile.apps.iter().any(|app| app.as_str() == "clock") {
            let pinned = rows_by_id
                .get("clock")
                .map(|row| row.launcher_default)
                .unwrap_or(false);
            checks.check(
                pinned,
                format!("{label} catalog pins the single Clock surface"),
            );
        }
    }

    checks.finish("launcher_catalog_cleanup")
}

#[cfg(test)]
#[test]
fn launcher_catalog_cleanup() -> Result<(), String> {
    check()
}
