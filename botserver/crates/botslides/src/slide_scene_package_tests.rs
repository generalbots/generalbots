use super::*;
use botooxml::display_list::Rect;
use botooxml::scene::{SceneError, ShapeOrigin, UnsupportedKind};
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn rels(items: &[(&str, &str, &str)]) -> String {
    let mut out = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (id, kind, target) in items {
        out.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\"/>"
        ));
    }
    out.push_str("</Relationships>");
    out
}

fn package(entries: &[(&str, String)]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated);
        for (name, content) in entries {
            zip.start_file(*name, options).expect("start entry");
            zip.write_all(content.as_bytes()).expect("write entry");
        }
        zip.finish().expect("finish package");
    }
    buffer.into_inner()
}

fn theme_xml() -> String {
    r##"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Aurora"><a:themeElements><a:clrScheme name="Aurora"><a:dk1><a:srgbClr val="101820"/></a:dk1><a:lt1><a:srgbClr val="FAFBFD"/></a:lt1><a:dk2><a:srgbClr val="334155"/></a:dk2><a:lt2><a:srgbClr val="E2E8F0"/></a:lt2><a:accent1><a:srgbClr val="2563EB"/></a:accent1><a:accent2><a:srgbClr val="DC2626"/></a:accent2></a:clrScheme><a:fontScheme name="Aurora"><a:majorFont><a:latin typeface="Aptos Display"/></a:majorFont><a:minorFont><a:latin typeface="Aptos"/></a:minorFont></a:fontScheme><a:fmtScheme name="Aurora"><a:fillStyleLst/><a:lnStyleLst/><a:effectStyleLst/><a:bgFillStyleLst/></a:fmtScheme></a:themeElements></a:theme>"##.to_string()
}

fn master_xml() -> String {
    r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld name="Aurora Master"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="Master Footer"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="7620000"/><a:ext cx="2540000" cy="254000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="2563EB"/></a:solidFill></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Footer</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Master Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="1016000"/><a:ext cx="10160000" cy="1270000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p/></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:sldMaster>"##.to_string()
}

fn layout_xml() -> String {
    r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="title" showMasterSp="1"><p:cSld name="Title Layout"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="Layout Rule"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="1524000"/><a:ext cx="2540000" cy="127000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="DC2626"/></a:solidFill></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Layout Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="1016000"/><a:ext cx="10160000" cy="1270000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="3600" b="1"><a:solidFill><a:srgbClr val="101820"/></a:solidFill><a:latin typeface="Aptos Display"/></a:defRPr></a:lvl1pPr></a:lstStyle><a:p/></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="Layout Body"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="2540000"/><a:ext cx="7620000" cy="3810000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:srgbClr val="101820"/></a:solidFill><a:latin typeface="Aptos"/></a:defRPr></a:lvl1pPr></a:lstStyle><a:p/></p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"##.to_string()
}

fn slide_xml(body: &str, extra: &str) -> String {
    format!(
        r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{body}</p:spTree></p:cSld>{extra}</p:sld>"##
    )
}

fn fixture_pptx() -> Vec<u8> {
    let presentation = r##"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst><p:sldSz cx="16256000" cy="9144000"/><p:notesSz cx="6858000" cy="12192000"/></p:presentation>"##.to_string();
    let title_shape = r##"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Inherited title</a:t></a:r></a:p></p:txBody></p:sp>"##;
    let body_shape = r##"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Body copy</a:t></a:r></a:p></p:txBody></p:sp>"##;
    let entries: Vec<(&str, String)> = vec![
        (
            "[Content_Types].xml",
            r##"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"##.to_string(),
        ),
        ("ppt/presentation.xml", presentation),
        (
            "ppt/_rels/presentation.xml.rels",
            rels(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "slide", "slides/slide1.xml"),
                ("rId3", "slide", "slides/slide2.xml"),
                ("rId4", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/slideMasters/slideMaster1.xml", master_xml()),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels(&[
                ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rId2", "theme", "../theme/theme1.xml"),
            ]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", layout_xml()),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ),
        ("ppt/theme/theme1.xml", theme_xml()),
        (
            "ppt/slides/slide1.xml",
            slide_xml(title_shape, "<p:transition><p:fade/></p:transition>"),
        ),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
        ("ppt/slides/slide2.xml", slide_xml(body_shape, "")),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
    ];
    package(&entries)
}

#[test]
fn package_scan_maps_placeholders_inherited_art_theme_and_static_transition() {
    let bytes = fixture_pptx();
    let scenes = compose_presentation_scenes_from_pptx(&bytes, &SlideSceneOptions::default())
        .expect("compose package");
    assert_eq!(scenes.slides.len(), 2);
    assert_eq!(scenes.width_css_px, 1280.0);
    assert_eq!(scenes.height_css_px, 720.0);
    assert_eq!(scenes.theme_font_family, "Aptos");

    let first = &scenes.slides[0].scene;
    assert_eq!(first.theme_font_family, "Aptos");
    assert_eq!(first.slide_name, "Slide 1");
    assert!(first.validate().is_ok());
    assert!(first
        .shapes
        .iter()
        .any(|shape| shape.origin == ShapeOrigin::Master && shape.name == "Master Footer"));
    assert!(first
        .shapes
        .iter()
        .any(|shape| shape.origin == ShapeOrigin::Layout && shape.name == "Layout Rule"));
    let title = first
        .shapes
        .iter()
        .find(|shape| {
            shape
                .text_box
                .as_ref()
                .is_some_and(|text| text.paragraphs.iter().any(|line| line == "Inherited title"))
        })
        .expect("title placeholder shape");
    assert_eq!(title.origin, ShapeOrigin::Slide);
    let placeholder = title.placeholder.as_ref().expect("title placeholder");
    assert_eq!(placeholder.kind, "title");
    assert_eq!(title.authored_bounds_css_px, Rect::new(100.0, 80.0, 800.0, 100.0));
    let text = title.text_box.as_ref().expect("title text box");
    assert_eq!(text.format.font_family.as_deref(), Some("Aptos Display"));
    assert!((text.format.font_size_css_px.unwrap_or_default() - 48.0).abs() < 0.01);
    assert!(text.format.bold);
    assert!(first
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.kind == UnsupportedKind::Animation
            && diagnostic.source == "slide-transition"
            && diagnostic.preserved));
    assert_eq!(
        first.validate_animation_playback(true),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );

    let second = &scenes.slides[1].scene;
    assert_eq!(second.slide_name, "Slide 2");
    let body = second
        .shapes
        .iter()
        .find(|shape| {
            shape
                .text_box
                .as_ref()
                .is_some_and(|text| text.paragraphs.iter().any(|line| line == "Body copy"))
        })
        .expect("body placeholder shape");
    let body_placeholder = body.placeholder.as_ref().expect("body placeholder");
    assert_eq!(body_placeholder.kind, "body");
    assert_eq!(body_placeholder.idx, Some(1));
    assert_eq!(body.authored_bounds_css_px, Rect::new(100.0, 200.0, 600.0, 300.0));
    assert!(!second
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.kind == UnsupportedKind::Animation));

    let json = serde_json::to_value(&scenes.geometry()).expect("serialize geometry");
    assert_eq!(json["slides"].as_array().map(Vec::len), Some(2));
    let shapes = json["slides"][0]["shapes"].as_array().expect("json shapes");
    assert!(shapes
        .iter()
        .any(|shape| shape["placeholder"]["kind"] == "title"));
    assert!(shapes.iter().any(|shape| shape["origin"] == "master"));
    assert!(shapes.iter().any(|shape| shape["origin"] == "layout"));
    assert_eq!(
        json["slides"][0]["diagnostics"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["source"] == "slide-transition"))
            .map(|item| item["kind"].clone()),
        Some(serde_json::json!("animation"))
    );
}
