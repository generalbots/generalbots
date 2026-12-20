use super::common::{read_abs, read_repo, regex, root, Checks};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const REGISTRY_FILES: &[&str] = &[
    "botserver/src/apps/registry/entries.rs",
    "botserver/src/apps/registry/entries_extra.rs",
];
const WINDOW_REGISTRY: &str = "botui/ui/suite/js/window-manager/01_registry.js";
pub(super) const EXPECTED_APPS: usize = 71;
pub(super) const DESKTOP_ONLY_IDS: &[&str] = &[
    "hover-only",
    "drag-only",
    "right-click",
    "keyboard-chord",
    "multi-pane",
    "permanent-rail",
    "desktop-shortcut",
    "fixed-layout",
    "desktop-drop",
    "free-float",
    "desktop-command",
    "device-feature",
];

#[derive(Clone)]
pub(super) struct Contract {
    pub(super) primary: Option<String>,
    pub(super) desktop_only: Option<Vec<String>>,
    pub(super) no_desktop_only_reason: Option<String>,
    pub(super) touch_alternative: Vec<String>,
    pub(super) disabled_reason: Vec<String>,
}

pub(super) struct CommandDef {
    pub(super) app: String,
    pub(super) name: String,
    pub(super) summary: String,
}

fn matching_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = open;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == b'"' {
            in_string = true;
        } else if ch == b'{' {
            depth += 1;
        } else if ch == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

pub(super) fn server_registry_ids() -> Result<Vec<String>, String> {
    let marker = regex(r"AppSpec\s*\{")?;
    let id_re = regex(r#"\bid:\s*"([^"]+)""#)?;
    let mut ids = Vec::new();
    for rel in REGISTRY_FILES {
        let source = read_repo(rel)?;
        for found in marker.find_iter(&source) {
            let open = found.start() + found.as_str().len() - 1;
            let close = match matching_brace(&source, open) {
                Some(value) => value,
                None => continue,
            };
            let inside = &source[open + 1..close];
            if let Some(caps) = id_re.captures(inside) {
                if let Some(id) = caps.get(1) {
                    ids.push(id.as_str().to_string());
                }
            }
        }
    }
    Ok(ids)
}

pub(super) fn window_registry_ids() -> Result<(Vec<String>, bool), String> {
    let source = read_repo(WINDOW_REGISTRY)?;
    let start = source.find("const APPS_REGISTRY = [");
    let end = start.and_then(|at| source[at..].find("\n];").map(|offset| at + offset));
    let parseable = matches!((start, end), (Some(s), Some(e)) if e > s);
    let block = match (start, end) {
        (Some(s), Some(e)) if e > s => &source[s..e],
        _ => "",
    };
    let re = regex(r#"(?s)\{\s*id:\s*"([^"]+)""#)?;
    let mut ids = Vec::new();
    for caps in re.captures_iter(block) {
        if let Some(id) = caps.get(1) {
            ids.push(id.as_str().to_string());
        }
    }
    Ok((ids, parseable))
}

fn strings_array(value: Option<&toml::Value>) -> Option<Vec<String>> {
    let array = value?.as_array()?;
    let mut out = Vec::new();
    for item in array {
        out.push(match item.as_str() {
            Some(text) => text.to_string(),
            None => format!("{item:?}"),
        });
    }
    Some(out)
}

fn parse_contract(entry: &toml::Table) -> Contract {
    Contract {
        primary: entry
            .get("primary")
            .and_then(toml::Value::as_str)
            .map(str::to_string),
        desktop_only: strings_array(entry.get("desktop_only")),
        no_desktop_only_reason: entry
            .get("no_desktop_only_reason")
            .and_then(toml::Value::as_str)
            .map(str::to_string),
        touch_alternative: strings_array(entry.get("touch_alternative")).unwrap_or_default(),
        disabled_reason: strings_array(entry.get("disabled_reason")).unwrap_or_default(),
    }
}

pub(super) fn mobile_contracts() -> Result<BTreeMap<String, Contract>, String> {
    let manifest = env::var("GB_MOBILE_CONTRACT")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "issues/app-contracts/app-smoke.toml".to_string());
    let path = Path::new(&manifest);
    let text = if path.is_absolute() {
        read_abs(path)?
    } else {
        read_repo(&manifest)?
    };
    let parsed: toml::Value =
        toml::from_str(&text).map_err(|error| format!("mobile contract TOML: {error}"))?;
    let mut contracts = BTreeMap::new();
    let table = parsed
        .get("mobile")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "mobile contract has no [mobile.*] tables".to_string())?;
    for (app, value) in table {
        if let Some(entry) = value.as_table() {
            contracts.insert(app.clone(), parse_contract(entry));
        } else {
            contracts.insert(
                app.clone(),
                Contract {
                    primary: None,
                    desktop_only: None,
                    no_desktop_only_reason: None,
                    touch_alternative: Vec::new(),
                    disabled_reason: Vec::new(),
                },
            );
        }
    }
    Ok(contracts)
}

pub(super) fn mapping_of(
    raw: &[String],
    field: &str,
    app: &str,
    checks: &mut Checks,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for item in raw {
        let at = match item.find('=') {
            Some(0) | None => {
                checks.check(
                    false,
                    format!("mobile.{app} {field} must be \"<id>=<text>\" {item}"),
                );
                continue;
            }
            Some(index) => index,
        };
        let id = item[..at].trim().to_string();
        let text = item[at + 1..].trim().to_string();
        if map.contains_key(&id) {
            checks.check(false, format!("mobile.{app} {field} repeats {id}"));
            continue;
        }
        map.insert(id, text);
    }
    map
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| format!("cannot list {}: {error}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|value| value.path()))
        .collect();
    entries.sort();
    for full in entries {
        if full.is_dir() {
            collect_rs(&full, out)?;
        } else {
            let name = full
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                out.push(full);
            }
        }
    }
    Ok(())
}

pub(super) fn command_definitions() -> Result<Vec<CommandDef>, String> {
    let dir = root().join("botserver/src/apps/commands");
    let mut files = Vec::new();
    collect_rs(&dir, &mut files)?;
    let pattern = regex(r#"\bcmd\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*"([^"]+)""#)?;
    let mut commands = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file)
            .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        for caps in pattern.captures_iter(&source) {
            let app = caps.get(1).map(|value| value.as_str()).unwrap_or("");
            let name = caps.get(2).map(|value| value.as_str()).unwrap_or("");
            let summary = caps.get(4).map(|value| value.as_str()).unwrap_or("");
            commands.push(CommandDef {
                app: app.to_string(),
                name: name.to_string(),
                summary: summary.to_string(),
            });
        }
    }
    Ok(commands)
}
