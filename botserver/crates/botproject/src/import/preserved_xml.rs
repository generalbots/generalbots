//! P02 — preserve unknown MSPDI XML verbatim.
//!
//! Extended attributes, custom fields, timephased data and vendor XML are not
//! represented by the schedule model. Instead of warning and dropping them,
//! the importer captures each source element's exact bytes and the exporter
//! re-emits them, so a save never silently removes data the reader does not
//! own.

use crate::types::PreservedXmlElement;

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

fn find_matching_close(xml: &str, open_at: usize, name: &str) -> Option<usize> {
    let mut depth = 1_usize;
    let mut cursor = tag_end(xml, open_at)?;
    while cursor < xml.len() {
        let Some(relative) = xml[cursor..].find('<') else {
            return None;
        };
        let start = cursor + relative;
        let end = tag_end(xml, start)?;
        let raw = xml.get(start..end)?;
        if let Some((tag_name, closing, self_closing)) = tag_name(raw) {
            if tag_name == name {
                if closing {
                    depth -= 1;
                    if depth == 0 {
                        return Some(end);
                    }
                } else if !self_closing {
                    depth += 1;
                }
            }
        }
        cursor = end;
    }
    None
}

pub(super) fn extract_preserved_elements(xml: &str) -> Vec<PreservedXmlElement> {
    let mut elements = Vec::new();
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
        let raw = &xml[start..end];
        let Some((name, closing, self_closing)) = tag_name(raw) else {
            cursor = end;
            continue;
        };
        if closing || !is_preservable(&name) {
            cursor = end;
            continue;
        }
        if self_closing {
            elements.push(PreservedXmlElement {
                element: name,
                xml: raw.to_string(),
            });
            cursor = end;
            continue;
        }
        if let Some(close_end) = find_matching_close(xml, start, &name) {
            elements.push(PreservedXmlElement {
                element: name,
                xml: xml[start..close_end].to_string(),
            });
            cursor = close_end;
        } else {
            cursor = end;
        }
    }
    elements
}
