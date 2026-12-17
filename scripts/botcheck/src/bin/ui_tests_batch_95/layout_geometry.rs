#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub paper: String,
    pub orientation: String,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub gutter: f64,
    pub mirror_margins: bool,
    pub columns: i64,
    pub column_gap: f64,
    pub header_height: f64,
    pub footer_height: f64,
}

pub fn default_setup() -> Setup {
    Setup {
        paper: "a4".to_string(),
        orientation: "portrait".to_string(),
        margin_top: 96.0,
        margin_bottom: 96.0,
        margin_left: 96.0,
        margin_right: 96.0,
        gutter: 0.0,
        mirror_margins: false,
        columns: 1,
        column_gap: 32.0,
        header_height: 32.0,
        footer_height: 40.0,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometryOverrides {
    pub paper: Option<String>,
    pub orientation: Option<String>,
    pub columns: Option<i64>,
    pub column_gap: Option<f64>,
    pub gutter: Option<f64>,
    pub margin_left: Option<f64>,
    pub margin_right: Option<f64>,
    pub mirror_margins: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Col {
    pub index: usize,
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub paper: String,
    pub orientation: String,
    pub width: f64,
    pub height: f64,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub gutter: f64,
    pub mirror_margins: bool,
    pub columns: i64,
    pub column_gap: f64,
    pub column_width: f64,
    pub content_width: f64,
    pub header_height: f64,
    pub footer_height: f64,
    pub body_top: f64,
    pub body_bottom: f64,
    pub body_height: f64,
    pub cols: Vec<Col>,
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

pub fn resolve_geometry(
    setup: Option<&Setup>,
    overrides: Option<&GeometryOverrides>,
    page_number: Option<f64>,
) -> Geometry {
    let base = match setup {
        Some(value) => value.clone(),
        None => default_setup(),
    };
    let mut paper_name = base.paper;
    let mut orientation = base.orientation;
    let mut columns_raw = base.columns as f64;
    let mut gap = base.column_gap;
    let mut gutter = base.gutter;
    let mut margin_left = base.margin_left;
    let mut margin_right = base.margin_right;
    let mut mirror = base.mirror_margins;
    if let Some(ov) = overrides {
        if let Some(value) = &ov.paper { paper_name = value.clone(); }
        if let Some(value) = &ov.orientation { orientation = value.clone(); }
        if let Some(value) = ov.columns { columns_raw = value as f64; }
        if let Some(value) = ov.column_gap { gap = value; }
        if let Some(value) = ov.gutter { gutter = value; }
        if let Some(value) = ov.margin_left { margin_left = value; }
        if let Some(value) = ov.margin_right { margin_right = value; }
        if let Some(value) = ov.mirror_margins { mirror = value; }
    }
    let (paper_w, paper_h) = if paper_name == "letter" {
        (816.0, 1056.0)
    } else {
        (794.0, 1123.0)
    };
    let mut width = paper_w;
    let mut height = paper_h;
    let is_landscape = orientation == "landscape";
    if is_landscape {
        width = paper_h;
        height = paper_w;
    }
    let gutter = finite_or(gutter, 0.0).max(0.0);
    let mut left = finite_or(margin_left, 96.0).max(0.0);
    let mut right = finite_or(margin_right, 96.0).max(0.0);
    let page = match page_number { Some(v) => v, None => 1.0 };
    if mirror && (page % 2.0 == 0.0) {
        std::mem::swap(&mut left, &mut right);
        right += gutter;
    } else {
        left += gutter;
    }
    let columns = columns_raw.round().clamp(1.0, 3.0) as i64;
    let gap = finite_or(gap, 0.0).max(0.0);
    let content_width = (width - left - right).max(0.0);
    let column_width = ((content_width - (columns as f64 - 1.0) * gap) / columns as f64).max(0.0);
    let header_height = finite_or(base.header_height, 0.0).max(0.0);
    let footer_height = finite_or(base.footer_height, 0.0).max(0.0);
    let body_top = finite_or(base.margin_top, 96.0).max(0.0) + header_height;
    let body_bottom = body_top.max(height - finite_or(base.margin_bottom, 96.0).max(0.0) - footer_height);
    let mut cols = Vec::new();
    for index in 0..columns as usize {
        cols.push(Col {
            index,
            top: body_top,
            bottom: body_bottom,
            left: left + index as f64 * (column_width + gap),
            width: column_width,
            height: body_bottom - body_top,
        });
    }
    Geometry {
        paper: if paper_name == "letter" { "letter".to_string() } else { "a4".to_string() },
        orientation: if is_landscape { "landscape".to_string() } else { "portrait".to_string() },
        width,
        height,
        margin_top: finite_or(base.margin_top, 96.0),
        margin_bottom: finite_or(base.margin_bottom, 96.0),
        margin_left: left,
        margin_right: right,
        gutter,
        mirror_margins: mirror,
        columns,
        column_gap: gap,
        column_width,
        content_width,
        header_height,
        footer_height,
        body_top,
        body_bottom,
        body_height: body_bottom - body_top,
        cols,
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Variants {
    pub first: Option<String>,
    pub even: Option<String>,
    pub odd: Option<String>,
}

impl Variants {
    pub fn get(&self, variant: &str) -> Option<&String> {
        match variant {
            "first" => self.first.as_ref(),
            "even" => self.even.as_ref(),
            "odd" => self.odd.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub id: String,
    pub name: String,
    pub start_line: i64,
    pub restart_numbering: bool,
    pub start_number: i64,
    pub first_page_different: bool,
    pub header: Variants,
    pub footer: Variants,
    pub watermark: Option<String>,
    pub geometry: GeometryOverrides,
}

pub fn section_basic(id: &str, start_line: i64) -> Section {
    Section {
        id: id.to_string(),
        name: String::new(),
        start_line,
        restart_numbering: false,
        start_number: 1,
        first_page_different: false,
        header: Variants::default(),
        footer: Variants::default(),
        watermark: None,
        geometry: GeometryOverrides::default(),
    }
}

pub fn default_sections() -> Vec<Section> {
    let section = Section {
        id: "section-1".to_string(),
        name: "Section 1".to_string(),
        start_line: 0,
        restart_numbering: false,
        start_number: 1,
        first_page_different: false,
        geometry: GeometryOverrides::default(),
        header: Variants {
            first: Some("{ $title } — { $date }".to_string()),
            even: Some("Internal — { $title }".to_string()),
            odd: Some("{ $title }".to_string()),
        },
        footer: Variants {
            first: Some("First edition".to_string()),
            even: Some("Page { $page } of { $total }".to_string()),
            odd: Some("Page { $page } of { $total }".to_string()),
        },
        watermark: Some("DRAFT".to_string()),
    };
    vec![section]
}

pub fn build_sections(input: Option<&[Section]>) -> Vec<Section> {
    let mut defaults = default_sections();
    let fallback = defaults.remove(0);
    let raw = match input {
        Some(list) if !list.is_empty() => list.to_vec(),
        _ => return vec![fallback],
    };
    let mut built: Vec<Section> = raw
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let header = if item.header == Variants::default() {
                fallback.header.clone()
            } else {
                item.header
            };
            let footer = if item.footer == Variants::default() {
                fallback.footer.clone()
            } else {
                item.footer
            };
            Section {
                id: if item.id.is_empty() {
                    format!("section-{}", index + 1)
                } else {
                    item.id
                },
                name: if item.name.is_empty() {
                    format!("Section {}", index + 1)
                } else {
                    item.name
                },
                start_line: item.start_line.max(0),
                restart_numbering: item.restart_numbering,
                start_number: item.start_number.max(1),
                first_page_different: item.first_page_different,
                geometry: item.geometry,
                header,
                footer,
                watermark: Some(match item.watermark {
                    Some(value) => value,
                    None => match &fallback.watermark {
                        Some(value) => value.clone(),
                        None => "DRAFT".to_string(),
                    },
                }),
            }
        })
        .collect();
    built.sort_by_key(|section| section.start_line);
    if built.is_empty() || built[0].start_line != 0 {
        built.insert(0, fallback);
    }
    built
}
