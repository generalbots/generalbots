//! D01 — independent story handles and protected boundaries.

use super::{
    build_story_map, story_kind_for_part, StoryBoundaryKind, StoryKind, StoryMapError,
    StoryNodeKind,
};

const NS: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#
);

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{body}</w:body></w:document>"#
    )
}

#[test]
fn identical_body_paragraphs_and_footer_text_have_three_independent_handles()
-> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:p><w:hyperlink r:id="rId5"><w:r><w:t>Link</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#
    );
    let doc_xml = document(body);
    let footer_xml = concat!(
        r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t>Repeated</w:t></w:r></w:p></w:ftr>"#
    );
    let map = build_story_map(&[
        ("word/document.xml", doc_xml.as_str()),
        ("word/footer1.xml", footer_xml),
    ])
    .map_err(|error| error.to_string())?;
    assert_eq!(story_kind_for_part("word/document.xml"), Some(StoryKind::Document));
    assert_eq!(story_kind_for_part("word/footer1.xml"), Some(StoryKind::Footer));

    let repeated: Vec<_> = map
        .nodes()
        .iter()
        .filter(|node| {
            node.handle.kind == StoryNodeKind::Text && node.text == "Repeated"
        })
        .collect();
    assert_eq!(repeated.len(), 3, "two body paragraphs + one footer paragraph");
    assert_eq!(repeated[0].handle.story, StoryKind::Document);
    assert_eq!(repeated[1].handle.story, StoryKind::Document);
    assert_eq!(repeated[2].handle.story, StoryKind::Footer);
    assert_ne!(repeated[0].handle, repeated[1].handle);
    assert_ne!(repeated[0].handle, repeated[2].handle);
    assert_ne!(repeated[1].handle, repeated[2].handle);
    assert_eq!(repeated[0].handle.part, "word/document.xml");
    assert_eq!(repeated[2].handle.part, "word/footer1.xml");
    assert_eq!(repeated[0].paragraph, Some(0));
    assert_eq!(repeated[1].paragraph, Some(1));
    assert_eq!(repeated[2].paragraph, Some(0), "footer coordinates restart per story");
    for node in &repeated {
        let resolved = map
            .resolve_handle(&node.handle)
            .map_err(|error| error.to_string())?;
        assert_eq!(resolved.handle, node.handle);
        assert!(resolved.editable);
    }

    let cell = map
        .nodes()
        .iter()
        .find(|node| node.handle.kind == StoryNodeKind::Text && node.text == "Cell")
        .ok_or("cell text handle missing")?;
    assert_eq!(cell.table, Some(0));
    assert_eq!(cell.row, Some(0));
    assert_eq!(cell.cell, Some(0));
    assert!(cell.paragraph.is_some());
    assert!(cell.run.is_some());
    assert!(cell.text_node.is_some());
    assert_eq!(cell.handle.path.len(), 5, "table/row/cell/paragraph/run path");
    assert!(map
        .nodes()
        .iter()
        .any(|node| node.handle.kind == StoryNodeKind::Table));

    let sections = crate::docx_fidelity::sections::section_summaries_from_document(&doc_xml);
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].headers.len(), 1);
    assert_eq!(sections[0].headers[0].rel_id, "rId1");
    let hyperlinks = crate::docx_fidelity::anchors::hyperlink_anchors(&doc_xml);
    assert_eq!(hyperlinks.len(), 1);
    assert!(hyperlinks[0].contains("rId5"));
    Ok(())
}

#[test]
fn boundaries_cover_fields_bookmarks_controls_revisions_alternate_and_unsupported()
-> Result<(), String> {
    let doc_xml = document(concat!(
        r#"<w:p><w:r><w:t>plain</w:t></w:r></w:p>"#,
        r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>inserted</w:t></w:r></w:ins></w:p>"#,
        r#"<w:p><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>"#,
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>2</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        r#"<w:sdt><w:sdtPr/><w:sdtContent><w:p><w:r><w:t>control</w:t></w:r></w:p></w:sdtContent></w:sdt>"#,
        r#"<w:p><w:bookmarkStart w:id="7" w:name="B"/><w:r><w:t>marked</w:t></w:r><w:bookmarkEnd w:id="7"/></w:p>"#,
        r#"<w:p><mc:AlternateContent><mc:Choice Requires="wps"><w:r><w:t>choice</w:t></w:r></mc:Choice></mc:AlternateContent></w:p>"#,
        r#"<w:p><w:r><w:object/></w:r></w:p>"#
    ));
    let map = build_story_map(&[("word/document.xml", doc_xml.as_str())])
        .map_err(|error| error.to_string())?;
    let kinds: Vec<StoryBoundaryKind> =
        map.boundaries().iter().map(|boundary| boundary.kind).collect();
    for wanted in [
        StoryBoundaryKind::Field,
        StoryBoundaryKind::Bookmark,
        StoryBoundaryKind::ContentControl,
        StoryBoundaryKind::TrackedChange,
        StoryBoundaryKind::AlternateContent,
        StoryBoundaryKind::Unsupported,
    ] {
        assert!(kinds.contains(&wanted), "missing boundary {wanted:?}: {kinds:?}");
    }
    let bookmark = map
        .boundaries()
        .iter()
        .find(|boundary| boundary.kind == StoryBoundaryKind::Bookmark)
        .ok_or("bookmark boundary")?;
    assert!(!bookmark.protected, "bookmark is anchored but editable inside");

    for (text, expected) in [
        ("plain", true),
        ("inserted", false),
        ("1", false),
        ("2", false),
        ("control", false),
        ("marked", true),
        ("choice", false),
    ] {
        let node = map
            .nodes()
            .iter()
            .find(|node| node.handle.kind == StoryNodeKind::Text && node.text == text)
            .ok_or_else(|| format!("text node {text:?} missing"))?;
        assert_eq!(
            node.editable, expected,
            "editable state for {text:?} inside protected markup"
        );
        assert_eq!(
            map.is_editable(&node.handle)
                .map_err(|error| error.to_string())?,
            expected
        );
    }
    Ok(())
}

#[test]
fn reused_paragraph_id_and_unresolvable_story_cannot_select_a_target() -> Result<(), String> {
    let doc_xml = document(concat!(
        r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="ONCE"><w:r><w:t>Only</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>No id</w:t></w:r></w:p>"#
    ));
    let footer_xml = concat!(
        r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">"#,
        r#"<w:p w14:paraId="ONCE"><w:r><w:t>Footer</w:t></w:r></w:p></w:ftr>"#
    );
    let map = build_story_map(&[
        ("word/document.xml", doc_xml.as_str()),
        ("word/footer1.xml", footer_xml),
    ])
    .map_err(|error| error.to_string())?;

    assert!(matches!(
        map.resolve_paragraph_id("word/document.xml", "DUP"),
        Err(StoryMapError::AmbiguousParagraphId(_))
    ));
    assert!(matches!(
        map.resolve_paragraph_id_global("DUP"),
        Err(StoryMapError::AmbiguousParagraphId(_))
    ));
    assert!(matches!(
        map.resolve_paragraph_id_global("ONCE"),
        Err(StoryMapError::AmbiguousParagraphId(_))
    ));
    let once = map
        .resolve_paragraph_id("word/document.xml", "ONCE")
        .map_err(|error| error.to_string())?;
    assert_eq!(once.kind, StoryNodeKind::Paragraph);
    assert_eq!(once.story, StoryKind::Document);
    let resolved = map
        .resolve_handle(&once)
        .map_err(|error| error.to_string())?;
    assert_eq!(resolved.paragraph_id.as_deref(), Some("ONCE"));

    assert!(matches!(
        map.resolve_paragraph_id("word/missing.xml", "ONCE"),
        Err(StoryMapError::UnresolvableStory(_))
    ));
    assert!(matches!(
        map.resolve_paragraph_id("word/document.xml", "MISSING"),
        Err(StoryMapError::UnresolvableStory(_))
    ));
    assert!(matches!(
        build_story_map(&[("word/customXml/item1.xml", "<x/>")]),
        Err(StoryMapError::UnresolvableStory(_))
    ));
    let mut wrong_story = once.clone();
    wrong_story.story = StoryKind::Header;
    assert!(matches!(
        map.resolve_handle(&wrong_story),
        Err(StoryMapError::UnresolvableStory(_))
    ));
    Ok(())
}

#[test]
fn story_map_keeps_section_bindings_and_inherited_header_footer_links_readable()
-> Result<(), String> {
    let doc_xml = document(concat!(
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rIdH"/>"#,
        r#"<w:footerReference w:type="default" r:id="rIdF"/>"#,
        r#"</w:sectPr></w:pPr><w:r><w:t>Section one</w:t></w:r></w:p>"#,
        r#"<w:p><w:hyperlink r:id="rIdLink"><w:r><w:t>Linked</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#
    ));
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rIdH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        r#"<Relationship Id="rIdLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/report" TargetMode="External"/>"#,
        r#"</Relationships>"#
    );
    let map = build_story_map(&[("word/document.xml", doc_xml.as_str())])
        .map_err(|error| error.to_string())?;
    assert!(map
        .nodes()
        .iter()
        .any(|node| node.handle.kind == StoryNodeKind::Text && node.text == "Section one"));
    assert!(map
        .nodes()
        .iter()
        .any(|node| node.handle.kind == StoryNodeKind::Text && node.text == "Linked"));

    let sections = crate::docx_fidelity::sections::section_summaries_from_document(&doc_xml);
    assert_eq!(sections.len(), 2);
    assert!(sections[1].headers.is_empty(), "second section inherits header binding");
    let bindings = crate::docx_fidelity::sections::effective_header_footer_bindings(
        &doc_xml,
        Some(rels),
    );
    let find = |section: usize, kind: &str| {
        bindings
            .iter()
            .find(|binding| binding.section == section && binding.kind == kind)
            .map(|binding| binding.target.as_str())
    };
    assert_eq!(find(0, "header"), Some("word/header1.xml"));
    assert_eq!(
        find(1, "header"),
        Some("word/header1.xml"),
        "second section keeps the inherited header target readable"
    );
    assert_eq!(find(0, "footer"), Some("word/footer1.xml"));
    assert_eq!(find(1, "footer"), Some("word/footer1.xml"));

    let hyperlinks = crate::docx_fidelity::anchors::hyperlink_anchors(&doc_xml);
    assert_eq!(hyperlinks.len(), 1);
    assert!(hyperlinks[0].contains("rIdLink"));
    Ok(())
}
