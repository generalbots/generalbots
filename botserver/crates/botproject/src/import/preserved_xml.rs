//! P02 — preserve unknown MSPDI XML verbatim with its parent context.
//!
//! Extended attributes, custom fields, timephased data and vendor XML are not
//! represented by the schedule model. Instead of warning and dropping them,
//! the importer captures each source element's exact bytes together with its
//! owning Project/Task/Resource/Assignment context. The exporter re-emits each
//! fragment inside the same parent element so data never gets flattened to
//! the project root.

use crate::types::{
    PreservedXmlElement, PRESERVED_PARENT_ASSIGNMENT, PRESERVED_PARENT_PROJECT,
    PRESERVED_PARENT_RESOURCE, PRESERVED_PARENT_TASK,
};

const PRESERVABLE_ELEMENTS: [&str; 10] = [
    "ExtendedAttribute",
    "CostRateTable",
    "AvailabilityPeriod",
    "WorkWeek",
    "OutlineCode",
    "TimephasedData",
    "TimePhasedData",
    "VendorExtension",
    "VendorExtensions",
    "CustomFieldDefinition",
];

#[derive(Debug, Clone)]
struct TagSpan {
    start: usize,
    end: usize,
    name: String,
    closing: bool,
    self_closing: bool,
}

#[derive(Debug, Clone)]
struct ParentSpan {
    start: usize,
    end: usize,
    kind: &'static str,
    uid: Option<i64>,
}

fn tag_end(xml: &str, start: usize) -> Option<usize> {
    let rest = xml.get(start..)?;
    if rest.starts_with("<!--") {
        return rest.find("-->").map(|offset| start + offset + 3);
    }
    if rest.starts_with("<![CDATA[") {
        return rest.find("]]>").map(|offset| start + offset + 3);
    }
    if rest.starts_with("<?") {
        return rest.find("?>").map(|offset| start + offset + 2);
    }
    if rest.starts_with("<!") {
        return rest.find('>').map(|offset| start + offset + 1);
    }
    rest.find('>').map(|offset| start + offset + 1)
}

fn tag_name(raw: &str) -> Option<(String, bool, bool)> {
    if raw.len() < 3 || !raw.starts_with('<') || !raw.ends_with('>') {
        return None;
    }
    let mut inner = raw[1..raw.len() - 1].trim();
    let closing = inner.starts_with('/');
    if closing {
        inner = inner[1..].trim_start();
    }
    let self_closing = !closing && inner.ends_with('/');
    if self_closing {
        inner = inner[..inner.len() - 1].trim_end();
    }
    let raw_name = inner.split_whitespace().next()?;
    let local = raw_name.split(':').next().unwrap_or(raw_name);
    if local.is_empty() {
        return None;
    }
    Some((local.to_string(), closing, self_closing))
}

fn is_preservable(name: &str) -> bool {
    PRESERVABLE_ELEMENTS.contains(&name)
        || name.to_ascii_lowercase().contains("vendor")
        || name.to_ascii_lowercase().contains("customfield")
        || name.to_ascii_lowercase().contains("extendedattribute")
}

fn scan_tags(xml: &str) -> Vec<TagSpan> {
    let mut tags = Vec::new();
    let mut cursor = 0_usize;
    while cursor < xml.len() {
        let Some(relative) = xml[cursor..].find('<') else {
            break;
        };
        let start = cursor + relative;
        let rest = &xml[start..];
        if rest.starts_with("<!--")
            || rest.starts_with("<![CDATA[")
            || rest.starts_with("<?")
            || rest.starts_with("<!")
        {
            cursor = match tag_end(xml, start) {
                Some(end) => end,
                None => break,
            };
            continue;
        }
        let Some(end) = tag_end(xml, start) else {
            break;
        };
        if let Some((name, closing, self_closing)) = tag_name(&xml[start..end]) {
            tags.push(TagSpan {
                start,
                end,
                name,
                closing,
                self_closing,
            });
        }
        cursor = end;
    }
    tags
}

fn matching_close_tag(tags: &[TagSpan], open_index: usize) -> Option<usize> {
    let open_name = tags.get(open_index)?.name.as_str();
    let mut depth = 1_usize;
    let mut index = open_index + 1;
    while index < tags.len() {
        let tag = &tags[index];
        if tag.name == open_name {
            if tag.closing {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            } else if !tag.self_closing {
                depth += 1;
            }
        }
        index += 1;
    }
    None
}

fn direct_child_uid(xml: &str, tags: &[TagSpan], open_index: usize, close_index: usize) -> Option<i64> {
    let mut depth = 0_usize;
    for tag in tags.get(open_index + 1..close_index)? {
        if tag.closing {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 0 && tag.name == "UID" && !tag.self_closing {
            let rest = xml.get(tag.end..)?;
            let text_end = rest.find('<').unwrap_or(rest.len());
            if let Ok(uid) = rest[..text_end].trim().parse::<i64>() {
                return Some(uid);
            }
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    None
}

fn parent_spans(xml: &str, tags: &[TagSpan]) -> Vec<ParentSpan> {
    let mut stack: Vec<usize> = Vec::new();
    let mut spans = Vec::new();
    for (index, tag) in tags.iter().enumerate() {
        if tag.closing {
            let Some(position) = stack
                .iter()
                .rposition(|open| tags.get(*open).map(|item| &item.name) == Some(&tag.name))
            else {
                continue;
            };
            let open_index = stack.remove(position);
            let kind = match tags[open_index].name.as_str() {
                "Task" => Some(PRESERVED_PARENT_TASK),
                "Resource" => Some(PRESERVED_PARENT_RESOURCE),
                "Assignment" => Some(PRESERVED_PARENT_ASSIGNMENT),
                _ => None,
            };
            if let Some(kind) = kind {
                spans.push(ParentSpan {
                    start: tags[open_index].start,
                    end: tag.end,
                    kind,
                    uid: direct_child_uid(xml, tags, open_index, index),
                });
            }
        } else if !tag.self_closing {
            stack.push(index);
        }
    }
    spans.sort_by_key(|span| span.start);
    spans
}

fn parent_for(spans: &[ParentSpan], start: usize, end: usize) -> Option<&ParentSpan> {
    spans
        .iter()
        .filter(|span| span.start < start && end <= span.end)
        .min_by_key(|span| span.end - span.start)
}

pub(super) fn extract_preserved_elements(xml: &str) -> Vec<PreservedXmlElement> {
    let tags = scan_tags(xml);
    let spans = parent_spans(xml, &tags);
    let mut elements = Vec::new();
    let mut index = 0_usize;
    while index < tags.len() {
        let tag = &tags[index];
        if tag.closing || !is_preservable(&tag.name) {
            index += 1;
            continue;
        }
        let (close_end, next_index) = if tag.self_closing {
            (tag.end, index + 1)
        } else {
            let Some(close_index) = matching_close_tag(&tags, index) else {
                index += 1;
                continue;
            };
            (tags[close_index].end, close_index + 1)
        };
        let (parent_kind, parent_uid) = match parent_for(&spans, tag.start, close_end) {
            Some(parent) => (parent.kind.to_string(), parent.uid),
            None => (PRESERVED_PARENT_PROJECT.to_string(), None),
        };
        elements.push(PreservedXmlElement {
            element: tag.name.clone(),
            xml: xml[tag.start..close_end].to_string(),
            parent_kind,
            parent_uid,
        });
        index = next_index;
    }
    elements
}

#[cfg(test)]
#[path = "preserved_xml_tests.rs"]
mod preserved_xml_tests;
