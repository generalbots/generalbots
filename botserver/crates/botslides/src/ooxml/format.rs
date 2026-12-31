//! Run and paragraph text formatting for the preserving save (#3268).
//!
//! The canvas model carries a minimal set of formatting — bold, italic, size,
//! colour, latin typeface and paragraph alignment. Import mirrors what the
//! package already holds into those fields, so an untouched deck compares equal
//! on both sides. A save then rewrites only the `a:rPr`/`a:pPr` elements whose
//! value changed: the run text, the shape geometry and every property the model
//! does not carry stay exactly as the author saved them.
//!
//! A value the shape holds differently across its runs (or paragraphs) is not
//! writable as one element-level value; the caller refuses it with a typed
//! warning instead of flattening the author's variation.

use super::plan::TextFormat;
use super::scan::{attribute_text, find_open, find_open_tag};

/// The `<a:rPr>` of one run, as the canvas model sees it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunFormat {
    /// Byte range of the whole `<a:rPr …>…</a:rPr>` element.
    pub element: Option<(usize, usize)>,
    /// Position right after `<a:r …>`: where a missing `<a:rPr>` is inserted.
    pub insert_at: usize,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub size_px: Option<f64>,
    pub color: Option<String>,
    pub font: Option<String>,
}

/// One paragraph's formatting: its run formats and the alignment of `a:pPr`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParagraphFormat {
    /// Byte range of the whole `<a:pPr …>…</a:pPr>` element, when present.
    pub ppr: Option<(usize, usize)>,
    /// Position right after `<a:p …>`: where a missing `<a:pPr>` is inserted.
    pub insert_at: usize,
    pub align: Option<String>,
    /// Bullet glyph or `auto` for a numbered list, from the `a:pPr` children.
    pub bullet: Option<String>,
    /// `a:pPr/@rtl` flag.
    pub rtl: Option<bool>,
    pub runs: Vec<RunFormat>,
}

/// The opening tag of the shape's `<a:bodyPr>` and its authored `rtlCol`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyPrFormat {
    /// Byte range of the `<a:bodyPr …>` opening tag.
    pub open: (usize, usize),
    pub rtl_col: Option<bool>,
}

/// Everything a formatting patch may rewrite on one shape.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeFormat {
    pub paragraphs: Vec<ParagraphFormat>,
    pub body_pr: Option<BodyPrFormat>,
}

impl ShapeFormat {
    /// The formatting import copies into the model: the first run's properties
    /// and the first paragraph's alignment. The planner compares every run
    /// against this baseline, so a deck the importer just read compares equal.
    pub fn baseline(&self) -> TextFormat {
        let first_run = self
            .paragraphs
            .iter()
            .flat_map(|paragraph| paragraph.runs.iter())
            .next();
        TextFormat {
            bold: first_run.and_then(|run| run.bold),
            italic: first_run.and_then(|run| run.italic),
            size_px: first_run.and_then(|run| run.size_px),
            color: first_run.and_then(|run| run.color.clone()),
            font: first_run.and_then(|run| run.font.clone()),
            align: self.paragraphs.first().and_then(|paragraph| paragraph.align.clone()),
            bullet: self
                .paragraphs
                .iter()
                .find_map(|paragraph| paragraph.bullet.clone().filter(|value| !value.is_empty())),
            rtl: if self.paragraphs.iter().any(|paragraph| paragraph.rtl == Some(true)) {
                Some(true)
            } else {
                None
            },
        }
    }
}

/// What one shape's formatting needs, or why it cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FormatDiff {
    /// The model asks for a value the package does not hold.
    pub changed: bool,
    /// The first field this shape holds differently across its runs or
    /// paragraphs, so one element-level value cannot be written.
    pub problem: Option<&'static str>,
}

/// One byte splice that writes a formatting change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// Reads the formatting of every paragraph inside `from..to` (one shape block
/// or a whole slide part). Byte ranges are absolute in `xml`.
pub fn scan_format(xml: &str, from: usize, to: usize) -> ShapeFormat {
    let mut paragraphs = Vec::new();
    let mut cursor = from;
    while let Some(start) = find_open(xml, cursor, "<a:p") {
        if start >= to {
            break;
        }
        let Some(tag_end) = xml.get(start..to).and_then(|rest| rest.find('>')) else {
            break;
        };
        let tag_end = start.saturating_add(tag_end);
        if xml.get(start..=tag_end).is_some_and(|tag| tag.ends_with("/>")) {
            // `<a:p/>`: an empty paragraph with no properties and no runs.
            paragraphs.push(ParagraphFormat {
                insert_at: tag_end.saturating_add(1),
                ..ParagraphFormat::default()
            });
            cursor = tag_end.saturating_add(1);
            continue;
        }
        let Some(close) = xml.get(tag_end..).and_then(|rest| rest.find("</a:p>")) else {
            break;
        };
        let end = tag_end.saturating_add(close).saturating_add("</a:p>".len());
        paragraphs.push(scan_paragraph(xml, start, end));
        cursor = end;
    }
    ShapeFormat {
        paragraphs,
        body_pr: scan_body_pr(xml, from, to),
    }
}

fn scan_body_pr(xml: &str, from: usize, to: usize) -> Option<BodyPrFormat> {
    let start = find_open_tag(xml, from, "<a:bodyPr")?;
    if start >= to {
        return None;
    }
    let tag_end = xml.get(start..to)?.find('>')?.saturating_add(start);
    let open = xml.get(start..=tag_end)?;
    Some(BodyPrFormat {
        open: (start, tag_end.saturating_add(1)),
        rtl_col: attribute_text(open, "rtlCol").and_then(|value| flag(&value)),
    })
}

fn scan_bullet(ppr: &str) -> Option<String> {
    if let Some(start) = find_open_tag(ppr, 0, "<a:buChar") {
        let tag = element_open_tag(ppr.get(start..)?).unwrap_or("");
        return Some(
            attribute_text(tag, "char")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "•".to_string()),
        );
    }
    if find_open_tag(ppr, 0, "<a:buAutoNum").is_some() {
        return Some("auto".to_string());
    }
    None
}

fn scan_paragraph(xml: &str, start: usize, end: usize) -> ParagraphFormat {
    let body = xml.get(start..end).unwrap_or("");
    let insert_at = body
        .find('>')
        .map(|offset| start.saturating_add(offset).saturating_add(1))
        .unwrap_or(start);
    let ppr = element_range(xml, start, end, "<a:pPr", "</a:pPr>");
    let ppr_xml = ppr.and_then(|(ppr_start, ppr_end)| xml.get(ppr_start..ppr_end));
    let align = ppr_xml
        .and_then(element_open_tag)
        .and_then(|tag| attribute_text(tag, "algn"))
        .and_then(|value| align_from_ooxml(&value));
    let rtl = ppr_xml
        .and_then(element_open_tag)
        .and_then(|tag| attribute_text(tag, "rtl"))
        .and_then(|value| flag(&value));
    let bullet = ppr_xml.and_then(scan_bullet);

    let mut runs = Vec::new();
    let body_end = end.saturating_sub("</a:p>".len());
    let mut cursor = insert_at;
    while let Some(run_start) = find_open(xml, cursor, "<a:r") {
        if run_start >= body_end {
            break;
        }
        let Some(tag_end) = xml.get(run_start..body_end).and_then(|rest| rest.find('>')) else {
            break;
        };
        let tag_end = run_start.saturating_add(tag_end);
        if xml.get(run_start..=tag_end).is_some_and(|tag| tag.ends_with("/>")) {
            cursor = tag_end.saturating_add(1);
            continue;
        }
        let Some(close) = xml.get(tag_end..).and_then(|rest| rest.find("</a:r>")) else {
            break;
        };
        let run_end = tag_end.saturating_add(close).saturating_add("</a:r>".len());
        runs.push(scan_run(xml, run_start, run_end));
        cursor = run_end;
    }

    ParagraphFormat {
        ppr,
        insert_at,
        align,
        bullet,
        rtl,
        runs,
    }
}

fn scan_run(xml: &str, start: usize, end: usize) -> RunFormat {
    let body = xml.get(start..end).unwrap_or("");
    let insert_at = body
        .find('>')
        .map(|offset| start.saturating_add(offset).saturating_add(1))
        .unwrap_or(start);
    let Some(element) = element_range(xml, start, end, "<a:rPr", "</a:rPr>") else {
        return RunFormat {
            element: None,
            insert_at,
            ..RunFormat::default()
        };
    };
    let Some(element_xml) = xml.get(element.0..element.1) else {
        return RunFormat {
            element: None,
            insert_at,
            ..RunFormat::default()
        };
    };
    let open = element_open_tag(element_xml).unwrap_or(element_xml);
    RunFormat {
        element: Some(element),
        insert_at,
        bold: attribute_text(open, "b").and_then(|value| flag(&value)),
        italic: attribute_text(open, "i").and_then(|value| flag(&value)),
        size_px: attribute_text(open, "sz")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .map(|value| value / 75.0)
            .filter(|value| value.is_finite() && *value > 0.0),
        color: element_value(element_xml, "<a:srgbClr", "val")
            .and_then(|value| normalize_color(&value)),
        font: element_value(element_xml, "<a:latin", "typeface"),
    }
}

/// Compares what the shape holds with what the canvas asks for.
pub fn diff(format: &ShapeFormat, desired: &TextFormat) -> FormatDiff {
    let baseline = format.baseline();
    let changed = changed_fields(&baseline, desired);
    if !changed.any() {
        return FormatDiff::default();
    }
    if changed.any_run() && !format.paragraphs.iter().any(|paragraph| !paragraph.runs.is_empty()) {
        return FormatDiff {
            changed: true,
            problem: Some("run"),
        };
    }
    if (changed.align || changed.rtl || changed.bullet) && format.paragraphs.is_empty() {
        return FormatDiff {
            changed: true,
            problem: Some(if changed.align {
                "align"
            } else if changed.rtl {
                "rtl"
            } else {
                "bullet"
            }),
        };
    }
    if changed.align {
        for paragraph in &format.paragraphs {
            if paragraph.align != baseline.align {
                return FormatDiff {
                    changed: true,
                    problem: Some("align"),
                };
            }
        }
    }
    for paragraph in &format.paragraphs {
        for run in &paragraph.runs {
            if let Some(problem) = run_problem(run, &baseline, changed) {
                return FormatDiff {
                    changed: true,
                    problem: Some(problem),
                };
            }
        }
    }
    FormatDiff {
        changed: true,
        problem: None,
    }
}

/// Which fields the model changed; the planner compares every run against the
/// baseline before writing any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Changed {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) size: bool,
    pub(crate) color: bool,
    pub(crate) font: bool,
    pub(crate) align: bool,
    pub(crate) bullet: bool,
    pub(crate) rtl: bool,
}

impl Changed {
    pub(crate) fn any(self) -> bool {
        self.bold
            || self.italic
            || self.size
            || self.color
            || self.font
            || self.align
            || self.bullet
            || self.rtl
    }

    pub(crate) fn any_run(self) -> bool {
        self.bold || self.italic || self.size || self.color || self.font
    }
}

pub(crate) fn changed_fields(baseline: &TextFormat, desired: &TextFormat) -> Changed {
    Changed {
        bold: baseline.bold != desired.bold,
        italic: baseline.italic != desired.italic,
        size: size_differs(baseline.size_px, desired.size_px),
        color: color_differs(baseline.color.as_deref(), desired.color.as_deref()),
        font: baseline.font != desired.font,
        align: baseline.align != desired.align,
        bullet: baseline.bullet != desired.bullet,
        rtl: baseline.rtl != desired.rtl,
    }
}

fn run_problem(run: &RunFormat, baseline: &TextFormat, changed: Changed) -> Option<&'static str> {
    if changed.bold && run.bold != baseline.bold {
        return Some("bold");
    }
    if changed.italic && run.italic != baseline.italic {
        return Some("italic");
    }
    if changed.size && size_differs(run.size_px, baseline.size_px) {
        return Some("size");
    }
    if changed.color && run.color != baseline.color {
        return Some("color");
    }
    if changed.font && run.font != baseline.font {
        return Some("font");
    }
    None
}

fn size_differs(left: Option<f64>, right: Option<f64>) -> bool {
    match (left, right) {
        (None, None) => false,
        (Some(left), Some(right)) => (left - right).abs() > 0.01,
        _ => true,
    }
}

/// The legal ink colours the HTML renderer synthesizes on every slide element.
/// A source shape with no explicit run colour inherits the theme; the canvas
/// fills that absence with one of these defaults. Keeping it out of the
/// formatting diff prevents an unchanged text edit from writing a colour (or
/// refusing a mixed-run shape) while real colour edits still compare normally.
fn is_renderer_default_color(value: &str) -> bool {
    value.eq_ignore_ascii_case("0f172a") || value.eq_ignore_ascii_case("f8fafc")
}

fn color_differs(baseline: Option<&str>, desired: Option<&str>) -> bool {
    if baseline.is_none() && desired.is_some_and(is_renderer_default_color) {
        return false;
    }
    baseline != desired
}

fn flag(value: &str) -> Option<bool> {
    match value.trim() {
        "1" | "true" | "on" => Some(true),
        "0" | "false" | "off" => Some(false),
        _ => None,
    }
}

/// Normalises a colour to lower-case `rrggbb`. Besides OOXML hex values this
/// accepts the CSS `rgb()`/`rgba()` forms the browser stores on captured inline
/// styles (#4186); anything else is no opinion.
pub fn normalize_color(value: &str) -> Option<String> {
    let text = value.trim();
    let hex = text.trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|character| character.is_ascii_hexdigit()) {
        return Some(hex.to_ascii_lowercase());
    }
    if hex.len() == 3 && hex.chars().all(|character| character.is_ascii_hexdigit()) {
        return Some(
            hex.chars()
                .flat_map(|character| [character, character])
                .collect::<String>()
                .to_ascii_lowercase(),
        );
    }
    let lower = text.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let normalized = inner.replace(',', " ").replace('/', " ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.len() != 3 && tokens.len() != 4 {
        return None;
    }
    if let Some(alpha) = tokens.get(3) {
        let alpha = if let Some(percent) = alpha.strip_suffix('%') {
            percent.parse::<f64>().ok().map(|value| value / 100.0)
        } else {
            alpha.parse::<f64>().ok()
        }?;
        if !alpha.is_finite() || alpha <= 0.0 {
            return None;
        }
    }
    let mut channels = [0u8; 3];
    for (index, token) in tokens.iter().take(3).enumerate() {
        let channel = if let Some(percent) = token.strip_suffix('%') {
            let value = percent.parse::<f64>().ok()?;
            if !value.is_finite() {
                return None;
            }
            (value.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8
        } else {
            let value = token.parse::<f64>().ok()?;
            if !value.is_finite() {
                return None;
            }
            value.clamp(0.0, 255.0).round() as u8
        };
        channels[index] = channel;
    }
    Some(format!(
        "{:02x}{:02x}{:02x}",
        channels[0], channels[1], channels[2]
    ))
}

/// Maps a canvas alignment (`left`, `center`, …) to `a:pPr/@algn`.
pub fn ooxml_align(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "start" => Some("l"),
        "center" | "centre" | "middle" => Some("ctr"),
        "right" | "end" => Some("r"),
        "justify" | "just" => Some("just"),
        _ => None,
    }
}

fn align_from_ooxml(value: &str) -> Option<String> {
    match value.trim() {
        "l" => Some("left".to_string()),
        "ctr" => Some("center".to_string()),
        "r" => Some("right".to_string()),
        "just" | "dist" => Some("justify".to_string()),
        _ => None,
    }
}

/// Maps a canvas alignment string onto the vocabulary [`TextFormat`] holds.
pub fn normalize_align(value: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "start" | "l" => Some("left".to_string()),
        "center" | "centre" | "middle" | "ctr" => Some("center".to_string()),
        "right" | "end" | "r" => Some("right".to_string()),
        "justify" | "just" | "dist" => Some("justify".to_string()),
        _ => None,
    }
}

/// The opening tag of an element fragment.
pub(crate) fn element_open_tag(element: &str) -> Option<&str> {
    let end = element.find('>')?;
    element.get(..=end)
}

/// Byte range of the element that opens with `open` and closes with `close`
/// inside `from..to`.
fn element_range(xml: &str, from: usize, to: usize, open: &str, close: &str) -> Option<(usize, usize)> {
    let start = find_open(xml, from, open)?;
    if start >= to {
        return None;
    }
    let tag_end = xml.get(start..to)?.find('>')?;
    let tag_end = start.saturating_add(tag_end);
    if xml.get(start..=tag_end).is_some_and(|tag| tag.ends_with("/>")) {
        return Some((start, tag_end.saturating_add(1)));
    }
    let close_at = xml.get(tag_end..)?.find(close)?;
    let end = tag_end.saturating_add(close_at).saturating_add(close.len());
    if end > to {
        return None;
    }
    Some((start, end))
}

pub(crate) fn block_ranges(xml: &str, open: &str, close: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(xml, cursor, open) {
        let Some(tag_end) = xml.get(start..).and_then(|rest| rest.find('>')) else {
            break;
        };
        let tag_end = start.saturating_add(tag_end);
        if xml.get(start..=tag_end).is_some_and(|tag| tag.ends_with("/>")) {
            ranges.push((start, tag_end.saturating_add(1)));
            cursor = tag_end.saturating_add(1);
            continue;
        }
        let Some(close_at) = xml.get(tag_end..).and_then(|rest| rest.find(close)) else {
            break;
        };
        let end = tag_end
            .saturating_add(close_at)
            .saturating_add(close.len());
        ranges.push((start, end));
        cursor = end;
    }
    ranges
}

/// The attribute of the first element opening with `open` that is not inside
/// one of `skip` (a line colour is not the text colour).
fn element_value(xml: &str, open: &str, attribute: &str) -> Option<String> {
    let skip = block_ranges(xml, "<a:ln", "</a:ln>");
    let mut cursor = 0;
    while let Some(start) = find_open(xml, cursor, open) {
        if skip.iter().any(|(from, to)| start >= *from && start < *to) {
            cursor = start.saturating_add(open.len());
            continue;
        }
        let rest = xml.get(start..)?;
        let tag = element_open_tag(rest)?;
        return attribute_text(tag, attribute);
    }
    None
}
