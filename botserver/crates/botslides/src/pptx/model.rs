//! The editor model as the preserve path aligns it (#3268).
//!
//! The canvas model is a flat element list per slide; the package is a list of
//! shapes per slide. Import builds one element per `p:sp` (in document order),
//! so the two line up positionally — and only when they do can a patch address
//! a shape. This module is that projection, plus the counters for content the
//! patch path does not model (pictures, charts, tables, anything else).

use crate::ooxml::GeometryPx;
use crate::types::{Presentation, Slide, SlideElement};

/// Paragraphs of one slide as the editor model sees them: each text element
/// contributes one entry per `\n`-separated line, in document order. Blank
/// lines are formatting the model cannot represent, so they are dropped here —
/// the source scan drops them too, which is what keeps the two sides aligned.
pub fn slide_paragraphs(slide: &Slide) -> Vec<String> {
    slide
        .elements
        .iter()
        .filter_map(|element| element.content.text.as_deref())
        .flat_map(|text| text.split('\n'))
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

pub struct ModelShape {
    pub paragraphs: Vec<String>,
    pub rect: GeometryPx,
}

/// One native table of the editor model.
pub struct ModelTable {
    pub rows: Vec<Vec<String>>,
}

/// One slide of the editor model, in presentation order.
pub struct ModelSlide {
    pub shapes: Vec<ModelShape>,
    pub tables: Vec<ModelTable>,
    pub pictures: usize,
    pub charts: usize,
    /// Element types the patch path does not model (a media clip, an embed).
    /// Their presence on a slide with a source package is refused, never
    /// dropped.
    pub other: Vec<String>,
}

impl ModelSlide {
    /// Every visible paragraph of the slide, flattened.
    pub fn flat_text(&self) -> String {
        self.shapes
            .iter()
            .flat_map(|shape| shape.paragraphs.iter())
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The model as the preserve path aligns it: one text/shape entry per source
/// `p:sp`, the tables the model holds, and the content the patch path does not
/// model (pictures, charts) counted so an added one is refused, never dropped.
pub fn model_slides(presentation: &Presentation) -> Vec<ModelSlide> {
    presentation
        .slides
        .iter()
        .map(|slide| {
            let mut shapes = Vec::new();
            let mut tables = Vec::new();
            let mut pictures = 0usize;
            let mut charts = 0usize;
            let mut other = Vec::new();
            for element in &slide.elements {
                match element.element_type.as_str() {
                    "text" | "shape" => shapes.push(model_shape(element)),
                    "image" => pictures = pictures.saturating_add(1),
                    "chart" => charts = charts.saturating_add(1),
                    "table" => {
                        if let Some(table) = &element.content.table_data {
                            tables.push(ModelTable {
                                rows: table
                                    .cells
                                    .iter()
                                    .map(|row| {
                                        row.iter()
                                            .map(|cell| cell.content.clone())
                                            .collect()
                                    })
                                    .collect(),
                            });
                        }
                    }
                    kind => other.push(kind.to_string()),
                }
            }
            ModelSlide {
                shapes,
                tables,
                pictures,
                charts,
                other,
            }
        })
        .collect()
}

fn model_shape(element: &SlideElement) -> ModelShape {
    let paragraphs = element
        .content
        .text
        .as_deref()
        .map(|text| {
            text.split('\n')
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default();
    ModelShape {
        paragraphs,
        rect: GeometryPx {
            x: element.x,
            y: element.y,
            width: element.width,
            height: element.height,
        },
    }
}
