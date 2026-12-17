//! Page → PDF content stream, with marked content for the structure tree.
//!
//! Every text block and image is wrapped in `/Tag <</MCID n>> BDC … EMC`, and
//! the sequence of `(tag, block, mcid)` is returned so [`super::structure`] can
//! build the structure tree that makes the file a tagged PDF.

use super::model::{Line, Page, PlacedImage, Tag};
use super::text::{measure, pdf_escape};

/// One marked-content run on a page; its index is the `MCID`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    pub(crate) tag: Tag,
    pub(crate) block: usize,
}

/// Serialised page plus the marks it declares.
pub(crate) struct PageContent {
    pub(crate) stream: Vec<u8>,
    pub(crate) marks: Vec<Mark>,
    /// JPEG payloads in `/Im0`, `/Im1`, … order.
    pub(crate) jpegs: Vec<Vec<u8>>,
}

enum Item<'a> {
    Lines {
        lines: Vec<&'a Line>,
        tag: Tag,
        block: usize,
    },
    Image(&'a PlacedImage),
}

struct Draw<'a> {
    top: f32,
    item: Item<'a>,
}

/// Font resource name per emphasis combination.
fn font_resource(mono: bool, bold: bool, italic: bool) -> &'static str {
    match (mono, bold, italic) {
        (true, _, _) => "F4",
        (false, true, _) => "F2",
        (false, false, true) => "F3",
        (false, false, false) => "F1",
    }
}

fn collect<'a>(pages_lines: &'a [Line], images: &'a [PlacedImage]) -> Vec<Draw<'a>> {
    let mut draws: Vec<Draw<'_>> = Vec::new();
    let mut group: Vec<&Line> = Vec::new();
    let mut group_key: Option<(Tag, usize)> = None;
    for line in pages_lines {
        let key = line.tag.clone().map(|tag| (tag, line.block));
        let continues = match (&group_key, &key) {
            (Some(current), Some(next)) => current == next,
            _ => false,
        };
        if !continues && !group.is_empty() {
            if let Some(key) = group_key.take() {
                draws.push(Draw {
                    top: group
                        .iter()
                        .map(|line| line.y + line.size)
                        .fold(f32::MIN, f32::max),
                    item: Item::Lines {
                        lines: std::mem::take(&mut group),
                        tag: key.0,
                        block: key.1,
                    },
                });
            }
        }
        group.push(line);
        group_key = key;
    }
    if let Some(key) = group_key {
        draws.push(Draw {
            top: group
                .iter()
                .map(|line| line.y + line.size)
                .fold(f32::MIN, f32::max),
            item: Item::Lines {
                lines: group,
                tag: key.0,
                block: key.1,
            },
        });
    }
    for image in images {
        draws.push(Draw {
            top: image.y + image.height,
            item: Item::Image(image),
        });
    }
    // Reading order is top-to-bottom; absolute positioning keeps the visual
    // output identical whatever order the operators are emitted in.
    draws.sort_by(|a, b| b.top.partial_cmp(&a.top).unwrap_or(std::cmp::Ordering::Equal));
    draws
}

/// Builds the content stream and marks of one page.
pub(crate) fn build(page: &Page) -> PageContent {
    let mut ops = String::new();
    let mut marks: Vec<Mark> = Vec::new();
    let mut jpegs: Vec<Vec<u8>> = Vec::new();
    let draws = collect(&page.lines, &page.images);
    let mut image_index = 0_usize;

    // Cell borders paint behind the text and are redrawn for every table
    // continuation slice so borders survive page breaks (#4209).
    for rule in &page.rules {
        ops.push_str(&format!(
            "q {:.2} w 0.5 G {:.1} {:.1} {:.1} {:.1} re S Q\n",
            rule.stroke, rule.x, rule.y, rule.width, rule.height
        ));
    }

    for draw in draws {
        match draw.item {
            Item::Lines { lines, tag, block } => {
                let mcid = marks.len();
                marks.push(Mark { tag: tag.clone(), block });
                ops.push_str(&format!("/{} <</MCID {mcid}>> BDC\n", tag.name()));
                ops.push_str("BT\n");
                let mut current_font: Option<(&'static str, String)> = None;
                for line in lines {
                    let size = line.size.max(1.0);
                    ops.push_str(&format!("1 0 0 1 {:.1} {:.1} Tm\n", line.x, line.y));
                    for segment in &line.segments {
                        let resource = font_resource(segment.mono, segment.bold, segment.italic);
                        let size_text = format!("{size:.1}");
                        if current_font.as_ref() != Some(&(resource, size_text.clone())) {
                            ops.push_str(&format!("/{resource} {size_text} Tf\n"));
                            current_font = Some((resource, size_text));
                        }
                        ops.push_str(&format!("({}) Tj\n", pdf_escape(&segment.text)));
                    }
                }
                ops.push_str("ET\nEMC\n");
            }
            Item::Image(image) => {
                let mcid = marks.len();
                marks.push(Mark {
                    tag: Tag::Figure,
                    block: image.block,
                });
                ops.push_str(&format!("/Figure <</MCID {mcid}>> BDC\n"));
                let x = image.x;
                let y = image.y;
                let width = image.width;
                let height = image.height;
                match &image.jpeg {
                    Some(jpeg) => {
                        ops.push_str(&format!(
                            "q {width:.1} 0 0 {height:.1} {x:.1} {y:.1} cm /Im{image_index} Do Q\n"
                        ));
                        image_index += 1;
                        jpegs.push(jpeg.clone());
                    }
                    None => {
                        ops.push_str(&format!(
                            "q 0.4 w 0.6 G {x:.1} {y:.1} {width:.1} {height:.1} re S Q\n"
                        ));
                        let label = placeholder_label(image);
                        ops.push_str("BT\n");
                        ops.push_str(&format!("/F3 9.0 Tf\n1 0 0 1 {:.1} {:.1} Tm\n", x + 6.0, y + height - 14.0));
                        ops.push_str(&format!("({}) Tj\nET\n", pdf_escape(&label)));
                    }
                }
                ops.push_str("EMC\n");
            }
        }
    }

    // Repeating header/footer zones are pagination artifacts, not content:
    // they stay outside the structure tree.
    if !page.header.trim().is_empty() {
        draw_simple_text(
            &mut ops,
            &page.header,
            page.margin,
            page.height - page.margin + 2.0,
            9.0,
            "F1",
        );
    }
    if !page.footer.trim().is_empty() {
        draw_simple_text(&mut ops, &page.footer, page.margin, page.margin - 14.0, 9.0, "F1");
    } else if page.page_no > 0 {
        let label = format!("{} / {}", page.page_no, page.page_count.max(1));
        let width = measure(&label, 9.0, false, false);
        let x = (page.width - width) / 2.0;
        draw_simple_text(&mut ops, &label, x, page.margin - 14.0, 9.0, "F1");
    }

    PageContent {
        stream: ops.into_bytes(),
        marks,
        jpegs,
    }
}

fn placeholder_label(image: &PlacedImage) -> String {
    let alt = image.alt.trim();
    if alt.is_empty() {
        "[image]".to_string()
    } else {
        format!("[image: {alt}]")
    }
}

fn draw_simple_text(ops: &mut String, text: &str, x: f32, y: f32, size: f32, font: &str) {
    let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    if clean.trim().is_empty() {
        return;
    }
    ops.push_str("BT\n");
    ops.push_str(&format!("/{font} {size:.1} Tf\n"));
    ops.push_str(&format!("1 0 0 1 {x:.1} {y:.1} Tm\n"));
    ops.push_str(&format!("({}) Tj\n", pdf_escape(&clean)));
    ops.push_str("ET\n");
}
