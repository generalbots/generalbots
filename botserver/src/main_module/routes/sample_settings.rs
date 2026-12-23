//! Settings → Sample (#4244).
//!
//! Backend for the Settings → Sample panel: ten localized company templates,
//! independent app groups, a side-effect-free preview and a per-user selection
//! persisted in `user_preferences` with optimistic revision checks.
//!
//! The fixed catalog is the same `bottemplates/sample-workday/catalog.json`
//! shipped with the localized workday examples; preview never downloads or
//! writes anything and resolves display strings through the project's
//! `botcore::i18n` catalog.

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use botcore::i18n::{self, Locale};
use botcore::shared::state::AppState;
use botsettings::settings_api::{read_pref, try_write_pref};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

/// Preference key holding the personal sample selection for one user.
const SAMPLE_PREF_KEY: &str = "settings_sample_v1";

/// Ten locale catalogs supported by Settings → Sample.
const SUPPORTED_LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

/// Canonical template order shown in the UI.
const TEMPLATE_ORDER: &[&str] = &[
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
const GROUP_ORDER: &[&str] = &[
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
const ASSET_KINDS: &[&str] = &["brief", "tracker", "request", "meeting"];

/// Embedded fixed catalog (no network access, no external data).
const CATALOG_JSON: &str = include_str!("../../../../bottemplates/sample-workday/catalog.json");

#[derive(Debug, Clone, Deserialize)]
struct Catalog {
    version: u32,
    reference_date: String,
    app_groups: std::collections::BTreeMap<String, Vec<String>>,
    templates: std::collections::BTreeMap<String, CatalogTemplate>,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogTemplate {
    company: String,
    case_id: String,
    #[serde(default)]
    staff: Vec<CatalogStaff>,
    #[serde(default)]
    locales: std::collections::BTreeMap<String, std::collections::BTreeMap<String, CatalogAsset>>,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogStaff {
    name: String,
    role: String,
    alias: String,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogAsset {
    path: String,
    sha256: String,
}

fn catalog() -> &'static Catalog {
    static CELL: OnceLock<Catalog> = OnceLock::new();
    CELL.get_or_init(|| {
        serde_json::from_str(CATALOG_JSON)
            .expect("embedded sample-workday catalog must be valid JSON")
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredSelection {
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    locale: Option<String>,
    #[serde(default)]
    last_template: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SelectionBody {
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    groups: Option<Vec<String>>,
    #[serde(default)]
    expected_revision: Option<u64>,
    #[serde(default)]
    locale: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    template: Option<String>,
    groups: Option<String>,
    locale: Option<String>,
}

type ApiResponse = (StatusCode, Json<Value>);

fn ok(body: Value) -> ApiResponse {
    (StatusCode::OK, Json(body))
}

fn bad_request(error: &str, message: &str) -> ApiResponse {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": error, "message": message })),
    )
}

fn unauthorized() -> ApiResponse {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "unauthorized", "message": "authentication required" })),
    )
}

fn service_unavailable(message: &str) -> ApiResponse {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": "service_unavailable", "message": message })),
    )
}

fn unsupported_locale(message: &str) -> ApiResponse {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "unsupported_locale", "message": message })),
    )
}

fn canonical_supported(raw: &str) -> Option<&'static str> {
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

fn locale_for_headers_or_override(headers: &HeaderMap, override_value: Option<&str>) -> (Locale, &'static str) {
    if let Some(canonical) = override_value.and_then(canonical_supported) {
        return (Locale::new(canonical).unwrap_or_default(), canonical);
    }
    let negotiated = i18n::locale_from_headers(headers);
    let rendered = negotiated.to_string();
    let canonical = canonical_supported(&rendered)
        .or_else(|| canonical_supported(negotiated.language()))
        .unwrap_or("en");
    (Locale::new(canonical).unwrap_or(negotiated), canonical)
}

fn translated(locale: &Locale, key: &str, fallback: &str) -> String {
    let value = i18n::t(locale, key);
    if value.is_empty() || value == format!("[{key}]") {
        fallback.to_string()
    } else {
        value
    }
}

fn group_fallback_name(id: &str) -> &'static str {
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

fn default_groups(template_id: &str) -> Vec<String> {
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

fn template_exists(id: &str) -> bool {
    TEMPLATE_ORDER.contains(&id) && catalog().templates.contains_key(id)
}

fn group_exists(id: &str) -> bool {
    GROUP_ORDER.contains(&id) && catalog().app_groups.contains_key(id)
}

fn normalize_groups(raw: &[String]) -> Result<Vec<String>, String> {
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

fn sanitize_stored(mut state: StoredSelection) -> StoredSelection {
    let template_valid = state.template.as_deref().is_some_and(template_exists);
    if !template_valid {
        state.template = None;
        state.groups.clear();
    }
    if state.template.is_none() {
        state.groups.clear();
    }
    state.groups = normalize_groups(&state.groups).unwrap_or_default();
    let last_valid = state
        .last_template
        .as_deref()
        .is_some_and(template_exists);
    if !last_valid {
        state.last_template = state.template.clone();
    }
    let locale_valid = state
        .locale
        .as_deref()
        .map(|locale| canonical_supported(locale).is_some());
    match locale_valid {
        Some(false) => {
            state.locale = state.template.as_ref().map(|_| "en".to_string());
        }
        None if state.template.is_some() => {
            state.locale = Some("en".to_string());
        }
        _ => {}
    }
    state
}

fn load_state(conn: &mut diesel::PgConnection, user_id: uuid::Uuid) -> StoredSelection {
    let value = read_pref(conn, user_id, SAMPLE_PREF_KEY);
    if value.is_null() {
        return StoredSelection::default();
    }
    match serde_json::from_value::<StoredSelection>(value) {
        Ok(state) => sanitize_stored(state),
        Err(_) => StoredSelection::default(),
    }
}

fn apps_for_groups(groups: &[String]) -> Vec<String> {
    let catalog = catalog();
    let mut apps: Vec<String> = Vec::new();
    for group in groups {
        if let Some(list) = catalog.app_groups.get(group) {
            for app in list {
                if !apps.contains(app) {
                    apps.push(app.clone());
                }
            }
        }
    }
    apps
}

fn affected_apps(
    old: &StoredSelection,
    new_template: &Option<String>,
    new_groups: &[String],
) -> Vec<String> {
    let mut groups: Vec<String> = Vec::new();
    if old.template != *new_template {
        groups.extend(old.groups.iter().cloned());
        groups.extend(new_groups.iter().cloned());
    } else {
        for group in &old.groups {
            if !new_groups.contains(group) {
                groups.push(group.clone());
            }
        }
        for group in new_groups {
            if !old.groups.contains(group) {
                groups.push(group.clone());
            }
        }
    }
    apps_for_groups(&groups)
}

fn group_availability(locale: &Locale) -> Value {
    let catalog = catalog();
    let mut map = Map::new();
    for group_id in GROUP_ORDER {
        let apps: Vec<Value> = catalog
            .app_groups
            .get(*group_id)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|app_id| {
                let app_name = translated(
                    locale,
                    &format!("sample-app-{app_id}"),
                    app_id,
                );
                json!({
                    "id": app_id,
                    "name": app_name,
                    "available": true,
                    "reason": ""
                })
            })
            .collect();
        let name = translated(
            locale,
            &format!("sample-group-{group_id}-name"),
            group_fallback_name(group_id),
        );
        let description = translated(
            locale,
            &format!("sample-group-{group_id}-desc"),
            &name,
        );
        map.insert(
            (*group_id).to_string(),
            json!({
                "id": group_id,
                "name": name,
                "description": description,
                "available": true,
                "enabled": true,
                "reason": "",
                "apps": apps
            }),
        );
    }
    Value::Object(map)
}

fn template_list(locale: &Locale) -> Vec<Value> {
    let catalog = catalog();
    TEMPLATE_ORDER
        .iter()
        .filter_map(|template_id| {
            let template = catalog.templates.get(*template_id)?;
            let name = translated(
                locale,
                &format!("sample-template-{template_id}-name"),
                template_id,
            );
            let task = translated(
                locale,
                &format!("sample-template-{template_id}-task"),
                "",
            );
            let mut locales: Vec<String> = template.locales.keys().cloned().collect();
            locales.sort();
            Some(json!({
                "id": template_id,
                "name": name,
                "task": task,
                "company": template.company,
                "case_id": template.case_id,
                "locales": locales
            }))
        })
        .collect()
}

fn asset_files(template: &CatalogTemplate, locale_code: &str) -> (Vec<String>, Vec<Value>) {
    let locale_assets = template
        .locales
        .get(locale_code)
        .or_else(|| template.locales.get("en"));
    let mut names: Vec<String> = Vec::new();
    let mut metadata: Vec<Value> = Vec::new();
    if let Some(assets) = locale_assets {
        for kind in ASSET_KINDS {
            if let Some(asset) = assets.get(*kind) {
                let filename = asset.path.rsplit('/').next().unwrap_or(&asset.path);
                if !filename.is_empty() && !names.contains(&filename.to_string()) {
                    names.push(filename.to_string());
                }
                metadata.push(json!({
                    "kind": kind,
                    "path": asset.path,
                    "sha256": asset.sha256,
                    "filename": filename
                }));
            }
        }
    }
    (names, metadata)
}

fn fixture_items(locale: &Locale, template_id: &str, group_id: &str) -> Vec<String> {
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

fn workday_items(locale: &Locale, template_id: &str) -> Vec<String> {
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

fn build_preview(
    template_id: &str,
    template: &CatalogTemplate,
    groups: &[String],
    locale: &Locale,
    locale_code: &str,
) -> Value {
    let catalog = catalog();
    let template_name = translated(
        locale,
        &format!("sample-template-{template_id}-name"),
        template_id,
    );
    let task = translated(
        locale,
        &format!("sample-template-{template_id}-task"),
        "",
    );
    let (file_names, file_metadata) = asset_files(template, locale_code);
    let mut examples: Vec<Value> = Vec::new();
    for group_id in groups {
        let group = group_id.as_str();
        let title = translated(
            locale,
            &format!("sample-group-{group}-name"),
            group_fallback_name(group),
        );
        let description = translated(
            locale,
            &format!("sample-group-{group}-desc"),
            &title,
        );
        let mut items = fixture_items(locale, template_id, group);
        if group == "collaboration" {
            for filename in &file_names {
                if !items.contains(filename) {
                    items.push(filename.clone());
                }
            }
        }
        if items.is_empty() {
            items = workday_items(locale, template_id);
        }
        let app_entries: Vec<Value> = catalog
            .app_groups
            .get(group)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|app_id| {
                json!({
                    "id": app_id,
                    "name": translated(locale, &format!("sample-app-{app_id}"), app_id),
                    "available": true,
                    "reason": ""
                })
            })
            .collect();
        let counts = json!({
            "items": items.len(),
            "apps": app_entries.len(),
            "files": file_metadata.len()
        });
        examples.push(json!({
            "group": group,
            "key": format!("sample-fixture-{template_id}-{group}"),
            "title": title,
            "description": description,
            "items": items,
            "counts": counts,
            "apps": app_entries
        }));
    }
    let staff: Vec<Value> = template
        .staff
        .iter()
        .map(|member| {
            json!({
                "name": member.name,
                "role": member.role,
                "alias": member.alias
            })
        })
        .collect();
    json!({
        "template": template_id,
        "template_name": template_name,
        "task": task,
        "locale": locale_code,
        "groups": groups,
        "examples": examples,
        "company": template.company,
        "case_id": template.case_id,
        "reference_date": catalog.reference_date,
        "catalog_version": catalog.version,
        "staff": staff,
        "files": file_metadata,
        "preview_only": true
    })
}

fn state_payload(
    state: &StoredSelection,
    display_locale: &Locale,
    display_locale_code: &str,
) -> Value {
    let catalog = catalog();
    let active_locale_code = state
        .locale
        .as_deref()
        .and_then(canonical_supported)
        .unwrap_or(display_locale_code);
    let active_locale = Locale::new(active_locale_code).unwrap_or_default();
    let examples = match (
        state.template.as_deref(),
        state.template.as_deref().and_then(|id| catalog.templates.get(id)),
    ) {
        (Some(template_id), Some(template)) => {
            let groups = normalize_groups(&state.groups).unwrap_or_default();
            build_preview(template_id, template, &groups, &active_locale, active_locale_code)
                .get("examples")
                .cloned()
                .unwrap_or_else(|| json!([]))
        }
        _ => json!([]),
    };
    json!({
        "template": state.template,
        "groups": state.groups,
        "enabled_groups": state.groups,
        "revision": state.revision,
        "locale": state.locale,
        "last_template": state.last_template,
        "group_availability": group_availability(display_locale),
        "templates": template_list(display_locale),
        "examples": examples
    })
}

/// `GET /api/settings/sample` — current selection for the signed-in user.
pub async fn handle_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user_id) = super::custom_instructions::authed_user(&headers) else {
        return unauthorized();
    };
    let (locale, locale_code) = locale_for_headers_or_override(&headers, None);
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("sample-settings: pool error: {error}");
            return service_unavailable("sample settings storage is unavailable");
        }
    };
    let stored = load_state(&mut conn, user_id);
    ok(state_payload(&stored, &locale, locale_code))
}

/// `GET /api/settings/sample/preview?template=…&groups=…` — localized
/// preview of one workday. Never creates records or writes preferences.
pub async fn handle_preview(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<PreviewQuery>,
) -> impl IntoResponse {
    if super::custom_instructions::authed_user(&headers).is_none() {
        return unauthorized();
    }
    let catalog = catalog();
    let Some(template_id) = query
        .template
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return bad_request("invalid_template", "template is required");
    };
    if !template_exists(template_id) {
        return bad_request("invalid_template", "unknown sample template");
    }
    let Some(template) = catalog.templates.get(template_id) else {
        return bad_request("invalid_template", "unknown sample template");
    };
    let (locale, locale_code) =
        locale_for_headers_or_override(&headers, query.locale.as_deref());
    if let Some(raw_locale) = query.locale.as_deref() {
        if !raw_locale.trim().is_empty() && canonical_supported(raw_locale).is_none() {
            return unsupported_locale("unsupported sample locale");
        }
    }
    let raw_groups: Vec<String> = match query.groups.as_deref() {
        Some(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .collect(),
        None => default_groups(template_id),
    };
    let groups = match normalize_groups(&raw_groups) {
        Ok(groups) => groups,
        Err(message) => return bad_request("invalid_group", &message),
    };
    ok(build_preview(
        template_id,
        template,
        &groups,
        &locale,
        locale_code,
    ))
}

/// `PUT /api/settings/sample` — persist the selection with an optimistic
/// `expected_revision` guard and return the new confirmed state.
pub async fn handle_put(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SelectionBody>,
) -> impl IntoResponse {
    let Some(user_id) = super::custom_instructions::authed_user(&headers) else {
        return unauthorized();
    };
    let (display_locale, display_locale_code) =
        locale_for_headers_or_override(&headers, body.locale.as_deref());
    if let Some(raw_locale) = body.locale.as_deref() {
        if !raw_locale.trim().is_empty() && canonical_supported(raw_locale).is_none() {
            return unsupported_locale("unsupported sample locale");
        }
    }
    let template = match body
        .template
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        Some(id) if template_exists(id) => Some(id.to_string()),
        Some(_) => return bad_request("invalid_template", "unknown sample template"),
        None => None,
    };
    let raw_groups = body.groups.unwrap_or_default();
    let groups = match normalize_groups(&raw_groups) {
        Ok(groups) => groups,
        Err(message) => return bad_request("invalid_group", &message),
    };
    if template.is_none() && !groups.is_empty() {
        return bad_request("invalid_group", "groups require a selected template");
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("sample-settings: pool error: {error}");
            return service_unavailable("sample settings storage is unavailable");
        }
    };
    let current = load_state(&mut conn, user_id);
    let expected = body.expected_revision.unwrap_or(0);
    if expected != current.revision {
        let mut conflict = state_payload(&current, &display_locale, display_locale_code);
        conflict["error"] = json!("conflict");
        conflict["message"] = json!("sample selection revision changed");
        conflict["current_revision"] = json!(current.revision);
        return (StatusCode::CONFLICT, Json(conflict));
    }
    let new_revision = current.revision.saturating_add(1);
    let new_state = StoredSelection {
        template: template.clone(),
        groups,
        revision: new_revision,
        locale: if template.is_some() {
            Some(display_locale_code.to_string())
        } else {
            None
        },
        last_template: template.or_else(|| current.last_template.clone()),
    };
    let affected = affected_apps(&current, &new_state.template, &new_state.groups);
    let value = match serde_json::to_value(&new_state) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("sample-settings: could not serialize selection: {error}");
            return service_unavailable("sample selection could not be saved");
        }
    };
    if let Err(error) = try_write_pref(&mut conn, user_id, SAMPLE_PREF_KEY, &value) {
        log::warn!("sample-settings: could not persist selection: {error}");
        return service_unavailable("sample selection could not be saved");
    }
    let mut payload = state_payload(&new_state, &display_locale, display_locale_code);
    payload["state"] = json!({
        "template": &new_state.template,
        "groups": &new_state.groups,
        "revision": new_state.revision,
        "locale": &new_state.locale,
        "last_template": &new_state.last_template
    });
    payload["affected_apps"] = json!(affected);
    ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_covers_ten_templates_ten_locales_and_71_apps() {
        let catalog = catalog();
        assert_eq!(catalog.version, 1);
        assert_eq!(catalog.templates.len(), 10);
        let app_count: usize = catalog.app_groups.values().map(Vec::len).sum();
        assert_eq!(app_count, 71, "catalog must cover all 71 registry app IDs");
        for template_id in TEMPLATE_ORDER {
            let template = catalog
                .templates
                .get(*template_id)
                .unwrap_or_else(|| panic!("missing template {template_id}"));
            assert_eq!(template.locales.len(), 10, "{template_id} needs ten locales");
            assert_eq!(template.staff.len(), 5, "{template_id} needs five colleagues");
            for locale in SUPPORTED_LOCALES {
                let assets = template
                    .locales
                    .get(*locale)
                    .unwrap_or_else(|| panic!("{template_id} missing locale {locale}"));
                for kind in ASSET_KINDS {
                    assert!(assets.contains_key(*kind), "{template_id}/{locale} missing {kind}");
                }
            }
        }
    }

    #[test]
    fn group_normalization_orders_and_rejects_unknown_groups() {
        let groups = normalize_groups(&[
            "utilities".to_string(),
            "collaboration".to_string(),
            "collaboration".to_string(),
        ])
        .expect("known groups normalize");
        assert_eq!(groups, vec!["collaboration".to_string(), "utilities".to_string()]);
        assert!(normalize_groups(&["not-a-group".to_string()]).is_err());
    }

    #[test]
    fn default_groups_include_independent_groups_from_the_issue_table() {
        let education = default_groups("education");
        assert!(education.contains(&"collaboration".to_string()));
        assert!(education.contains(&"work".to_string()));
        assert!(education.contains(&"billing".to_string()));
        assert!(education.contains(&"utilities".to_string()));

        let media = default_groups("media-marketing");
        assert!(media.contains(&"creative".to_string()));
    }

    #[test]
    fn sanitize_stored_drops_unknown_template_and_groups() {
        let state = sanitize_stored(StoredSelection {
            template: Some("nope".to_string()),
            groups: vec!["collaboration".to_string()],
            revision: 4,
            locale: Some("sv".to_string()),
            last_template: Some("education".to_string()),
        });
        assert!(state.template.is_none());
        assert!(state.groups.is_empty());
        assert_eq!(state.revision, 4);
        assert!(state.locale.is_none());
        assert_eq!(state.last_template.as_deref(), Some("education"));
    }
}
