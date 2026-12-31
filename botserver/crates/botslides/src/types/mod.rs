use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

mod diagram;
mod metadata;
mod patch_report;
mod requests;
mod save_report;
mod rich_text;
mod text_run;
pub use diagram::*;
pub use metadata::PresentationMetadata;
pub use patch_report::*;
pub use requests::*;
pub use save_report::*;
pub use rich_text::{sync_paragraphs_from_text, TextParagraph, TextRun};
pub use text_run::TextRunSelection;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollaborationCursor {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub slide_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    pub last_activity: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollaborationSelection {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub slide_index: usize,
    pub element_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionConfig {
    pub transition_type: String,
    pub duration: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub easing: Option<String>,
    #[serde(default)]
    pub advance_on_click: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advance_after_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<TransitionSound>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionSound {
    pub src: String,
    pub name: String,
    #[serde(default)]
    pub loop_until_next: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaElement {
    pub id: String,
    pub media_type: String,
    pub src: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captions: Option<CaptionTrack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(default)]
    pub autoplay: bool,
    #[serde(default)]
    pub loop_playback: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub controls: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

mod captions;
pub use captions::CaptionTrack;
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PresenterViewSettings {
    pub show_notes: bool,
    pub show_next_slide: bool,
    pub show_timer: bool,
    pub show_clock: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_font_size: Option<f64>,
    #[serde(default)]
    pub zoom_level: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenterSession {
    pub id: String,
    pub presentation_id: String,
    pub current_slide: usize,
    pub started_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_time: Option<u64>,
    pub is_paused: bool,
    pub settings: PresenterViewSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideMessage {
    pub msg_type: String,
    /// Filled by the server from the WS route — the browser client sends
    /// `doc_id` instead, so this must tolerate a missing value.
    #[serde(default)]
    pub presentation_id: String,
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    /// Optional string payload for server-emitted control frames such as
    /// `resync`, shared with the Docs/Sheets wire shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// The browser sends `Date.now()` (epoch millis); the server stamps the
    /// authoritative time anyway, so accept millis and default when absent.
    #[serde(default = "chrono::Utc::now", with = "chrono::serde::ts_milliseconds")]
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collaborator {
    pub id: String,
    pub name: String,
    pub color: String,
    pub current_slide: Option<usize>,
    pub connected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SlideSize {
    pub width: f64,
    pub height: f64,
}

impl SlideSize {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// A named section of a presentation (#4851). `start` is the 0-based slide
/// index where the section begins; `start_key` is the stable slide identity
/// (persistent PPTX id + part on import) so the boundary follows the slide
/// when the deck is reordered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationSection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub start: usize,
    #[serde(default, alias = "startKey", skip_serializing_if = "Option::is_none")]
    pub start_key: Option<String>,
    /// #4851 — ordered stable slide IDs belonging to this section. Empty on
    /// legacy decks whose boundaries are expressed only by `start`/`start_key`.
    #[serde(
        default,
        alias = "slideIds",
        alias = "slides",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub slide_ids: Vec<String>,
}

impl PresentationSection {
    /// Resolve the section start against the current slide order. A known
    /// `start_key` wins over the stored index so a reorder keeps the boundary
    /// on the same slide; an unresolvable key falls back to the stored index.
    pub fn resolved_start(&self, slide_keys: &[String]) -> usize {
        if let Some(key) = self.start_key.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
            if let Some(index) = slide_keys.iter().position(|candidate| candidate == key) {
                return index;
            }
        }
        if let Some(first) = self.slide_ids.first() {
            if let Some(index) = slide_keys.iter().position(|candidate| candidate == first) {
                return index;
            }
        }
        self.start
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Presentation {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    pub slides: Vec<Slide>,
    pub theme: PresentationTheme,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// #4192 — the authored PowerPoint page (`p:sldSz`) in editor pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide_size: Option<SlideSize>,
    /// Drive object the deck was imported from, when the opener supplied its
    /// identity. Saving the deck writes the exported .pptx back to this object
    /// so the Office file stays the single source of truth (#1710).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_bucket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// #3718 — source classification for thumbnails/exports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classification: Option<serde_json::Value>,
    /// #4851 — ordered named sections persisted with the deck. Absent on
    /// legacy decks, which stay readable with no named sections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<PresentationSection>,
}

impl Presentation {
    /// Named sections authored in a PowerPoint package (`p14:sectionLst`),
    /// resolved to presentation order and stable slide keys (#4851).
    pub fn sections_from_pptx(bytes: &[u8]) -> Result<Vec<PresentationSection>, String> {
        crate::pptx::order::slide_sections(bytes)
    }
}

/// One imported top-level `p:grpSp` preserved in the editable slide model
/// (#4847). Child elements stay individually addressable; the group carries
/// the persisted shape id and the authored group frame so the Objects panel
/// and canvas can select/drag the group as one object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideGroup {
    /// Stable model id (the persisted shape id as a decimal string).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub shape_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default, alias = "parentId")]
    pub parent_id: Option<String>,
    /// Direct child element ids (and connector ids) owned by this group.
    #[serde(default)]
    pub children: Vec<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default, alias = "flipH")]
    pub flip_h: bool,
    #[serde(default, alias = "flipV")]
    pub flip_v: bool,
    #[serde(default)]
    pub nested: bool,
    #[serde(default)]
    pub top_level: bool,
    #[serde(default)]
    pub off_emu: [i64; 2],
    #[serde(default)]
    pub ext_emu: [i64; 2],
    #[serde(default)]
    pub ch_off_emu: [i64; 2],
    #[serde(default)]
    pub ch_ext_emu: [i64; 2],
    #[serde(default)]
    pub z_index: i32,
}

/// One imported `p:cxnSp` connector link preserved in the editable model
/// (#4847). Endpoints reference the editable child element ids while
/// `from_shape_id`/`to_shape_id` keep the persisted source identity.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideConnector {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub shape_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub from_id: Option<String>,
    #[serde(default)]
    pub to_id: Option<String>,
    #[serde(default)]
    pub from_shape_id: Option<u32>,
    #[serde(default)]
    pub to_shape_id: Option<u32>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub z_index: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Slide {
    pub id: String,
    pub layout: String,
    pub elements: Vec<SlideElement>,
    pub background: SlideBackground,
    /// PowerPoint hidden slide (`p:sld/@show="0"`). Omitted from JSON when
    /// false so existing decks keep their wire shape; true round-trips.
    #[serde(default, skip_serializing_if = "hidden_is_false")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<SlideTransition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition_config: Option<TransitionConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<Vec<MediaElement>>,
    /// #4850 — deck-owned process diagrams authored in Slides. Absent on
    /// legacy decks and serialized only when present.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagrams: Vec<ProcessDiagram>,
    /// #4847 — imported `p:grpSp` groups preserved as editable objects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<SlideGroup>,
    /// #4847 — imported `p:cxnSp` connectors preserved as editable links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<SlideConnector>,
}

fn hidden_is_false(hidden: &bool) -> bool {
    !*hidden
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideElement {
    pub id: String,
    pub element_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub rotation: f64,
    pub content: ElementContent,
    pub style: ElementStyle,
    #[serde(default)]
    pub animations: Vec<Animation>,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub locked: bool,
}

/// Crop fractions of a source picture, in reading order. Every edge is a
/// fraction (`0.0..=1.0`) of the original image removed before stretching the
/// remainder to the authored frame (#4193). Imported from OOXML `a:srcRect`
/// where `100_000` units equal the full source extent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct ImageCrop {
    #[serde(default)]
    pub left: f64,
    #[serde(default)]
    pub top: f64,
    #[serde(default)]
    pub right: f64,
    #[serde(default)]
    pub bottom: f64,
}

impl ImageCrop {
    /// True when all edges are finite, in range, and at least one pixel row
    /// and column remains visible.
    pub fn is_visible(&self) -> bool {
        let edges = [self.left, self.top, self.right, self.bottom];
        edges
            .iter()
            .all(|edge| edge.is_finite() && *edge >= 0.0 && *edge <= 1.0)
            && self.left + self.right < 1.0
            && self.top + self.bottom < 1.0
    }

    /// A crop that leaves the full source image untouched.
    pub fn is_identity(&self) -> bool {
        self.left == 0.0 && self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0
    }

    /// Visible horizontal fraction of the source image, clamped away from
    /// zero so a hostile crop can never divide by zero.
    pub fn visible_width(&self) -> f64 {
        (1.0 - self.left - self.right).clamp(0.01, 1.0)
    }

    /// Visible vertical fraction of the source image, clamped away from zero.
    pub fn visible_height(&self) -> f64 {
        (1.0 - self.top - self.bottom).clamp(0.01, 1.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ElementContent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<ImageCrop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_data: Option<ChartData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_data: Option<TableData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_run: Option<TextRunSelection>,
    /// Authored paragraphs/runs with mixed formatting (#4187).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<TextParagraph>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ElementStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<ShadowStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_radius: Option<f64>,
    /// RTL base direction for text elements/paragraphs (#4187).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtl: Option<bool>,
    /// Default list bullet glyph (`•`) or `auto` for numbered lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<String>,
    /// Auto-fit font scale from `a:normAutofit/@fontScale` (1.0 = 100%).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowStyle {
    pub color: String,
    pub blur: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SlideBackground {
    #[serde(default = "default_bg_type")]
    pub bg_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<GradientStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_fit: Option<String>,
    /// PowerPoint layout/master artwork composed behind editable slide items.
    /// Kept with the background so slide editing APIs never treat source master
    /// content as an ordinary editable/exported slide element.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inherited_elements: Vec<crate::pptx::InheritedElement>,
}

fn default_bg_type() -> String {
    "solid".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientStyle {
    pub gradient_type: String,
    pub angle: f64,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientStop {
    pub color: String,
    pub position: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideTransition {
    pub transition_type: String,
    pub duration: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Animation {
    pub animation_type: String,
    pub trigger: String,
    pub duration: f64,
    pub delay: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresentationTheme {
    pub name: String,
    pub colors: ThemeColors,
    pub fonts: ThemeFonts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeColors {
    pub primary: String,
    pub secondary: String,
    pub accent: String,
    pub background: String,
    pub text: String,
    pub text_light: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeFonts {
    pub heading: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartData {
    pub chart_type: String,
    pub labels: Vec<String>,
    pub datasets: Vec<ChartDataset>,
    /// Set when a chart family/combination cannot be rendered faithfully
    /// (#4188). The cached values still render, but the boundary is shown to
    /// the user and the object stays read-only instead of silently collapsing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary: Option<String>,
}

/// Default series colour for a chart dataset that arrives without one. The
/// chart builder overwrites it from the deck theme; the value is the documented
/// identity accent (`identity/tokens.css`), never a vendor palette (#3169).
fn default_chart_color() -> String {
    crate::identity::DEFAULT_ACCENT.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartDataset {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub data: Vec<f64>,
    #[serde(default = "default_chart_color")]
    pub color: String,
    /// Per-series chart family for combination charts (#4188), e.g. `line`
    /// for the line series of a bar+line combo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_type: Option<String>,
    /// Per-series axis assignment (`primary` or `secondary`), #4188.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableData {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Vec<TableCell>>,
    pub col_widths: Vec<f64>,
    pub row_heights: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TableCell {
    pub content: String,
    #[serde(default)]
    pub colspan: usize,
    #[serde(default)]
    pub rowspan: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<ElementStyle>,
}
