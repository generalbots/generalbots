//! Preserved MSPDI custom-field mapping for the native MPP14 candidate writer.

use std::collections::BTreeMap;

use alterion_mpp_parser::{
    resource_custom_field_from_field_id, task_custom_field_from_field_id, CustomField, CustomKind,
    CustomValue,
};
use chrono::{NaiveDate, NaiveDateTime};

use crate::types::*;

pub(super) struct PreservedCustomFields {
    pub tasks: BTreeMap<i64, Vec<(CustomField, CustomValue)>>,
    pub resources: BTreeMap<i64, Vec<(CustomField, CustomValue)>>,
}

fn child_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let open_with_attrs = format!("<{tag} ");
    let close = format!("</{tag}>");
    let start = if let Some(index) = xml.find(&open) {
        index + open.len()
    } else {
        let index = xml.find(&open_with_attrs)?;
        let after = xml.get(index..)?;
        index + after.find('>')? + 1
    };
    let remainder = xml.get(start..)?;
    let end = remainder.find(&close)?;
    Some(xml_unescape(remainder.get(..end)?.trim()))
}

fn xml_unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn parse_datetime(text: &str) -> Option<NaiveDateTime> {
    let trimmed = text.trim();
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(value) = NaiveDateTime::parse_from_str(trimmed, format) {
            return Some(value);
        }
    }
    let date = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()?;
    date.and_hms_opt(8, 0, 0)
}

fn parse_value(field: CustomField, raw: &str) -> Option<CustomValue> {
    let text = raw.trim();
    match field.kind {
        CustomKind::Text => Some(CustomValue::Text(text.to_string())),
        CustomKind::Number => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(CustomValue::Number),
        CustomKind::Cost => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(CustomValue::Cost),
        CustomKind::Flag => match text.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some(CustomValue::Flag(true)),
            "0" | "false" | "no" => Some(CustomValue::Flag(false)),
            _ => None,
        },
        CustomKind::Date | CustomKind::Start | CustomKind::Finish => {
            parse_datetime(text).map(CustomValue::Date)
        }
        CustomKind::Duration => None,
    }
}

fn insert(
    target: &mut BTreeMap<i64, Vec<(CustomField, CustomValue)>>,
    parent_uid: i64,
    field: CustomField,
    value: CustomValue,
) {
    let entries = target.entry(parent_uid).or_default();
    if let Some(existing) = entries.iter_mut().find(|entry| entry.0 == field) {
        existing.1 = value;
    } else {
        entries.push((field, value));
    }
}

pub(super) fn preserved_custom_fields(project: &Project) -> PreservedCustomFields {
    let mut tasks = BTreeMap::new();
    let mut resources = BTreeMap::new();
    for element in &project.settings.preserved_source_xml {
        if !element.element.eq_ignore_ascii_case("ExtendedAttribute") {
            continue;
        }
        let Some(parent_uid) = element.parent_uid.filter(|uid| *uid > 0) else {
            continue;
        };
        let kind = element.effective_parent_kind();
        if kind != PRESERVED_PARENT_TASK && kind != PRESERVED_PARENT_RESOURCE {
            continue;
        }
        let Some(field_id) = child_text(&element.xml, "FieldID")
            .and_then(|raw| raw.trim().parse::<u32>().ok())
        else {
            continue;
        };
        let Some(raw_value) = child_text(&element.xml, "Value") else {
            continue;
        };
        if kind == PRESERVED_PARENT_TASK {
            let Some(field) = task_custom_field_from_field_id(field_id) else {
                continue;
            };
            let Some(value) = parse_value(field, &raw_value) else {
                continue;
            };
            insert(&mut tasks, parent_uid, field, value);
        } else {
            let Some(field) = resource_custom_field_from_field_id(field_id) else {
                continue;
            };
            let Some(value) = parse_value(field, &raw_value) else {
                continue;
            };
            insert(&mut resources, parent_uid, field, value);
        }
    }
    PreservedCustomFields { tasks, resources }
}
