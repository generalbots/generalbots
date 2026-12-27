//! Independent test-only reader for emitted pivot cache XML (#4838).

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeMap;

fn local_name(name: &[u8]) -> String {
    String::from_utf8_lossy(name)
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .to_string()
}

pub(super) fn attr(element: &BytesStart<'_>, key: &str) -> Option<String> {
    element.attributes().flatten().find_map(|attribute| {
        if local_name(attribute.key.as_ref()) != key {
            return None;
        }
        attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .ok()
            .map(|value| value.into_owned())
            .or_else(|| Some(attribute.value.to_string()))
    })
}

fn attrs(element: &BytesStart<'_>) -> BTreeMap<String, String> {
    element
        .attributes()
        .flatten()
        .filter_map(|attribute| {
            let key = local_name(attribute.key.as_ref());
            let value = attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|value| value.into_owned())
                .or_else(|| Some(attribute.value.to_string()))?;
            Some((key, value))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ReadValue {
    Text(String),
    Number(f64),
    Bool(bool),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadField {
    pub(super) attrs: BTreeMap<String, String>,
    pub(super) items: Vec<ReadValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ReadCell {
    Missing,
    Index(u32),
    Direct(ReadValue),
}

fn parse_item(name: &str, value: &str) -> Option<ReadValue> {
    match name {
        "s" => Some(ReadValue::Text(value.to_string())),
        "n" => value.parse::<f64>().ok().map(ReadValue::Number),
        "b" => Some(ReadValue::Bool(value != "0")),
        "e" => Some(ReadValue::Error(value.to_string())),
        _ => None,
    }
}

pub(super) fn read_definition(xml: &str) -> (BTreeMap<String, String>, Vec<ReadField>) {
    let mut reader = Reader::from_reader(xml.as_bytes());
    let mut buf = Vec::new();
    let mut root = BTreeMap::new();
    let mut fields = Vec::new();
    let mut current: Option<ReadField> = None;
    let mut in_shared = false;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref());
                match name.as_str() {
                    "pivotCacheDefinition" => root = attrs(&element),
                    "cacheField" => {
                        current = Some(ReadField {
                            attrs: BTreeMap::new(),
                            items: Vec::new(),
                        })
                    }
                    "sharedItems" => {
                        if let Some(field) = current.as_mut() {
                            field.attrs = attrs(&element);
                        }
                        in_shared = true;
                    }
                    "s" | "n" | "b" | "e" if in_shared => {
                        if let (Some(field), Some(value)) = (
                            current.as_mut(),
                            attr(&element, "v").and_then(|v| parse_item(&name, &v)),
                        ) {
                            field.items.push(value);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "sharedItems" {
                    if let Some(field) = current.as_mut() {
                        field.attrs = attrs(&element);
                    }
                } else if (name == "s" || name == "n" || name == "b" || name == "e")
                    && in_shared
                {
                    if let (Some(field), Some(value)) = (
                        current.as_mut(),
                        attr(&element, "v").and_then(|v| parse_item(&name, &v)),
                    ) {
                        field.items.push(value);
                    }
                }
            }
            Ok(Event::End(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "sharedItems" {
                    in_shared = false;
                }
                if name == "cacheField" {
                    if let Some(field) = current.take() {
                        fields.push(field);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (root, fields)
}

fn record_cell(element: &BytesStart<'_>, name: &str) -> Option<ReadCell> {
    let value = attr(element, "v");
    match name {
        "m" => Some(ReadCell::Missing),
        "x" => value
            .and_then(|value| value.parse::<u32>().ok())
            .map(ReadCell::Index),
        "s" | "n" | "b" | "e" => value
            .and_then(|value| parse_item(name, &value))
            .map(ReadCell::Direct),
        _ => None,
    }
}

pub(super) fn read_records(xml: &str) -> (BTreeMap<String, String>, Vec<Vec<ReadCell>>) {
    let mut reader = Reader::from_reader(xml.as_bytes());
    let mut buf = Vec::new();
    let mut root = BTreeMap::new();
    let mut records = Vec::new();
    let mut current: Option<Vec<ReadCell>> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "pivotCacheRecords" {
                    root = attrs(&element);
                } else if name == "r" {
                    current = Some(Vec::new());
                } else if let (Some(cells), Some(cell)) =
                    (current.as_mut(), record_cell(&element, &name))
                {
                    cells.push(cell);
                }
            }
            Ok(Event::Empty(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "pivotCacheRecords" {
                    root = attrs(&element);
                } else if name == "r" {
                    records.push(Vec::new());
                } else if let (Some(cells), Some(cell)) =
                    (current.as_mut(), record_cell(&element, &name))
                {
                    cells.push(cell);
                }
            }
            Ok(Event::End(element)) => {
                if local_name(element.name().as_ref()) == "r" {
                    if let Some(cells) = current.take() {
                        records.push(cells);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (root, records)
}

pub(super) fn read_pivot_fields(xml: &str) -> Vec<(BTreeMap<String, String>, Vec<u32>)> {
    let mut reader = Reader::from_reader(xml.as_bytes());
    let mut buf = Vec::new();
    let mut fields = Vec::new();
    let mut current: Option<(BTreeMap<String, String>, Vec<u32>)> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "pivotField" {
                    current = Some((attrs(&element), Vec::new()));
                } else if name == "item" {
                    if let (Some((_, items)), Some(index)) = (
                        current.as_mut(),
                        attr(&element, "x").and_then(|value| value.parse::<u32>().ok()),
                    ) {
                        items.push(index);
                    }
                }
            }
            Ok(Event::Empty(element)) => {
                let name = local_name(element.name().as_ref());
                if name == "pivotField" {
                    fields.push((attrs(&element), Vec::new()));
                } else if name == "item" {
                    if let (Some((_, items)), Some(index)) = (
                        current.as_mut(),
                        attr(&element, "x").and_then(|value| value.parse::<u32>().ok()),
                    ) {
                        items.push(index);
                    }
                }
            }
            Ok(Event::End(element)) => {
                if local_name(element.name().as_ref()) == "pivotField" {
                    if let Some(field) = current.take() {
                        fields.push(field);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    fields
}

pub(super) fn resolve(
    fields: &[ReadField],
    column: usize,
    cell: &ReadCell,
) -> Option<ReadValue> {
    match cell {
        ReadCell::Missing => None,
        ReadCell::Index(index) => fields.get(column)?.items.get(*index as usize).cloned(),
        ReadCell::Direct(value) => Some(value.clone()),
    }
}

pub(super) fn attr_is(attrs: &BTreeMap<String, String>, key: &str, expected: &str) -> bool {
    attrs.get(key).map(String::as_str) == Some(expected)
}
