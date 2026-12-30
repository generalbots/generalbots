//! Independently authored synthetic #4260 fixtures and reopen helpers.
//!
//! The complex slide carries nested groups with different transforms, two
//! matching labels in different group depths with distinct animations, a
//! paragraph target range, build order, a trigger condition, transition
//! settings, unknown extension XML and speaker notes. All helpers run the real
//! import/model/preserve path rather than asserting on source strings.

use std::collections::BTreeSet;

use super::super::import::load_pptx;
use super::super::model::{model_slides, ModelSlide};
use super::super::test_support::package;
use crate::ooxml::timing::TimingInfo;

fn shape_xml(id: u32, name: &str, x: i64, y: i64, paragraphs: &[&str]) -> String {
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
        .collect();
    format!(
        concat!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/>",
            "<p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
            "<p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/>",
            "<a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>",
            "<p:txBody><a:bodyPr/>{body}</p:txBody></p:sp>"
        ),
        id = id,
        name = name,
        x = x,
        y = y,
        body = body
    )
}

fn group_xml(id: u32, name: &str, x: i64, y: i64, children: &str) -> String {
    format!(
        concat!(
            "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/>",
            "<p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>",
            "<p:grpSpPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/>",
            "<a:ext cx=\"333000\" cy=\"444000\"/><a:chOff x=\"10\" y=\"20\"/>",
            "<a:chExt cx=\"30\" cy=\"40\"/></a:xfrm></p:grpSpPr>",
            "{children}</p:grpSp>"
        ),
        id = id,
        name = name,
        x = x,
        y = y,
        children = children
    )
}

fn slide_document(body: &str, transition: &str, timing: &str) -> String {
    format!(
        concat!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
            "<p:cSld><p:spTree>{body}</p:spTree></p:cSld>{transition}{timing}</p:sld>"
        ),
        body = body,
        transition = transition,
        timing = timing
    )
}

pub(super) fn complex_slide_document() -> String {
    let inner = shape_xml(12, "Label A", 0, 0, &["Same", "Second"]);
    let outer_children = format!(
        "{}{}",
        group_xml(11, "InnerGroup", 0, 0, &inner),
        shape_xml(13, "Label B", 12700, 0, &["Same"])
    );
    let body = format!(
        "{}{}{}",
        shape_xml(2, "Title", 0, 0, &["Timing slide"]),
        group_xml(10, "OuterGroup", 111, 222, &outer_children),
        shape_xml(25, "Unrelated footer", 0, 381000, &["Unrelated footer"])
    );
    let transition = concat!(
        "<p:transition spd=\"slow\" advTm=\"5000\" advClick=\"0\">",
        "<p:fade dir=\"out\"/></p:transition>"
    );
    let timing = concat!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>",
        "<p:par><p:cTn id=\"2\" dur=\"500\"><p:childTnLst>",
        "<p:animEffect transition=\"in\" filter=\"fade\"><p:cBhvr><p:cTn id=\"3\" dur=\"500\"/>",
        "<p:tgtEl><p:spTgt spid=\"12\"><p:txEl><p:pRg st=\"1\" end=\"1\"/></p:txEl></p:spTgt></p:tgtEl>",
        "</p:cBhvr></p:animEffect>",
        "<p:animEffect transition=\"out\" filter=\"wipe\"><p:cBhvr><p:cTn id=\"4\" dur=\"250\"/>",
        "<p:tgtEl><p:spTgt spid=\"13\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par>",
        "<p:cond evt=\"onClick\" delay=\"100\"><p:tn val=\"3\"/>",
        "<p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl></p:cond>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst>",
        "<p:bldLst><p:bldP spid=\"12\" grpId=\"0\" build=\"p\"/>",
        "<p:bldP spid=\"13\" grpId=\"1\" build=\"whole\"/></p:bldLst>",
        "<p:extLst><p:ext uri=\"{TEST-4260}\">",
        "<x:custom xmlns:x=\"urn:test\">keep-me</x:custom></p:ext></p:extLst></p:timing>"
    );
    slide_document(&body, transition, timing)
}

pub(super) fn simple_slide_document() -> String {
    let body = shape_xml(2, "Title", 0, 0, &["Q3 review"]);
    let transition = "<p:transition advClick=\"1\"><p:push/></p:transition>";
    let timing = concat!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\">",
        "<p:childTnLst><p:animEffect><p:cBhvr><p:cTn id=\"2\" dur=\"300\"/>",
        "<p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"
    );
    slide_document(&body, transition, timing)
}

fn notes_xml(text: &str) -> String {
    format!(
        concat!(
            "<p:notes><p:cSld><p:spTree><p:sp><p:nvSpPr>",
            "<p:cNvPr id=\"2\" name=\"Notes\"/><p:cNvSpPr/>",
            "<p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr>",
            "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>",
            "<a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
            "<p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody>",
            "</p:sp></p:spTree></p:cSld></p:notes>"
        ),
        text = text
    )
}

pub(super) fn deck(slides: &[String], notes: &[Option<&str>]) -> Vec<u8> {
    let slide_ids: String = (0..slides.len())
        .map(|index| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + index, 2 + index))
        .collect();
    let presentation = format!(
        concat!(
            "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
            "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">",
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "<p:sldIdLst>{slide_ids}</p:sldIdLst>",
            "<p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/>",
            "</p:presentation>"
        ),
        slide_ids = slide_ids
    );
    let mut relationships = String::from(
        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>",
    );
    for index in 0..slides.len() {
        relationships.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{}.xml\"/>",
            2 + index,
            index + 1
        ));
    }
    let mut overrides = String::from(
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
    );
    let mut entries: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), String::new()),
        ("ppt/presentation.xml".to_string(), presentation),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
            ),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            "<p:sldMaster/>".to_string(),
        ),
    ];
    for (index, slide) in slides.iter().enumerate() {
        let number = index + 1;
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
        entries.push((format!("ppt/slides/slide{number}.xml"), slide.clone()));
        if let Some(Some(text)) = notes.get(index) {
            entries.push((
                format!("ppt/notesSlides/notesSlide{number}.xml"),
                notes_xml(text),
            ));
            entries.push((
                format!("ppt/slides/_rels/slide{number}.xml.rels"),
                format!(
                    concat!(
                        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
                        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" ",
                        "Target=\"../notesSlides/notesSlide{number}.xml\"/></Relationships>"
                    ),
                    number = number
                ),
            ));
            overrides.push_str(&format!(
                "<Override PartName=\"/ppt/notesSlides/notesSlide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>"
            ));
        }
    }
    let types = format!(
        concat!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
            "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
            "<Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>"
        ),
        overrides = overrides
    );
    entries[0] = ("[Content_Types].xml".to_string(), types);
    package(&entries)
}

pub(super) fn set(values: &[u32]) -> BTreeSet<u32> {
    values.iter().copied().collect()
}

pub(super) fn model_from(original: &[u8]) -> Vec<ModelSlide> {
    let presentation = load_pptx(original).expect("import model");
    model_slides(&presentation)
}

pub(super) fn shape_with_exact(model: &ModelSlide, paragraphs: &[&str]) -> usize {
    let expected: Vec<String> = paragraphs.iter().map(|text| text.to_string()).collect();
    model
        .shapes
        .iter()
        .position(|shape| shape.paragraphs == expected)
        .unwrap_or_else(|| panic!("shape with paragraphs {expected:?} not found"))
}

pub(super) fn element(xml: &str, open: &str, close: &str) -> String {
    let start = xml.find(open).unwrap_or_else(|| panic!("missing {open}"));
    let end = xml[start..]
        .find(close)
        .map(|offset| start + offset + close.len())
        .unwrap_or_else(|| panic!("missing {close}"));
    xml[start..end].to_string()
}

pub(super) fn group_transforms(xml: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = xml[cursor..].find("<p:grpSpPr>") {
        let start = cursor + offset;
        let end = xml[start..]
            .find("</p:grpSpPr>")
            .map(|at| start + at + "</p:grpSpPr>".len())
            .unwrap_or_else(|| panic!("unterminated p:grpSpPr"));
        found.push(xml[start..end].to_string());
        cursor = end;
    }
    found
}

pub(super) fn shape_ids(xml: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = xml[cursor..].find("<p:cNvPr ") {
        let start = cursor + offset;
        let end = xml[start..]
            .find('>')
            .map(|at| start + at)
            .unwrap_or_else(|| panic!("unterminated p:cNvPr"));
        let tag = &xml[start..=end];
        if let Some(id_start) = tag.find("id=\"") {
            let value_start = id_start + 4;
            let value_end = tag[value_start..]
                .find('"')
                .map(|at| value_start + at)
                .unwrap_or_else(|| panic!("unterminated cNvPr id"));
            if let Ok(id) = tag[value_start..value_end].parse::<u32>() {
                ids.push(id);
            }
        }
        cursor = end + 1;
    }
    ids
}

pub(super) fn assert_timing_references_equal(before: &TimingInfo, after: &TimingInfo) {
    assert_eq!(before.effect_targets, after.effect_targets);
    assert_eq!(before.targets, after.targets);
    assert_eq!(before.builds, after.builds);
    assert_eq!(before.paragraph_ranges, after.paragraph_ranges);
    assert_eq!(before.paragraph_animated, after.paragraph_animated);
    assert_eq!(before.build_order, after.build_order);
    assert_eq!(before.connectors, after.connectors);
    assert_eq!(before.connector_targets, after.connector_targets);
    assert_eq!(before.triggers, after.triggers);
    assert_eq!(before.trigger_targets, after.trigger_targets);
    assert_eq!(before.timing_nodes, after.timing_nodes);
    assert_eq!(before.timing_node_targets, after.timing_node_targets);
    assert_eq!(before.timing_node_refs, after.timing_node_refs);
    assert_eq!(before.transitions, after.transitions);
}
