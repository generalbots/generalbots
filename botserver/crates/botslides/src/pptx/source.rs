//! The original package as the preserve path aligns it (#3268).
//!
//! `SourceTexts` is the model's mirror image: presentation order, one entry per
//! slide, with that slide's shapes (paragraphs + rectangle) and native tables.
//! Import and the patch both read it, so the two sides can never disagree about
//! which shape a paragraph belongs to.

use crate::ooxml::notes::NotesPart;
use crate::ooxml::scan::Shape;
use crate::ooxml::table::TableFrame;
use crate::ooxml::timing::TimingInfo;
use crate::ooxml::GeometryPx;
use crate::ooxml::OoxmlPresentation;

/// One slide of the original package, in presentation order.
pub struct SourceSlide {
    /// Slide part name (`ppt/slides/slideN.xml`) — the address a patch uses,
    /// because file-name order is not presentation order.
    pub part: String,
    /// Stable source identity (persistent presentation id + resolved part).
    pub source_id: String,
    /// Visible shape text of the slide, one entry per paragraph.
    pub texts: Vec<String>,
    /// The slide's shapes, in document order.
    pub shapes: Vec<Shape>,
    /// The slide's native tables, in document order.
    pub tables: Vec<TableFrame>,
    /// Pictures of the slide (content the patch path does not model).
    pub pictures: usize,
    /// Authored picture frames in document order (#4194).
    pub picture_frames: Vec<GeometryPx>,
    /// Authored picture rotations in degrees, in document order (#4194).
    pub picture_rotations: Vec<f64>,
    /// Chart references of the slide (content the patch path does not model).
    pub charts: usize,
    /// Authored chart frame rotations in degrees, in document order (#4194).
    pub chart_rotations: Vec<f64>,
    /// Non-table graphic frames (charts, diagrams, OLE) present in the slide.
    pub graphic_frames: usize,
    /// Animation timing/build dependencies of the slide (#4260).
    pub timing: TimingInfo,
    /// The slide's notes page, when the package has one (#3268).
    pub notes: Option<NotesPart>,
}

/// What the original package says, slide by slide.
pub struct SourceTexts {
    pub slides: Vec<SourceSlide>,
    /// Flattened visible paragraphs per slide (the pre-#3268 contract).
    pub paragraphs: Vec<Vec<String>>,
    /// Slide part names in presentation order.
    pub parts: Vec<String>,
}

impl SourceTexts {
    pub fn of(parsed: &OoxmlPresentation) -> Self {
        Self {
            slides: parsed
                .slides
                .iter()
                .map(|slide| SourceSlide {
                    part: slide.part_name.clone(),
                    source_id: slide.source_id.clone(),
                    texts: slide.texts.clone(),
                    shapes: slide.shapes.clone(),
                    tables: slide.tables.clone(),
                    pictures: slide.pictures,
                    picture_frames: slide.picture_frames.clone(),
                    picture_rotations: slide.picture_rotations.clone(),
                    charts: slide.charts,
                    chart_rotations: slide.chart_rotations.clone(),
                    graphic_frames: slide.graphic_frames,
                    timing: slide.timing.clone(),
                    notes: slide.notes.clone(),
                })
                .collect(),
            paragraphs: parsed
                .slides
                .iter()
                .map(|slide| slide.texts.clone())
                .collect(),
            parts: parsed
                .slides
                .iter()
                .map(|slide| slide.part_name.clone())
                .collect(),
        }
    }
}

