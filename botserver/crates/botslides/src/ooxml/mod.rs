//! Package-level access to a `.pptx` for the preserving save path (#2041).
//!
//! Import builds the canvas model from the uploaded file, but the file itself
//! is what a save writes back: text, paragraph and rectangle edits are patched
//! into the original parts, everything else stays as the author saved it. This
//! module reads each slide (in presentation order) as shapes with their
//! paragraphs and geometry (#3268) and writes an edited model back into the
//! package without re-authoring it.

mod edits;
pub mod format;
mod format_patch;
mod group_frame;
mod group_patch;
mod range_patch;
pub mod notes;
pub mod package;
pub mod paragraphs;
pub mod patch;
mod picture_scan;
pub mod plan;
pub mod scan;
mod run_selection;
mod shape_identity;
mod shape_structure;
mod structure;
pub mod table;
mod table_fresh;
mod timing_index;
mod timing_model;
pub(crate) mod timing;
mod timing_transition;
pub(crate) mod xml;

pub use package::{
    part_names, read_part_bytes, read_part_text, rewrite_package, rewrite_package_editing,
    PackageEdits,
};
pub use patch::{update_pptx_parts, update_pptx_parts_and_structure, PatchedPackage};
pub use plan::{
    extent_px, CellEdit, FillEdit, GeometryPx, GroupOffsetPatch, ParagraphOp, ShapeInsert,
    ShapePatch, ShapeRemoval, ShapeStructure, SlidePatch, SlideStructure, TableCellPlan,
    TableColumnPlan, TableGridPatch, TableGridPlan, TablePatch, TableRowPlan, TextFormat,
    EMU_PER_PX, MIN_EXTENT_PX,
};
pub use scan::{
    paragraph_texts, scan_chart_rotations, scan_picture_frames, scan_picture_rotations,
    scan_shapes, shape_blocks,
};

#[cfg(test)]
#[path = "patch_tests.rs"]
mod patch_tests;

#[cfg(test)]
#[path = "format_tests.rs"]
mod format_tests;

#[cfg(test)]
#[path = "scan_tests.rs"]
mod scan_tests;

#[cfg(test)]
#[path = "run_selection_tests.rs"]
mod run_selection_tests;

#[cfg(test)]
#[path = "table_tests.rs"]
mod table_tests;

#[cfg(test)]
#[path = "package_tests.rs"]
mod package_tests;

use std::io::{Cursor, Read};

use crate::pptx::order::slide_order;
use zip::ZipArchive;

pub struct OoxmlPresentation {
    pub original_bytes: Vec<u8>,
    pub slides: Vec<SlideInfo>,
}

pub struct SlideInfo {
    pub index: usize,
    /// Part name inside the package (`ppt/slides/slide7.xml`), in presentation
    /// order — the address a patch must use.
    pub part_name: String,
    /// Stable source identity (persistent presentation id + resolved part).
    pub source_id: String,
    /// Persistent presentation id (`p:sldId/@id`), when the manifest names one.
    pub presentation_id: Option<String>,
    /// Visible shape text of the slide, one entry per paragraph.
    pub texts: Vec<String>,
    /// The slide's shapes, in document order, with paragraphs and geometry.
    pub shapes: Vec<scan::Shape>,
    /// The slide's native tables, in document order.
    pub tables: Vec<table::TableFrame>,
    /// Pictures of the slide — content the patch path does not model.
    pub pictures: usize,
    /// Authored picture frames in document order, for change detection.
    pub picture_frames: Vec<GeometryPx>,
    /// Authored picture rotations in degrees, in document order.
    pub picture_rotations: Vec<f64>,
    /// Chart references of the slide — content the patch path does not model.
    pub charts: usize,
    /// Authored chart frame rotations in degrees, in document order.
    pub chart_rotations: Vec<f64>,
    /// Non-table graphic frames (charts, diagrams, OLE placeholders) present
    /// in the package.
    pub graphic_frames: usize,
    /// Animation timing/build dependencies of the slide (#4260).
    pub timing: timing::TimingInfo,
    /// The slide's notes page, when it has one (#3268).
    pub notes: Option<notes::NotesPart>,
}

/// Reads the original package, every slide's shapes and their visible text.
pub fn load_pptx_preserving(bytes: &[u8]) -> Result<OoxmlPresentation, String> {
    let order = slide_order(bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("open pptx: {e}"))?;

    let mut slides = Vec::new();
    for (index, slide_ref) in order.iter().enumerate() {
        let part_name = &slide_ref.part;
        let mut file = archive
            .by_name(part_name)
            .map_err(|e| format!("open {part_name}: {e}"))?;
        let mut content = Vec::new();
        file.read_to_end(&mut content)
            .map_err(|e| format!("read {part_name}: {e}"))?;
        let xml = String::from_utf8_lossy(&content);
        drop(file);
        slides.push(SlideInfo {
            index,
            part_name: part_name.clone(),
            source_id: slide_ref.key(),
            presentation_id: slide_ref.presentation_id.clone(),
            texts: paragraph_texts(&xml),
            shapes: scan_shapes(&xml),
            tables: table::scan_tables(&xml),
            pictures: scan::count_pictures(&xml),
            picture_frames: scan_picture_frames(&xml),
            picture_rotations: scan_picture_rotations(&xml),
            charts: scan::count_charts(&xml),
            chart_rotations: scan_chart_rotations(&xml),
            graphic_frames: timing::count_non_table_graphic_frames(&xml),
            timing: timing::scan_timing(&xml),
            notes: slide_notes(&mut archive, part_name),
        });
    }
    let mut notes_uses: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for slide in &slides {
        if let Some(notes) = &slide.notes {
            if !notes.part.is_empty() {
                *notes_uses.entry(notes.part.clone()).or_insert(0) += 1;
            }
        }
    }
    for slide in &mut slides {
        if let Some(notes) = &mut slide.notes {
            if !notes.part.is_empty() && notes_uses.get(&notes.part).copied().unwrap_or(0) > 1 {
                let reason = format!("notes target {} is shared by more than one slide", notes.part);
                notes.invalid = Some(reason);
            }
        }
    }

    Ok(OoxmlPresentation {
        original_bytes: bytes.to_vec(),
        slides,
    })
}

/// The notes page of one slide: the slide's rels name it, the part holds it.
fn slide_notes(archive: &mut ZipArchive<Cursor<&[u8]>>, slide_part: &str) -> Option<notes::NotesPart> {
    let base = slide_part.rsplit('/').next()?;
    let rels = read_part(archive, &format!("ppt/slides/_rels/{base}.rels"))?;
    let notes_name = match notes::notes_part_checked(&rels, slide_part) {
        Ok(Some(name)) => name,
        Ok(None) => return None,
        Err(reason) => {
            return Some(notes::NotesPart {
                part: String::new(),
                paragraphs: Vec::new(),
                body: Vec::new(),
                invalid: Some(reason),
            })
        }
    };
    let Some(xml) = read_part(archive, &notes_name) else {
        return Some(notes::NotesPart {
            part: notes_name.clone(),
            paragraphs: Vec::new(),
            body: Vec::new(),
            invalid: Some(format!("notes target {notes_name} is missing")),
        });
    };
    let mut notes = notes::parse_notes(&notes_name, &xml);
    let notes_base = notes_name.rsplit('/').next().unwrap_or(&notes_name);
    let notes_rels_name = match notes_name.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{notes_base}.rels"),
        None => format!("_rels/{notes_base}.rels"),
    };
    match read_part(archive, &notes_rels_name) {
        Some(notes_rels) => {
            if !notes::notes_backlink(&notes_rels, &notes_name, slide_part) {
                notes.invalid = Some(format!(
                    "notes target {notes_name} has no backlink to {slide_part}"
                ));
            }
        }
        None => {
            notes.invalid = Some(format!(
                "notes target {notes_name} has no relationship part for its backlink"
            ));
        }
    }
    Some(notes)
}

fn read_part(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut content = Vec::new();
    file.read_to_end(&mut content).ok()?;
    Some(String::from_utf8_lossy(&content).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn package(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, content) in entries {
                zip.start_file(*name, options).expect("entry");
                zip.write_all(content.as_bytes()).expect("write");
            }
            zip.finish().expect("finish");
        }
        buf.into_inner()
    }

    #[test]
    fn slides_are_read_in_presentation_order() {
        let bytes = package(&[
            (
                "ppt/presentation.xml",
                "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
                 xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
                 <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/>\
                 <p:sldId id=\"257\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>",
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide2.xml\"/>\
                 </Relationships>",
            ),
            (
                "ppt/slides/slide1.xml",
                "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
                 xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
                 <p:sp><p:txBody><a:p><a:r><a:t>First file</a:t></a:r></a:p></p:txBody></p:sp></p:sld>",
            ),
            (
                "ppt/slides/slide2.xml",
                "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
                 xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
                 <p:sp><p:txBody><a:p><a:r><a:t>Second file</a:t></a:r></a:p></p:txBody></p:sp></p:sld>",
            ),
        ]);

        let parsed = load_pptx_preserving(&bytes).expect("parse");
        assert_eq!(parsed.slides.len(), 2);
        assert_eq!(parsed.slides[0].part_name, "ppt/slides/slide2.xml");
        assert_eq!(parsed.slides[0].texts, vec!["Second file".to_string()]);
        assert_eq!(parsed.slides[1].part_name, "ppt/slides/slide1.xml");
        assert_eq!(parsed.slides[1].shapes.len(), 1);
    }
}
