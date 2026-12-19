use super::util::py_repr_str;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const BUCKETS: [&str; 3] = ["apps", "preview_apps", "hidden_apps"];
pub const CORE_APPS: [&str; 2] = ["about", "settings"];
const MIN_REASON_CHARS: usize = 20;

pub fn load_contracts(root: &Path) -> Result<HashMap<String, toml::Value>, String> {
    let path = root.join("issues/app-contracts/apps.toml");
    if !path.is_file() {
        return Err(format!("{} is missing", path.display()));
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let document: toml::Value =
        toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
    let apps = match &document {
        toml::Value::Table(table) => match table.get("app") {
            Some(toml::Value::Table(apps)) if !apps.is_empty() => apps,
            _ => return Err(format!("{}: no [app.<id>] entries", path.display())),
        },
        _ => return Err(format!("{}: no [app.<id>] entries", path.display())),
    };
    let mut result = HashMap::new();
    for (id, entry) in apps {
        result.insert(id.clone(), entry.clone());
    }
    Ok(result)
}

fn collect_rs(dir: &Path, files: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs(&path, files);
            } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
                files.push(path);
            }
        }
    }
}

pub fn route_literals(root: &Path) -> Result<HashSet<String>, String> {
    let regex = Regex::new(r#""(/api/[A-Za-z0-9_/{}\.\-]+)""#)
        .map_err(|e| e.to_string())?;
    let mut literals = HashSet::new();
    for directory in ["botserver/src", "botserver/crates"] {
        let base = root.join(directory);
        if !base.is_dir() {
            continue;
        }
        let mut files: Vec<PathBuf> = Vec::new();
        collect_rs(&base, &mut files);
        for path in files {
            let bytes = fs::read(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            for captures in regex.captures_iter(&text) {
                if let Some(m) = captures.get(1) {
                    literals.insert(m.as_str().to_string());
                }
            }
        }
    }
    if literals.is_empty() {
        return Err("no `/api/...` literals found; the sources moved".to_string());
    }
    Ok(literals)
}

pub fn product_root(root: &Path) -> PathBuf {
    match env::var("GB_PRODUCT_ROOT") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => root.to_path_buf(),
    }
}

pub fn parse_product(path: &Path) -> HashMap<String, Vec<String>> {
    let mut result: HashMap<String, Vec<String>> = HashMap::new();
    for key in BUCKETS {
        result.insert(key.to_string(), Vec::new());
    }
    let text = fs::read_to_string(path).unwrap_or_default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || !line.contains('=') {
            continue;
        }
        let (key_raw, value) = match line.split_once('=') {
            Some(pair) => pair,
            None => continue,
        };
        let key = key_raw.trim().to_lowercase();
        if !result.contains_key(&key) {
            continue;
        }
        let values: Vec<String> = value
            .split(',')
            .map(|part| part.trim().to_lowercase())
            .filter(|part| !part.is_empty())
            .collect();
        result.insert(key, values);
    }
    result
}

pub fn product_files(root: &Path) -> Vec<PathBuf> {
    let base = product_root(root).join("botserver");
    let matrix = base.join(".product.matrix");
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if name.starts_with(".product") && path.is_file() && path != matrix {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

pub fn classification(root: &Path) -> HashMap<String, String> {
    let mut buckets: HashMap<String, String> = HashMap::new();
    for app in CORE_APPS {
        buckets.insert(app.to_string(), "core".to_string());
    }
    for path in product_files(root) {
        let parsed = parse_product(&path);
        for bucket in BUCKETS {
            if let Some(values) = parsed.get(bucket) {
                for app in values {
                    buckets
                        .entry(app.clone())
                        .or_insert_with(|| bucket.to_string());
                }
            }
        }
    }
    buckets
}

fn toml_get<'a>(value: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    match value {
        toml::Value::Table(table) => table.get(key),
        _ => None,
    }
}

fn toml_truthy(value: Option<&toml::Value>) -> bool {
    match value {
        None => false,
        Some(toml::Value::Boolean(v)) => *v,
        Some(toml::Value::Integer(v)) => *v != 0,
        Some(toml::Value::Float(v)) => *v != 0.0,
        Some(toml::Value::String(v)) => !v.is_empty(),
        Some(toml::Value::Array(v)) => !v.is_empty(),
        Some(toml::Value::Table(v)) => !v.is_empty(),
        Some(toml::Value::Datetime(_)) => true,
    }
}

fn toml_py_str(value: Option<&toml::Value>) -> String {
    match value {
        None => String::new(),
        Some(toml::Value::String(v)) => v.clone(),
        Some(toml::Value::Integer(v)) => v.to_string(),
        Some(toml::Value::Float(v)) => format!("{}", v),
        Some(toml::Value::Boolean(v)) => {
            if *v {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Some(other) => format!("{:?}", other),
    }
}

fn toml_repr(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => py_repr_str(s),
        other => toml_py_str(Some(other)),
    }
}

pub fn validate(
    registry: &[(String, String)],
    contracts: &HashMap<String, toml::Value>,
    classified: &HashMap<String, String>,
    literals: &HashSet<String>,
    smoke_ids: &HashSet<String>,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let ids: HashSet<String> = registry.iter().map(|(id, _)| id.clone()).collect();
    let mut unknown: Vec<String> = contracts
        .keys()
        .filter(|id| !ids.contains(*id))
        .cloned()
        .collect();
    unknown.sort();
    for name in unknown {
        errors.push(format!(
            "contract for `{}`, which is not a registry app",
            name
        ));
    }
    for (app_id, url) in registry {
        let entry = match contracts.get(app_id) {
            Some(entry) => entry,
            None => {
                errors.push(format!("`{}` has no [app.{}] contract entry", app_id, app_id));
                continue;
            }
        };
        if !classified.contains_key(app_id) {
            errors.push(format!("`{}` is not classified in a product file", app_id));
        }
        if !smoke_ids.contains(app_id) {
            errors.push(format!(
                "`{}` is not in the app-surface smoke list (url: {})",
                app_id, url
            ));
        }
        let routes = toml_get(entry, "routes");
        let no_api = toml_get(entry, "no_api");
        if toml_truthy(no_api) && toml_truthy(routes) {
            errors.push(format!(
                "`{}` declares both `routes` and `no_api`",
                app_id
            ));
            continue;
        }
        if toml_truthy(no_api) {
            let reason = toml_py_str(toml_get(entry, "reason")).trim().to_string();
            if reason.chars().count() < MIN_REASON_CHARS {
                errors.push(format!(
                    "`{}` is no_api but needs a real reason (>= {} chars)",
                    app_id, MIN_REASON_CHARS
                ));
            }
            if !matches!(toml_get(entry, "issue"), Some(toml::Value::Integer(_))) {
                errors.push(format!("`{}` is no_api but has no `issue` number", app_id));
            }
            continue;
        }
        let route_list = match routes {
            Some(toml::Value::Array(values)) if !values.is_empty() => values,
            _ => {
                errors.push(format!(
                    "`{}` declares neither `routes` nor `no_api = true`",
                    app_id
                ));
                continue;
            }
        };
        for route in route_list {
            match route {
                toml::Value::String(route_path) if route_path.starts_with("/api/") => {
                    if !literals.contains(route_path) {
                        errors.push(format!(
                            "`{}` documents {}, which no botserver source serves",
                            app_id, route_path
                        ));
                    }
                }
                other => {
                    errors.push(format!(
                        "`{}` route {} is not an /api/ path",
                        app_id,
                        toml_repr(other)
                    ));
                }
            }
        }
    }
    errors
}

pub fn report(registry: &[(String, String)], errors: &[String]) -> i32 {
    if !errors.is_empty() {
        eprintln!("app contracts: FAILED");
        for error in errors {
            eprintln!("  - {}", error);
        }
        return 1;
    }
    println!(
        "app contracts: {} registry apps classified, smoked and documented",
        registry.len()
    );
    0
}

fn table(pairs: Vec<(&str, toml::Value)>) -> toml::Value {
    let mut map = toml::map::Map::new();
    for (key, value) in pairs {
        map.insert(key.to_string(), value);
    }
    toml::Value::Table(map)
}

fn route_list(items: &[&str]) -> toml::Value {
    toml::Value::Array(
        items
            .iter()
            .map(|item| toml::Value::String(item.to_string()))
            .collect(),
    )
}

pub fn self_test() -> i32 {
    let mut failures = 0usize;
    let registry = vec![
        ("chat".to_string(), "/suite/partials/chat.html".to_string()),
        ("about".to_string(), "/suite/about/about.html".to_string()),
    ];
    let mut classified = HashMap::new();
    classified.insert("chat".to_string(), "apps".to_string());
    classified.insert("about".to_string(), "apps".to_string());
    let smoke_ids: HashSet<String> = ["chat", "about"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let literals: HashSet<String> = ["/api/chat", "/api/product"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let about_clean = table(vec![
        ("no_api", toml::Value::Boolean(true)),
        (
            "reason",
            toml::Value::String("static page rendered from the bundle".to_string()),
        ),
        ("issue", toml::Value::Integer(2119)),
    ]);
    let mut clean = HashMap::new();
    clean.insert(
        "chat".to_string(),
        table(vec![("routes", route_list(&["/api/chat"]))]),
    );
    clean.insert("about".to_string(), about_clean.clone());
    if !validate(&registry, &clean, &classified, &literals, &smoke_ids).is_empty() {
        failures += 1;
        println!("self-test FAILED: clean set passes");
    }
    let mut missing = clean.clone();
    missing.remove("about");
    if validate(&registry, &missing, &classified, &literals, &smoke_ids).is_empty() {
        failures += 1;
        println!("self-test FAILED: missing entry fails");
    }
    let mut invented = HashMap::new();
    invented.insert(
        "chat".to_string(),
        table(vec![("routes", route_list(&["/api/chat/nope"]))]),
    );
    invented.insert("about".to_string(), about_clean.clone());
    if validate(&registry, &invented, &classified, &literals, &smoke_ids).is_empty() {
        failures += 1;
        println!("self-test FAILED: invented route fails");
    }
    let mut vague = HashMap::new();
    vague.insert(
        "chat".to_string(),
        table(vec![("routes", route_list(&["/api/chat"]))]),
    );
    vague.insert(
        "about".to_string(),
        table(vec![
            ("no_api", toml::Value::Boolean(true)),
            ("reason", toml::Value::String("n/a".to_string())),
        ]),
    );
    if validate(&registry, &vague, &classified, &literals, &smoke_ids).is_empty() {
        failures += 1;
        println!("self-test FAILED: vague no_api reason fails");
    }
    let mut unclassified = HashMap::new();
    unclassified.insert("chat".to_string(), "apps".to_string());
    let mut unclassified_contracts = HashMap::new();
    unclassified_contracts.insert(
        "chat".to_string(),
        table(vec![("routes", route_list(&["/api/chat"]))]),
    );
    unclassified_contracts.insert("about".to_string(), about_clean.clone());
    if validate(
        &registry,
        &unclassified_contracts,
        &unclassified,
        &literals,
        &smoke_ids,
    )
    .is_empty()
    {
        failures += 1;
        println!("self-test FAILED: unclassified app fails");
    }
    let smoke_chat: HashSet<String> = ["chat"].iter().map(|s| s.to_string()).collect();
    if validate(
        &registry,
        &unclassified_contracts,
        &classified,
        &literals,
        &smoke_chat,
    )
    .is_empty()
    {
        failures += 1;
        println!("self-test FAILED: app missing from the smoke list fails");
    }
    let mut with_ghost = clean.clone();
    with_ghost.insert(
        "ghost".to_string(),
        table(vec![
            ("no_api", toml::Value::Boolean(true)),
            ("reason", toml::Value::String("x".repeat(30))),
            ("issue", toml::Value::Integer(1)),
        ]),
    );
    if validate(&registry, &with_ghost, &classified, &literals, &smoke_ids).is_empty() {
        failures += 1;
        println!("self-test FAILED: contract for an unknown app fails");
    }
    if failures > 0 {
        println!("app contracts self-test: {} failure(s)", failures);
        return 1;
    }
    println!("app contracts self-test: ok");
    0
}
