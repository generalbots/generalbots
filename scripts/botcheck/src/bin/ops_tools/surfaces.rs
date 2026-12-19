use super::app_contracts;
use super::util::{
    curl_request, normalize_long_equals, py_list_repr, py_repr_str, py_str_value, py_truthy,
    repo_root, take_value,
};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const SHELL_PATH: &str = "/suite/desktop.html";

struct SurfaceError {
    code: i32,
    lines: Vec<String>,
}

impl SurfaceError {
    fn one(code: i32, line: String) -> Self {
        Self {
            code,
            lines: vec![line],
        }
    }
}

fn registry_entries(root: &Path) -> Result<Vec<(String, String)>, SurfaceError> {
    let registry = root.join("botserver/src/apps/registry");
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&registry) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "rs").unwrap_or(false) {
                files.push(path);
            }
        }
    }
    files.sort();
    let regex = match Regex::new(r#"\b(id|url):\s*"([^"]+)""#) {
        Ok(regex) => regex,
        Err(error) => return Err(SurfaceError::one(1, error.to_string())),
    };
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for path in files {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => return Err(SurfaceError::one(1, error.to_string())),
        };
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let pairs: Vec<(String, String)> = regex
            .captures_iter(&text)
            .filter_map(|c| {
                Some((
                    c.get(1).map(|m| m.as_str().to_string())?,
                    c.get(2).map(|m| m.as_str().to_string())?,
                ))
            })
            .collect();
        if pairs.len() % 2 != 0 {
            return Err(SurfaceError::one(
                1,
                format!(
                    "smoke_app_surfaces: {} has an unpaired id/url; the registry layout changed and the surface list can no longer be derived",
                    file_name
                ),
            ));
        }
        let mut index = 0usize;
        while index + 1 < pairs.len() {
            let first = &pairs[index];
            let second = &pairs[index + 1];
            if first.0 != "id" || second.0 != "url" {
                return Err(SurfaceError::one(
                    1,
                    format!(
                        "smoke_app_surfaces: {} declares `{}: {}` before `{}: {}`; expected `id` then `url`",
                        file_name, first.0, first.1, second.0, second.1
                    ),
                ));
            }
            let app_id = first.1.clone();
            let url = second.1.clone();
            if url.starts_with("/suite/") && !seen.contains(&url) {
                seen.insert(url.clone());
                entries.push((app_id, url));
            }
            index += 2;
        }
    }
    if entries.is_empty() {
        return Err(SurfaceError::one(
            1,
            format!("smoke_app_surfaces: no app surfaces in {}", registry.display()),
        ));
    }
    Ok(entries)
}

fn suite_paths(root: &Path) -> Result<Vec<(String, String)>, SurfaceError> {
    let mut surfaces = vec![("desktop-shell".to_string(), SHELL_PATH.to_string())];
    surfaces.extend(registry_entries(root)?);
    Ok(surfaces)
}

fn static_pages(root: &Path) -> Result<Vec<(String, String)>, SurfaceError> {
    let ui = root.join("botui/ui");
    let mut surfaces: Vec<(String, String)> = Vec::new();
    for app in ["cloud", "login"] {
        let directory = ui.join(app);
        if !directory.is_dir() {
            return Err(SurfaceError::one(
                1,
                format!("smoke_app_surfaces: missing {}", directory.display()),
            ));
        }
        let mut pages: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "html").unwrap_or(false) {
                    pages.push(path);
                }
            }
        }
        pages.sort();
        for page in pages {
            let name = page
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let stem = name.strip_suffix(".html").unwrap_or(&name).to_string();
            surfaces.push((format!("{}-{}", app, stem), format!("/{}/{}", app, name)));
        }
    }
    if surfaces.is_empty() {
        return Err(SurfaceError::one(
            1,
            "smoke_app_surfaces: no cloud/login pages found".to_string(),
        ));
    }
    Ok(surfaces)
}

fn verify_files(root: &Path, surfaces: &[(String, String)]) -> Result<(), SurfaceError> {
    let ui = root.join("botui/ui");
    let mut missing: Vec<String> = Vec::new();
    for (label, path) in surfaces {
        let without_query = path.split('?').next().unwrap_or(path);
        let relative = without_query.trim_start_matches('/');
        if !ui.join(relative).is_file() {
            missing.push(format!(
                "smoke_app_surfaces: {} has no file botui/ui{}",
                label, path
            ));
        }
    }
    if !missing.is_empty() {
        return Err(SurfaceError { code: 2, lines: missing });
    }
    Ok(())
}

fn fetch(url: &str) -> Result<(u16, String, String), SurfaceError> {
    let response = match curl_request(url, &[("Accept", "text/html,*/*")], None, 30.0) {
        Ok(response) => response,
        Err(reason) => {
            return Err(SurfaceError::one(
                1,
                format!("FAIL: GET {} did not answer ({})", url, reason),
            ))
        }
    };
    let body = String::from_utf8_lossy(&response.body).to_string();
    Ok((response.status, response.content_type, body))
}

fn check_surface(base: &str, label: &str, path: &str) -> Result<(), SurfaceError> {
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let (status, content_type, body) = fetch(&url)?;
    if status != 200 {
        return Err(SurfaceError::one(
            1,
            format!("FAIL {}: GET {} -> {} (expected 200)", label, url, status),
        ));
    }
    if body.trim().is_empty() {
        return Err(SurfaceError::one(
            1,
            format!("FAIL {}: GET {} -> 200 with an empty body", label, url),
        ));
    }
    if !body.contains('<') {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL {}: GET {} -> 200 but the body has no HTML",
                label, url
            ),
        ));
    }
    if !content_type.contains("text/html") {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL {}: GET {} -> 200 with content-type {} (expected text/html)",
                label,
                url,
                py_repr_str(&content_type)
            ),
        ));
    }
    println!("ok   {:<24} {}", label, path);
    Ok(())
}

fn catalog_entries(payload: &Value) -> HashMap<String, Value> {
    let mut entries = HashMap::new();
    if let Some(apps) = payload.get("apps").and_then(Value::as_array) {
        for item in apps {
            if let Some(obj) = item.as_object() {
                let key = match obj.get("id") {
                    Some(value) => py_str_value(value),
                    None => "None".to_string(),
                };
                entries.insert(key, item.clone());
            }
        }
    }
    entries
}

fn check_catalog(url: &str, ids: &HashSet<String>) -> Result<(), SurfaceError> {
    let (status, _, body) = fetch(url)?;
    if status != 200 {
        return Err(SurfaceError::one(
            1,
            format!("FAIL catalog: GET {} -> {} (expected 200)", url, status),
        ));
    }
    let payload: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            return Err(SurfaceError::one(
                1,
                format!("FAIL catalog: GET {} is not JSON ({})", url, error),
            ))
        }
    };
    let entries = catalog_entries(&payload);
    let mut missing: Vec<String> = ids
        .iter()
        .filter(|id| !entries.contains_key(*id))
        .cloned()
        .collect();
    missing.sort();
    if !missing.is_empty() {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL catalog: GET /api/apps/catalog does not list {}; the launcher cannot open them",
                missing.join(", ")
            ),
        ));
    }
    let mut uncompiled: Vec<String> = ids
        .iter()
        .filter(|id| {
            !matches!(
                entries.get(*id).and_then(|item| item.get("compiled")),
                Some(Value::Bool(true))
            )
        })
        .cloned()
        .collect();
    uncompiled.sort();
    if !uncompiled.is_empty() {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL catalog: the shipping profile does not compile {} (catalog reports compiled=false)",
                uncompiled.join(", ")
            ),
        ));
    }
    println!(
        "ok   {:<24} {} registry ids present and compiled",
        "catalog",
        ids.len()
    );
    Ok(())
}

fn check_integrations_api(base: &str) -> Result<(), SurfaceError> {
    let root = base.trim_end_matches('/');
    let (status, _, body) = fetch(&format!("{}/api/apps/integrations/catalog", root))?;
    if status != 200 {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL integrations: GET /api/apps/integrations/catalog -> {} (expected 200; the Explore pane would be empty)",
                status
            ),
        ));
    }
    let payload: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            return Err(SurfaceError::one(
                1,
                format!(
                    "FAIL integrations: catalog is not JSON ({}); the app cannot render it",
                    error
                ),
            ))
        }
    };
    let providers = match payload.get("providers").and_then(Value::as_array) {
        Some(providers) if !providers.is_empty() => providers,
        _ => {
            return Err(SurfaceError::one(
                1,
                "FAIL integrations: GET /api/apps/integrations/catalog returned no providers"
                    .to_string(),
            ))
        }
    };
    let mut unusable: Vec<String> = Vec::new();
    for item in providers {
        let id = item.as_object().and_then(|o| o.get("id"));
        let truthy = id.map(py_truthy).unwrap_or(false);
        if !truthy {
            unusable.push(match id {
                Some(value) => py_str_value(value),
                None => "None".to_string(),
            });
        }
    }
    if !unusable.is_empty() {
        let shown: Vec<String> = unusable.into_iter().take(5).collect();
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL integrations: catalog providers without an id: {}",
                shown.join(", ")
            ),
        ));
    }
    let (status, _, body) = fetch(&format!("{}/api/apps/integrations/context", root))?;
    if status != 200 {
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL integrations: GET /api/apps/integrations/context -> {} (expected 200, or the documented no_active_bot payload)",
                status
            ),
        ));
    }
    let context: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            return Err(SurfaceError::one(
                1,
                format!("FAIL integrations: context is not JSON ({})", error),
            ))
        }
    };
    let bot_id = context.get("bot_id").map(py_truthy).unwrap_or(false);
    let reason_no_bot = context
        .get("reason")
        .and_then(Value::as_str)
        .map(|s| s == "no_active_bot")
        .unwrap_or(false);
    if !bot_id && !reason_no_bot {
        let mut keys: Vec<String> = context
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        keys.sort();
        return Err(SurfaceError::one(
            1,
            format!(
                "FAIL integrations: context has no bot_id and no documented no_active_bot reason (got {})",
                py_list_repr(&keys)
            ),
        ));
    }
    println!(
        "ok   {:<24} {} providers, context {}",
        "integrations",
        providers.len(),
        if bot_id { "bound" } else { "no_active_bot" }
    );
    Ok(())
}

fn fail(error: SurfaceError) -> i32 {
    for line in error.lines {
        eprintln!("{}", line);
    }
    error.code
}

pub fn smoke_app_surfaces_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut suite_base: Option<String> = None;
    let mut static_base: Option<String> = None;
    let mut catalog: Option<String> = None;
    let mut contracts = false;
    let mut self_test = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--contracts" => contracts = true,
            "--self-test" => self_test = true,
            "--suite-base" => match take_value(&args, &mut i, arg) {
                Ok(v) => suite_base = Some(v),
                Err(msg) => { eprintln!("smoke_app_surfaces.py: error: {}", msg); return 2; }
            },
            "--static-base" => match take_value(&args, &mut i, arg) {
                Ok(v) => static_base = Some(v),
                Err(msg) => { eprintln!("smoke_app_surfaces.py: error: {}", msg); return 2; }
            },
            "--catalog" => match take_value(&args, &mut i, arg) {
                Ok(v) => catalog = Some(v),
                Err(msg) => { eprintln!("smoke_app_surfaces.py: error: {}", msg); return 2; }
            },
            _ => {
                eprintln!("smoke_app_surfaces.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    let root = repo_root();
    if self_test {
        return app_contracts::self_test();
    }
    if contracts {
        let registry = match registry_entries(&root) {
            Ok(registry) => registry,
            Err(error) => return fail(error),
        };
        let loaded = match app_contracts::load_contracts(&root) {
            Ok(contracts) => contracts,
            Err(error) => {
                eprintln!("error: {}", error);
                return 2;
            }
        };
        let classified = app_contracts::classification(&root);
        let literals = match app_contracts::route_literals(&root) {
            Ok(literals) => literals,
            Err(error) => {
                eprintln!("error: {}", error);
                return 2;
            }
        };
        let all_surfaces = match suite_paths(&root) {
            Ok(surfaces) => surfaces,
            Err(error) => return fail(error),
        };
        let smoke_ids: HashSet<String> = all_surfaces.into_iter().map(|(id, _)| id).collect();
        let errors = app_contracts::validate(
            &registry,
            &loaded,
            &classified,
            &literals,
            &smoke_ids,
        );
        return app_contracts::report(&registry, &errors);
    }
    let suite_base = match suite_base {
        Some(value) => value,
        None => {
            eprintln!(
                "smoke_app_surfaces.py: error: --suite-base and --static-base are required (or use --contracts)"
            );
            return 2;
        }
    };
    let static_base = match static_base {
        Some(value) => value,
        None => {
            eprintln!(
                "smoke_app_surfaces.py: error: --suite-base and --static-base are required (or use --contracts)"
            );
            return 2;
        }
    };
    let suite_all = match suite_paths(&root) {
        Ok(surfaces) => surfaces,
        Err(error) => return fail(error),
    };
    let static_surfaces = match static_pages(&root) {
        Ok(surfaces) => surfaces,
        Err(error) => return fail(error),
    };
    let catalog_url = catalog.unwrap_or_else(|| {
        format!(
            "{}/api/apps/catalog",
            suite_base.trim_end_matches('/')
        )
    });
    let (status, _, body) = match fetch(&catalog_url) {
        Ok(result) => result,
        Err(error) => return fail(error),
    };
    if status != 200 {
        return fail(SurfaceError::one(
            1,
            format!(
                "FAIL catalog: GET {} -> {} (expected 200)",
                catalog_url, status
            ),
        ));
    }
    let payload: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            return fail(SurfaceError::one(
                1,
                format!("FAIL catalog: GET {} is not JSON ({})", catalog_url, error),
            ))
        }
    };
    let entries = catalog_entries(&payload);
    let registry = match registry_entries(&root) {
        Ok(registry) => registry,
        Err(error) => return fail(error),
    };
    let registry_ids: HashSet<String> = registry.iter().map(|(id, _)| id.clone()).collect();
    let mut missing: Vec<String> = registry_ids
        .iter()
        .filter(|id| !entries.contains_key(*id))
        .cloned()
        .collect();
    missing.sort();
    if !missing.is_empty() {
        return fail(SurfaceError::one(
            1,
            format!(
                "FAIL catalog: GET /api/apps/catalog does not list {}; the launcher cannot open them",
                missing.join(", ")
            ),
        ));
    }
    let compiled_ids: HashSet<String> = registry_ids
        .iter()
        .filter(|id| {
            matches!(
                entries.get(*id).and_then(|item| item.get("compiled")),
                Some(Value::Bool(true))
            )
        })
        .cloned()
        .collect();
    let mut uncompiled: Vec<String> = registry_ids
        .difference(&compiled_ids)
        .cloned()
        .collect();
    uncompiled.sort();
    if !uncompiled.is_empty() {
        println!(
            "smoke_app_surfaces: skipping non-compiled registry apps in this profile: {}",
            uncompiled.join(", ")
        );
    }
    let suite: Vec<(String, String)> = suite_all
        .into_iter()
        .filter(|(label, _)| {
            label.as_str() == "desktop-shell" || compiled_ids.contains(label.as_str())
        })
        .collect();
    if let Err(error) = verify_files(&root, &suite) {
        return fail(error);
    }
    if let Err(error) = verify_files(&root, &static_surfaces) {
        return fail(error);
    }
    println!(
        "smoke_app_surfaces: {} suite + {} static surfaces",
        suite.len(),
        static_surfaces.len()
    );
    for (label, path) in &suite {
        if let Err(error) = check_surface(&suite_base, label, path) {
            return fail(error);
        }
    }
    for (label, path) in &static_surfaces {
        if let Err(error) = check_surface(&static_base, label, path) {
            return fail(error);
        }
    }
    if let Err(error) = check_catalog(&catalog_url, &compiled_ids) {
        return fail(error);
    }
    if compiled_ids.contains("integrations") {
        if let Err(error) = check_integrations_api(&suite_base) {
            return fail(error);
        }
    } else {
        println!(
            "smoke_app_surfaces: integrations not compiled in this profile, skipping API check"
        );
    }
    println!("smoke_app_surfaces: every shipped app surface answered");
    0
}
