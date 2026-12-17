//! HTML-style diffing for patched Word tables (#4207/#4210).

use std::collections::{BTreeMap, BTreeSet};

use super::table_scan::HtmlTable;

#[derive(Default)]
pub(super) struct TablePropChanges {
    pub(super) borders: Option<String>,
    pub(super) width: Option<(u32, &'static str)>,
    pub(super) layout: Option<String>,
}

pub(super) fn collect_table_changes(
    actual: &HtmlTable,
    expected: &HtmlTable,
    changes: &mut TablePropChanges,
) -> Result<(), ()> {
    let actual_classes = classes(&actual.attrs);
    let expected_classes = classes(&expected.attrs);
    if actual_classes != expected_classes {
        let added: Vec<&String> = actual_classes.difference(&expected_classes).collect();
        let removed: Vec<&String> = expected_classes.difference(&actual_classes).collect();
        for class in added.iter().chain(removed.iter()) {
            match class.as_str() {
                "docs-tbl-style-plain" => changes.borders = Some(table_borders_xml("plain")),
                "docs-tbl-style-grid" | "docs-tbl-style-banded" => {
                    changes.borders = Some(table_borders_xml("grid"))
                }
                "docs-tbl-style-accent" => changes.borders = Some(table_borders_xml("accent")),
                "docs-tbl-style-minimal" => changes.borders = Some(table_borders_xml("minimal")),
                "docs-tbl-noborders" => {
                    changes.borders = Some(if actual_classes.contains(class.as_str()) {
                        table_borders_xml("plain")
                    } else {
                        table_borders_xml("grid")
                    })
                }
                _ => return Err(()),
            }
        }
    }
    let actual_css = css_map(&actual.attrs);
    let expected_css = css_map(&expected.attrs);
    for property in actual_css.keys().chain(expected_css.keys()) {
        if actual_css.get(property) == expected_css.get(property) {
            continue;
        }
        match property.as_str() {
            "width" => {
                let value = actual_css.get(property).map(String::as_str).unwrap_or("auto");
                changes.width = Some(parse_length_value(value).ok_or(())?);
            }
            "table-layout" => {
                let value = actual_css
                    .get(property)
                    .cloned()
                    .filter(|value| matches!(value.as_str(), "auto" | "fixed"))
                    .unwrap_or_else(|| "auto".to_string());
                changes.layout = Some(value);
            }
            "border-collapse" | "border-spacing" => {}
            _ => return Err(()),
        }
    }
    Ok(())
}

pub(super) fn table_borders_xml(preset: &str) -> String {
    let (sides, style, color) = match preset {
        "plain" => return format!(
            "<w:tblBorders>{}</w:tblBorders>",
            ["top", "left", "bottom", "right", "insideH", "insideV"]
                .iter()
                .map(|side| format!("<w:{side} w:val=\"nil\"/>"))
                .collect::<String>()
        ),
        "minimal" => (
            vec![("top", "single"), ("bottom", "single"), ("left", "nil"), ("right", "nil"), ("insideH", "nil"), ("insideV", "nil")],
            "single",
            "auto",
        ),
        "accent" => (
            vec![("top", "single"), ("left", "single"), ("bottom", "single"), ("right", "single"), ("insideH", "single"), ("insideV", "single")],
            "single",
            "4472C4",
        ),
        _ => (
            vec![("top", "single"), ("left", "single"), ("bottom", "single"), ("right", "single"), ("insideH", "single"), ("insideV", "single")],
            "single",
            "auto",
        ),
    };
    let mut xml = String::from("<w:tblBorders>");
    for (side, val) in sides {
        if val == "nil" || style == "nil" {
            xml.push_str(&format!("<w:{side} w:val=\"nil\"/>"));
        } else {
            xml.push_str(&format!(
                "<w:{side} w:val=\"{val}\" w:sz=\"4\" w:space=\"0\" w:color=\"{color}\"/>"
            ));
        }
    }
    xml.push_str("</w:tblBorders>");
    xml
}

#[derive(Default)]
pub(super) struct CellChanges {
    pub(super) shading: Option<Option<String>>,
    pub(super) borders: BTreeMap<String, BorderSpec>,
    pub(super) margins: BTreeMap<String, (u32, &'static str)>,
    pub(super) v_align: Option<Option<String>>,
    pub(super) no_wrap: Option<bool>,
    pub(super) width: Option<(u32, &'static str)>,
}

#[derive(Clone)]
pub(super) struct BorderSpec {
    pub(super) style: &'static str,
    pub(super) size: u32,
    pub(super) color: String,
}

pub(super) fn collect_cell_changes(
    actual_attrs: &[(String, String)],
    expected_attrs: &[(String, String)],
) -> Result<CellChanges, ()> {
    let mut changes = CellChanges::default();
    let actual_css = css_map(actual_attrs);
    let expected_css = css_map(expected_attrs);
    let actual_classes = classes(actual_attrs);
    let expected_classes = classes(expected_attrs);
    for class in actual_classes.symmetric_difference(&expected_classes) {
        let added = actual_classes.contains(class);
        match class.as_str() {
            "docs-cell-shade" => {
                changes.shading = Some(if added {
                    Some("D9E2F3".to_string())
                } else {
                    None
                });
            }
            "docs-cell-valign-top" => {
                changes.v_align = Some(added.then(|| "top".to_string()));
            }
            "docs-cell-valign-middle" => {
                changes.v_align = Some(added.then(|| "center".to_string()));
            }
            "docs-cell-valign-bottom" => {
                changes.v_align = Some(added.then(|| "bottom".to_string()));
            }
            _ => return Err(()),
        }
    }
    for property in actual_css.keys().chain(expected_css.keys()) {
        let actual_value = actual_css.get(property).map(String::as_str);
        let expected_value = expected_css.get(property).map(String::as_str);
        if actual_value == expected_value {
            continue;
        }
        match property.as_str() {
            "background-color" | "background" => {
                let Some(value) = actual_value else {
                    changes.shading = Some(None);
                    continue;
                };
                if matches!(value, "none" | "transparent" | "") {
                    changes.shading = Some(None);
                } else if let Some(hex) = parse_hex_color(value) {
                    changes.shading = Some(Some(hex));
                } else {
                    return Err(());
                }
            }
            "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let side = property.trim_start_matches("border-").to_string();
                let Some(value) = actual_value else {
                    changes.borders.insert(
                        side.clone(),
                        BorderSpec {
                            style: "nil",
                            size: 0,
                            color: "auto".to_string(),
                        },
                    );
                    continue;
                };
                changes.borders.insert(side, parse_css_border(value)?);
            }
            "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
                let side = property.trim_start_matches("padding-").to_string();
                let Some(value) = actual_value else {
                    return Err(());
                };
                changes.margins.insert(side, parse_length_value(value)?);
            }
            "vertical-align" => {
                let mapped = actual_value.and_then(|value| match value {
                    "middle" | "center" => Some("center".to_string()),
                    "bottom" => Some("bottom".to_string()),
                    "top" => Some("top".to_string()),
                    _ => None,
                });
                changes.v_align = Some(mapped);
            }
            "white-space" => {
                changes.no_wrap = Some(actual_value == Some("nowrap"));
            }
            "width" => {
                let Some(value) = actual_value else {
                    return Err(());
                };
                changes.width = Some(parse_length_value(value)?);
            }
            _ => return Err(()),
        }
    }
    Ok(changes)
}

impl CellChanges {
    pub(super) fn is_empty(&self) -> bool {
        self.shading.is_none()
            && self.borders.is_empty()
            && self.margins.is_empty()
            && self.v_align.is_none()
            && self.no_wrap.is_none()
            && self.width.is_none()
    }
}

fn parse_css_border(value: &str) -> Result<BorderSpec, ()> {
    if value == "none" || value.starts_with("0") {
        return Ok(BorderSpec {
            style: "nil",
            size: 0,
            color: "auto".to_string(),
        });
    }
    let mut width = 1.0f32;
    let mut style = "single";
    let mut color = "auto".to_string();
    for token in value.split_whitespace() {
        if let Some(px) = token.strip_suffix("px") {
            width = px.parse::<f32>().map_err(|_| ())?;
        } else if let Some(hex) = parse_hex_color(token) {
            color = hex;
        } else {
            style = match token {
                "solid" => "single",
                "dashed" => "dashed",
                "dotted" => "dotted",
                "double" => "double",
                "groove" => "threeDEngrave",
                _ => return Err(()),
            };
        }
    }
    if style == "single" && width <= 0.0 {
        return Ok(BorderSpec {
            style: "nil",
            size: 0,
            color: "auto".to_string(),
        });
    }
    Ok(BorderSpec {
        style,
        size: (width * 6.0).round().max(2.0) as u32,
        color,
    })
}

pub(super) fn parse_length_value(value: &str) -> Result<(u32, &'static str), ()> {
    let value = value.trim();
    if let Some(px) = value.strip_suffix("px") {
        let number = px.parse::<f32>().map_err(|_| ())?;
        return Ok(((number * 15.0).round().max(0.0) as u32, "dxa"));
    }
    if let Some(pct) = value.strip_suffix('%') {
        let number = pct.parse::<f32>().map_err(|_| ())?;
        return Ok(((number * 50.0).round().max(0.0) as u32, "pct"));
    }
    if value == "auto" || value == "0" {
        return Ok((0, "auto"));
    }
    Err(())
}

fn parse_hex_color(value: &str) -> Option<String> {
    let value = value.trim().trim_start_matches('#').to_ascii_uppercase();
    (value.len() == 6 && value.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(value)
}

pub(super) fn css_map(attrs: &[(String, String)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (name, value) in attrs {
        if name != "style" {
            continue;
        }
        for declaration in value.split(';') {
            let Some((property, raw)) = declaration.split_once(':') else {
                continue;
            };
            let property = property.trim().to_ascii_lowercase();
            let raw = raw.trim().to_ascii_lowercase();
            if !property.is_empty() && !raw.is_empty() {
                map.insert(property, raw);
            }
        }
    }
    map
}

pub(super) fn classes(attrs: &[(String, String)]) -> BTreeSet<String> {
    attrs
        .iter()
        .filter(|(name, _)| name == "class")
        .flat_map(|(_, value)| value.split_whitespace())
        .map(str::to_string)
        .collect()
}

