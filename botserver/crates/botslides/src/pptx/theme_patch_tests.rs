use super::*;

#[test]
fn surgery_changes_only_rgb_value_and_keeps_aliases() -> Result<(), String> {
    let xml = "<x:theme xmlns:x='http://schemas.openxmlformats.org/drawingml/2006/main'><x:themeElements><x:clrScheme name='original'><x:accent1><x:srgbClr val = '336699'/></x:accent1><x:accent2><x:srgbClr val='CC0000'/></x:accent2></x:clrScheme><x:fontScheme name='untouched'/></x:themeElements></x:theme>";
    assert_eq!(
        patch_theme_xml(xml, "accent1", "#228855")?,
        xml.replace("336699", "228855")
    );
    Ok(())
}
#[test]
fn refuses_transforms_unsupported_and_duplicate_slots() {
    for body in [
        "<a:sysClr val='window'/>",
        "<a:srgbClr val='336699'><a:lumMod val='50000'/></a:srgbClr>",
        "<a:srgbClr val='336699'/><a:srgbClr val='112233'/>",
    ] {
        let xml = format!("<a:theme xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><a:clrScheme><a:accent1>{body}</a:accent1></a:clrScheme></a:theme>");
        assert!(patch_theme_xml(&xml, "accent1", "228855").is_err());
    }
}

fn fixture_entries() -> Vec<(String, String)> {
    fn rel(kind: &str, target: &str) -> String {
        format!("<Relationships xmlns='http://schemas.openxmlformats.org/package/2006/relationships'><Relationship Id='rId1' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}' Target='{target}'/></Relationships>")
    }
    let mut entries: Vec<(String, String)> = Vec::new();
    entries.push(("ppt/presentation.xml".to_string(), "<p:presentation xmlns:p='http://schemas.openxmlformats.org/presentationml/2006/main' xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships'><p:sldMasterIdLst><p:sldMasterId id='2147483648' r:id='m1'/><p:sldMasterId id='2147483649' r:id='m2'/></p:sldMasterIdLst><p:sldIdLst><p:sldId id='256' r:id='s1'/><p:sldId id='257' r:id='s2'/><p:sldId id='258' r:id='s3'/></p:sldIdLst><p:sldSz cx='9144000' cy='5143500'/></p:presentation>".to_string()));
    let mut presentation_rels =
        "<Relationships xmlns='http://schemas.openxmlformats.org/package/2006/relationships'>"
            .to_string();
    let mut content_types = "<Types xmlns='http://schemas.openxmlformats.org/package/2006/content-types'><Default Extension='rels' ContentType='application/vnd.openxmlformats-package.relationships+xml'/><Default Extension='xml' ContentType='application/xml'/><Override PartName='/ppt/presentation.xml' ContentType='application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml'/>".to_string();
    for n in 1..=3 {
        presentation_rels.push_str(&format!("<Relationship Id='s{n}' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide' Target='slides/slide{n}.xml'/>"));
        content_types.push_str(&format!("<Override PartName='/ppt/slides/slide{n}.xml' ContentType='application/vnd.openxmlformats-officedocument.presentationml.slide+xml'/>"));
    }
    for n in 1..=2 {
        presentation_rels.push_str(&format!("<Relationship Id='m{n}' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster' Target='slideMasters/slideMaster{n}.xml'/>"));
        for (directory, stem, kind) in [
            ("slideMasters", "slideMaster", "slideMaster"),
            ("slideLayouts", "slideLayout", "slideLayout"),
            ("theme", "theme", "theme"),
        ] {
            let content_type = if kind == "theme" {
                "application/vnd.openxmlformats-officedocument.theme+xml".to_string()
            } else {
                format!("application/vnd.openxmlformats-officedocument.presentationml.{kind}+xml")
            };
            content_types.push_str(&format!("<Override PartName='/ppt/{directory}/{stem}{n}.xml' ContentType='{content_type}'/>"));
        }
    }
    presentation_rels.push_str("</Relationships>");
    content_types.push_str("</Types>");
    entries.push((
        "ppt/_rels/presentation.xml.rels".to_string(),
        presentation_rels,
    ));
    entries.push(("[Content_Types].xml".to_string(), content_types));
    entries.push((
        "_rels/.rels".to_string(),
        rel("officeDocument", "ppt/presentation.xml"),
    ));
    for (number, color) in [(1, "336699"), (2, "AA5500")] {
        entries.push((format!("ppt/theme/theme{number}.xml"), format!("<a:theme xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><a:themeElements><a:clrScheme name='test'><a:accent1><a:srgbClr val='{color}'/></a:accent1></a:clrScheme></a:themeElements></a:theme>")));
        entries.push((
            format!("ppt/slideMasters/slideMaster{number}.xml"),
            "<p:sldMaster xmlns:p='http://schemas.openxmlformats.org/presentationml/2006/main' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><p:cSld><p:spTree/></p:cSld></p:sldMaster>".to_string(),
        ));
        entries.push((
            format!("ppt/slideMasters/_rels/slideMaster{number}.xml.rels"),
            rel("theme", &format!("../theme/theme{number}.xml")),
        ));
        entries.push((
            format!("ppt/slideLayouts/slideLayout{number}.xml"),
            "<p:sldLayout xmlns:p='http://schemas.openxmlformats.org/presentationml/2006/main' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><p:cSld><p:spTree/></p:cSld></p:sldLayout>".to_string(),
        ));
        entries.push((
            format!("ppt/slideLayouts/_rels/slideLayout{number}.xml.rels"),
            rel(
                "slideMaster",
                &format!("../slideMasters/slideMaster{number}.xml"),
            ),
        ));
    }
    for number in 1..=3 {
        let layout = if number == 3 { 2 } else { 1 };
        let fill = if number == 2 {
            "<a:srgbClr val='CC0000'/>"
        } else {
            "<a:schemeClr val='accent1'/>"
        };
        entries.push((format!("ppt/slides/slide{number}.xml"), format!("<p:sld xmlns:p='http://schemas.openxmlformats.org/presentationml/2006/main' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><p:cSld><p:spTree><p:sp><p:spPr><a:solidFill>{fill}</a:solidFill></p:spPr></p:sp></p:spTree></p:cSld></p:sld>")));
        entries.push((
            format!("ppt/slides/_rels/slide{number}.xml.rels"),
            rel(
                "slideLayout",
                &format!("../slideLayouts/slideLayout{layout}.xml"),
            ),
        ));
    }
    entries.push((
        "ppt/notesSlides/notesSlide1.xml".to_string(),
        "<p:notes xmlns:p='http://schemas.openxmlformats.org/presentationml/2006/main' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main'><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>private notes unchanged</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>".to_string(),
    ));
    entries
}

#[test]
fn three_slide_production_graph_and_package_round_trip() -> Result<(), String> {
    use crate::pptx::MasterChain;
    use botslides_core::theme::resolve_theme_accent;
    use std::io::{Cursor, Read};
    let entries = fixture_entries();
    let original = crate::pptx::test_support::package(&entries);
    let snapshot = MasterChain::theme_snapshot_from_package(&original, 7)?;
    let edit = ThemeAccentEdit {
        clear_slide_override: None,
        revision: 7,
        theme_id: "ppt/theme/theme1.xml".to_string(),
        token: "accent1".to_string(),
        color: "228855".to_string(),
    };
    let preview = resolve_theme_accent(&snapshot, &edit).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    assert_eq!(preview.values["ppt/slides/slide2.xml"].color, "#CC0000");
    assert_eq!(preview.values["ppt/slides/slide3.xml"].color, "#AA5500");
    let patched = MasterChain::prepare_theme_package(&original, 7, &[edit])?;
    let reopened = MasterChain::theme_snapshot_from_package(&patched, 8)?;
    assert_eq!(
        reopened.themes["ppt/theme/theme1.xml"]["accent1"],
        "#228855"
    );
    let clear = ThemeAccentEdit {
        revision: 8,
        theme_id: "ppt/theme/theme1.xml".to_string(),
        token: "accent1".to_string(),
        color: "228855".to_string(),
        clear_slide_override: Some("ppt/slides/slide2.xml".to_string()),
    };
    let cleared = MasterChain::prepare_theme_package(&patched, 8, &[clear])?;
    let cleared_graph = MasterChain::theme_snapshot_from_package(&cleared, 9)?;
    assert!(cleared_graph.slides["ppt/slides/slide2.xml"]
        .overrides
        .is_empty());
    let clear_preview = resolve_theme_accent(
        &cleared_graph,
        &ThemeAccentEdit {
            revision: 9,
            theme_id: "ppt/theme/theme1.xml".to_string(),
            token: "accent1".to_string(),
            color: "228855".to_string(),
            clear_slide_override: None,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(clear_preview.values["ppt/slides/slide2.xml"].owner, "theme");
    assert_eq!(
        clear_preview.values["ppt/slides/slide2.xml"].color,
        "#228855"
    );
    let mut clear_archive =
        zip::ZipArchive::new(Cursor::new(&cleared)).map_err(|e| e.to_string())?;
    for (name, source) in &entries {
        let mut actual = String::new();
        clear_archive
            .by_name(name)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut actual)
            .map_err(|e| e.to_string())?;
        let expected = if name == "ppt/theme/theme1.xml" {
            source.replace("336699", "228855")
        } else if name == "ppt/slides/slide2.xml" {
            source.replace(
                "<a:srgbClr val='CC0000'/>",
                "<a:schemeClr val=\"accent1\"/>",
            )
        } else {
            source.clone()
        };
        assert_eq!(
            actual, expected,
            "clearing changed only owning fill and selected theme"
        );
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(patched)).map_err(|e| e.to_string())?;
    for (name, source) in entries {
        let mut actual = String::new();
        archive
            .by_name(&name)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut actual)
            .map_err(|e| e.to_string())?;
        assert_eq!(
            actual,
            if name == "ppt/theme/theme1.xml" {
                source.replace("336699", "228855")
            } else {
                source
            }
        );
    }
    Ok(())
}

#[path = "theme_source_tests.rs"]
mod source_regressions;
