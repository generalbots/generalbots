//! #3317 — detail-drawer rendering for the typed CRM custom fields.

use serde_json::Value;

use crate::custom_fields::{fields_for, FieldKind};
use crate::models::html_escape;

fn custom_field_value(kind: FieldKind, value: &Value) -> String {
    match kind {
        FieldKind::Boolean => {
            let truthy = value.as_bool() == Some(true) || value.as_str() == Some("true");
            if truthy {
                r#"<span data-i18n="label-yes">Yes</span>"#.to_string()
            } else {
                r#"<span data-i18n="label-no">No</span>"#.to_string()
            }
        }
        FieldKind::Number => value
            .as_f64()
            .map(|number| number.to_string())
            .unwrap_or_else(|| html_escape(&value.to_string())),
        _ => match value.as_str() {
            Some(text) => html_escape(text),
            None => html_escape(&value.to_string()),
        },
    }
}

/// Renders the configured typed fields plus any unknown legacy key present in
/// the stored object, so legacy data stays visible in the detail drawer.
pub fn custom_fields_html(entity: &str, custom_fields: Option<&Value>) -> String {
    let map = match custom_fields {
        Some(value) => match value {
            Value::Object(map) => map,
            _ => return String::new(),
        },
        None => return String::new(),
    };
    if map.is_empty() {
        return String::new();
    }

    let defs = fields_for(entity);
    let mut rows = String::new();
    for def in defs {
        if let Some(value) = map.get(def.key) {
            if value.is_null() {
                continue;
            }
            rows.push_str(&format!(
                r#"<div class="detail-field"><label data-i18n="{key}">{fallback}</label><span>{value}</span></div>"#,
                key = html_escape(def.label_key),
                fallback = html_escape(def.label),
                value = custom_field_value(def.kind, value),
            ));
        }
    }
    for (key, value) in map {
        if defs.iter().any(|def| def.key == key.as_str()) || value.is_null() {
            continue;
        }
        rows.push_str(&format!(
            r#"<div class="detail-field"><label>{key}</label><span>{value}</span></div>"#,
            key = html_escape(key),
            value = html_escape(&value.to_string()),
        ));
    }

    if rows.is_empty() {
        return String::new();
    }
    format!(
        r#"<div class="detail-custom-fields"><h4 class="lead-detail-subtitle" data-i18n="crm-custom-fields">Custom fields</h4><div class="record-detail-fields">{rows}</div></div>"#
    )
}
