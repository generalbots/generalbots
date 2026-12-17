use super::layout_geometry::{resolve_geometry, Col, Geometry};
use super::layout_rules::{Entry, Footnote, Line};

#[derive(Clone, Debug, PartialEq)]
pub struct FootnoteOut {
    pub id: String,
    pub text: String,
    pub ref_line_id: String,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuleFiring {
    pub rule: String,
    pub id: String,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageBox {
    pub id: String,
    pub kind: String,
    pub anchor: String,
    pub column: usize,
    pub y: f64,
    pub height: f64,
    pub line_index: Option<usize>,
    pub order: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub index: usize,
    pub number: i64,
    pub section_id: String,
    pub section_index: usize,
    pub section_name: String,
    pub is_section_first: bool,
    pub geometry: Geometry,
    pub lines: Vec<Entry>,
    pub footnotes: Vec<FootnoteOut>,
    pub keep_rules_fired: Vec<RuleFiring>,
    pub boxes: Vec<PageBox>,
    pub line_count: usize,
    pub signature: String,
    pub variant: String,
    pub header_lines: Vec<String>,
    pub footer_lines: Vec<String>,
    pub watermark: String,
}

pub fn page_of(geometry: Geometry, lines: Vec<Entry>) -> Page {
    Page {
        index: 0,
        number: 1,
        section_id: "section-1".to_string(),
        section_index: 0,
        section_name: "Section 1".to_string(),
        is_section_first: true,
        geometry,
        lines,
        footnotes: Vec::new(),
        keep_rules_fired: Vec::new(),
        boxes: Vec::new(),
        line_count: 0,
        signature: String::new(),
        variant: String::new(),
        header_lines: Vec::new(),
        footer_lines: Vec::new(),
        watermark: String::new(),
    }
}

pub fn page_for_chrome(number: i64, is_section_first: bool) -> Page {
    let geometry = resolve_geometry(None, None, Some(number as f64));
    let mut page = page_of(geometry, Vec::new());
    page.number = number;
    page.is_section_first = is_section_first;
    page
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeepSettings {
    pub widows: Option<i64>,
    pub orphans: Option<i64>,
    pub table_split: bool,
}

impl Default for KeepSettings {
    fn default() -> Self {
        KeepSettings { widows: None, orphans: None, table_split: false }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fields {
    pub title: String,
    pub author: String,
    pub date: String,
}

pub fn apply_widow_orphan(
    pages: &mut [Page],
    settings: Option<&KeepSettings>,
) -> Vec<RuleFiring> {
    let (widows, orphans) = match settings {
        Some(value) => (
            match value.widows { Some(v) => v, None => 2 }.max(1),
            match value.orphans { Some(v) => v, None => 2 }.max(1),
        ),
        None => (2, 2),
    };
    let mut firings: Vec<RuleFiring> = Vec::new();
    if pages.len() < 2 {
        return firings;
    }
    for p in 0..pages.len() - 1 {
        let (head, tail) = pages.split_at_mut(p + 1);
        let a = &mut head[p];
        let b = &mut tail[0];
        if a.lines.is_empty() || b.lines.is_empty() {
            continue;
        }
        let para = match a.lines.last().and_then(|line| line.para_id.clone()) {
            Some(value) if !value.is_empty() => value,
            _ => continue,
        };
        if b.lines[0].para_id.as_deref() != Some(para.as_str()) {
            continue;
        }
        let mut tail_count = 0usize;
        for line in a.lines.iter().rev() {
            if line.para_id.as_deref() == Some(para.as_str()) {
                tail_count += 1;
            } else {
                break;
            }
        }
        let mut head_count = 0i64;
        for line in b.lines.iter() {
            if line.para_id.as_deref() == Some(para.as_str()) {
                head_count += 1;
            } else {
                break;
            }
        }
        let need_widow = (widows - head_count).max(0);
        let need_orphan = (orphans - tail_count as i64).max(0);
        let mut move_count = need_widow.max(need_orphan);
        if move_count <= 0 || move_count > tail_count as i64 {
            move_count = move_count.min(tail_count as i64);
        }
        if move_count <= 0 {
            continue;
        }
        let move_usize = move_count as usize;
        let keep_len = a.lines.len() - move_usize;
        let movable = a.lines.split_off(keep_len);
        let mut next_lines = movable.clone();
        next_lines.append(&mut b.lines);
        b.lines = next_lines;
        let mut fired: Vec<String> = Vec::new();
        if need_widow > 0 {
            fired.push("widow-control".to_string());
        }
        if need_orphan > 0 {
            fired.push("orphan-control".to_string());
        }
        let joined = fired.join("+");
        for moved in &movable {
            b.keep_rules_fired.push(RuleFiring {
                rule: joined.clone(),
                id: moved.id.clone(),
                page: b.index,
            });
        }
        if let Some(last) = movable.last() {
            for name in &fired {
                firings.push(RuleFiring {
                    rule: name.clone(),
                    id: last.id.clone(),
                    page: b.index,
                });
            }
        }
    }
    firings
}

pub fn normalize_boxes(page: &mut Page) -> Vec<PageBox> {
    let geometry = &page.geometry;
    let cols = if geometry.cols.is_empty() {
        vec![Col {
            index: 0,
            top: 0.0,
            bottom: geometry.body_height,
            left: 0.0,
            width: 0.0,
            height: geometry.body_height,
        }]
    } else {
        geometry.cols.clone()
    };
    let mut col_index = 0usize;
    let mut y = cols[0].top;
    let mut boxes: Vec<PageBox> = Vec::new();
    for (order, item) in page.lines.iter().enumerate() {
        let metrics = &item.metrics;
        if metrics.anchor == "float" {
            let last = cols.len() - 1;
            boxes.push(PageBox {
                id: item.id.clone(),
                kind: metrics.kind.clone(),
                anchor: "float".to_string(),
                column: last,
                y: cols[last].top,
                height: metrics.height,
                line_index: Some(item.line_index),
                order,
            });
            continue;
        }
        if y > cols[col_index].top
            && y + metrics.height > cols[col_index].bottom
            && col_index + 1 < cols.len()
        {
            col_index += 1;
            y = cols[col_index].top;
        }
        boxes.push(PageBox {
            id: item.id.clone(),
            kind: metrics.kind.clone(),
            anchor: "inline".to_string(),
            column: col_index,
            y,
            height: metrics.height,
            line_index: Some(item.line_index),
            order,
        });
        y += metrics.height;
    }
    page.boxes = boxes.clone();
    page.line_count = boxes.iter().filter(|item| item.anchor != "float").count();
    boxes
}

pub fn footnote_of(line: Option<&Line>) -> Option<Footnote> {
    match line {
        Some(value) => value.footnote.clone(),
        None => None,
    }
}
