//! Content fingerprints used to prove slide identity when no stable source id
//! matched (#4259).
//!
//! The source package and the editor model describe the same attributes with
//! different Rust shapes (EMU vs pixels, `ShapeFormat` vs `TextFormat`). Both
//! sides are normalised into one token list here so the fingerprint is a real
//! proof of identical content, never a format that can only match itself.

use crate::ooxml::plan::EMU_PER_PX;
use crate::ooxml::{extent_px, TextFormat};

use super::model::ModelSlide;
use super::source::SourceSlide;

pub(super) fn source_signature(slide: &SourceSlide) -> String {
    let mut parts = vec![
        format!("text:{}", flatten(&slide.texts)),
        format!(
            "notes:{}",
            slide
                .notes
                .as_ref()
                .map(|notes| notes.paragraphs.join("\u{1e}"))
                .unwrap_or_default()
        ),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let geometry = match &shape.geometry {
            Some(geometry) => {
                let (x, y, cx, cy) = geometry.emu;
                format!(
                    "{:.2},{:.2},{:.2},{:.2}",
                    x as f64 / EMU_PER_PX,
                    y as f64 / EMU_PER_PX,
                    extent_px(cx),
                    extent_px(cy)
                )
            }
            None => "nogeom".to_string(),
        };
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{geometry}:{:.2}:{}:{}:{paragraphs}",
            shape.rotation,
            shape.grouped,
            format_token(&shape.format.baseline())
        ));
    }
    for table in &slide.tables {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.text.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
        parts.push(format!("trr:{:.2}", table.rotation));
    }
    parts.join("\u{1f}")
}

pub(super) fn model_signature(slide: &ModelSlide) -> String {
    let mut parts = vec![
        format!("text:{}", slide.flat_text()),
        format!("notes:{}", slide.notes.join("\u{1e}")),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{:.2},{:.2},{:.2},{:.2}:{:.2}:false:{}:{paragraphs}",
            shape.rect.x,
            shape.rect.y,
            shape.rect.width,
            shape.rect.height,
            shape.rotation,
            format_token(&shape.format)
        ));
    }
    for (index, table) in slide.tables.iter().enumerate() {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
        if let Some(rotation) = slide.table_rotations.get(index) {
            parts.push(format!("trr:{rotation:.2}"));
        }
    }
    parts.join("\u{1f}")
}

fn format_token(text_format: &TextFormat) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}",
        text_format.bold.map(|value| value as u8).unwrap_or(2),
        text_format.italic.map(|value| value as u8).unwrap_or(2),
        text_format
            .size_px
            .map(|value| format!("{value:.2}"))
            .unwrap_or_default(),
        text_format.color.clone().unwrap_or_default(),
        text_format.font.clone().unwrap_or_default(),
        text_format.align.clone().unwrap_or_default(),
        text_format.bullet.clone().unwrap_or_default(),
        text_format.rtl.map(|value| value as u8).unwrap_or(2),
    )
}

fn flatten(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .map(|paragraph| paragraph.trim())
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
