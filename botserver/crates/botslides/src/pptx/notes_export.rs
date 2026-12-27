//! Speaker-notes package parts for regenerated `.pptx` exports (#4776).
//!
//! A regenerated deck used to write `notesSlideN.xml` without linking it from
//! the slide relationships, without a backlink to the slide, and without a
//! notes master. PowerPoint ignores such orphan parts and re-import lost every
//! speaker note. This module writes the complete, minimal notes graph:
//!
//! * `ppt/notesSlides/notesSlideN.xml` with a body placeholder per paragraph
//! * `ppt/notesSlides/_rels/notesSlideN.xml.rels` → notes master + slide
//! * `ppt/slides/_rels/slideN.xml.rels` → notes slide
//! * `ppt/notesMasters/notesMaster1.xml` + rels → theme
//! * presentation master id/relationship and content-type overrides

use super::export::xml_escape;

const NOTES_SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
const NOTES_MASTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
const NOTES_SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
const NOTES_MASTER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
const SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const THEME_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn notes_paragraphs(notes: &str) -> String {
    let lines: Vec<&str> = notes.lines().collect();
    if lines.is_empty() {
        return "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_string();
    }
    lines
        .iter()
        .map(|line| {
            format!(
                "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\"/><a:t>{}</a:t></a:r></a:p>",
                xml_escape(line)
            )
        })
        .collect()
}

/// One notes page with the speaker text in a body placeholder.
pub(super) fn notes_slide_xml(notes: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:cSld><p:spTree>\
         <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes Placeholder 1\"/>\
         <p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr>\
         <p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"685800\" y=\"4343400\"/>\
         <a:ext cx=\"5486400\" cy=\"4114800\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>\
         </p:spTree></p:cSld>\
         <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        notes_paragraphs(notes)
    )
}

/// Relationship part for a notes page: backlink to its slide and the master.
pub(super) fn notes_slide_rels_xml(slide_number: usize) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{NOTES_MASTER_REL}\" Target=\"../notesMasters/notesMaster1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{SLIDE_REL}\" Target=\"../slides/slide{slide_number}.xml\"/>\
         </Relationships>"
    )
}

/// Minimal valid notes master so PowerPoint accepts the notes pages.
pub(super) fn notes_master_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <p:notesMaster xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
     xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
     <p:cSld><p:spTree>\
     <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
     <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>\
     <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
     <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes Placeholder 1\"/>\
     <p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr>\
     <p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>\
     <p:spPr><a:xfrm><a:off x=\"685800\" y=\"4343400\"/>\
     <a:ext cx=\"5486400\" cy=\"4114800\"/></a:xfrm></p:spPr>\
     <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp>\
     </p:spTree></p:cSld>\
     <p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" \
     accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" \
     accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
     </p:notesMaster>"
        .to_string()
}

/// Relationship part for the notes master (its theme).
pub(super) fn notes_master_rels_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{THEME_REL}\" Target=\"../theme/theme1.xml\"/>\
         </Relationships>"
    )
}

fn insert_before_closing(xml: String, close: &str, entry: &str) -> String {
    if let Some(index) = xml.rfind(close) {
        let mut out = String::with_capacity(xml.len() + entry.len());
        out.push_str(&xml[..index]);
        out.push_str(entry);
        out.push_str(&xml[index..]);
        out
    } else {
        xml
    }
}

/// Adds the slide → notes-slide relationship to an existing slide rels part.
pub(super) fn attach_notes_to_slide(rels: String, notes_number: usize) -> String {
    let entry = format!(
        "<Relationship Id=\"rIdNotes{notes_number}\" Type=\"{NOTES_SLIDE_REL}\" \
         Target=\"../notesSlides/notesSlide{notes_number}.xml\"/>"
    );
    insert_before_closing(rels, "</Relationships>", &entry)
}

/// Adds the presentation → notes-master relationship once per deck.
pub(super) fn attach_notes_master(rels: String) -> String {
    let entry = format!(
        "<Relationship Id=\"rIdNotesMaster\" Type=\"{NOTES_MASTER_REL}\" \
         Target=\"notesMasters/notesMaster1.xml\"/>"
    );
    insert_before_closing(rels, "</Relationships>", &entry)
}

/// Adds `<p:notesMasterIdLst>` to the presentation manifest.
pub(super) fn insert_notes_master_id(presentation: String) -> String {
    if presentation.contains("<p:notesMasterIdLst>") {
        return presentation;
    }
    let entry = "<p:notesMasterIdLst><p:notesMasterId r:id=\"rIdNotesMaster\"/></p:notesMasterIdLst>";
    match presentation.find("</p:sldMasterIdLst>") {
        Some(index) => {
            let cut = index + "</p:sldMasterIdLst>".len();
            let mut out = String::with_capacity(presentation.len() + entry.len());
            out.push_str(&presentation[..cut]);
            out.push_str(entry);
            out.push_str(&presentation[cut..]);
            out
        }
        None => presentation,
    }
}

/// Appends notes-slide and notes-master content-type overrides when needed.
pub(super) fn ensure_notes_content_types(
    mut types: String,
    slide_count: usize,
    notes: &[bool],
) -> String {
    let any_notes = notes.iter().any(|flag| *flag);
    if !any_notes {
        return types;
    }
    let mut entry = String::new();
    if !types.contains("notesMaster+xml") {
        entry.push_str(&format!(
            "<Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" \
             ContentType=\"{NOTES_MASTER_CONTENT_TYPE}\"/>"
        ));
    }
    for number in 1..=slide_count {
        if notes.get(number - 1).copied().unwrap_or(false) {
            let part = format!("/ppt/notesSlides/notesSlide{number}.xml");
            if !types.contains(&part) {
                entry.push_str(&format!(
                    "<Override PartName=\"{part}\" ContentType=\"{NOTES_SLIDE_CONTENT_TYPE}\"/>"
                ));
            }
        }
    }
    types = insert_before_closing(types, "</Types>", &entry);
    types
}
