//! Tagged-PDF metadata: structure tree, parent tree, document outline and
//! information dictionary.
//!
//! The exporter is its own PDF writer, so it can emit the accessibility
//! machinery the PDF spec requires: `/MarkInfo << /Marked true >>`, a
//! structure tree whose elements point at the marked-content ids used by the
//! content stream, a `/Lang` tag and an outline built from the headings.
//! `ActualText`/`Alt` for individual glyph runs and embedded font subsets are
//! still missing — see the module docs of [`super::writer`].

use super::content::PageContent;
use super::model::{Page, Tag, MARGIN};
use super::text::pdf_escape;

pub(crate) const CATALOG_ID: u32 = 1;
pub(crate) const PAGES_ID: u32 = 2;
pub(crate) const STRUCT_ROOT_ID: u32 = 7;
pub(crate) const PARENT_TREE_ID: u32 = 8;
pub(crate) const INFO_ID: u32 = 9;
pub(crate) const OUTLINES_ID: u32 = 10;
pub(crate) const FIRST_FREE_ID: u32 = 11;

/// Number of outline items and structure elements the document needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) outlines: usize,
    pub(crate) elems: usize,
}

#[derive(Clone, Debug)]
struct ElemAcc {
    tag: String,
    /// `(page index, MCID)` pairs, in reading order.
    mcrs: Vec<(usize, usize)>,
}

fn group_markers(contents: &[PageContent]) -> Vec<ElemAcc> {
    let mut elems: Vec<ElemAcc> = Vec::new();
    let mut index: std::collections::HashMap<(usize, String), usize> =
        std::collections::HashMap::new();
    for (page_index, content) in contents.iter().enumerate() {
        for (mcid, mark) in content.marks.iter().enumerate() {
            let tag = mark.tag.name();
            match index.get(&(mark.block, tag.clone())) {
                Some(position) => elems[*position].mcrs.push((page_index, mcid)),
                None => {
                    index.insert((mark.block, tag.clone()), elems.len());
                    elems.push(ElemAcc {
                        tag,
                        mcrs: vec![(page_index, mcid)],
                    });
                }
            }
        }
    }
    elems
}

/// One outline entry per heading block, taken from the line it starts on.
///
/// A heading that wraps over two lines must not create two bookmarks, so the
/// block ordinal — not the line — decides uniqueness.
fn outline_items(pages: &[Page]) -> Vec<(String, usize, f32)> {
    let mut out: Vec<(String, usize, f32)> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for (page_index, page) in pages.iter().enumerate() {
        for line in &page.lines {
            if !matches!(line.tag, Some(Tag::H(_))) || line.text().trim().is_empty() {
                continue;
            }
            if seen.contains(&line.block) {
                continue;
            }
            seen.push(line.block);
            out.push((line.text(), page_index, line.y));
        }
    }
    out
}

/// Counts what the structure tree will contain, before any id is assigned.
pub(crate) fn plan(pages: &[Page], contents: &[PageContent]) -> Plan {
    Plan {
        outlines: outline_items(pages).len(),
        elems: group_markers(contents).len(),
    }
}

/// Serialised structure objects.
pub(crate) struct Built {
    pub(crate) struct_root: String,
    pub(crate) parent_tree: String,
    pub(crate) outlines_root: String,
    pub(crate) outline_items: Vec<String>,
    pub(crate) elems: Vec<String>,
}

/// Builds the structure tree, parent tree and outline.
///
/// `page_ids[i]` is the object id of page `i`; `first_outline`/`first_elem`
/// are the ids of the first outline item and first structure element.
pub(crate) fn build(
    pages: &[Page],
    contents: &[PageContent],
    page_ids: &[u32],
    first_outline: u32,
    first_elem: u32,
) -> Built {
    let elems = group_markers(contents);
    let headings = outline_items(pages);

    // Structure elements: one per (block, tag) with every marked-content run
    // it owns, so a paragraph split across pages stays a single element.
    let mut elem_objects = Vec::with_capacity(elems.len());
    for elem in &elems {
        let page_id = page_ids
            .get(elem.mcrs.first().map(|(page, _)| *page).unwrap_or(0))
            .copied()
            .unwrap_or(page_ids.first().copied().unwrap_or(PAGES_ID));
        let mcrs: Vec<String> = elem
            .mcrs
            .iter()
            .map(|(page, mcid)| {
                let id = page_ids.get(*page).copied().unwrap_or(page_id);
                format!("<< /Type /MCR /Pg {id} 0 R /MCID {mcid} >>")
            })
            .collect();
        elem_objects.push(format!(
            "<< /Type /StructElem /S /{} /P {STRUCT_ROOT_ID} 0 R /Pg {page_id} 0 R /K [{}] >>",
            elem.tag,
            mcrs.join(" ")
        ));
    }

    let root_ids: Vec<String> = (0..elems.len())
        .map(|position| format!("{} 0 R", first_elem + position as u32))
        .collect();
    let struct_root = format!(
        "<< /Type /StructTreeRoot /K [{}] /ParentTree {PARENT_TREE_ID} 0 R /ParentTreeNextKey {} >>",
        root_ids.join(" "),
        pages.len()
    );

    // Parent tree: per page, one entry per MCID pointing at the owning element.
    let mut entries: Vec<String> = Vec::with_capacity(pages.len());
    for (page_index, content) in contents.iter().enumerate() {
        let mut owners = vec![String::new(); content.marks.len()];
        for (position, elem) in elems.iter().enumerate() {
            for (page, mcid) in &elem.mcrs {
                if *page == page_index {
                    if let Some(slot) = owners.get_mut(*mcid) {
                        *slot = format!("{} 0 R", first_elem + position as u32);
                    }
                }
            }
        }
        entries.push(format!("{page_index} [{}]", owners.join(" ")));
    }
    let parent_tree = format!("<< /Nums [{}] >>", entries.join(" "));

    // Outline: a flat linked list of the headings, in reading order.
    let mut items = Vec::with_capacity(headings.len());
    for (position, (title, page_index, baseline)) in headings.iter().enumerate() {
        let id = first_outline + position as u32;
        let page_id = page_ids
            .get(*page_index)
            .copied()
            .unwrap_or(PAGES_ID);
        let mut links = String::new();
        if position > 0 {
            links.push_str(&format!("/Prev {} 0 R ", id - 1));
        }
        if position + 1 < headings.len() {
            links.push_str(&format!("/Next {} 0 R ", id + 1));
        }
        items.push(format!(
            "<< /Title ({}) /Parent {OUTLINES_ID} 0 R /Dest [{page_id} 0 R /XYZ {MARGIN:.1} {baseline:.1} 0] {links}>>",
            pdf_escape(title)
        ));
    }
    let outlines_root = match (items.len(), first_outline) {
        (0, _) => "<< /Type /Outlines /Count 0 >>".to_string(),
        (count, first) => format!(
            "<< /Type /Outlines /First {first} 0 R /Last {} 0 R /Count {count} >>",
            first + count as u32 - 1
        ),
    };

    Built {
        struct_root,
        parent_tree,
        outlines_root,
        outline_items: items,
        elems: elem_objects,
    }
}
