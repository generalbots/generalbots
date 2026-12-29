//! HTML-style diffing for patched Word tables (#4207/#4210/#4203/#4206).

use std::collections::{BTreeMap, BTreeSet};

use super::table_scan::HtmlTable;

#[derive(Default)]
pub(super) struct TablePropChanges {
    pub(super) width: Option<(u32, &'static str)>,
    pub(super) layout: Option<String>,
}

/// Table design attributes that carry preset paint, borders, banding,
/// header/repeat or region semantics (#4203/#4206). Writing only a partial
/// border approximation would drop the header shading and replace direct cell
/// formatting with nil borders, so a design edit is refused and routed to the
/// explicit rebuilt-copy path instead of reporting `preserved` falsely.
const TABLE_DESIGN_ATTRS: &[&str] = &[
    "data-docs-tbl-style",
    "data-docs-tbl-borders",
    "data-docs-tbl-banded",
    "data-docs-tbl-total-row",
    "data-docs-tbl-first-col",
    "data-docs-tbl-last-col",
    "data-docs-tbl-col-banded",
    "data-docs-tbl-line-color",
    "data-docs-tbl-line-width",
    "data-docs-tbl-line-style",
    "data-docs-tbl-edges",
    "data-docs-tbl-border-width",
    "data-docs-tbl-repeat",
    "data-docs-tbl-fit",
    "data-docs-tbl-header",
    "data-docs-tbl-pad",
    "data-docx-tbl-style",
    "data-docx-table-style",
    "data-table-style",
];

fn table_design_changed(actual: &HtmlTable, expected: &HtmlTable) -> bool {
    if classes(&actual.attrs) != classes(&expected.attrs) {
        return true;
    }
    TABLE_DESIGN_ATTRS.iter().any(|name| {
        let actual_value = actual
            .attrs
            .iter()
            .find(|(key, _)| key.as_str() == *name)
            .map(|(_, value)| value.as_str());
        let expected_value = expected
            .attrs
            .iter()
            .find(|(key, _)| key.as_str() == *name)
            .map(|(_, value)| value.as_str());
        actual_value != expected_value
    })
}

pub(super) fn collect_table_changes(
    actual: &HtmlTable,
    expected: &HtmlTable,
    changes: &mut TablePropChanges,
) -> Result<(), ()> {
    if table_design_changed(actual, expected) {
        return Err(());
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
                changes.width = Some(parse_length_value(value)?);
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

