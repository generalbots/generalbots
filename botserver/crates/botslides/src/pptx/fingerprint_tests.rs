
use super::ReferenceFingerprints;
use std::io::{Cursor, Read, Write};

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

const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn layout_deck(layout_target: &str) -> Vec<u8> {
    let slide = concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
        "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/>",
        "<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>",
        "<p:txBody><a:p><a:r><a:t>Deck</a:t></a:r></a:p></p:txBody></p:sp>",
        "</p:spTree></p:cSld></p:sld>"
    );
    let slide_rels = format!(
        "<Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_BASE}/slideLayout\" Target=\"{layout_target}\"/>\
         <Relationship Id=\"rIdImg\" Type=\"{REL_BASE}/image\" Target=\"../media/image1.png\"/>\
         </Relationships>"
    );
    let layout1 = format!(
        "<Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rIdM\" Type=\"{REL_BASE}/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\
         </Relationships>"
    );
    let layout2 = format!(
        "<Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rIdM\" Type=\"{REL_BASE}/slideMaster\" Target=\"../slideMasters/slideMaster2.xml\"/>\
         </Relationships>"
    );
    let master1 = format!(
        "<Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rIdT\" Type=\"{REL_BASE}/theme\" Target=\"../theme/theme1.xml\"/>\
         </Relationships>"
    );
    let master2 = format!(
        "<Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rIdT\" Type=\"{REL_BASE}/theme\" Target=\"../theme/theme2.xml\"/>\
         </Relationships>"
    );
    package(&[
        ("ppt/slides/slide1.xml", slide),
        ("ppt/slides/_rels/slide1.xml.rels", slide_rels.as_str()),
        ("ppt/slideLayouts/slideLayout1.xml", "<p:sldLayout/>"),
        ("ppt/slideLayouts/slideLayout2.xml", "<p:sldLayout/>"),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            layout1.as_str(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout2.xml.rels",
            layout2.as_str(),
        ),
        ("ppt/slideMasters/slideMaster1.xml", "<p:sldMaster/>"),
        ("ppt/slideMasters/slideMaster2.xml", "<p:sldMaster/>"),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            master1.as_str(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster2.xml.rels",
            master2.as_str(),
        ),
        ("ppt/theme/theme1.xml", "<a:theme/>"),
        ("ppt/theme/theme2.xml", "<a:theme/>"),
        ("ppt/media/image1.png", "PNG"),
    ])
}

fn timing_slide(with_shape: bool, with_target: bool) -> String {
    let shape = if with_shape {
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr/><p:txBody><a:p><a:r><a:t>Timed</a:t></a:r></a:p></p:txBody></p:sp>"
    } else {
        ""
    };
    let target = if with_target {
        "<p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl>"
    } else {
        ""
    };
    format!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
         <p:cSld><p:spTree>{shape}</p:spTree></p:cSld>\
         <p:transition spd=\"slow\"/>\
         <p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>\
         <p:animEffect><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/>{target}</p:cBhvr></p:animEffect>\
         </p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"
    )
}

#[test]
fn a_swapped_layout_target_is_refused_even_when_both_layouts_exist() {
    let original = layout_deck("../slideLayouts/slideLayout1.xml");
    let swapped = layout_deck("../slideLayouts/slideLayout2.xml");
    let parts = vec!["ppt/slides/slide1.xml".to_string()];
    let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
    guards.verify(&original).expect("unchanged package verifies");
    let failure = guards
        .verify(&swapped)
        .expect_err("a swapped layout target must be refused");
    assert_eq!(failure.kind, "layout");
    assert!(
        failure.detail.contains("slideLayout1.xml")
            || failure.detail.contains("slideLayout2.xml"),
        "{failure:?}"
    );
}

#[test]
fn a_removed_timing_target_or_changed_transition_is_refused() {
    let original_xml = timing_slide(true, true);
    let removed_xml = timing_slide(false, true);
    let no_target_xml = timing_slide(true, false);
    let transition_xml = original_xml.replace("spd=\"slow\"", "spd=\"fast\"");
    let original = package(&[("ppt/slides/slide1.xml", original_xml.as_str())]);
    let removed = package(&[("ppt/slides/slide1.xml", removed_xml.as_str())]);
    let no_target = package(&[("ppt/slides/slide1.xml", no_target_xml.as_str())]);
    let transition = package(&[("ppt/slides/slide1.xml", transition_xml.as_str())]);
    let parts = vec!["ppt/slides/slide1.xml".to_string()];
    let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
    guards.verify(&original).expect("unchanged timing verifies");
    let failure = guards
        .verify(&removed)
        .expect_err("removing the animation target shape must be refused");
    assert_eq!(failure.kind, "timing");
    let failure = guards
        .verify(&no_target)
        .expect_err("changing the timing target list must be refused");
    assert_eq!(failure.kind, "timing");
    let failure = guards
        .verify(&transition)
        .expect_err("changing the transition must be refused");
    assert_eq!(failure.kind, "transition");
}

fn rewrite_entry(bytes: &[u8], target: &str, replacement: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut rebuilt = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file
            .name()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let mut content = String::new();
        file.read_to_string(&mut content).expect("read");
        if name == target {
            content = replacement.to_string();
        }
        rebuilt.push((name, content));
    }
    let borrowed: Vec<(&str, &str)> = rebuilt
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();
    package(&borrowed)
}

#[test]
fn changed_media_bytes_or_theme_part_are_refused() {
    let original = layout_deck("../slideLayouts/slideLayout1.xml");
    let parts = vec!["ppt/slides/slide1.xml".to_string()];
    let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
    let changed_theme = rewrite_entry(&original, "ppt/theme/theme1.xml", "<a:theme name=\"changed\"/>");
    let failure = guards
        .verify(&changed_theme)
        .expect_err("changed theme bytes must be refused");
    assert_eq!(failure.kind, "theme");
    let changed_media = rewrite_entry(&original, "ppt/media/image1.png", "JPG");
    let failure = guards
        .verify(&changed_media)
        .expect_err("changed shared media bytes must be refused");
    assert_eq!(failure.kind, "media");
}
