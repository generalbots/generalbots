//! Write mode, phantom reporting and the provenance listing.

use crate::cli_build;
use crate::cli_checks;
use crate::inventory::{self, Asset};
use crate::paths;
use crate::registry;
use crate::screens;
use std::collections::{BTreeSet, HashSet};
use std::fs;

pub fn write(only: Option<&HashSet<String>>) -> Result<i32, String> {
    let built = cli_build::build()?;
    let mut written = 0usize;
    for (name, svg) in &built {
        if let Some(only) = only {
            if !only.is_empty() && !only.contains(name) {
                continue;
            }
        }
        let path = paths::suite_assets().join(name);
        if path.is_file() {
            if let Ok(existing) = fs::read_to_string(&path) {
                if existing.as_str() == svg.as_str() {
                    continue;
                }
            }
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("write {}: {error}", parent.display()))?;
        }
        fs::write(&path, svg).map_err(|error| format!("write {}: {error}", path.display()))?;
        written += 1;
    }
    let pages = cli_checks::rewrite_embeds(&built)?;
    println!(
        "gen_botbook_svgs: {written} asset(s) written of {}, {pages} page(s) rewrapped",
        built.len()
    );
    Ok(0)
}

fn not_an_app(asset: &Asset) -> bool {
    for page in &asset.referenced_by {
        let path = paths::book().join(page);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&bytes);
        if text.contains("botbook:not-an-app") {
            return true;
        }
    }
    false
}

fn phantom_ids() -> Result<Vec<String>, String> {
    let apps = registry::apps()?;
    let mut found: BTreeSet<String> = BTreeSet::new();
    for asset in inventory::assets()? {
        if asset.kind == "screen" && !apps.contains_key(&asset.app_id) && !not_an_app(asset) {
            found.insert(asset.app_id.clone());
        }
    }
    Ok(found.into_iter().collect())
}

pub fn listing() -> Result<i32, String> {
    let coverage = screens::coverage()?;
    println!(
        "{:<34} {:<8} {:<8} {:>3} {:>3} {:>3}  sources",
        "asset", "kind", "registry", "nav", "col", "act"
    );
    let apps = registry::apps()?;
    let mut missing_registry: Vec<String> = Vec::new();
    for asset in inventory::assets()? {
        let app = apps.get(&asset.app_id);
        let stats = coverage.get(&asset.name);
        if asset.kind == "screen" && app.is_none() {
            missing_registry.push(asset.app_id.clone());
        }
        let nav = stats.and_then(|map| map.get("nav")).copied().unwrap_or(0);
        let columns = stats
            .and_then(|map| map.get("columns"))
            .copied()
            .unwrap_or(0);
        let actions = stats
            .and_then(|map| map.get("actions"))
            .copied()
            .unwrap_or(0);
        let source = match asset.sources.first() {
            Some(value) => value.as_str(),
            None => "-",
        };
        println!(
            "{:<34} {:<8} {:<8} {:>3} {:>3} {:>3}  {}",
            asset.name,
            asset.kind,
            if app.is_some() { "yes" } else { "no" },
            nav,
            columns,
            actions,
            source
        );
    }
    missing_registry.sort();
    missing_registry.dedup();
    let phantoms = phantom_ids()?;
    let phantoms_again = phantom_ids()?;
    println!(
        "\nnot in the app catalogue ({}): {}",
        missing_registry.len(),
        missing_registry.join(", ")
    );
    println!(
        "screens with no registry id and no `botbook:not-an-app` note ({}): {}",
        phantoms.len(),
        phantoms_again.join(", ")
    );
    Ok(0)
}
