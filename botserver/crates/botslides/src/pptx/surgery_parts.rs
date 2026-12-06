//! Control-part edits for slide add/delete (#3268).
//!
//! A slide add/delete rewrites exactly three package parts — the slide list in
//! `ppt/presentation.xml`, its relationship part `ppt/_rels/presentation.xml.rels`
//! and the overrides in `[Content_Types].xml` — plus the slide's own part (and
//! its notes page on delete). Every other part is raw-copied by
//! [`crate::ooxml::package::rewrite_package_editing`].

use crate::ooxml::scan::{attribute_text, find_open};

pub const SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const LAYOUT_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
/// PowerPoint reserves ids below this value for the master pages.
const FIRST_SLIDE_ID: u32 = 256;

/// One `<p:sldId>` of `p:sldIdLst`, with its raw tag for byte-faithful reuse.
pub struct SlideIdEntry {
    pub id: u32,
    pub rid: String,
    pub tag: String,
}

/// One `<Relationship>` of the presentation relationship part.
pub struct Relationship {
    pub id: String,
    pub target: String,
    /// True for the relationships that address a slide part.
    pub is_slide: bool,
    pub tag: String,
}

/// `<p:sldId>` entries in document order.
pub fn slide_id_entries(presentation: &str) -> Vec<SlideIdEntry> {
    let Some(start) = find_open(presentation, 0, "<p:sldIdLst") else {
        return Vec::new();
    };
    let Some(close) = presentation[start..].find("</p:sldIdLst>") else {
        return Vec::new();
    };
    let list = &presentation[start..start + close + "</p:sldIdLst>".len()];
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(list, cursor, "<p:sldId") {
        let Some(end) = list[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let tag = &list[start..end];
        cursor = end;
        let Some(id) = attribute_text(tag, "id").and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        let Some(rid) = attribute_text(tag, "r:id") else {
            continue;
        };
        out.push(SlideIdEntry {
            id,
            rid,
            tag: tag.to_string(),
        });
    }
    out
}

/// The next free `p:sldId` id (always at least 256, as PowerPoint requires).
pub fn next_slide_id(presentation: &str) -> u32 {
    let highest = slide_id_entries(presentation)
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(FIRST_SLIDE_ID - 1);
    highest.saturating_add(1).max(FIRST_SLIDE_ID)
}

/// Replaces the whole `p:sldIdLst` element with the given raw tags.
pub fn replace_slide_ids(presentation: &str, tags: &[String]) -> Result<String, String> {
    let body = tags.join("");
    let rebuilt = format!("<p:sldIdLst>{body}</p:sldIdLst>");
    let Some(start) = find_open(presentation, 0, "<p:sldIdLst") else {
        // A deck without a slide list: put one before the slide size.
        let anchor = find_open(presentation, 0, "<p:sldSz")
            .ok_or_else(|| "presentation.xml has no slide list and no slide size".to_string())?;
        let mut out = String::with_capacity(presentation.len() + rebuilt.len());
        out.push_str(&presentation[..anchor]);
        out.push_str(&rebuilt);
        out.push_str(&presentation[anchor..]);
        return Ok(out);
    };
    let open_end = presentation[start..]
        .find('>')
        .map(|offset| start + offset + 1)
        .ok_or_else(|| "p:sldIdLst has no closing bracket".to_string())?;
    let end = if presentation[start..open_end].trim_end().ends_with("/>") {
        open_end
    } else {
        let close = presentation[open_end..]
            .find("</p:sldIdLst>")
            .map(|offset| open_end + offset)
            .ok_or_else(|| "p:sldIdLst is not closed".to_string())?;
        close + "</p:sldIdLst>".len()
    };
    let mut out = String::with_capacity(presentation.len() + rebuilt.len());
    out.push_str(&presentation[..start]);
    out.push_str(&rebuilt);
    out.push_str(&presentation[end..]);
    Ok(out)
}

/// Every relationship of `ppt/_rels/presentation.xml.rels`.
pub fn relationships(rels: &str) -> Vec<Relationship> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(rels, cursor, "<Relationship") {
        let Some(end) = rels[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let tag = &rels[start..end];
        cursor = end;
        let id = attribute_text(tag, "Id").unwrap_or_default();
        let target = attribute_text(tag, "Target").unwrap_or_default();
        let kind = attribute_text(tag, "Type").unwrap_or_default();
        out.push(Relationship {
            id,
            target,
            is_slide: kind.ends_with("/slide"),
            tag: tag.to_string(),
        });
    }
    out
}

/// The next free `rIdN` in a relationship part.
pub fn next_relationship_id(rels: &str) -> String {
    let highest = relationships(rels)
        .iter()
        .filter_map(|relationship| relationship.id.strip_prefix("rId"))
        .filter_map(|number| number.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("rId{}", highest.saturating_add(1))
}

/// Rebuilds the relationship part: `keep` are raw tags kept in place, `added`
/// are `(id, target)` pairs for the slide parts that were just created.
pub fn rebuild_relationships(rels: &str, keep: &[&str], added: &[(String, String)]) -> String {
    let mut out = String::with_capacity(rels.len() + added.len() * 160);
    out.push_str(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\">"));
    for tag in keep {
        out.push_str(tag);
    }
    for (id, target) in added {
        out.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{SLIDE_REL}\" Target=\"{}\"/>",
            escape(id),
            escape(target)
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// Adds a `<Override>` for one part, keeping every other byte of the part list.
pub fn add_content_type(content_types: &str, part_name: &str, content_type: &str) -> String {
    let entry = format!(
        "<Override PartName=\"/{}\" ContentType=\"{}\"/>",
        part_name.trim_start_matches('/'),
        content_type
    );
    match content_types.find("</Types>") {
        Some(position) => {
            let mut out = String::with_capacity(content_types.len() + entry.len());
            out.push_str(&content_types[..position]);
            out.push_str(&entry);
            out.push_str(&content_types[position..]);
            out
        }
        None => format!("{content_types}{entry}"),
    }
}

/// Drops the `<Override>` of one part, leaving every other override verbatim.
pub fn remove_content_type(content_types: &str, part_name: &str) -> String {
    let wanted = format!("/{}", part_name.trim_start_matches('/'));
    let mut removals: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(content_types, cursor, "<Override") {
        let Some(end) = content_types[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let tag = &content_types[start..end];
        cursor = end;
        if attribute_text(tag, "PartName").as_deref() == Some(wanted.as_str()) {
            removals.push((start, end));
        }
    }
    let mut out = content_types.to_string();
    for (start, end) in removals.into_iter().rev() {
        out.replace_range(start..end, "");
    }
    out
}

/// The layout relationship of a slide part, kept verbatim for a new slide so it
/// is placed on the same layout as its neighbour.
pub fn layout_target(slide_rels: &str) -> Option<String> {
    relationships(slide_rels)
        .into_iter()
        .find(|relationship| relationship.tag.contains("/slideLayout"))
        .map(|relationship| relationship.target)
}

/// A minimal relationship part for a new slide: the layout it follows.
pub fn slide_rels_xml(layout: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{LAYOUT_REL}\" Target=\"{}\"/></Relationships>",
        escape(layout)
    )
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
