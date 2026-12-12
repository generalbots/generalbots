//! #3317 — detail-drawer rendering for the typed XRM custom fields.
//! #3328 — a category supplies its own `field_schema`; those fields render
//! first (with the schema's labels/types), then unknown legacy keys.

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

fn schema_value(field_type: &str, value: &Value) -> String {
    match field_type {
        "boolean" => custom_field_value(FieldKind::Boolean, value),
        "number" | "integer" => custom_field_value(FieldKind::Number, value),
        _ => custom_field_value(FieldKind::Text, value),
    }
}

/// Renders the category schema fields plus any unknown legacy key present in
/// the stored object, so legacy data stays visible in the detail drawer.
pub fn custom_fields_html(
    entity: &str,
    custom_fields: Option<&Value>,
    category_fields: Option<&Value>,
) -> String {
    let empty = serde_json::Map::new();
    let map = match custom_fields {
        Some(Value::Object(map)) => map,
        Some(_) => return String::new(),
        None => &empty,
    };
    let schema_fields = category_fields.and_then(Value::as_array);
    if map.is_empty() && schema_fields.map(|fields| fields.is_empty()).unwrap_or(true) {
        return String::new();
    }

    let mut rendered: Vec<String> = Vec::new();
    let mut rows = String::new();

    // Category schema first: the drawer must show the fields the category
    // defines, even when the value is still absent (rendered as "—").
    if let Some(Value::Array(fields)) = category_fields {
        for field in fields {
            let Some(key) = field.get("key").and_then(Value::as_str) else {
                continue;
            };
            let label = field
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(key);
            let kind = field
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("text");
            let value = match map.get(key) {
                Some(value) if !value.is_null() => schema_value(kind, value),
                _ => "—".to_string(),
            };
            rendered.push(key.to_string());
            rows.push_str(&format!(
                r#"<div class="detail-field"><label>{label}</label><span>{value}</span></div>"#,
                label = html_escape(label),
                value = value,
            ));
        }
    }

    let defs = fields_for(entity);
    for def in defs {
        if rendered.iter().any(|key| key == def.key) {
            continue;
        }
        if let Some(value) = map.get(def.key) {
            if value.is_null() {
                continue;
            }
            rendered.push(def.key.to_string());
            rows.push_str(&format!(
                r#"<div class="detail-field"><label data-i18n="{key}">{fallback}</label><span>{value}</span></div>"#,
                key = html_escape(def.label_key),
                fallback = html_escape(def.label),
                value = custom_field_value(def.kind, value),
            ));
        }
    }
    for (key, value) in map {
        if rendered.iter().any(|rendered| rendered == key) || value.is_null() {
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
        r#"<div class="detail-custom-fields"><h4 class="lead-detail-subtitle" data-i18n="xrm-custom-fields">Custom fields</h4><div class="record-detail-fields">{rows}</div></div>"#
    )
}

/// Loads the category schema for a record and renders the drawer fields.
pub fn custom_fields_html_scoped(
    conn: &mut diesel::PgConnection,
    entity: &str,
    custom_fields: Option<&Value>,
    category_slug: Option<&str>,
) -> String {
    let schema = crate::categories::field_schema(conn, category_slug);
    custom_fields_html(entity, custom_fields, schema.as_ref())
}
