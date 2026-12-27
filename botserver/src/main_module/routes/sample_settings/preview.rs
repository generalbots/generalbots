//! Sample preview and availability projections.

use botcore::i18n::Locale;
use serde_json::{json, Map, Value};

use super::catalog::{catalog, group_fallback_name, translated, GROUP_ORDER, TEMPLATE_ORDER};

pub(super) fn apps_for_groups(groups: &[String]) -> Vec<String> {
    let catalog = match catalog() {
        Ok(catalog) => catalog,
        Err(_) => return Vec::new(),
    };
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

pub(super) fn affected_apps(
    old: &super::state::StoredSelection,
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

pub(super) fn group_availability(locale: &Locale) -> Result<Value, &'static str> {
    let catalog = catalog()?;
    let mut map = Map::new();
    for group_id in GROUP_ORDER {
        let (apps, name) = match catalog.app_groups.get(*group_id) {
            Some(app_ids) => {
                let apps: Vec<Value> = app_ids
                    .iter()
                    .map(|app_id| {
                        let app_name = translated(locale, &format!("sample-app-{app_id}"), app_id);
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
                (apps, name)
            }
            None => {
                let name = translated(
                    locale,
                    &format!("sample-group-{group_id}-name"),
                    group_fallback_name(group_id),
                );
                (Vec::new(), name)
            }
        };
        let description = translated(locale, &format!("sample-group-{group_id}-desc"), &name);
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
    Ok(Value::Object(map))
}

pub(super) fn template_list(locale: &Locale) -> Result<Vec<Value>, &'static str> {
    let catalog = catalog()?;
    Ok(TEMPLATE_ORDER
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
                "locales": locales,
                "staff": template.staff.iter().map(|member| json!({
                    "name": member.name,
                    "role": member.role,
                    "alias": member.alias
                })).collect::<Vec<_>>(),
                "next_meeting": format!("{}T11:00:00", catalog.reference_date),
                "next_meeting_time": "11:00"
            }))
        })
        .collect())
}
