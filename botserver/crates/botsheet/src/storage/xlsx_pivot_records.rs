//! Record-cell parsing/rendering for safe pivot cache refresh (#4245).

use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, xml_escape, XmlScanner};

#[derive(Clone, Default)]
pub(super) struct CacheField {
    pub(super) shared: Option<Vec<(String, String)>>,
}

pub(super) struct RecordCell {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) prefix: String,
    pub(super) local: String,
}

pub(super) struct RecordRow {
    pub(super) cells: Vec<RecordCell>,
}

pub(super) fn parse_record_rows(
    xml: &str,
    width: usize,
    expected_rows: usize,
) -> Result<Vec<RecordRow>, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut rows = Vec::new();
    let mut current: Option<Vec<RecordCell>> = None;
    let mut pending: Option<(usize, String, String)> = None;
    let mut seen_root = false;
    while let Some(tag) = scanner.next_tag()? {
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        match tag.local.as_str() {
            "pivotCacheRecords" if !tag.closing => seen_root = true,
            "r" if !tag.closing => {
                if tag.self_closing {
                    rows.push(RecordRow { cells: Vec::new() });
                } else {
                    current = Some(Vec::new());
                }
            }
            "r" if tag.closing => {
                let Some(cells) = current.take() else {
                    return Err("pivot cache record row is unbalanced".to_string());
                };
                rows.push(RecordRow { cells });
            }
            "m" | "x" | "n" | "s" | "b" | "e" => {
                if current.is_none() {
                    continue;
                }
                if tag.closing {
                    let Some((start, prefix, local)) = pending.take() else {
                        return Err("pivot cache record cell is unbalanced".to_string());
                    };
                    if let Some(cells) = current.as_mut() {
                        cells.push(RecordCell {
                            start,
                            end: tag.end,
                            prefix,
                            local,
                        });
                    }
                } else if tag.self_closing {
                    if let Some(cells) = current.as_mut() {
                        cells.push(RecordCell {
                            start: tag.start,
                            end: tag.end,
                            prefix: tag.prefix.clone(),
                            local: tag.local.clone(),
                        });
                    }
                } else {
                    pending = Some((tag.start, tag.prefix.clone(), tag.local.clone()));
                }
            }
            _ => {}
        }
    }
    if !seen_root {
        return Err("pivot cache records root is missing".to_string());
    }
    if rows.len() != expected_rows {
        return Err(format!(
            "pivot cache record count {} does not match source range rows {expected_rows}",
            rows.len()
        ));
    }
    if rows.iter().any(|row| row.cells.len() != width) {
        return Err("pivot cache record width does not match source range".to_string());
    }
    Ok(rows)
}

pub(super) fn render_record_cell(
    field: &CacheField,
    existing: &RecordCell,
    raw_value: &str,
    xml: &str,
    refuse: &impl Fn(&str) -> String,
) -> Result<String, String> {
    let prefix = &existing.prefix;
    let qualified = |local: &str| {
        if prefix.is_empty() {
            local.to_string()
        } else {
            format!("{prefix}:{local}")
        }
    };
    let blank = raw_value.is_empty();
    let shared = field.shared.as_deref().filter(|items| !items.is_empty());
    if let Some(items) = shared {
        let existing_index = if existing.local == "x" {
            xml.get(existing.start..existing.end)
                .and_then(|raw| plain_attr_from_fragment(raw, "v"))
                .and_then(|value| value.parse::<usize>().ok())
        } else {
            None
        };
        let hint = existing_index
            .and_then(|index| items.get(index))
            .map(|(kind, _)| kind.as_str());
        let mut found = None;
        for (index, (kind, item)) in items.iter().enumerate() {
            if hint.is_some_and(|hint| hint != kind) {
                continue;
            }
            if shared_item_matches(kind, item, raw_value, blank) {
                found = Some(index);
                break;
            }
        }
        if found.is_none() && hint.is_some() {
            for (index, (kind, item)) in items.iter().enumerate() {
                if shared_item_matches(kind, item, raw_value, blank) {
                    found = Some(index);
                    break;
                }
            }
        }
        let Some(index) = found else {
            return Err(refuse(
                "changed value is not present in the cache shared items",
            ));
        };
        return Ok(format!(r#"<{} v="{index}"/>"#, qualified("x")));
    }
    let local = if matches!(existing.local.as_str(), "n" | "s" | "b" | "e") {
        existing.local.as_str()
    } else if blank {
        "m"
    } else if raw_value.trim().parse::<f64>().is_ok() {
        "n"
    } else if raw_value.eq_ignore_ascii_case("true") || raw_value.eq_ignore_ascii_case("false") {
        "b"
    } else if raw_value.starts_with('#') {
        "e"
    } else {
        "s"
    };
    if blank || local == "m" {
        return Ok(format!("<{}/>", qualified("m")));
    }
    match local {
        "n" => {
            let number = raw_value.trim().parse::<f64>().map_err(|_| {
                refuse("changed numeric pivot value could not be parsed")
            })?;
            if !number.is_finite() {
                return Err(refuse("changed pivot number is not finite"));
            }
            let text = if number == 0.0 {
                "0".to_string()
            } else if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
                format!("{}", number as i64)
            } else {
                number.to_string()
            };
            Ok(format!(r#"<{} v="{text}"/>"#, qualified("n")))
        }
        "b" => {
            let flag = if raw_value.eq_ignore_ascii_case("true")
                || raw_value.trim() == "1"
            {
                "1"
            } else {
                "0"
            };
            Ok(format!(r#"<{} v="{flag}"/>"#, qualified("b")))
        }
        "e" => Ok(format!(
            r#"<{} v="{}"/>"#,
            qualified("e"),
            xml_escape(raw_value, true)
        )),
        _ => Ok(format!(
            r#"<{} v="{}"/>"#,
            qualified("s"),
            xml_escape(raw_value, true)
        )),
    }
}

fn shared_item_matches(kind: &str, item: &str, raw_value: &str, blank: bool) -> bool {
    match kind {
        "n" => {
            if blank {
                return false;
            }
            match (
                raw_value.trim().parse::<f64>(),
                item.trim().parse::<f64>(),
            ) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            }
        }
        "s" => !blank && raw_value == item,
        "b" => {
            let raw = raw_value.eq_ignore_ascii_case("true") || raw_value.trim() == "1";
            let stored = item == "1" || item.eq_ignore_ascii_case("true");
            raw == stored && !blank
        }
        "e" => raw_value.eq_ignore_ascii_case(item),
        _ => false,
    }
}

fn plain_attr_from_fragment(fragment: &str, local: &str) -> Option<String> {
    let mut scanner = XmlScanner::new(fragment);
    let tag = scanner.next_tag().ok().flatten()?;
    plain_attr(&tag, local).map(str::to_string)
}
