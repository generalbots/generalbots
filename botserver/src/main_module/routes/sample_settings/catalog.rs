//! Embedded sample-workday catalog, locale normalization and group helpers.

use botcore::i18n::{self, Locale};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use super::CATALOG_JSON;

/// Ten locale catalogs supported by Settings → Sample.
pub(super) const SUPPORTED_LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

/// Canonical template order shown in the UI.
pub(super) const TEMPLATE_ORDER: &[&str] = &[
    "finance",
    "legal-services",
    "agribusiness",
    "media-marketing",
    "telecom",
    "engineering-manufacturing",
    "logistics",
    "healthcare",
    "education",
    "retail",
];

/// Canonical group order from the catalog (all 71 registry app IDs).
pub(super) const GROUP_ORDER: &[&str] = &[
    "collaboration",
    "work",
    "xrm",
    "billing",
    "store",
    "support",
    "utilities",
    "creative",
    "development",
    "operations",
];

/// The four files every company/locale combination ships (issue #4244).
pub(super) const ASSET_KINDS: &[&str] = &["brief", "tracker", "request", "meeting"];

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Catalog {
    pub(super) version: u32,
    pub(super) reference_date: String,
    #[serde(default)]
    pub(super) app_groups: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub(super) templates: BTreeMap<String, CatalogTemplate>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogPack {
    pub(super) path: String,
    pub(super) sha256: String,
    pub(super) bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogTemplate {
    pub(super) company: String,
    pub(super) case_id: String,
    #[serde(default)]
    pub(super) staff: Vec<CatalogStaff>,
    #[serde(default)]
    pub(super) learner: Option<CatalogLearner>,
    #[serde(default)]
    pub(super) reviews: Vec<CatalogReview>,
    #[serde(default)]
    pub(super) locales: BTreeMap<String, BTreeMap<String, CatalogAsset>>,
    #[serde(default)]
    pub(super) packs: BTreeMap<String, CatalogPack>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogStaff {
    pub(super) name: String,
    pub(super) role: String,
    pub(super) alias: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogLearner {
    #[serde(default)]
    pub(super) alias: String,
    #[serde(default)]
    pub(super) source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogReview {
    pub(super) item_key: String,
    pub(super) planned: i64,
    pub(super) checked: i64,
    pub(super) owner: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CatalogAsset {
    pub(super) path: String,
    pub(super) sha256: String,
    #[serde(default)]
    pub(super) bytes: Option<u64>,
    #[serde(default)]
    pub(super) filename: Option<String>,
}

pub(super) fn catalog() -> Result<&'static Catalog, &'static str> {
    static CELL: OnceLock<Result<Catalog, String>> = OnceLock::new();
    let loaded = CELL.get_or_init(|| {
        serde_json::from_str(CATALOG_JSON)
            .map_err(|error| format!("embedded sample-workday catalog is invalid: {error}"))
    });
    match loaded {
        Ok(catalog) => Ok(catalog),
        Err(message) => Err(message.as_str()),
    }
}

pub(super) fn canonical_supported(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    for candidate in SUPPORTED_LOCALES {
        if candidate.eq_ignore_ascii_case(trimmed) {
            return Some(candidate);
        }
    }
    let parsed = Locale::new(trimmed)?;
    let language = parsed.language();
    for candidate in SUPPORTED_LOCALES {
        if candidate.eq_ignore_ascii_case(language) {
            return Some(candidate);
        }
    }
    match language {
        "pt" => Some("pt-BR"),
        "zh" => Some("zh-CN"),
        _ => None,
    }
}

pub(super) fn translated(locale: &Locale, key: &str, fallback: &str) -> String {
    let value = i18n::t(locale, key);
    if value.is_empty() || value == format!("[{key}]") {
        fallback.to_string()
    } else {
        value
    }
}

pub(super) fn group_fallback_name(id: &str) -> &'static str {
    match id {
        "collaboration" => "Collaboration",
        "work" => "Work",
        "xrm" => "XRM & People",
        "billing" => "Billing",
        "store" => "Store",
        "support" => "Support",
        "utilities" => "Timer & Notepad",
        "creative" => "Creative",
        "development" => "Development",
        "operations" => "Operations",
        _ => "Sample",
    }
}

pub(super) fn default_groups(template_id: &str) -> Vec<String> {
    let groups: &[&str] = match template_id {
        "finance" => &["collaboration", "work", "billing", "xrm"],
        "legal-services" => &["collaboration", "work", "xrm", "billing", "support"],
        "agribusiness" => &["collaboration", "work", "store", "utilities"],
        "media-marketing" => &["collaboration", "work", "creative", "xrm"],
        "telecom" => &["collaboration", "work", "xrm", "support", "store", "billing"],
        "engineering-manufacturing" => &["collaboration", "work", "store", "support", "operations"],
        "logistics" => &["collaboration", "work", "support", "xrm", "utilities"],
        "healthcare" => &["collaboration", "work", "support", "utilities"],
        "education" => &["collaboration", "work", "billing", "utilities"],
        "retail" => &["collaboration", "work", "store", "xrm", "billing", "support"],
        _ => &["collaboration"],
    };
    groups.iter().map(|id| (*id).to_string()).collect()
}

pub(super) fn template_exists(id: &str) -> bool {
    if !TEMPLATE_ORDER.contains(&id) {
        return false;
    }
    match catalog() {
        Ok(catalog) => catalog.templates.contains_key(id),
        Err(_) => false,
    }
}

fn group_exists(id: &str) -> bool {
    if !GROUP_ORDER.contains(&id) {
        return false;
    }
    match catalog() {
        Ok(catalog) => catalog.app_groups.contains_key(id),
        Err(_) => false,
    }
}

pub(super) fn normalize_groups(raw: &[String]) -> Result<Vec<String>, String> {
    let mut selected: BTreeSet<String> = BTreeSet::new();
    for entry in raw {
        let id = entry.trim();
        if id.is_empty() {
            continue;
        }
        if !group_exists(id) {
            return Err(format!("unknown sample group: {id}"));
        }
        selected.insert(id.to_string());
    }
    Ok(GROUP_ORDER
        .iter()
        .filter(|group| selected.contains(**group))
        .map(|group| (*group).to_string())
        .collect())
}

pub(super) fn asset_filename(asset: &CatalogAsset) -> String {
    asset
        .filename
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| asset.path.rsplit('/').next().unwrap_or(&asset.path).to_string())
}

pub(super) fn asset_files(
    template: &CatalogTemplate,
    locale_code: &str,
) -> (Vec<String>, Vec<serde_json::Value>) {
    let locale_assets = template
        .locales
        .get(locale_code)
        .or_else(|| template.locales.get("en"));
    let mut names: Vec<String> = Vec::new();
    let mut metadata: Vec<serde_json::Value> = Vec::new();
    if let Some(assets) = locale_assets {
        for kind in ASSET_KINDS {
            if let Some(asset) = assets.get(*kind) {
                let filename = asset_filename(asset);
                if !filename.is_empty() && !names.contains(&filename) {
                    names.push(filename.clone());
                }
                metadata.push(serde_json::json!({
                    "kind": kind,
                    "path": asset.path,
                    "sha256": asset.sha256,
                    "bytes": asset.bytes,
                    "filename": filename
                }));
            }
        }
    }
    (names, metadata)
}

pub(super) fn fixture_items(locale: &Locale, template_id: &str, group_id: &str) -> Vec<String> {
    let key = format!("sample-fixture-{template_id}-{group_id}");
    if i18n::has_message(&key) {
        let raw = i18n::t(locale, &key);
        let items: Vec<String> = raw
            .split('|')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect();
        if !items.is_empty() {
            return items;
        }
    }
    Vec::new()
}

pub(super) fn workday_items(locale: &Locale, template_id: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let suffixes = ["title", "context", "request", "item-a", "item-b", "item-c", "item-d"];
    for suffix in suffixes {
        let key = format!("sample-workday-{template_id}-{suffix}");
        if !i18n::has_message(&key) {
            continue;
        }
        let value = i18n::t(locale, &key);
        if !value.is_empty() && !value.starts_with('[') && !items.contains(&value) {
            items.push(value);
        }
    }
    items
}
