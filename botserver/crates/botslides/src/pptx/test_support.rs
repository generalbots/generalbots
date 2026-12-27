//! Builders shared by the preserve and slide-surgery tests (#3268).
//!
//! Every fixture is generated here: a real `.pptx` for these paths only needs
//! the parts the code reads (presentation list, relationships, content types,
//! slide and notes parts), so a test can state exactly the package it means.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

use super::model::{ModelShape, ModelSlide};
use super::source::SourceTexts;
use crate::ooxml::{GeometryPx, OoxmlPresentation, TextFormat};

pub(super) const PX: i64 = 12_700;

pub(super) fn text_box(
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    paragraphs: &[&str],
    tx_box: bool,
) -> String {
    let flag = if tx_box { " txBox=\"1\"" } else { "" };
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
        .collect();
    format!(
        "<p:sp><p:nvSpPr><p:cNvSpPr{flag}/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/>{body}</p:txBody></p:sp>",
        x * PX,
        y * PX,
        width * PX,
        height * PX
    )
}

fn cell(text: &str) -> String {
    format!("<a:tc><a:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></a:txBody></a:tc>")
}

pub(super) fn table(rows: &[&[&str]]) -> String {
    let grid: String = (0..rows.first().map(|row| row.len()).unwrap_or(0))
        .map(|_| "<a:gridCol w=\"127000\"/>".to_string())
        .collect();
    let body: String = rows
        .iter()
        .map(|row| {
            let cells: String = row.iter().map(|text| cell(text)).collect();
            format!("<a:tr>{cells}</a:tr>")
        })
        .collect();
    format!(
        "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"254000\" cy=\"742000\"/></p:xfrm>\
         <a:graphic><a:graphicData><a:tbl><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

pub(super) fn slide_xml(body: &str) -> String {
    format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>")
}

/// A notes page: an optional slide-image placeholder plus the speaker text.
pub(super) fn notes_xml(paragraphs: &[&str], with_image_placeholder: bool) -> String {
    let image = if with_image_placeholder {
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image\"/><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>Slide image</a:t></a:r></a:p></p:txBody></p:sp>"
    } else {
        ""
    };
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
        .collect();
    format!(
        "<p:notes><p:cSld><p:spTree>{image}\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"685800\" y=\"685800\"/><a:ext cx=\"10820400\" cy=\"5486400\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/>{body}</p:txBody></p:sp></p:spTree></p:cSld></p:notes>"
    )
}

pub(super) fn package(entries: &[(String, String)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in entries {
            zip.start_file(name.as_str(), options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

/// A full deck: slide list, relationships, content types, one part per body and
/// an optional notes page per slide.
pub(super) fn full_deck(bodies: &[&str], notes: &[Option<&str>]) -> Vec<u8> {
    deck(bodies, notes, false)
}

/// The same deck with a notes master, so a save may create a notes page (#3268).
pub(super) fn full_deck_with_notes_master(bodies: &[&str], notes: &[Option<&str>]) -> Vec<u8> {
    deck(bodies, notes, true)
}

fn deck(bodies: &[&str], notes: &[Option<&str>], with_notes_master: bool) -> Vec<u8> {
    let slide_ids: String = (0..bodies.len())
        .map(|index| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + index, 2 + index))
        .collect();
    let presentation = format!(
        "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst>{slide_ids}</p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/></p:presentation>"
    );
    let mut relationships = String::from(
        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>",
    );
    for index in 0..bodies.len() {
        relationships.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{}.xml\"/>",
            2 + index,
            index + 1
        ));
    }
    if with_notes_master {
        relationships.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>",
            2 + bodies.len()
        ));
    }
    let mut overrides = String::from(
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
    );
    let mut entries: Vec<(String, String)> = vec![
        (
            "[Content_Types].xml".to_string(),
            String::new(),
        ),
        ("ppt/presentation.xml".to_string(), presentation),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            "<p:sldMaster/>".to_string(),
        ),
    ];
    if with_notes_master {
        overrides.push_str(
            "<Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml\"/>",
        );
        entries.push((
            "ppt/notesMasters/notesMaster1.xml".to_string(),
            "<p:notesMaster/>".to_string(),
        ));
    }
    for (index, body) in bodies.iter().enumerate() {
        let number = index + 1;
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
        entries.push((
            format!("ppt/slides/slide{number}.xml"),
            slide_xml(body),
        ));
        if let Some(Some(text)) = notes.get(index) {
            let paragraphs: Vec<&str> = text.split('\n').collect();
            entries.push((
                format!("ppt/notesSlides/notesSlide{number}.xml"),
                notes_xml(&paragraphs, true),
            ));
            entries.push((
                format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels"),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"../slides/slide{number}.xml\"/></Relationships>"
                ),
            ));
            entries.push((
                format!("ppt/slides/_rels/slide{number}.xml.rels"),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide{number}.xml\"/></Relationships>"
                ),
            ));
            overrides.push_str(&format!(
                "<Override PartName=\"/ppt/notesSlides/notesSlide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>"
            ));
        }
    }
    let types = format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>"
    );
    entries[0] = ("[Content_Types].xml".to_string(), types);
    package(&entries)
}

pub(super) fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

pub(super) fn has_part(bytes: &[u8], name: &str) -> bool {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let found = archive.by_name(name).is_ok();
    found
}

/// Rebuilds a package with one text part replaced. Used only by focused tests.
pub(super) fn rewrite_part(bytes: &[u8], target: &str, update: impl FnOnce(&str) -> String) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut update = Some(update);
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(std::borrow::Cow::into_owned).unwrap_or_default();
        let mut content = String::new();
        file.read_to_string(&mut content).expect("read");
        if name == target {
            if let Some(update) = update.take() {
                content = update(&content);
            }
        }
        entries.push((name, content));
    }
    package(&entries)
}

/// Rebuilds a package without one part. Used only by focused tests.
pub(super) fn remove_part(bytes: &[u8], target: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(std::borrow::Cow::into_owned).unwrap_or_default();
        if name == target {
            continue;
        }
        let mut content = String::new();
        file.read_to_string(&mut content).expect("read");
        entries.push((name, content));
    }
    package(&entries)
}

/// Rebuilds a package with one text part added. Used only by focused tests.
pub(super) fn add_part(bytes: &[u8], target: &str, content: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(std::borrow::Cow::into_owned).unwrap_or_default();
        let mut existing = String::new();
        file.read_to_string(&mut existing).expect("read");
        if name == target {
            existing = content.to_string();
        }
        entries.push((name, existing));
    }
    if !entries.iter().any(|(name, _)| name == target) {
        entries.push((target.to_string(), content.to_string()));
    }
    package(&entries)
}

/// The entry's compressed bytes, exactly as the package stores them.
pub(super) fn raw_entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let file = archive.by_name(name).expect("part");
    let start = file.data_start().expect("data start") as usize;
    let size = file.compressed_size() as usize;
    bytes[start..start + size].to_vec()
}

pub(super) fn source_of(bytes: &[u8]) -> SourceTexts {
    SourceTexts::of(&parse(bytes))
}

fn parse(bytes: &[u8]) -> OoxmlPresentation {
    crate::ooxml::load_pptx_preserving(bytes).expect("parse")
}

pub(super) fn shape(paragraphs: &[&str], rect: (f64, f64, f64, f64)) -> ModelShape {
    styled_shape(paragraphs, rect, TextFormat::default())
}

/// The same shape with the formatting the canvas would hold for it (#3268).
pub(super) fn styled_shape(
    paragraphs: &[&str],
    rect: (f64, f64, f64, f64),
    format: TextFormat,
) -> ModelShape {
    ModelShape {
        paragraphs: paragraphs.iter().map(|text| text.to_string()).collect(),
        run_selection: None,
        rect: GeometryPx {
            x: rect.0,
            y: rect.1,
            width: rect.2,
            height: rect.3,
        },
        format,
        fill: None,
        fill_opacity: None,
        fill_change: None,
        rotation: 0.0,
    }
}

pub(super) fn model(shapes: Vec<ModelShape>) -> ModelSlide {
    model_with(shapes, &[])
}

pub(super) fn model_with(shapes: Vec<ModelShape>, notes: &[&str]) -> ModelSlide {
    let body: String = shapes
        .iter()
        .map(|shape| {
            let paragraphs: String = shape
                .paragraphs
                .iter()
                .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
                .collect();
            format!(
                "<p:sp><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>\
                 <p:txBody>{paragraphs}</p:txBody></p:sp>"
            )
        })
        .collect();
    ModelSlide {
        source_id: None,
        shapes,
        tables: Vec::new(),
        pictures: 0,
        picture_frames: Vec::new(),
        picture_rotations: Vec::new(),
        picture_signatures: Vec::new(),
        charts: 0,
        chart_rotations: Vec::new(),
        chart_data: Vec::new(),
        chart_elements: Vec::new(),
        table_rotations: Vec::new(),
        other: Vec::new(),
        other_signatures: Vec::new(),
        notes: notes.iter().map(|line| line.to_string()).collect(),
        part_xml: slide_xml(&body),
        needs_media: false,
    }
}
