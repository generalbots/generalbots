//! The editor model as the preserve path aligns it (#3268).
//!
//! The canvas model is a flat element list per slide; the package is a list of
//! shapes per slide. Import builds one element per `p:sp` (in document order),
//! so the two line up positionally — and only when they do can a patch address
//! a shape. This module is that projection, plus the counters for content the
//! patch path does not model (pictures, charts, tables, anything else).

use crate::ooxml::format::{normalize_align, normalize_color};
use crate::ooxml::FillEdit;
use crate::ooxml::GeometryPx;
use crate::ooxml::TextFormat;
use crate::types::{ChartData, Presentation, Slide, SlideElement, TextRunSelection};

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

#[derive(Debug, Clone)]
pub struct ModelShape {
    pub paragraphs: Vec<String>,
    /// Explicit paragraph/run target for a multi-run edit (#4694 S02).
    pub run_selection: Option<TextRunSelection>,
    pub rect: GeometryPx,
    /// Text formatting the canvas holds for this shape (#3268). Import fills
    /// it from the package, so an untouched deck compares equal on both sides.
    pub format: TextFormat,
    /// Canvas fill colour as lower-case `rrggbb`, or `None` for no fill.
    pub fill: Option<String>,
    /// Canvas fill alpha (`0.0..=1.0`), when the source fill authored one.
    pub fill_opacity: Option<f64>,
    /// Fill change established against the source import; `None` means the
    /// fill matches the package and must stay byte-identical (#4194).
    pub fill_change: Option<FillEdit>,
    /// Authored rotation in degrees (#4194).
    pub rotation: f64,
}

/// One native chart of the editor model.
#[derive(Debug, Clone)]
pub struct ModelChart {
    pub rect: GeometryPx,
    pub rotation: f64,
    /// Chart values/labels; `None` when a chart element carries no structured
    /// data, which cannot be written as a native chart part.
    pub data: Option<ChartData>,
    pub title: Option<String>,
}

/// One native table of the editor model.
#[derive(Debug, Clone)]
pub struct ModelTable {
    pub rows: Vec<Vec<String>>,
}

/// One slide of the editor model, in presentation order.
#[derive(Debug, Clone)]
pub struct ModelSlide {
    /// Stable source identity carried from import (#4259).
/// `None` for slides created in the editor.
    pub source_id: Option<String>,
    pub shapes: Vec<ModelShape>,
    pub tables: Vec<ModelTable>,
    pub pictures: usize,
    /// Picture frames in document order, for change detection (#4194).
    pub picture_frames: Vec<GeometryPx>,
    /// Picture rotations in degrees, in document order (#4194).
    pub picture_rotations: Vec<f64>,
    /// Fingerprints of picture content the patch path cannot rewrite (source,
    /// crop, label and style), parallel to `picture_frames`.
    pub picture_signatures: Vec<String>,
    pub charts: usize,
    /// Chart frame rotations in degrees, in document order (#4194).
    pub chart_rotations: Vec<f64>,
    /// Native chart values/labels in document order, for cache patching (#4188).
    pub chart_data: Vec<ChartData>,
    /// Native chart elements in document order, including charts inserted in
    /// the editor that the source package does not hold yet (#4843).
    pub chart_elements: Vec<ModelChart>,
    /// Table frame rotations in degrees, in table order (#4194).
    pub table_rotations: Vec<f64>,
    /// Element types the patch path does not model (a media clip, an embed).
    /// Their presence on a slide with a source package is refused, never
    /// dropped.
    pub other: Vec<String>,
    /// Fingerprints of those unmodelled elements (geometry, text, rotation and
    /// style), parallel to `other`.
    pub other_signatures: Vec<String>,
    /// Speaker notes, one entry per line (#3268).
    pub notes: Vec<String>,
    /// XML for a fresh `ppt/slides/slideN.xml` when this slide is added to an
    /// imported deck. Always produced (it is pure string building); only the
    /// added slides' XML is written.
    pub part_xml: String,
    /// True when the slide needs package parts the surgery cannot add (an
    /// embedded image or chart), so adding it must be refused instead of
    /// writing a slide with a dangling relationship.
    pub needs_media: bool,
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
            let mut table_rotations = Vec::new();
            let mut pictures = 0usize;
            let mut picture_frames = Vec::new();
            let mut picture_rotations = Vec::new();
            let mut picture_signatures = Vec::new();
            let mut charts = 0usize;
            let mut chart_rotations = Vec::new();
            let mut chart_data = Vec::new();
            let mut chart_elements = Vec::new();
            let mut other = Vec::new();
            let mut other_signatures = Vec::new();
            for element in &slide.elements {
                match element.element_type.as_str() {
                    "text" | "shape" => shapes.push(model_shape(element)),
                    "image" | "media" => {
                        // #4186 — an unsupported video/audio picture still
                        // occupies its source p:pic slot; counting it here
                        // keeps the preserve alignment exact while the element
                        // stays an honest read-only media placeholder.
                        pictures = pictures.saturating_add(1);
                        picture_frames.push(GeometryPx {
                            x: element.x,
                            y: element.y,
                            width: element.width,
                            height: element.height,
                        });
                        picture_rotations.push(element.rotation);
                        picture_signatures.push(picture_signature(element));
                    }
                    "chart" => {
                        charts = charts.saturating_add(1);
                        chart_rotations.push(element.rotation);
                        if let Some(data) = &element.content.chart_data {
                            chart_data.push(data.clone());
                        }
                        chart_elements.push(ModelChart {
                            rect: GeometryPx {
                                x: element.x,
                                y: element.y,
                                width: element.width,
                                height: element.height,
                            },
                            rotation: element.rotation,
                            data: element.content.chart_data.clone(),
                            title: element.content.text.clone(),
                        });
                    }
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
                            table_rotations.push(element.rotation);
                        }
                    }
                    kind => {
                        other.push(kind.to_string());
                        other_signatures.push(unsupported_signature(element));
                    }
                }
            }
            for diagram in &slide.diagrams {
                if !diagram.id.trim().is_empty() {
                    other.push("process-diagram".to_string());
                    other_signatures.push(format!(
                        "{}:{}:{}",
                        diagram.id,
                        diagram.nodes.len(),
                        diagram.connectors.len()
                    ));
                }
            }
            let mut images = Vec::new();
            let mut chart_parts = Vec::new();
            let part_xml = super::export::slide_xml(slide, &mut images, &mut chart_parts);
            ModelSlide {
                source_id: Some(slide.id.clone()),
                shapes,
                tables,
                pictures,
                picture_frames,
                picture_rotations,
                picture_signatures,
                charts,
                chart_rotations,
                chart_data,
                chart_elements,
                table_rotations,
                other,
                other_signatures,
                notes: slide
                    .notes
                    .as_deref()
                    .map(|text| {
                        text.split('\n')
                            .map(|line| line.trim().to_string())
                            .filter(|line| !line.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                part_xml,
                needs_media: !images.is_empty() || !chart_parts.is_empty(),
            }
        })
        .collect()
}

/// FNV-1a hash bytes; stable across runs and cheap enough for media data URIs.
fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn hash_text(seed: u64, text: &str) -> u64 {
    let hash = hash_bytes(seed, &(text.len() as u64).to_le_bytes());
    hash_bytes(hash, text.as_bytes())
}

fn hash_optional_text(seed: u64, text: Option<&str>) -> u64 {
    match text {
        Some(text) => hash_text(hash_bytes(seed, &[1]), text),
        None => hash_bytes(seed, &[0]),
    }
}

fn hash_f64(seed: u64, value: f64) -> u64 {
    hash_bytes(seed, &value.to_bits().to_le_bytes())
}

/// Fingerprint of an image's unmodelled attributes (crop, source, label and
/// picture-relevant paint). Frame and rotation changes stay on their own typed
/// checks. DOM-only typography is ignored because the renderer writes CSS font
/// defaults onto every element, including pictures (#4186).
fn picture_style_token(element: &SlideElement) -> String {
    let style = &element.style;
    let opacity = style
        .opacity
        .filter(|value| value.is_finite() && (*value - 1.0).abs() > f64::EPSILON);
    format!(
        "{:?}",
        (
            style.fill.as_deref(),
            style.stroke.as_deref(),
            style.stroke_width.filter(|value| value.is_finite()),
            opacity,
            style
                .shadow
                .as_ref()
                .map(|shadow| (&shadow.color, shadow.blur, shadow.offset_x, shadow.offset_y)),
        )
    )
}

fn picture_signature(element: &SlideElement) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    hash = hash_optional_text(
        hash,
        element.content.text.as_deref().filter(|text| !text.is_empty()),
    );
    hash = hash_optional_text(
        hash,
        element.content.html.as_deref().filter(|text| !text.is_empty()),
    );
    hash = hash_optional_text(hash, element.content.src.as_deref());
    hash = hash_optional_text(hash, element.content.shape_type.as_deref());
    hash = hash_optional_text(hash, element.content.alt.as_deref());
    hash = hash_text(hash, &picture_style_token(element));
    hash = match element.content.crop {
        Some(crop) => {
            let hash = hash_bytes(hash, &[1]);
            let hash = hash_f64(hash, crop.left);
            let hash = hash_f64(hash, crop.top);
            let hash = hash_f64(hash, crop.right);
            hash_f64(hash, crop.bottom)
        }
        None => hash_bytes(hash, &[0]),
    };
    hash = hash_bytes(hash, &[if element.locked { 1 } else { 0 }]);
    format!("{hash:016x}")
}

/// Fingerprint of an unsupported graphic target (SmartArt, OLE object or
/// unknown graphic). Any edit to it must refuse because the patch path only
/// writes `p:sp` text/geometry.
fn unsupported_signature(element: &SlideElement) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    hash = hash_optional_text(hash, element.content.text.as_deref());
    hash = hash_optional_text(hash, element.content.html.as_deref());
    hash = hash_optional_text(hash, element.content.shape_type.as_deref());
    hash = hash_text(hash, &format!("{:?}", element.style));
    hash = hash_f64(hash, element.x);
    hash = hash_f64(hash, element.y);
    hash = hash_f64(hash, element.width);
    hash = hash_f64(hash, element.height);
    hash = hash_f64(hash, element.rotation);
    hash = hash_bytes(hash, &[if element.locked { 1 } else { 0 }]);
    format!("{hash:016x}")
}

fn model_shape(element: &SlideElement) -> ModelShape {
    let paragraphs = element
        .content
        .text
        .as_deref()
        .map(|text| {
            if text.trim().is_empty() {
                return Vec::new();
            }
            text.split('\n')
                .map(|line| line.trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    let style = &element.style;
    ModelShape {
        paragraphs,
        run_selection: element.content.text_run.clone(),
        rect: GeometryPx {
            x: element.x,
            y: element.y,
            width: element.width,
            height: element.height,
        },
        format: text_format(element),
        fill: style.fill.as_deref().and_then(normalize_color),
        fill_opacity: style
            .opacity
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 1.0)),
        fill_change: None,
        rotation: element.rotation,
    }
}

/// The canvas formatting, in the vocabulary the patch writes. Every field is
/// the value import read from the package, so `None` really means "the package
/// holds no explicit value" and a difference is always an edit.
fn text_format(element: &SlideElement) -> TextFormat {
    let style = &element.style;
    TextFormat {
        bold: match style.font_weight.as_deref() {
            Some(weight) if weight.eq_ignore_ascii_case("bold") => Some(true),
            Some(weight) if weight.eq_ignore_ascii_case("normal") => Some(false),
            _ => None,
        },
        italic: match style.font_style.as_deref() {
            Some(value) if value.eq_ignore_ascii_case("italic") => Some(true),
            Some(value) if value.eq_ignore_ascii_case("normal") => Some(false),
            _ => None,
        },
        size_px: style.font_size.filter(|value| value.is_finite() && *value > 0.0),
        color: style.color.as_deref().and_then(normalize_color),
        font: style
            .font_family
            .clone()
            .filter(|family| !family.trim().is_empty()),
        align: style.text_align.as_deref().and_then(normalize_align),
        bullet: style
            .bullet
            .clone()
            .filter(|value| !value.is_empty())
            .or_else(|| {
                element
                    .content
                    .paragraphs
                    .iter()
                    .find_map(|paragraph| paragraph.bullet.clone().filter(|value| !value.is_empty()))
            }),
        rtl: style.rtl.or_else(|| {
            element
                .content
                .paragraphs
                .iter()
                .any(|paragraph| paragraph.rtl == Some(true))
                .then_some(true)
        }),
    }
}
