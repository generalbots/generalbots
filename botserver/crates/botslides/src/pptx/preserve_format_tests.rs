//! #3268 — formatting-only edits (bold, size, colour, typeface, alignment)
//! must patch the run/paragraph properties in the original package instead of
//! being dropped or forcing a rebuild.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, model, part, source_of, styled_shape, text_box};
use crate::ooxml::TextFormat;
use crate::types::PptxPatchWarning;

#[test]
fn a_formatting_only_edit_is_patched_into_the_runs() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let format = TextFormat {
        bold: Some(true),
        italic: Some(true),
        size_px: Some(24.0),
        color: Some("ff0000".to_string()),
        font: Some("Arial".to_string()),
        align: Some("center".to_string()),
        ..TextFormat::default()
    };
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![styled_shape(
            &["Body"],
            (10.0, 20.0, 400.0, 100.0),
            format,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.re_emitted, 0, "no paragraph text was rewritten");
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a formatting edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:t>Body</a:t>"), "the text stays: {xml}");
    assert!(xml.contains(" b=\"1\""), "bold is written: {xml}");
    assert!(xml.contains(" i=\"1\""), "italic is written: {xml}");
    assert!(xml.contains(" sz=\"1800\""), "18pt is 24px: {xml}");
    assert!(
        xml.contains("<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>"),
        "the run colour is written: {xml}"
    );
    assert!(
        xml.contains("<a:latin typeface=\"Arial\"/>"),
        "the typeface is written: {xml}"
    );
    assert!(
        xml.contains("<a:pPr algn=\"ctr\"/>"),
        "the paragraph alignment is written: {xml}"
    );
}

#[test]
fn formatting_read_from_the_package_saves_untouched() {
    let body = text_box(10, 20, 400, 100, &["Body"], true).replace(
        "<a:p><a:r><a:t>Body</a:t></a:r></a:p>",
        "<a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr sz=\"1100\" b=\"1\"><a:solidFill>\
         <a:srgbClr val=\"FF0000\"/></a:solidFill><a:latin typeface=\"Arial\"/></a:rPr>\
         <a:t>Body</a:t></a:r></a:p>",
    );
    let original = full_deck(&[&body], &[None]);
    let source = source_of(&original);
    let baseline = source.slides[0].shapes[0].format.baseline();
    assert_eq!(baseline.bold, Some(true), "the scan reads the package");
    assert_eq!(baseline.color.as_deref(), Some("ff0000"));
    assert_eq!(baseline.font.as_deref(), Some("Arial"));
    assert_eq!(baseline.align.as_deref(), Some("center"));
    let model = [model(vec![styled_shape(
        &["Body"],
        (10.0, 20.0, 400.0, 100.0),
        baseline,
    )])];
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original, "an untouched deck keeps its bytes");
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("formatting the model did not change must not patch: {other:?}"),
    }
}

#[test]
fn clearing_a_source_formatting_edits_only_that_property() {
    let body = text_box(10, 20, 400, 100, &["Body"], true).replace(
        "<a:p><a:r><a:t>Body</a:t></a:r></a:p>",
        "<a:p><a:r><a:rPr sz=\"1100\" b=\"1\"><a:latin typeface=\"Arial\"/></a:rPr>\
         <a:t>Body</a:t></a:r></a:p>",
    );
    let original = full_deck(&[&body], &[None]);
    let source = source_of(&original);
    let mut desired = source.slides[0].shapes[0].format.baseline();
    desired.bold = None;
    desired.size_px = Some(24.0);
    let patched = match preserve_pptx(
        &original,
        &source,
        &[model(vec![styled_shape(
            &["Body"],
            (10.0, 20.0, 400.0, 100.0),
            desired,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.re_emitted, 0);
            bytes
        }
        other => panic!("clearing bold must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(!xml.contains(" b=\"1\""), "bold is removed: {xml}");
    assert!(xml.contains(" sz=\"1800\""), "the new size is written: {xml}");
    assert!(
        xml.contains("<a:latin typeface=\"Arial\"/>"),
        "the untouched typeface stays: {xml}"
    );
    assert!(xml.contains("<a:t>Body</a:t>"), "the text stays: {xml}");
}

#[test]
fn bullet_and_rtl_edits_patch_paragraph_properties_and_body_direction() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Sales rose"], true)], &[None]);
    let source = source_of(&original);
    let mut desired = source.slides[0].shapes[0].format.baseline();
    desired.bullet = Some("•".to_string());
    desired.rtl = Some(true);
    let patched = match preserve_pptx(
        &original,
        &source,
        &[model(vec![styled_shape(
            &["Sales rose"],
            (10.0, 20.0, 400.0, 100.0),
            desired,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.re_emitted, 0, "no paragraph text was rewritten");
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("a bullet/RTL edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(
        xml.contains("<a:bodyPr rtlCol=\"1\"/>"),
        "the text body direction is written: {xml}"
    );
    assert!(
        xml.contains("rtl=\"1\""),
        "the paragraph direction is written: {xml}"
    );
    assert!(
        xml.contains("<a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>"),
        "the bullet glyph is written: {xml}"
    );
    assert!(xml.contains("<a:t>Sales rose</a:t>"), "the text stays: {xml}");

    let reopened = super::load_pptx(&patched).expect("reopen patched deck");
    let element = reopened.slides[0]
        .elements
        .first()
        .expect("the callout shape is imported");
    assert_eq!(element.style.bullet.as_deref(), Some("•"));
    assert_eq!(element.style.rtl, Some(true));
    let paragraph = element
        .content
        .paragraphs
        .first()
        .expect("the paragraph is imported");
    assert_eq!(paragraph.bullet.as_deref(), Some("•"));
    assert_eq!(paragraph.rtl, Some(true));
}

#[test]
fn numbered_and_cleared_bullets_write_the_matching_drawingml() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Item"], true)], &[None]);
    let source = source_of(&original);
    let mut numbered = source.slides[0].shapes[0].format.baseline();
    numbered.bullet = Some("auto".to_string());
    let patched = match preserve_pptx(
        &original,
        &source,
        &[model(vec![styled_shape(
            &["Item"],
            (10.0, 20.0, 400.0, 100.0),
            numbered,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("a numbered-list edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(
        xml.contains("<a:buAutoNum type=\"arabicPeriod\"/>"),
        "auto numbering is written: {xml}"
    );
    assert!(!xml.contains("<a:buChar"), "no bullet glyph remains: {xml}");

    let source = source_of(&patched);
    let mut cleared = source.slides[0].shapes[0].format.baseline();
    cleared.bullet = None;
    let cleared_bytes = match preserve_pptx(
        &patched,
        &source,
        &[model(vec![styled_shape(
            &["Item"],
            (10.0, 20.0, 400.0, 100.0),
            cleared,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("clearing the list must patch: {other:?}"),
    };
    let xml = part(&cleared_bytes, "ppt/slides/slide1.xml");
    assert!(!xml.contains("<a:buAutoNum"), "numbering is removed: {xml}");
    assert!(xml.contains("<a:buNone/>"), "explicit no-bullet is written: {xml}");
}

#[test]
fn a_shape_with_mixed_run_formatting_refuses_the_format_edit() {
    let body = text_box(10, 20, 400, 100, &["One", "Two"], true)
        .replace(
            "<a:p><a:r><a:t>One</a:t></a:r></a:p>",
            "<a:p><a:r><a:rPr sz=\"1100\"/><a:t>One</a:t></a:r></a:p>",
        )
        .replace(
            "<a:p><a:r><a:t>Two</a:t></a:r></a:p>",
            "<a:p><a:r><a:rPr sz=\"2400\"/><a:t>Two</a:t></a:r></a:p>",
        );
    let original = full_deck(&[&body], &[None]);
    let source = source_of(&original);
    let mut desired = source.slides[0].shapes[0].format.baseline();
    desired.size_px = Some(24.0);
    match preserve_pptx(
        &original,
        &source,
        &[model(vec![styled_shape(
            &["One", "Two"],
            (10.0, 20.0, 400.0, 100.0),
            desired,
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "formatting_unsupported");
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::FormattingUnsupported {
                    part: "ppt/slides/slide1.xml".to_string(),
                    attribute: "size".to_string(),
                }]
            );
            assert_eq!(report.re_emitted, 0, "nothing was written");
        }
        other => panic!("mixed run formatting cannot hold one value: {other:?}"),
    }
}
