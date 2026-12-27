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
use botcore::i18n::Locale;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

mod catalog;
mod preview;
mod state;
mod support;
mod workday_model;
mod workday_ops;
mod workday_ops_apply;
mod workday_ops_lifecycle;
mod workday_ops_summary;
mod workday_pack;
mod workday_pos_pack;
mod workday_route_credentials;
mod workday_route_drive;
mod workday_route_events;
mod workday_route_records;
mod workday_routes;
mod workday_store;
mod workday_store_analytics;
mod workday_store_credentials;
mod workday_store_drive;
mod workday_store_rows;
mod workday_store_runs;
mod workday_store_seed;
mod workday_store_seed_apps;
mod workday_store_seed_collab;
mod workday_store_seed_context;
mod workday_store_seed_work;
mod workday_store_work;
#[cfg(test)]
mod tests;

use catalog::{
    asset_files, catalog, canonical_supported, default_groups, fixture_items, group_fallback_name,
    normalize_groups, template_exists, translated, workday_items, CatalogTemplate,
};
use preview::{group_availability, template_list};
use state::{load_state, StoredSelection};
use support::{
    bad_request, locale_for_headers_or_override, ok, service_unavailable, unauthorized,
    unsupported_locale,
};

pub use workday_routes::{
    handle_credentials, handle_drive_content, handle_drive_list, handle_drive_update,
    handle_events, handle_records, handle_reset, handle_revoke, handle_sign_in,
    handle_status as handle_run_status, handle_transition, SignInBody, ResetBody,
    RecordsQuery, TransitionBody, DriveQuery, DriveUpdateBody, EventsQuery,
};

/// Preference key holding the personal sample selection for one user.
pub(super) const SAMPLE_PREF_KEY: &str = "settings_sample_v1";

/// Embedded fixed catalog (no network access, no external data).
const CATALOG_JSON: &str = include_str!("../../../../bottemplates/sample-workday/catalog.json");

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

fn catalog_unavailable(message: &str) -> (StatusCode, Json<Value>) {
    log::warn!("sample-settings: catalog unavailable: {message}");
    service_unavailable("sample settings catalog is unavailable")
}

fn build_preview(
    template_id: &str,
    template: &CatalogTemplate,
    groups: &[String],
    locale: &Locale,
    locale_code: &str,
) -> Result<Value, &'static str> {
    let catalog = catalog()?;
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
        let description = translated(locale, &format!("sample-group-{group}-desc"), &title);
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
        let app_entries: Vec<Value> = match catalog.app_groups.get(group) {
            Some(app_ids) => app_ids
                .iter()
                .map(|app_id| {
                    json!({
                        "id": app_id,
                        "name": translated(locale, &format!("sample-app-{app_id}"), app_id),
                        "available": true,
                        "reason": ""
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        let counts = json!({"items": items.len(), "apps": app_entries.len(), "files": file_metadata.len()});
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
    Ok(json!({
        "template": template_id,
        "template_name": template_name,
        "task": task,
        "locale": locale_code,
        "groups": groups,
        "examples": examples,
        "company": template.company,
        "case_id": template.case_id,
        "next_meeting": format!("{}T11:00:00", catalog.reference_date), "next_meeting_time": "11:00",
        "reference_date": catalog.reference_date,
        "catalog_version": catalog.version,
        "staff": staff,
        "files": file_metadata,
        "preview_only": true
    }))
}

fn state_payload(
    state: &StoredSelection,
    display_locale: &Locale,
    display_locale_code: &str,
) -> Result<Value, &'static str> {
    let catalog = catalog()?;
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
            let groups = match normalize_groups(&state.groups) {
                Ok(groups) => groups,
                Err(_) => Vec::new(),
            };
            let preview = build_preview(
                template_id,
                template,
                &groups,
                &active_locale,
                active_locale_code,
            )?;
            match preview.get("examples").cloned() {
                Some(examples) => examples,
                None => json!([]),
            }
        }
        _ => json!([]),
    };
    Ok(json!({
        "template": state.template,
        "groups": state.groups,
        "enabled_groups": state.groups,
        "revision": state.revision,
        "locale": state.locale, "display_locale": display_locale_code,
        "last_template": state.last_template,
        "group_availability": group_availability(display_locale)?,
        "templates": template_list(display_locale)?,
        "examples": examples
    }))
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
    drop(conn);
    match state_payload(&stored, &locale, locale_code) {
        Ok(mut payload) => {
            payload["run"] = workday_ops::selection_summary(&state, user_id, &stored)
                .unwrap_or(Value::Null);
            ok(payload)
        }
        Err(message) => catalog_unavailable(message),
    }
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
    let catalog = match catalog() {
        Ok(catalog) => catalog,
        Err(message) => return catalog_unavailable(message),
    };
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
    match build_preview(template_id, template, &groups, &locale, locale_code) {
        Ok(payload) => ok(payload),
        Err(message) => catalog_unavailable(message),
    }
}

/// `PUT /api/settings/sample` — persist the selection with an optimistic
/// `expected_revision` guard and return the new confirmed state. Preference
/// writes still go through the shared `try_write_pref` helper (inside
/// `workday_ops`) so this endpoint keeps the single source of truth. A template
/// selection activates/updates a persisted sample workday run; an empty
/// group set turns samples off and removes the active collaboration mirror.
pub async fn handle_put(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SelectionBody>,
) -> impl IntoResponse {
    let Some(user_id) = super::custom_instructions::authed_user(&headers) else {
        return unauthorized();
    };
    if let Err(message) = catalog() {
        return catalog_unavailable(message);
    }
    let (display_locale, display_locale_code) =
        locale_for_headers_or_override(&headers, body.locale.as_deref());
    if let Some(raw_locale) = body.locale.as_deref() {
        if !raw_locale.trim().is_empty() && canonical_supported(raw_locale).is_none() {
            return unsupported_locale("unsupported sample locale");
        }
    }
    let template = match body.template.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) if template_exists(id) => Some(id.to_string()),
        Some(_) => return bad_request("invalid_template", "unknown sample template"),
        None => None,
    };
    let raw_groups = body.groups.unwrap_or_else(Vec::new);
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
    drop(conn);
    let active_run = workday_store::load_active_run(&state.conn, user_id)
        .ok()
        .flatten();
    let same_selection = current.template.as_deref() == template.as_deref()
        && current.groups.as_slice() == groups.as_slice()
        && (template.is_none() || current.locale.as_deref() == Some(display_locale_code));
    let active_matches = active_run
        .as_ref()
        .is_some_and(|run| Some(run.template_id.as_str()) == template.as_deref());
    let same_effective = same_selection
        && (if template.is_none() { active_run.is_none() } else { active_matches });
    if same_effective {
        let mut payload = match state_payload(&current, &display_locale, display_locale_code) { Ok(payload) => payload, Err(message) => return catalog_unavailable(message) };
        payload["run"] = workday_ops::selection_summary(&state, user_id, &current)
            .unwrap_or(Value::Null);
        payload["state"] = json!({
            "template": &current.template,
            "groups": &current.groups,
            "revision": current.revision,
            "locale": &current.locale,
            "last_template": &current.last_template
        });
        payload["affected_apps"] = json!([]);
        payload["idempotent"] = json!(true);
        return ok(payload);
    }
    let expected = body.expected_revision.unwrap_or(0);
    if expected != current.revision {
        let mut conflict = match state_payload(&current, &display_locale, display_locale_code) { Ok(payload) => payload, Err(message) => return catalog_unavailable(message) };
        conflict["run"] = workday_ops::selection_summary(&state, user_id, &current)
            .unwrap_or(Value::Null);
        conflict["error"] = json!("conflict");
        conflict["message"] = json!("sample selection revision changed");
        conflict["current_revision"] = json!(current.revision);
        return (StatusCode::CONFLICT, Json(conflict));
    }
    let outcome = if let Some(template_id) = template.as_deref() {
        workday_ops::apply_workday(&state, user_id, template_id, &groups, display_locale_code, &current)
            .await
            .map(|(selection, _, affected)| (selection, affected))
    } else {
        workday_ops::turn_off(&state, user_id, &current)
            .await
            .map(|(selection, affected, _)| (selection, affected))
    };
    let (new_state, affected) = match outcome {
        Ok(value) => value,
        Err(error) => {
            let message = if error.message.is_empty() {
                "sample workday activation failed"
            } else {
                error.message.as_str()
            };
            return (
                error.status,
                Json(json!({"error": error.code, "message": message})),
            );
        }
    };
    let mut payload = match state_payload(&new_state, &display_locale, display_locale_code) { Ok(payload) => payload, Err(message) => return catalog_unavailable(message) };
    payload["state"] = json!({
        "template": &new_state.template,
        "groups": &new_state.groups,
        "revision": new_state.revision,
        "locale": &new_state.locale,
        "last_template": &new_state.last_template
    });
    payload["affected_apps"] = json!(affected);
    payload["run"] = workday_ops::selection_summary(&state, user_id, &new_state)
        .unwrap_or(Value::Null);
    ok(payload)
}
