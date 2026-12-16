//! CSS value helpers for imported tables.

use crate::storage_core::escape_html;

use super::model::{TableWidth, WidthKind};
use super::style::TextStyle;

pub(crate) fn push_text_style(style: &mut String, text: &TextStyle) {
    if let Some(bold) = text.bold {
        style.push_str(if bold {
            "font-weight:bold;"
        } else {
            "font-weight:normal;"
        });
    }
    if let Some(italic) = text.italic {
        style.push_str(if italic {
            "font-style:italic;"
        } else {
            "font-style:normal;"
        });
    }
    let mut decorations: Vec<&str> = Vec::new();
    if text.underline == Some(true) {
        decorations.push("underline");
    }
    if text.strike == Some(true) {
        decorations.push("line-through");
    }
    if !decorations.is_empty() {
        style.push_str(&format!("text-decoration:{};", decorations.join(" ")));
    }
    if let Some(color) = &text.color {
        if let Some(hex) = hex_color_str(color) {
            style.push_str(&format!("color:#{};", hex));
        }
    }
    if let Some(size) = text.font_size_half_points {
        if size > 0 {
            style.push_str(&format!(
                "font-size:{}px;",
                num(size as f32 / 2.0 * 96.0 / 72.0)
            ));
        }
    }
    if let Some(family) = &text.font_family {
        if !family.trim().is_empty() {
            style.push_str(&format!("font-family:{};", escape_html(family)));
        }
    }
    if text.all_caps == Some(true) {
        style.push_str("text-transform:uppercase;");
    }
    if text.small_caps == Some(true) {
        style.push_str("font-variant:small-caps;");
    }
}

pub(crate) fn hex_color_str(value: &str) -> Option<&str> {
    let value = value.trim().trim_start_matches('#');
    (value.len() == 6 && value.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(value)
}

pub(crate) fn width_css(width: TableWidth) -> String {
    match width.kind {
        WidthKind::Dxa => {
            if width.value > 0 {
                format!("{}px", num(width.value as f32 / 15.0))
            } else {
                "auto".to_string()
            }
        }
        WidthKind::Pct => format!("{}%", num(width.value as f32 / 50.0)),
        WidthKind::Nil => "0".to_string(),
        WidthKind::Auto => "auto".to_string(),
    }
}

pub(crate) fn num(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 0.005 {
        format!("{}", rounded.round() as i64)
    } else {
        let mut text = format!("{:.2}", rounded);
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}
