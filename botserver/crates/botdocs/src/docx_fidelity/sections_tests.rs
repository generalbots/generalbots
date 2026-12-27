//! Behavioral tests for #4258 section summaries, page spans, inheritance and
//! diagnostics. Fixtures are independently authored synthetic XML.

use std::collections::BTreeMap;

use super::*;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn document(body: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body>{body}</w:body></w:document>"#)
}

#[test]
fn section_summaries_preserve_reference_order_inheritance_and_page_metrics() -> Result<(), String> {
    let doc = document(concat!(
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rId10"/>"#,
        r#"<w:headerReference w:type="even" r:id="rId11"/>"#,
        r#"<w:footerReference w:type="first" r:id="rId20"/>"#,
        r#"<w:titlePg/><w:pgSz w:w="12240" w:h="15840"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
        r#"<w:cols w:num="1"/><w:pgNumType w:fmt="lowerRoman" w:start="1"/>"#,
        r#"<w:type w:val="nextPage"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rId12"/>"#,
        r#"<w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/>"#,
        r#"<w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720"/>"#,
        r#"<w:cols w:num="2"/><w:pgNumType w:fmt="decimal" w:start="1"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:footerReference w:type="default" r:id="rId21"/>"#,
        r#"<w:pgSz w:w="12240" w:h="15840"/>"#,
        r#"<w:type w:val="nextPage"/></w:sectPr>"#,
    ));
    let sections = section_summaries_from_document(&doc);
    assert_eq!(sections.len(), 3, "all three raw section breaks are preserved");

    let first = &sections[0];
    assert_eq!(
        first.headers,
        vec![
            HeaderFooterRef {
                reference_type: "default".to_string(),
                rel_id: "rId10".to_string()
            },
            HeaderFooterRef {
                reference_type: "even".to_string(),
                rel_id: "rId11".to_string()
            }
        ],
        "header reference order must not be sorted or deduplicated"
    );
    assert_eq!(first.footers.len(), 1);
    assert_eq!(first.footers[0].reference_type, "first");
    assert_eq!(first.footers[0].rel_id, "rId20");
    assert!(first.title_page);
    assert_eq!(first.page_width.as_deref(), Some("12240"));
    assert_eq!(first.page_height.as_deref(), Some("15840"));
    assert_eq!(first.page_format.as_deref(), Some("lowerRoman"));
    assert_eq!(first.page_start.as_deref(), Some("1"));
    assert!(first
        .page_numbering
        .as_deref()
        .unwrap_or_default()
        .contains("lowerRoman"));
    assert!(first
        .page_size_xml
        .as_deref()
        .unwrap_or_default()
        .contains("12240"));
    assert!(first
        .columns_xml
        .as_deref()
        .unwrap_or_default()
        .contains(r#"w:num="1""#));
    assert!(first.margins.as_deref().unwrap_or_default().contains("1440"));
    assert!(first.raw_xml.contains("</w:sectPr>"));

    let second = &sections[1];
    assert_eq!(second.headers.len(), 1, "omitted variants are not materialized");
    assert_eq!(second.headers[0].rel_id, "rId12");
    assert!(second.footers.is_empty(), "omitted footer encodes inheritance");
    assert!(!second.title_page);
    assert_eq!(second.orientation.as_deref(), Some("landscape"));
    assert_eq!(second.columns.as_deref(), Some("2"));

    let third = &sections[2];
    assert!(third.headers.is_empty(), "linked header must stay omitted");
    assert_eq!(third.footers.len(), 1);
    assert_eq!(third.footers[0].rel_id, "rId21");
    assert!(third.raw_xml.contains(r#"w:val="nextPage""#));

    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId10" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
        <Relationship Id="rId11" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/>
        <Relationship Id="rId12" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header3.xml"/>
        <Relationship Id="rId20" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
        <Relationship Id="rId21" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer2.xml"/>
    </Relationships>"#;
    let bindings = effective_header_footer_bindings(&doc, Some(rels));
    let find = |section: usize, kind: &str, variant: &str| {
        bindings
            .iter()
            .find(|binding| {
                binding.section == section && binding.kind == kind && binding.variant == variant
            })
            .map(|binding| binding.target.clone())
    };
    assert_eq!(
        find(0, "header", "even").as_deref(),
        Some("word/header2.xml"),
        "even header is explicit in section 1"
    );
    assert_eq!(
        find(1, "header", "even").as_deref(),
        Some("word/header2.xml"),
        "section 2 inherits the even header from section 1"
    );
    assert_eq!(
        find(1, "header", "default").as_deref(),
        Some("word/header3.xml")
    );
    assert_eq!(
        find(2, "header", "default").as_deref(),
        Some("word/header3.xml"),
        "section 3 omits its header so it inherits section 2's header"
    );
    assert_eq!(
        find(2, "footer", "default").as_deref(),
        Some("word/footer2.xml")
    );
    Ok(())
}

#[test]
fn section_page_ranges_follow_page_breaks_section_breaks_and_last_rendered_breaks() {
    let doc = document(concat!(
        r#"<w:p><w:r><w:t>front 1</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:t>front 2</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgNumType w:fmt="lowerRoman" w:start="1"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>body 1</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:t>body 2</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgNumType w:fmt="decimal" w:start="1"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:lastRenderedPageBreak/><w:t>appendix 1</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    ));
    let ranges = section_page_ranges(&doc);
    assert_eq!(ranges.len(), 3);
    assert_eq!((ranges[0].first_page, ranges[0].last_page), (1, 2));
    assert_eq!((ranges[1].first_page, ranges[1].last_page), (3, 4));
    assert_eq!((ranges[2].first_page, ranges[2].last_page), (5, 6));
    let sections = section_summaries_from_document(&doc);
    assert_eq!(sections[0].page_format.as_deref(), Some("lowerRoman"));
    assert_eq!(sections[1].page_start.as_deref(), Some("1"));
}

#[test]
fn validate_section_relationships_reports_section_and_page_numbers() -> Result<(), String> {
    let doc = document(concat!(
        r#"<w:p><w:r><w:br w:type="page"/><w:t>first</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rIdH"/>"#,
        r#"<w:footerReference w:type="default" r:id="rIdF"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdH2"/></w:sectPr>"#,
    ));
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rIdH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="header1.xml"/>
        <Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
    </Relationships>"#;
    let mut parts = BTreeMap::new();
    parts.insert(
        "word/header1.xml".to_string(),
        b"<w:hdr xmlns:w=\"w\"><w:p/></w:hdr>".to_vec(),
    );
    parts.insert(
        "word/footer1.xml".to_string(),
        b"<w:document xmlns:w=\"w\"><w:body/></w:document>".to_vec(),
    );
    let errors = match validate_section_relationships(&doc, Some(rels), &parts) {
        Ok(()) => return Err("broken references must be rejected".to_string()),
        Err(errors) => errors,
    };
    let joined = errors.join("\n");
    assert!(
        joined.contains("section 1 default header reference rIdH")
            && joined.contains("points at relationship type")
            && joined.contains("section 1 (pages 1-2"),
        "wrong relationship type must name section and pages: {joined}"
    );
    assert!(
        joined.contains("section 1 default footer reference rIdF")
            && joined.contains("instead of ftr")
            && joined.contains("pages 1-2"),
        "wrong root must name section and pages: {joined}"
    );
    assert!(
        joined.contains("section 2 default header reference rIdH2")
            && joined.contains("has no relationship")
            && joined.contains("pages 3-3"),
        "missing relationship must name section and page: {joined}"
    );

    let bad_rels = rels.replace("Target=\"header1.xml\"", "Target=\"header9.xml\"");
    let errors = match validate_section_relationships(&doc, Some(bad_rels.as_str()), &parts) {
        Ok(()) => return Err("missing target must be rejected".to_string()),
        Err(errors) => errors,
    };
    let joined = errors.join("\n");
    assert!(
        joined.contains("targets missing part word/header9.xml")
            && joined.contains("section 1")
            && joined.contains("pages 1-2"),
        "missing target must name section and pages: {joined}"
    );
    Ok(())
}

#[test]
fn wrong_but_valid_footer_substitution_reports_affected_section_and_pages() {
    let doc = document(concat!(
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:footerReference w:type="default" r:id="rIdF1"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>body one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:t>body two</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:footerReference w:type="default" r:id="rIdF2"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>appendix inherits footer</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    ));
    let good_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
        <Relationship Id="rIdF2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer2.xml"/>
        <Relationship Id="rIdF3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer3.xml"/>
    </Relationships>"#;
    let bad_rels = good_rels.replace("Target=\"footer2.xml\"", "Target=\"footer3.xml\"");
    let mut parts = BTreeMap::new();
    for name in ["word/footer1.xml", "word/footer2.xml", "word/footer3.xml"] {
        parts.insert(
            name.to_string(),
            b"<w:ftr xmlns:w=\"w\"><w:p/></w:ftr>".to_vec(),
        );
    }
    assert!(
        validate_section_relationships(&doc, Some(&bad_rels), &parts).is_ok(),
        "the substituted footer is structurally valid: existing ftr part and footer relationship"
    );
    let errors = compare_header_footer_bindings(&doc, Some(good_rels), &doc, Some(&bad_rels));
    let joined = errors.join("\n");
    assert!(
        joined.contains("section 2 footer default binding changed")
            && joined.contains("footer2.xml")
            && joined.contains("footer3.xml")
            && joined.contains("pages 2-3"),
        "section 2 footer swap must report section and pages: {joined}"
    );
    assert!(
        joined.contains("section 3 footer default binding changed")
            && joined.contains("pages 4-4"),
        "inherited footer in section 3 must be reported too: {joined}"
    );
}

#[test]
fn compare_section_summaries_rejects_orphan_breaks_resets_and_variant_drift() {
    let before = section_summaries_from_document(&document(concat!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
        r#"<w:titlePg/><w:pgNumType w:start="1" w:fmt="decimal"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    )));
    let after_orphan = section_summaries_from_document(&document(concat!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
        r#"<w:titlePg/><w:pgNumType w:start="1" w:fmt="decimal"/></w:sectPr></w:pPr></w:p>"#,
    )));
    let errors = compare_section_summaries(&before, &after_orphan);
    assert!(
        errors.iter().any(|error| error.contains("section count changed from 2 to 1")),
        "orphan section break must be rejected: {errors:?}"
    );

    let after_reset = section_summaries_from_document(&document(concat!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
        r#"<w:titlePg/><w:pgNumType w:start="5" w:fmt="decimal"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    )));
    let errors = compare_section_summaries(&before, &after_reset);
    assert!(
        errors.iter().any(|error| error.contains("section 0 page numbering changed")),
        "wrong page-number reset must be rejected: {errors:?}"
    );

    let after_variant = section_summaries_from_document(&document(concat!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="even" r:id="rId1"/>"#,
        r#"<w:pgNumType w:start="1" w:fmt="decimal"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    )));
    let errors = compare_section_summaries(&before, &after_variant);
    let joined = errors.join("\n");
    assert!(
        joined.contains("header references changed") && joined.contains("titlePg changed"),
        "swapped variant and titlePg drift must be rejected: {joined}"
    );
}

#[test]
fn section_page_ranges_ignore_textbox_fallback_and_deleted_breaks() {
    let doc = document(concat!(
        r#"<w:p><w:r><w:t>front</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:drawing><wps:txbx><w:txbxContent>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:lastRenderedPageBreak/>"#,
        r#"<w:t>box</w:t></w:r></w:p>"#,
        r#"</w:txbxContent></wps:txbx></w:drawing></w:r></w:p>"#,
        r#"<mc:AlternateContent><mc:Choice Requires="wps">"#,
        r#"<w:p><w:r><w:t>choice</w:t></w:r></w:p></mc:Choice>"#,
        r#"<mc:Fallback><w:p><w:r><w:br w:type="page"/>"#,
        r#"<w:lastRenderedPageBreak/></w:r></w:p></mc:Fallback></mc:AlternateContent>"#,
        r#"<w:p><w:del><w:r><w:br w:type="page"/></w:r></w:del></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:t>front two</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgNumType w:fmt="lowerRoman" w:start="1"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:lastRenderedPageBreak/><w:t>body</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    ));
    let ranges = section_page_ranges(&doc);
    assert_eq!(ranges.len(), 2);
    assert_eq!((ranges[0].first_page, ranges[0].last_page), (1, 2));
    assert_eq!(
        (ranges[1].first_page, ranges[1].last_page),
        (3, 4),
        "real breaks are still counted after ignored nested/fallback/deleted breaks"
    );
}

#[test]
fn section_relationships_require_exact_header_footer_relationship_suffix() -> Result<(), String> {
    let doc = document(concat!(
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="first" r:id="rIdH"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    ));
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rIdH" Type="http://example.invalid/header-not-real" Target="header1.xml"/>
    </Relationships>"#;
    let mut parts = BTreeMap::new();
    parts.insert(
        "word/header1.xml".to_string(),
        b"<w:hdr xmlns:w=\"w\"><w:p/></w:hdr>".to_vec(),
    );
    let errors = match validate_section_relationships(&doc, Some(rels), &parts) {
        Ok(()) => return Err("relationship type containing 'header' must not pass".to_string()),
        Err(errors) => errors,
    };
    let joined = errors.join("\n");
    assert!(
        joined.contains("section 1 first header reference rIdH")
            && joined.contains("points at relationship type"),
        "inexact relationship type must be rejected: {joined}"
    );
    Ok(())
}

#[test]
fn body_edit_preserves_first_default_even_associations_and_absent_inherited_refs(
) -> Result<(), String> {
    let doc = document(concat!(
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rIdH1"/>"#,
        r#"<w:headerReference w:type="first" r:id="rIdH2"/>"#,
        r#"<w:headerReference w:type="even" r:id="rIdH3"/>"#,
        r#"<w:footerReference w:type="default" r:id="rIdF1"/>"#,
        r#"<w:titlePg/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>Body one</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:headerReference w:type="default" r:id="rIdH4"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>Body two</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr>"#,
        r#"<w:footerReference w:type="even" r:id="rIdF3"/>"#,
        r#"</w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>Appendix</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
    ));
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
        <Relationship Id="rIdH2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/>
        <Relationship Id="rIdH3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header3.xml"/>
        <Relationship Id="rIdH4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header4.xml"/>
        <Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
        <Relationship Id="rIdF3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer3.xml"/>
    </Relationships>"#;
    let before_sections = section_summaries_from_document(&doc);
    let before_bindings = effective_header_footer_bindings(&doc, Some(rels));
    let edited = doc.replace("Body one", "Body one edited");
    assert_ne!(doc, edited);
    let after_sections = section_summaries_from_document(&edited);
    assert_eq!(before_sections, after_sections);
    assert!(
        after_sections[1].footers.is_empty() && after_sections[2].headers.is_empty(),
        "absent inherited references stay omitted after a body edit"
    );
    assert_eq!(
        effective_header_footer_bindings(&edited, Some(rels)),
        before_bindings
    );
    assert!(compare_section_summaries(&before_sections, &after_sections).is_empty());
    assert!(
        compare_header_footer_bindings(&doc, Some(rels), &edited, Some(rels)).is_empty(),
        "body edit must preserve every inherited first/default/even binding"
    );

    let find = |bindings: &[HeaderFooterBinding], section: usize, kind: &str, variant: &str| {
        bindings
            .iter()
            .find(|binding| {
                binding.section == section && binding.kind == kind && binding.variant == variant
            })
            .map(|binding| binding.target.clone())
    };
    assert_eq!(find(&before_bindings, 2, "footer", "default").as_deref(), Some("word/footer1.xml"));
    assert_eq!(find(&before_bindings, 2, "footer", "even").as_deref(), Some("word/footer3.xml"));
    assert_eq!(find(&before_bindings, 2, "header", "first").as_deref(), Some("word/header2.xml"));
    assert_eq!(find(&before_bindings, 2, "header", "even").as_deref(), Some("word/header3.xml"));

    let swapped = doc.replace(
        r#"<w:headerReference w:type="default" r:id="rIdH1"/>"#,
        r#"<w:headerReference w:type="default" r:id="rIdH4"/>"#,
    );
    assert_ne!(doc, swapped);
    let errors = compare_header_footer_bindings(&doc, Some(rels), &swapped, Some(rels));
    let joined = errors.join("\n");
    assert!(
        joined.contains("section 1 header default binding changed")
            && joined.contains("header1.xml")
            && joined.contains("header4.xml"),
        "same-count header target substitution must fail: {joined}"
    );
    Ok(())
}
