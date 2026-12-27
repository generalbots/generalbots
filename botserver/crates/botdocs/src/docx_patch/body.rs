//! A single revision-bound splice. Never align repeated text by position.
use super::{paragraph_model_text, scan_paragraphs, DocxPatchReport, DocxPatchWarning};
use botooxml::body_edit::{plan_body_edit, Plan, Refusal};
use botooxml::{hex, sha256, Limits, XmlElement, XmlSourceMap};
use std::collections::HashMap;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

struct Index {
    revision: String,
    rows: Vec<(u32, u8)>,
    ranges: Vec<std::ops::Range<usize>>,
}

fn id(p: &XmlElement) -> Option<u32> {
    let attr = p
        .attributes
        .iter()
        .find(|a| a.namespace_uri.as_deref() == Some(W14) && a.local == "paraId")?;
    (attr.value.len() == 8)
        .then(|| u32::from_str_radix(&attr.value, 16).ok())
        .flatten()
        .filter(|v| *v > 0 && *v <= i32::MAX as u32)
}

fn plain(map: &XmlSourceMap, element: &XmlElement) -> bool {
    element.children.iter().all(|child| {
        let node = &map.elements[*child];
        node.namespace_uri.as_deref() == Some(WORD)
            && match (element.local.as_str(), node.local.as_str()) {
                ("p", "r" | "pPr") | ("r", "rPr") => plain(map, node),
                ("r", "t")
                | ("rPr", "b" | "i" | "u" | "color" | "sz" | "rFonts" | "lang" | "strike")
                | ("pPr", "jc" | "spacing" | "ind") => node.children.is_empty(),
                _ => false,
            }
    })
}

fn index(xml: &str) -> Result<Index, Refusal> {
    let map =
        XmlSourceMap::parse(xml.as_bytes(), &Limits::default()).map_err(|_| Refusal::Invalid)?;
    let root = &map.elements[map.root];
    let word =
        |e: &XmlElement, name: &str| e.namespace_uri.as_deref() == Some(WORD) && e.local == name;
    let mut bodies = map
        .elements
        .iter()
        .filter(|e| e.parent == Some(root.index) && word(e, "body"));
    let body = bodies.next().ok_or(Refusal::Missing)?;
    if !word(root, "document") || bodies.next().is_some() {
        return Err(Refusal::Invalid);
    }
    let mut counts = HashMap::new();
    for key in map.elements.iter().filter(|e| word(e, "p")).filter_map(id) {
        *counts.entry(key).or_insert(0usize) += 1;
    }
    let mut result = Index {
        revision: hex(&sha256(xml.as_bytes())),
        rows: Vec::new(),
        ranges: Vec::new(),
    };
    // A range crossing paragraphs may protect an otherwise plain run.
    let crossing = map.elements.iter().any(|e| {
        matches!(
            e.local.as_str(),
            "bookmarkStart"
                | "bookmarkEnd"
                | "fldChar"
                | "commentRangeStart"
                | "commentRangeEnd"
                | "moveFromRangeStart"
                | "moveToRangeStart"
                | "permStart"
        )
    });
    for child in &body.children {
        let p = &map.elements[*child];
        if !word(p, "p") {
            continue;
        }
        let key = id(p).unwrap_or_default();
        let flag = if counts.get(&key).copied().unwrap_or_default() > 1 {
            2
        } else if crossing || !plain(&map, p) || p.raw_name != "w:p" {
            1
        } else {
            0
        };
        result.rows.push((key, flag));
        result.ranges.push(p.start..p.end);
    }
    Ok(result)
}

pub(crate) fn anchors(xml: &str) -> Vec<Option<String>> {
    if !xml.contains(":paraId") {
        return Vec::new();
    }
    let Ok(source) = index(xml) else {
        return Vec::new();
    };
    source
        .rows
        .iter()
        .map(|(key, flag)| (*key != 0).then(|| format!("{}:{key:08x}:{flag}", source.revision)))
        .collect()
}

/// docx-rs renders a drawing's host paragraph but omits its textbox story.
/// Import the nested paragraphs after their host, in the same source order
/// used by the patcher. Only add them when the rendered host contains just
/// its own text, so a reader that already includes drawing text cannot double it.
pub(crate) fn textbox_blocks(
    xml: &str,
    body_count: usize,
    styles: &crate::docx_fidelity::StyleTable,
) -> HashMap<usize, (Vec<String>, String)> {
    let mut blocks = HashMap::new();
    if !xml.contains("<w:txbxContent") {
        return blocks;
    }
    let Ok(source) = index(xml) else {
        return blocks;
    };
    if source.ranges.len() != body_count {
        return blocks;
    }
    for (slot, range) in source.ranges.into_iter().enumerate() {
        let host = &xml[range];
        if !host.contains("<w:txbxContent") {
            continue;
        }
        let spans = scan_paragraphs(host);
        if spans.len() < 2 || spans[0].start != 0 || spans[0].end != host.len() {
            continue;
        }
        let inline = |index| {
            let own = super::own_content(host, &spans, index);
            crate::math_omml::paragraph_inline_html(&own)
        };
        let own = crate::storage_core::html_to_paragraphs(&format!("<p>{}</p>", inline(0)));
        let nested = (1..spans.len()).map(inline).collect::<Vec<_>>();
        let html = crate::storage_core::paragraphs_inner_html_to_html(&nested);
        // Do not turn a lost inherited style or an unsupported nested story
        // into an apparent edit to a textbox the user never touched.
        let rich = crate::docx_fidelity::parse_editor_paragraphs(&html);
        if rich.len() == spans.len() - 1
            && rich.iter().zip(&spans[1..]).all(|(rendered, span)| {
                let original = crate::docx_fidelity::parse_source_paragraph_with_styles(
                    host, span.start, span.end, styles,
                );
                original.display_text == rendered.text && original.styles == rendered.styles
            })
        {
            blocks.insert(slot, (own, html));
        }
    }
    blocks
}

pub(super) fn stage(xml: &str, model: &[String], html: &str) -> Result<String, Refusal> {
    let source = index(xml)?;
    let mut markers = html.match_indices(" data-gb-edit=\"");
    let (offset, prefix) = markers.next().ok_or(Refusal::Missing)?;
    if markers.next().is_some() {
        return Err(Refusal::Ambiguous);
    }
    let (op, _) = html[offset + prefix.len()..]
        .split_once('"')
        .ok_or(Refusal::Invalid)?;
    let plan = plan_body_edit(&source.rows, &source.revision, op)?;
    let (idx, insert) = match plan {
        Plan::InsertAt(slot) => (slot - 1, true),
        Plan::Remove(key) => (
            source
                .rows
                .iter()
                .position(|r| r.0 == key)
                .ok_or(Refusal::Missing)?,
            false,
        ),
    };
    // Check all surviving identities as well as the text so an operation on
    // one of two equal paragraphs cannot be relabelled as the other.
    let expected = source
        .rows
        .iter()
        .enumerate()
        .filter(|(i, row)| row.0 != 0 && (insert || *i != idx))
        .map(|(_, (key, flag))| format!("{}:{key:08x}:{flag}", source.revision));
    let actual = html
        .split(" data-gb-body=\"")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|v| v.0));
    if !expected.eq(actual) {
        return Err(Refusal::Stale);
    }
    let range = source.ranges[idx].clone();
    let spans = scan_paragraphs(xml);
    let mut visible = Vec::new();
    let mut position = None;
    for (i, span) in spans.iter().enumerate() {
        let text = paragraph_model_text(xml, &spans, i);
        if text.trim().is_empty() {
            continue;
        }
        if span.start == range.start {
            position = Some(visible.len())
        }
        visible.push(text);
    }
    let pos = position.ok_or(Refusal::Protected)?;
    let mut staged = xml.to_owned();
    if insert {
        let text = model.get(pos + 1).ok_or(Refusal::Missing)?;
        if text.trim().is_empty() || text.contains(['\n', '\r', '\t']) {
            return Err(Refusal::Invalid);
        }
        let escaped = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        staged.insert_str(
            range.end,
            &format!("<w:p><w:r><w:t xml:space=\"preserve\">{escaped}</w:t></w:r></w:p>"),
        );
        visible.insert(pos + 1, text.clone());
    } else {
        staged.replace_range(range, "");
        visible.remove(pos);
    }
    if visible != model {
        return Err(Refusal::Invalid);
    }
    let checked = index(&staged)?;
    let mut after = checked
        .ranges
        .iter()
        .enumerate()
        .filter(|(i, _)| !insert || *i != idx + 1)
        .map(|(_, r)| &staged[r.clone()]);
    let before = source
        .ranges
        .iter()
        .enumerate()
        .filter(|(i, _)| insert || *i != idx)
        .map(|(_, r)| &xml[r.clone()]);
    if !after.by_ref().eq(before) {
        return Err(Refusal::Invalid);
    }
    let spans = scan_paragraphs(&staged);
    let texts = (0..spans.len())
        .map(|i| paragraph_model_text(&staged, &spans, i))
        .filter(|s| !s.trim().is_empty());
    if !texts.eq(model.iter().cloned()) {
        return Err(Refusal::Invalid);
    }
    Ok(staged)
}

pub(super) fn patch(
    xml: &str,
    model: &[String],
    html: &str,
    count: usize,
) -> (Option<String>, DocxPatchReport) {
    match stage(xml, model, html) {
        Ok(staged) => (
            Some(staged),
            DocxPatchReport {
                preserved: count.min(model.len()),
                re_emitted: usize::from(model.len() > count),
                ..Default::default()
            },
        ),
        Err(reason) => (
            None,
            DocxPatchReport::refused(DocxPatchWarning::PreservationConflict {
                detail: format!("DOCX body edit refused ({reason:?})"),
            }),
        ),
    }
}
