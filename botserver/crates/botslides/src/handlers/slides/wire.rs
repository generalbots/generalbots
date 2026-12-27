//! Canvas payload → typed element conversion.
//!
//! The canvas posts flat element fields (`slide_id`, `element_id`,
//! `element_type`, x/y/width/height, rotation, fill, shape_type) while this
//! API was typed for a nested SlideElement — every canvas edit 422'd. The
//! helpers below accept both shapes and the bare `elements: [ids]` order
//! payload sent when elements move between slides.

use crate::types::{
    sync_paragraphs_from_text, ChartData, ChartDataset, ElementContent, ElementStyle, SlideElement,
    TableCell, TableData, TextParagraph, TextRunSelection,
};
use uuid::Uuid;

pub(super) fn presentation_id_of(payload: &serde_json::Value) -> String {
    payload
        .get("presentation_id")
        .and_then(|value| value.as_str())
        .unwrap_or("current")
        .to_string()
}

pub(super) fn slide_index_of(payload: &serde_json::Value) -> usize {
    payload
        .get("slide_index")
        .and_then(|value| {
            value.as_u64().or_else(|| {
                value
                    .as_str()
                    .and_then(|text| text.trim().parse::<u64>().ok())
            })
        })
        .or_else(|| {
            payload
                .get("slide_id")
                .and_then(|value| value.as_str())
                .and_then(|value| value.parse::<u64>().ok())
        })
        .unwrap_or(0) as usize
}

/// Explicit paragraph/run address for a multi-run text replacement (#4694).
/// Accepts `text_run: {paragraph, run}` or flat `paragraph_index`+`run_index`.
pub(super) fn text_run_selection(payload: &serde_json::Value) -> Option<TextRunSelection> {
    if let Some(value) = payload.get("text_run") {
        if let Ok(selection) = serde_json::from_value::<TextRunSelection>(value.clone()) {
            return Some(selection);
        }
    }
    let index = |key: &str| {
        payload.get(key).and_then(|value| {
            value.as_u64().and_then(|number| usize::try_from(number).ok()).or_else(|| {
                value
                    .as_str()
                    .and_then(|text| text.trim().parse::<usize>().ok())
            })
        })
    };
    let optional = |keys: &[&str]| keys.iter().find_map(|key| index(key));
    let revision = optional(&["expected_revision", "revision"])
        .and_then(|value| u64::try_from(value).ok());
    Some(TextRunSelection {
        paragraph: index("paragraph_index")?,
        run: index("run_index")?,
        end_run: optional(&["end_run", "end_run_index"]),
        start_utf16: optional(&["start_utf16", "start"]),
        end_utf16: optional(&["end_utf16", "end"]),
        replacement: payload
            .get("replacement")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        expected_revision: revision,
    })
}

/// Explicit run address from either a nested `element.content.text_run` or
/// the flat canvas payload, mirroring `wire_element`'s accepted shapes.
pub(super) fn payload_text_run(payload: &serde_json::Value) -> Option<TextRunSelection> {
    if let Some(element) = payload.get("element") {
        if let Ok(element) = serde_json::from_value::<SlideElement>(element.clone()) {
            return element.content.text_run;
        }
    }
    text_run_selection(payload)
}

pub(super) fn wire_element(payload: &serde_json::Value) -> Option<SlideElement> {
    if let Some(element) = payload.get("element") {
        if let Ok(element) = serde_json::from_value::<SlideElement>(element.clone()) {
            return Some(element);
        }
    }
    // Toolbar modals add elements without an id; generate one instead of
    // rejecting the request (the id only has to be unique inside the slide).
    let id = payload
        .get("element_id")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("el_{}", Uuid::new_v4()));
    let number = |key: &str| {
        payload
            .get(key)
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0)
    };
    let number_opt = |key: &str| {
        payload.get(key).and_then(|value| {
            value.as_f64().or_else(|| {
                value
                    .as_str()
                    .and_then(|text| text.trim().parse::<f64>().ok())
            })
        })
    };
    let bool_opt = |key: &str| {
        payload.get(key).and_then(|value| {
            value.as_bool().or_else(|| {
                value.as_str().and_then(|text| match text.trim() {
                    "true" | "1" | "on" => Some(true),
                    "false" | "0" | "off" => Some(false),
                    _ => None,
                })
            })
        })
    };
    let text = |key: &str| {
        payload
            .get(key)
            .and_then(|value| value.as_str())
            .map(str::to_string)
    };
    let element_type = text("element_type").unwrap_or_else(|| "shape".to_string());
    // Toolbar modals send only text/colour, so a 0×0 element at (0,0) was
    // saved and stayed invisible. Give the standard insert actions a visible
    // default box.
    let width = number("width");
    let width = if width > 0.0 {
        width
    } else if element_type == "text" {
        360.0
    } else {
        200.0
    };
    let height = number("height");
    let height = if height > 0.0 {
        height
    } else if element_type == "text" {
        80.0
    } else {
        120.0
    };
    let x = number("x");
    let x = if x > 0.0 { x } else { 80.0 };
    let y = number("y");
    let y = if y > 0.0 { y } else { 80.0 };
    let table_data = if element_type == "table" {
        let unsigned = |key: &str, default: u64| {
            payload
                .get(key)
                .and_then(|value| {
                    value.as_u64().or_else(|| {
                        value
                            .as_str()
                            .and_then(|text| text.trim().parse::<u64>().ok())
                    })
                })
                .map(|value| value.clamp(1, 50))
                .unwrap_or(default)
        };
        let rows = unsigned("rows", 3) as usize;
        let cols = unsigned("cols", 3) as usize;
        let headers: Vec<String> = payload
            .get("headers")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .split(',')
            .map(|header| header.trim().to_string())
            .collect();
        let mut cells = vec![vec![TableCell::default(); cols]; rows];
        for (column, header) in headers.iter().enumerate().take(cols) {
            if !header.is_empty() {
                cells[0][column].content = header.clone();
            }
        }
        Some(TableData {
            rows,
            cols,
            cells,
            col_widths: Vec::new(),
            row_heights: Vec::new(),
        })
    } else {
        None
    };
    let chart_data = if element_type == "chart" {
        let parsed = payload.get("data").and_then(|value| {
            if value.is_string() {
                value
                    .as_str()
                    .and_then(|text| serde_json::from_str(text).ok())
            } else {
                Some(value.clone())
            }
        });
        parsed.map(|value| {
            // An empty form (`{}`) legitimately has neither field; the demo
            // series below keeps the inserted chart visible. No warning here.
            let mut labels: Vec<String> =
                match value.get("labels").and_then(|items| items.as_array()) {
                    Some(items) => items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect(),
                    None => Vec::new(),
                };
            let mut datasets: Vec<ChartDataset> = match value
                .get("datasets")
                .and_then(|items| items.as_array())
            {
                Some(items) => items
                    .iter()
                    .filter_map(|item| serde_json::from_value::<ChartDataset>(item.clone()).ok())
                    .collect(),
                None => Vec::new(),
            };
            // The form starts with `{}`; a demo series keeps the inserted
            // chart visible instead of saving an empty box.
            if datasets.is_empty() {
                datasets.push(ChartDataset {
                    label: "Series 1".to_string(),
                    data: vec![1.0, 2.0, 3.0],
                    color: crate::identity::DEFAULT_ACCENT.to_string(),
                    series_type: None,
                    axis: None,
                });
            }
            if labels.is_empty() {
                labels = vec!["A".to_string(), "B".to_string(), "C".to_string()];
            }
            ChartData {
                chart_type: text("chart_type").unwrap_or_else(|| "bar".to_string()),
                labels,
                datasets,
                boundary: value
                    .get("boundary")
                    .and_then(|item| item.as_str())
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string),
            }
        })
    } else {
        None
    };
    let text_value = text("chart_title").or_else(|| text("text"));
    let mut paragraphs: Vec<TextParagraph> = payload
        .get("paragraphs")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<TextParagraph>>(value).ok())
        .unwrap_or_default();
    if paragraphs.is_empty() {
        if let Some(value) = text_value.as_deref() {
            sync_paragraphs_from_text(&mut paragraphs, value);
        }
    }
    let bullet = match payload.get("bullet") {
        Some(serde_json::Value::String(value)) if !value.is_empty() => Some(value.clone()),
        Some(serde_json::Value::Bool(true)) => Some("•".to_string()),
        Some(serde_json::Value::Bool(false)) => None,
        _ => text("bullet").filter(|value| !value.is_empty()),
    };
    Some(SlideElement {
        id,
        element_type,
        x,
        y,
        width,
        height,
        rotation: number("rotation"),
        content: ElementContent {
            alt: text("alt"),
            text: text_value,
            html: None,
            src: text("src"),
            crop: payload
                .get("crop")
                .and_then(|value| serde_json::from_value::<crate::types::ImageCrop>(value.clone()).ok()),
            shape_type: text("shape_type"),
            chart_data,
            table_data,
            text_run: text_run_selection(payload),
            paragraphs,
        },
        style: ElementStyle {
            fill: text("fill"),
            stroke: text("stroke"),
            stroke_width: number_opt("stroke_width").or_else(|| number_opt("strokeWidth")),
            opacity: number_opt("opacity"),
            font_size: number_opt("font_size").or_else(|| number_opt("fontSize")),
            font_weight: text("font_weight").or_else(|| text("fontWeight")),
            font_style: text("font_style").or_else(|| text("fontStyle")),
            font_family: text("font_family").or_else(|| text("fontFamily")),
            text_align: text("text_align").or_else(|| text("textAlign")),
            vertical_align: text("vertical_align").or_else(|| text("verticalAlign")),
            color: text("color"),
            line_height: number_opt("line_height").or_else(|| number_opt("lineHeight")),
            border_radius: number_opt("border_radius").or_else(|| number_opt("borderRadius")),
            rtl: bool_opt("rtl"),
            bullet,
            font_scale: number_opt("font_scale").or_else(|| number_opt("fontScale")),
            ..Default::default()
        },
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{payload_text_run, text_run_selection, wire_element};
    use crate::types::{ElementContent, TextRunSelection};
    use serde_json::json;

    #[test]
    fn explicit_text_run_is_accepted_in_nested_and_flat_payloads() {
        let nested = json!({ "text_run": { "paragraph": 1, "run": 2 } });
        assert_eq!(
            text_run_selection(&nested),
            Some(TextRunSelection::single(1, 2))
        );
        let flat = json!({ "paragraph_index": "1", "run_index": 2 });
        assert_eq!(
            text_run_selection(&flat),
            Some(TextRunSelection::single(1, 2))
        );
        let element = wire_element(&json!({
            "element_id": "e1", "element_type": "text", "text": "Bold Xplain",
            "paragraph_index": 0, "run_index": 1
        }))
        .expect("flat element");
        assert_eq!(element.content.text.as_deref(), Some("Bold Xplain"));
        assert_eq!(
            element.content.text_run,
            Some(TextRunSelection::single(0, 1))
        );
        let content: ElementContent = serde_json::from_value(json!({
            "text": "Bold Xplain",
            "text_run": { "paragraph": 0, "run": 1 }
        }))
        .expect("nested model content");
        assert_eq!(
            content.text_run,
            Some(TextRunSelection::single(0, 1))
        );
        let range = json!({
            "text_run": {
                "paragraph": 0, "run": 0, "end_run": 1,
                "start_utf16": 2, "end_utf16": 6,
                "replacement": "w ", "expected_revision": 7
            }
        });
        assert_eq!(
            text_run_selection(&range),
            Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", Some(7)))
        );
        let flat_range = json!({
            "paragraph_index": 0, "run_index": 0, "end_run": 1,
            "start_utf16": 2, "end_utf16": 6,
            "replacement": "w ", "expected_revision": "7"
        });
        assert_eq!(
            text_run_selection(&flat_range),
            Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", Some(7)))
        );
        let nested_element = json!({
            "element": {
                "id": "e1", "element_type": "text",
                "x": 0, "y": 0, "width": 100, "height": 40,
                "content": {
                    "text": "New les",
                    "text_run": {
                        "paragraph": 0, "run": 0, "end_run": 1,
                        "start_utf16": 2, "end_utf16": 6,
                        "replacement": "w ", "expected_revision": 7
                    }
                },
                "style": {}
            }
        });
        assert_eq!(
            payload_text_run(&nested_element),
            Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", Some(7)))
        );
    }
}
