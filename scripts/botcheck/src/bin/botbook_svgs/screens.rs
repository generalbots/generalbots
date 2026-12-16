//! Screen models: the app's real shell, drawn with skeleton records.

use crate::inventory;
use crate::markup;
use crate::registry;
use crate::render::Screen;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

fn noise_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        Regex::new(r"(?i)^(loading[.…]*|loading\b.*|service unavailable|saving|saved|cancel|close|ok|yes|no)$")
            .map_err(|error| error.to_string())
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn clean(values: &[String], limit: usize) -> Result<Vec<String>, String> {
    let noise = noise_re()?;
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim();
        if value.is_empty() || noise.is_match(value) || value.contains('{') {
            continue;
        }
        if !out.iter().any(|existing| existing.as_str() == value) {
            out.push(value.to_owned());
        }
    }
    out.truncate(limit);
    Ok(out)
}

fn load_screen(asset_name: &str) -> Result<Screen, String> {
    let assets = inventory::assets()?;
    let asset = match assets
        .iter()
        .find(|item| item.name.as_str() == asset_name)
    {
        Some(asset) => asset,
        None => return Err(format!("screens: unknown asset {asset_name}")),
    };
    let apps = registry::apps()?;
    let app = apps.get(&asset.app_id);
    let structure = markup::structure(&asset.sources, &asset.focus)?;
    let categories = registry::categories()?;
    let category = match app {
        Some(app) => categories
            .get(&app.category)
            .cloned()
            .unwrap_or_else(|| app.category.clone()),
        None => String::new(),
    };
    let accent = app.map_or(String::new(), |app| app.color.clone());
    Ok(Screen {
        app_id: asset.app_id.clone(),
        title: asset.title.clone(),
        category,
        accent,
        nav: clean(&structure.nav, 6)?,
        columns: clean(&structure.columns, 6)?,
        filters: clean(&structure.filters, 1)?,
        actions: clean(&structure.actions, 2)?,
        regions: clean(&structure.regions, 3)?,
        skeleton_rows: 7,
        board: structure.has_board && structure.columns.len() < 2,
        calendar: structure.has_calendar && !structure.has_board,
        caption: String::new(),
        sources: structure.source.clone(),
    })
}

pub fn screen(asset_name: &str) -> Result<Screen, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Screen>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = match cache.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        if let Some(found) = guard.get(asset_name) {
            return Ok(found.clone());
        }
    }
    let built = load_screen(asset_name)?;
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    };
    guard.insert(asset_name.to_owned(), built.clone());
    Ok(built)
}

pub fn coverage() -> Result<BTreeMap<String, BTreeMap<String, usize>>, String> {
    let mut summary = BTreeMap::new();
    for asset in inventory::assets()? {
        if asset.kind != "screen" {
            continue;
        }
        let model = screen(&asset.name)?;
        let mut stats = BTreeMap::new();
        stats.insert("nav".to_owned(), model.nav.len());
        stats.insert("columns".to_owned(), model.columns.len());
        stats.insert("filters".to_owned(), model.filters.len());
        stats.insert("actions".to_owned(), model.actions.len());
        stats.insert("regions".to_owned(), model.regions.len());
        summary.insert(asset.name.clone(), stats);
    }
    Ok(summary)
}

pub fn screen_source_paths(asset_name: &str) -> Result<Vec<String>, String> {
    let assets = inventory::assets()?;
    match assets
        .iter()
        .find(|item| item.name.as_str() == asset_name)
    {
        Some(asset) => Ok(asset.sources.clone()),
        None => Err(format!("screens: unknown asset {asset_name}")),
    }
}
