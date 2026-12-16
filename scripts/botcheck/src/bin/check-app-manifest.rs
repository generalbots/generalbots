use regex::Regex;
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const REGISTRY_PATH: &str = "botui/ui/suite/js/window-manager/01_registry.js";
const PRODUCT_PATH: &str = "botserver/.product";
// Use JavaScript's whitespace set for the source patterns and .product values.
const JS_SPACE: &str =
    r"[\x09-\x0D\x20\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000\uFEFF]";
const CORE_IDS: [&str; 4] = ["about", "admin", "settings", "auth"];

struct App<'a> {
    id: &'a str,
    hx_get: Option<&'a str>,
}

fn parse_registry(source: &str) -> Result<Vec<App<'_>>, regex::Error> {
    let blocks = Regex::new(&format!(
        r#"\{{{JS_SPACE}*id:{JS_SPACE}*"([^"]+)"(?s:.*?)(?:\n{JS_SPACE}*\}}|\}},)"#
    ))?;
    let targets = Regex::new(&format!(r#"hxGet:{JS_SPACE}*"([^"]*)""#))?;
    Ok(blocks
        .captures_iter(source)
        .map(|block| {
            let (block, [id]) = block.extract();
            let hx_get = targets
                .captures(block)
                .map(|target| target.extract::<1>().1[0]);
            App { id, hx_get }
        })
        .collect())
}

fn product_list<'a>(source: &'a str, key: &str) -> Vec<&'a str> {
    source
        .split(['\r', '\n', '\u{2028}', '\u{2029}'])
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .into_iter()
        .flat_map(|line| line.split(','))
        .map(|id| {
            id.trim_matches(|ch: char| ch == '\u{FEFF}' || (ch.is_whitespace() && ch != '\u{85}'))
        })
        .filter(|id| !id.is_empty())
        .collect()
}

fn duplicates<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    let mut repeated = HashSet::new();
    ids.into_iter()
        .filter(|&id| !seen.insert(id) && repeated.insert(id))
        .collect()
}

fn hx_get_file(target: &str) -> String {
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    if path.starts_with('/') {
        format!("botui/ui{path}")
    } else {
        path.to_owned()
    }
}

fn target_path(root: &Path, file: &str) -> PathBuf {
    // Node normalized `..` before checking the path, even across missing directories.
    let mut path = root.to_path_buf();
    for part in Path::new(file).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    if file.ends_with('/') || (cfg!(windows) && file.ends_with('\\')) {
        path.push("");
    }
    path
}

fn add_list(problems: &mut Vec<String>, message: &str, ids: &[&str]) {
    if !ids.is_empty() {
        problems.push(format!("{message}{}", ids.join(", ")));
    }
}

fn manifest_problems(
    root: &Path,
    registry: &[App<'_>],
    apps: &[&str],
    preview: &[&str],
    hidden: &[&str],
) -> Vec<String> {
    let reg_ids: Vec<_> = registry.iter().map(|app| app.id).collect();
    let registered: HashSet<_> = reg_ids.iter().copied().collect();
    let all_listed: Vec<_> = apps.iter().chain(preview).chain(hidden).copied().collect();
    let listed: HashSet<_> = all_listed.iter().copied().collect();
    let mut problems = Vec::new();

    add_list(
        &mut problems,
        "Duplicate registry ids: ",
        &duplicates(reg_ids.iter().copied()),
    );
    let unclassified: Vec<_> = reg_ids
        .into_iter()
        .filter(|id| !listed.contains(id) && !CORE_IDS.contains(id))
        .collect();
    add_list(
        &mut problems,
        "Registered but not classified in .product (ship in apps=, preview_apps=, or hidden_apps=):\n  ",
        &unclassified,
    );

    for (ids, message) in [
        (
            apps,
            "In .product apps= but missing from APPS_REGISTRY (no launcher tile):\n  ",
        ),
        (
            preview,
            "In .product preview_apps= but missing from APPS_REGISTRY:\n  ",
        ),
        (
            hidden,
            "In .product hidden_apps= but missing from APPS_REGISTRY:\n  ",
        ),
    ] {
        let missing: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| !registered.contains(id))
            .collect();
        add_list(&mut problems, message, &missing);
    }

    for app in registry {
        let Some(target) = app.hx_get.filter(|target| !target.is_empty()) else {
            problems.push(format!("Registry app '{}' has no hxGet", app.id));
            continue;
        };
        let file = hx_get_file(target);
        if !file.is_empty() && !target_path(root, &file).exists() {
            problems.push(format!(
                "Registry app '{}' hxGet target missing: {target} (expected {file})",
                app.id
            ));
        }
    }

    add_list(
        &mut problems,
        "Ids listed in more than one of apps/preview_apps/hidden_apps: ",
        &duplicates(all_listed),
    );
    problems
}

fn read(root: &Path, relative: &str) -> io::Result<String> {
    fs::read(root.join(relative))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| io::Error::new(error.kind(), format!("{relative}: {error}")))
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let root = std::env::current_dir()?;
    let registry = read(&root, REGISTRY_PATH)?;
    let registry = parse_registry(&registry)?;
    let product = read(&root, PRODUCT_PATH)?;
    let apps = product_list(&product, "apps");
    let preview = product_list(&product, "preview_apps");
    let hidden = product_list(&product, "hidden_apps");
    let problems = manifest_problems(&root, &registry, &apps, &preview, &hidden);
    let (registry_count, apps_count, preview_count, hidden_count) =
        (registry.len(), apps.len(), preview.len(), hidden.len());

    if problems.is_empty() {
        println!("App manifest check OK");
        println!("Registry apps: {registry_count}");
        println!("Product: apps={apps_count} preview={preview_count} hidden={hidden_count}");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("App manifest check FAILED\n");
        for problem in problems {
            eprintln!("- {problem}");
        }
        eprintln!("\nRegistry: {REGISTRY_PATH} ({registry_count} apps)");
        eprintln!(
            "Product:  {PRODUCT_PATH} (apps={apps_count}, preview={preview_count}, hidden={hidden_count})"
        );
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("App manifest check FAILED\n\n- {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_product_uses_first_assignment_and_trims_values() {
        let source = "apps =ignored\rapps= first, ,\u{FEFF}second \r\napps=ignored";
        assert_eq!(product_list(source, "apps"), ["first", "second"]);
        assert!(product_list(source, "preview_apps").is_empty());
    }

    #[test]
    fn test_manifest_reports_unclassified_duplicates_and_targets() -> Result<(), regex::Error> {
        let registry = parse_registry(
            r#"
            { id: "about", hxGet: "?only-a-query" },
            { id: "alpha", hxGet: "/suite/missing.html?view=1" },
            { id: "alpha", hxGet: "" },
            { id: "unclassified"
            },
            "#,
        )?;
        let problems = manifest_problems(
            Path::new(env!("CARGO_MANIFEST_DIR")),
            &registry,
            &["alpha"],
            &["alpha"],
            &[],
        );
        assert_eq!(
            problems,
            [
                "Duplicate registry ids: alpha",
                "Registered but not classified in .product (ship in apps=, preview_apps=, or hidden_apps=):\n  unclassified",
                "Registry app 'alpha' hxGet target missing: /suite/missing.html?view=1 (expected botui/ui/suite/missing.html)",
                "Registry app 'alpha' has no hxGet",
                "Registry app 'unclassified' has no hxGet",
                "Ids listed in more than one of apps/preview_apps/hidden_apps: alpha",
            ]
        );
        Ok(())
    }
}
