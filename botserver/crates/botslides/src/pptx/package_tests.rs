//! #4851 — server persistence and PPTX p14 section package tests.

use super::*;
use super::super::static_parts::SECTION_LIST_EXT_URI;

#[test]
fn export_writes_model_sections_and_reopen_reads_them_back() {
    let mut deck = crate::storage::create_new_presentation("owner-4851");
    let theme = deck.theme.clone();
    deck.slides = ["Title", "A", "C", "B", "D"]
        .iter()
        .map(|id| {
            let mut slide = crate::utils::create_blank_slide(&theme);
            slide.id = (*id).to_string();
            slide
        })
        .collect();
    deck.sections = vec![
        PresentationSection {
            id: "opening".to_string(),
            name: "Opening".to_string(),
            start: 0,
            start_key: Some("Title".to_string()),
            slide_ids: vec!["Title".to_string(), "A".to_string()],
        },
        PresentationSection {
            id: "results".to_string(),
            name: "Results".to_string(),
            start: 2,
            start_key: Some("C".to_string()),
            slide_ids: vec!["C".to_string(), "B".to_string(), "D".to_string()],
        },
    ];
    let bytes = super::super::export_to_pptx(&deck).expect("export deck with sections");
    let parsed = slide_sections(&bytes).expect("exported sections reopen");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].name, "Opening");
    assert_eq!(parsed[0].slide_ids.len(), 2);
    assert_eq!(parsed[1].name, "Results");
    assert_eq!(parsed[1].start, 2);
    assert_eq!(parsed[1].slide_ids.len(), 3);
    let reopened = super::super::load_pptx(&bytes).expect("reopen exported deck");
    assert_eq!(reopened.sections.len(), 2);
    assert_eq!(reopened.sections[1].name, "Results");
    assert_eq!(reopened.sections[1].slide_ids.len(), 3);
}

#[test]
fn preserving_patch_keeps_unrelated_extensions_and_maps_persistent_slide_ids() {
    let presentation = format!(
        "<p:presentation xmlns:p=\"{PRESENTATION_NS}\" xmlns:r=\"{OFFICE_REL_NS}\" \
         xmlns:p14=\"{SECTION_LIST_NS}\">\
         <p:sldIdLst>\
         <p:sldId id=\"257\" r:id=\"rId2\"/>\
         <p:sldId id=\"256\" r:id=\"rId1\"/>\
         <p:sldId id=\"258\" r:id=\"rId3\"/>\
         </p:sldIdLst>\
         <p:extLst>\
         <p:ext uri=\"{{11111111-2222-3333-4444-555555555555}}\"><x:keep xmlns:x=\"urn:keep\"/></p:ext>\
         <p:ext uri=\"{SECTION_LIST_EXT_URI}\"><p14:sectionLst>\
         <p14:section name=\"Old\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section>\
         </p14:sectionLst></p:ext></p:extLst></p:presentation>"
    );
    let refs = vec![
        super::SlideRef {
            part: "ppt/slides/slide2.xml".to_string(),
            presentation_id: Some("257".to_string()),
            relationship_id: Some("rId2".to_string()),
        },
        super::SlideRef {
            part: "ppt/slides/slide1.xml".to_string(),
            presentation_id: Some("256".to_string()),
            relationship_id: Some("rId1".to_string()),
        },
        super::SlideRef {
            part: "ppt/slides/slide3.xml".to_string(),
            presentation_id: Some("258".to_string()),
            relationship_id: Some("rId3".to_string()),
        },
    ];
    let sections = vec![
        PresentationSection {
            id: "opening".to_string(),
            name: "Opening".to_string(),
            start: 0,
            start_key: None,
            slide_ids: vec![refs[0].key(), refs[1].key()],
        },
        PresentationSection {
            id: "results".to_string(),
            name: "Results".to_string(),
            start: 2,
            start_key: None,
            slide_ids: vec![refs[2].key()],
        },
    ];
    let updated = crate::pptx::sections::presentation_xml_with_sections(
        &presentation,
        &refs,
        &sections,
    )
    .expect("update sections");
    assert!(updated.contains("<x:keep xmlns:x=\"urn:keep\"/>"), "{updated}");
    assert!(updated.contains("name=\"Opening\""), "{updated}");
    assert!(updated.contains("name=\"Results\""), "{updated}");
    assert!(!updated.contains("name=\"Old\""), "{updated}");
    assert!(
        updated.contains("<p14:sldId id=\"257\"/><p14:sldId id=\"256\"/>"),
        "{updated}"
    );
    assert!(updated.contains("<p14:sldId id=\"258\"/>"), "{updated}");
}

#[test]
fn section_helpers_keep_membership_across_insert_reorder_and_delete() {
    let theme = crate::utils::create_default_theme();
    let make = |id: &str| {
        let mut slide = crate::utils::create_blank_slide(&theme);
        slide.id = id.to_string();
        slide
    };
    let slides = vec![make("Title"), make("A"), make("B"), make("C"), make("D")];
    let sections = vec![
        PresentationSection {
            id: "opening".to_string(),
            name: "Opening".to_string(),
            start: 0,
            start_key: Some("Title".to_string()),
            slide_ids: Vec::new(),
        },
        PresentationSection {
            id: "results".to_string(),
            name: "Results".to_string(),
            start: 2,
            start_key: Some("B".to_string()),
            slide_ids: Vec::new(),
        },
    ];
    let reordered = vec![
        make("Title"),
        make("A"),
        make("C"),
        make("B"),
        make("D"),
    ];
    let synced = crate::sections::normalize_after_reorder(&reordered, &sections)
        .expect("reorder sync");
    assert_eq!(synced[0].slide_ids, vec!["Title", "A"]);
    assert_eq!(synced[1].slide_ids, vec!["C", "B", "D"]);
    assert_eq!(synced[1].start, 2);

    let with_cover = vec![
        make("Cover"),
        make("Title"),
        make("A"),
        make("C"),
        make("B"),
        make("D"),
    ];
    let inserted = crate::sections::after_insert(&with_cover, &synced, 0, "Cover")
        .expect("insert at head");
    assert_eq!(inserted[0].slide_ids[0], "Cover");

    let removed = crate::sections::after_delete(
        &reordered,
        &[make("Title"), make("A"), make("C"), make("B")],
        &synced,
        "D",
    )
    .expect("delete slide");
    assert_eq!(removed[1].slide_ids, vec!["C", "B"]);
}

#[test]
fn invalid_section_lists_are_rejected_without_changing_input() {
    let theme = crate::utils::create_default_theme();
    let mut slide = crate::utils::create_blank_slide(&theme);
    slide.id = "A".to_string();
    let slides = vec![slide];
    let duplicate = vec![
        PresentationSection {
            id: "dup".to_string(),
            name: "One".to_string(),
            start: 0,
            start_key: Some("A".to_string()),
            slide_ids: vec!["A".to_string()],
        },
        PresentationSection {
            id: "dup".to_string(),
            name: "Two".to_string(),
            start: 0,
            start_key: Some("A".to_string()),
            slide_ids: vec!["A".to_string()],
        },
    ];
    assert_eq!(
        crate::sections::normalize_requested(&slides, &duplicate).expect_err("duplicate section id"),
        "duplicate-section-id"
    );
    let unknown = vec![PresentationSection {
        id: "opening".to_string(),
        name: "Opening".to_string(),
        start: 0,
        start_key: Some("missing".to_string()),
        slide_ids: vec!["missing".to_string()],
    }];
    assert_eq!(
        crate::sections::normalize_requested(&slides, &unknown).expect_err("unknown slide id"),
        "unknown-slide-id"
    );
}
