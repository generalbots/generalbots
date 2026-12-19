//! Layout model shared by the pagination pipeline and the PDF serialiser.
//!
//! Keeping the geometry and the page/line structures in one place lets the
//! layout stage ([`super::flow`]) and the writer ([`super::writer`]) share the
//! exact same numbers, and lets tables and images be laid out next to prose.

/// A4 in PDF points (210 × 297 mm).
pub const PAGE_WIDTH: f32 = 595.3;
pub const PAGE_HEIGHT: f32 = 841.9;
pub const MARGIN: f32 = 56.7;
pub const BODY_SIZE: f32 = 11.0;
pub const BODY_LEADING: f32 = 15.0;
pub const LIST_INDENT: f32 = 18.0;

/// PDF structure tag carried by a line or image.
///
/// The tag is serialised as a marked-content operator (`/P <</MCID 0>> BDC`)
/// and referenced from the structure tree, which is what makes the export a
/// tagged PDF instead of an untagged text dump.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag {
    P,
    H(u8),
    Li,
    BlockQuote,
    Code,
    Th,
    Td,
    Figure,
}

impl Tag {
    /// Standard structure type name (`H1`, `P`, `TH`, …).
    pub fn name(&self) -> String {
        match self {
            Tag::P => "P".to_string(),
            Tag::H(level) => format!("H{}", (*level).clamp(1, 6)),
            Tag::Li => "LI".to_string(),
            Tag::BlockQuote => "BlockQuote".to_string(),
            Tag::Code => "Code".to_string(),
            Tag::Th => "TH".to_string(),
            Tag::Td => "TD".to_string(),
            Tag::Figure => "Figure".to_string(),
        }
    }
}

/// A stretch of text sharing one emphasis combination.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

/// One positioned text line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub segments: Vec<Segment>,
    /// Rendered width in points, used to size an internal link annotation.
    pub width: f32,
    /// Internal PDF destination (`#anchor` without the `#`) this line links to.
    pub link: Option<String>,
    /// Structure tag of the block this line belongs to.
    pub tag: Option<Tag>,
    /// Block ordinal, used to group lines into a single structure element.
    pub block: usize,
}

impl Line {
    /// Plain text of the line, independent of emphasis.
    pub fn text(&self) -> String {
        self.segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect()
    }
}

/// A raster image placed on a page.
///
/// The writer embeds JPEG payloads as a `DCTDecode` XObject; anything else is
/// drawn as a framed placeholder carrying the alternative text. That is the
/// documented best effort: no PNG/zlib decoder is linked into the exporter.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedImage {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub alt: String,
    pub jpeg: Option<Vec<u8>>,
    pub block: usize,
}

/// A page frame: A4 portrait by default, landscape or Letter when requested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeometry {
    pub width: f32,
    pub height: f32,
    pub margin: f32,
}

impl Default for PageGeometry {
    fn default() -> Self {
        Self {
            width: PAGE_WIDTH,
            height: PAGE_HEIGHT,
            margin: MARGIN,
        }
    }
}

impl PageGeometry {
    pub fn a4_portrait() -> Self {
        Self::default()
    }

    pub fn a4_landscape() -> Self {
        Self {
            width: PAGE_HEIGHT,
            height: PAGE_WIDTH,
            margin: MARGIN,
        }
    }

    pub fn letter_portrait() -> Self {
        Self {
            width: 612.0,
            height: 792.0,
            margin: MARGIN,
        }
    }

    pub fn letter_landscape() -> Self {
        Self {
            width: 792.0,
            height: 612.0,
            margin: MARGIN,
        }
    }
}

/// A drawn border/rule rectangle on a page (table cell borders at page breaks).
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub stroke: f32,
}

/// A laid-out page: positioned text, images, anchors and chrome.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub lines: Vec<Line>,
    pub images: Vec<PlacedImage>,
    /// Table cell border rectangles painted behind the text.
    pub rules: Vec<Rule>,
    /// Heading destinations placed on this page: `(anchor, baseline y)`.
    pub anchors: Vec<(String, f32)>,
    /// Resolved repeating header/footer text for this page.
    pub header: String,
    pub footer: String,
    pub page_no: usize,
    pub page_count: usize,
    /// Page dimensions in PDF points.
    pub width: f32,
    pub height: f32,
    pub margin: f32,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            images: Vec::new(),
            rules: Vec::new(),
            anchors: Vec::new(),
            header: String::new(),
            footer: String::new(),
            page_no: 0,
            page_count: 0,
            width: PAGE_WIDTH,
            height: PAGE_HEIGHT,
            margin: MARGIN,
        }
    }
}

impl Page {
    pub fn with_geometry(width: f32, height: f32, margin: f32) -> Self {
        Self {
            width,
            height,
            margin,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
            && self.images.is_empty()
            && self.rules.is_empty()
            && self.header.trim().is_empty()
            && self.footer.trim().is_empty()
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(Line::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A4 header/footer frame with `{{page}}`/`{{pages}}` tokens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageFrame {
    pub header: Option<String>,
    pub footer: Option<String>,
}

/// Document metadata written to the PDF information dictionary and catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfMetadata {
    pub title: String,
    /// RFC 3066 language tag (`/Lang`), defaults to Brazilian Portuguese.
    pub language: String,
}

impl Default for PdfMetadata {
    fn default() -> Self {
        Self {
            title: String::new(),
            language: "pt-BR".to_string(),
        }
    }
}
