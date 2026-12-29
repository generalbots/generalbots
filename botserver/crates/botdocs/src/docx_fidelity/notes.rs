//! Footnote/endnote link snapshots and package validation (#4257).
//!
//! A body reference must resolve through the document relationships to a real
//! note in the matching note part. Separator and continuation notes are kept
//! distinct from real notes so a reference can never silently retarget one.

use std::collections::BTreeMap;

use crate::docx_fidelity::FieldDepthMap;
use crate::docx_fidelity::source::parse_source_paragraph_with_depth;
use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Footnote,
    Endnote,
}

impl NoteKind {
    fn label(self) -> &'static str {
        match self {
            Self::Footnote => "footnote",
            Self::Endnote => "endnote",
        }
    }

    fn relationship_suffix(self) -> &'static str {
        match self {
            Self::Footnote => "/footnotes",
            Self::Endnote => "/endnotes",
        }
    }

    fn reference_local(self) -> &'static str {
        match self {
            Self::Footnote => "footnoteReference",
            Self::Endnote => "endnoteReference",
        }
    }
}

/// One body reference to an owning note part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteReference {
    pub kind: NoteKind,
    pub id: String,
    pub story_part: String,
    pub paragraph: Option<usize>,
    pub offset: usize,
    pub tag: String,
}

/// A body note reference paired with the note part that owns its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLink {
    pub kind: NoteKind,
    pub id: String,
    pub story_part: String,
    pub note_part: String,
    pub paragraph: Option<usize>,
    pub offset: usize,
}

/// Real notes and separator-style notes of one `footnotes.xml`/`endnotes.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotePartSnapshot {
    pub part: String,
    pub real_ids: Vec<String>,
    pub separator_ids: Vec<String>,
    pub continuation_separator_ids: Vec<String>,
    pub continuation_notice_ids: Vec<String>,
}

fn local_name(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    let name = content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("");
    name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name)
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let body = tag
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    tag_attr(body, name).map(str::to_string)
}

/// Parses the real notes and separators of one `word/footnotes.xml` or
/// `word/endnotes.xml` part. The separator `w:type` values are `separator`,
/// `continuationSeparator` and `continuationNotice`.
pub fn parse_note_part(xml: &str, part: &str) -> Result<NotePartSnapshot, String> {
    let mut snapshot = NotePartSnapshot {
        part: part.to_string(),
        real_ids: Vec::new(),
        separator_ids: Vec::new(),
        continuation_separator_ids: Vec::new(),
        continuation_notice_ids: Vec::new(),
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let name = local_name(tag.body);
        if name != "footnote" && name != "endnote" {
            continue;
        }
        let tag_xml = &xml[tag.start..tag.end];
        let id = attr(tag_xml, "w:id").unwrap_or_default();
        if id.is_empty() {
            return Err(format!("{} note without an id in {part}", name));
        }
        let note_type = attr(tag_xml, "w:type").unwrap_or_default();
        match note_type.trim().to_ascii_lowercase().as_str() {
            "separator" => snapshot.separator_ids.push(id),
            "continuationseparator" => snapshot.continuation_separator_ids.push(id),
            "continuationnotice" => snapshot.continuation_notice_ids.push(id),
            _ => {
                if snapshot.real_ids.contains(&id) {
                    return Err(format!("duplicate note id {id} in {part}"));
                }
                snapshot.real_ids.push(id);
            }
        }
    }
    Ok(snapshot)
}

impl NotePartSnapshot {
    pub fn is_separator(&self, id: &str) -> bool {
        self.separator_ids.iter().any(|item| item == id)
            || self
                .continuation_separator_ids
                .iter()
                .any(|item| item == id)
            || self
                .continuation_notice_ids
                .iter()
                .any(|item| item == id)
    }

    pub fn has_real_note(&self, id: &str) -> bool {
        self.real_ids.iter().any(|item| item == id)
    }
}

/// Every footnote/endnote reference of one story part, with its own coordinate.
pub fn note_references_in_part(
    xml: &str,
    part: &str,
) -> Result<Vec<NoteReference>, String> {
    // #4833 — most documents have no note references; avoid parsing every
    // paragraph of the body just to find an empty marker list.
    if !xml.contains("footnoteReference") && !xml.contains("endnoteReference") {
        return Ok(Vec::new());
    }
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let depths = FieldDepthMap::scan(xml);
    let mut references = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        let parsed = parse_source_paragraph_with_depth(
            xml,
            span.start,
            span.end,
            depths.depth_before(span.start),
        );
        for marker in parsed.markers {
            let local = marker
                .name
                .rsplit_once(':')
                .map(|(_, local)| local)
                .unwrap_or(marker.name.as_str());
            let kind = if local == NoteKind::Footnote.reference_local() {
                NoteKind::Footnote
            } else if local == NoteKind::Endnote.reference_local() {
                NoteKind::Endnote
            } else {
                continue;
            };
            let id = attr(&marker.tag, "w:id").unwrap_or_default();
            if id.is_empty() {
                return Err(format!("{local} without an id in paragraph {index}"));
            }
            references.push(NoteReference {
                kind,
                id,
                story_part: part.to_string(),
                paragraph: Some(index),
                offset: marker.offset,
                tag: marker.tag,
            });
        }
    }
    Ok(references)
}

fn parse_relationships(rels_xml: &str) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rels_xml, pos) {
        pos = tag.end;
        if tag.closing || local_name(tag.body) != "Relationship" {
            continue;
        }
        let id = tag_attr(tag.body, "Id").unwrap_or("");
        let kind = tag_attr(tag.body, "Type").unwrap_or("");
        let target = tag_attr(tag.body, "Target").unwrap_or("");
        if !id.is_empty() {
            out.insert(id.to_string(), (kind.to_string(), target.to_string()));
        }
    }
    out
}

fn resolve_target(target: &str) -> String {
    let trimmed = target.trim();
    let raw = if let Some(stripped) = trimmed.strip_prefix('/') {
        stripped.to_string()
    } else if trimmed.starts_with("word/") {
        trimmed.to_string()
    } else {
        format!("word/{trimmed}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Resolves every body note reference to its owning note part, rejecting
/// missing relationships, missing real notes and separator targets.
pub fn resolve_note_links(
    document_xml: &str,
    rels_xml: Option<&str>,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<NoteLink>, Vec<String>> {
    let references = match note_references_in_part(document_xml, "word/document.xml") {
        Ok(references) => references,
        Err(error) => return Err(vec![error]),
    };
    let rels = parse_relationships(rels_xml.unwrap_or(""));
    let mut errors = Vec::new();
    let mut links = Vec::new();
    for kind in [NoteKind::Footnote, NoteKind::Endnote] {
        let label = kind.label();
        let related: Vec<&NoteReference> = references
            .iter()
            .filter(|reference| reference.kind == kind)
            .collect();
        let mut relationship: Option<&(String, String)> = None;
        for entry in rels.values() {
            if entry
                .0
                .to_ascii_lowercase()
                .ends_with(kind.relationship_suffix())
            {
                relationship = Some(entry);
                break;
            }
        }
        let Some(entry) = relationship else {
            for reference in related {
                errors.push(format!(
                    "{label} reference id {} has no {label} relationship",
                    reference.id
                ));
            }
            continue;
        };
        let resolved = resolve_target(&entry.1);
        let Some(bytes) = parts.get(&resolved) else {
            errors.push(format!(
                "{label} relationship targets missing part {resolved}"
            ));
            continue;
        };
        let xml = String::from_utf8_lossy(bytes);
        let snapshot = match parse_note_part(&xml, &resolved) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        for reference in related {
            if snapshot.is_separator(&reference.id) {
                errors.push(format!(
                    "{label} reference id {} targets a separator note in {resolved}",
                    reference.id
                ));
            } else if !snapshot.has_real_note(&reference.id) {
                errors.push(format!(
                    "{label} reference id {} has no real note in {resolved}",
                    reference.id
                ));
            } else {
                links.push(NoteLink {
                    kind,
                    id: reference.id.clone(),
                    story_part: reference.story_part.clone(),
                    note_part: resolved.clone(),
                    paragraph: reference.paragraph,
                    offset: reference.offset,
                });
            }
        }
    }
    if errors.is_empty() {
        Ok(links)
    } else {
        Err(errors)
    }
}

/// Validates body note references against relationships and their owning note
/// part, distinguishing separator notes from real notes.
pub fn validate_note_parts(
    document_xml: &str,
    rels_xml: Option<&str>,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Vec<String>> {
    resolve_note_links(document_xml, rels_xml, parts).map(|_| ())
}
