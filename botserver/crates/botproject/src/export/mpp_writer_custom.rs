//! Preserved MSPDI custom-field mapping for the native MPP14 candidate writer.

use std::collections::BTreeMap;

use alterion_mpp_parser::{
    resource_custom_field_from_field_id, task_custom_field_from_field_id, CustomField, CustomKind,
    CustomValue, Plan,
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

fn parse_duration_minutes(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if let Ok(minutes) = trimmed.parse::<i64>() {
        return Some(minutes);
    }
    let body = trimmed
        .strip_prefix("PT")
        .or_else(|| trimmed.strip_prefix("pt"))?;
    let mut minutes = 0i64;
    let mut number = String::new();
    let mut saw_unit = false;
    for ch in body.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
            number.push(ch);
            continue;
        }
        let value: f64 = number.parse().ok()?;
        number.clear();
        saw_unit = true;
        match ch.to_ascii_uppercase() {
            'H' => minutes = minutes.saturating_add((value * 60.0).round() as i64),
            'M' => minutes = minutes.saturating_add(value.round() as i64),
            'S' => minutes = minutes.saturating_add((value / 60.0).round() as i64),
            'D' => minutes = minutes.saturating_add((value * 480.0).round() as i64),
            _ => return None,
        }
    }
    if !number.is_empty() || !saw_unit {
        return None;
    }
    Some(minutes)
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn custom_value_text(value: &CustomValue) -> String {
    match value {
        CustomValue::Text(text) => text.clone(),
        CustomValue::Number(number) => number.to_string(),
        CustomValue::Cost(amount) => amount.to_string(),
        CustomValue::Flag(on) => if *on { "1".to_string() } else { "0".to_string() },
        CustomValue::Date(at) => at.format("%Y-%m-%dT%H:%M:%S").to_string(),
        CustomValue::Duration(minutes) => {
            let total = (*minutes).max(0);
            format!("PT{}H{}M0S", total / 60, total % 60)
        }
    }
}

fn task_field_id(field: CustomField) -> Option<u32> {
    const BASE: u32 = 0x0B40_0000;
    (0..1024u32).find_map(|index| {
        let id = BASE.checked_add(index)?;
        (task_custom_field_from_field_id(id) == Some(field)).then_some(id)
    })
}

fn resource_field_id(field: CustomField) -> Option<u32> {
    const BASE: u32 = 0x0C40_0000;
    (0..1024u32).find_map(|index| {
        let id = BASE.checked_add(index)?;
        (resource_custom_field_from_field_id(id) == Some(field)).then_some(id)
    })
}

fn extended_attribute_xml(field_id: u32, value: &CustomValue) -> String {
    format!(
        "<ExtendedAttribute><FieldID>{field_id}</FieldID><Value>{}</Value></ExtendedAttribute>",
        xml_escape(&custom_value_text(value))
    )
}

/// Convert custom fields decoded from a native MPP plan into the preserved
/// ExtendedAttribute records the model and XML export already carry, so a
/// native import followed by a candidate save keeps Text/Number/Date/Cost/
/// Duration/Flag values on their task or resource UID.
pub(crate) fn preserved_elements_from_plan(plan: &Plan) -> (Vec<PreservedXmlElement>, u32) {
    let mut elements = Vec::new();
    for task in &plan.tasks {
        if task.uid == 0 {
            continue;
        }
        for (field, value) in &task.custom {
            let Some(field_id) = task_field_id(*field) else {
                continue;
            };
            elements.push(PreservedXmlElement {
                element: "ExtendedAttribute".to_string(),
                xml: extended_attribute_xml(field_id, value),
                parent_kind: PRESERVED_PARENT_TASK.to_string(),
                parent_uid: Some(i64::from(task.uid)),
            });
        }
    }
    for resource in &plan.resources {
        if resource.uid == 0 {
            continue;
        }
        for (field, value) in &resource.custom {
            let Some(field_id) = resource_field_id(*field) else {
                continue;
            };
            elements.push(PreservedXmlElement {
                element: "ExtendedAttribute".to_string(),
                xml: extended_attribute_xml(field_id, value),
                parent_kind: PRESERVED_PARENT_RESOURCE.to_string(),
                parent_uid: Some(i64::from(resource.uid)),
            });
        }
    }
    let count = u32::try_from(elements.len()).unwrap_or(u32::MAX);
    (elements, count)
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
        CustomKind::Duration => parse_duration_minutes(text).map(CustomValue::Duration),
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
