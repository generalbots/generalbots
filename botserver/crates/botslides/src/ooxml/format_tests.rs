//! Byte-level contract of the formatting patch (#3268): a changed property is
//! written and everything the model does not carry survives.

use super::format::{diff, normalize_color, scan_format, FormatDiff, FormatEdit};
use super::format_patch::plan_shape_format;
use crate::ooxml::TextFormat;

fn text_run(properties: &str, text: &str) -> String {
    format!("<p:sp><p:txBody><a:p><a:r>{properties}<a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>")
}

fn apply(xml: &str, mut edits: Vec<FormatEdit>) -> String {
    edits.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
    let mut patched = xml.to_string();
    for edit in edits {
        patched.replace_range(edit.start..edit.end, &edit.replacement);
    }
    patched
}

#[test]
fn a_size_edit_keeps_every_other_property() {
    let xml = text_run(
        "<a:rPr lang=\"en-US\" dirty=\"0\" sz=\"1100\"><a:ln><a:solidFill>\
         <a:srgbClr val=\"000000\"/></a:solidFill></a:ln><a:latin typeface=\"Arial\"/></a:rPr>",
        "Body",
    );
    let format = scan_format(&xml, 0, xml.len());
    let baseline = format.baseline();
    assert_eq!(baseline.size_px.map(|value| (value * 10.0).round()), Some(147.0));
    assert_eq!(baseline.color, None, "a line colour is not the text colour");

    let mut desired = baseline;
    desired.size_px = Some(24.0);
    assert!(diff(&format, &desired).changed);
    let patched = apply(&xml, plan_shape_format(&xml, &format, &desired));

    assert!(patched.contains("lang=\"en-US\""), "{patched}");
    assert!(patched.contains("dirty=\"0\""), "{patched}");
    assert!(patched.contains(" sz=\"1800\""), "18pt is 24px: {patched}");
    assert!(
        patched.contains("<a:latin typeface=\"Arial\"/>"),
        "the typeface stays: {patched}"
    );
    assert!(
        patched.contains("<a:srgbClr val=\"000000\"/>"),
        "the line colour stays: {patched}"
    );
    assert!(patched.contains("<a:t>Body</a:t>"), "{patched}");
}

#[test]
fn a_missing_run_properties_element_is_created() {
    let xml = text_run("", "Body");
    let format = scan_format(&xml, 0, xml.len());
    let desired = TextFormat {
        bold: Some(true),
        color: Some("ff0000".to_string()),
        ..TextFormat::default()
    };
    assert!(diff(&format, &desired).changed);
    let patched = apply(&xml, plan_shape_format(&xml, &format, &desired));
    assert!(
        patched.contains(
            "<a:rPr lang=\"en-US\" b=\"1\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
             </a:solidFill></a:rPr>"
        ),
        "{patched}"
    );
    assert!(patched.contains("<a:t>Body</a:t>"), "{patched}");
}

#[test]
fn a_self_closing_run_properties_gains_the_new_child() {
    let xml = text_run("<a:rPr lang=\"en-US\" sz=\"1100\"/>", "Body");
    let format = scan_format(&xml, 0, xml.len());
    let desired = TextFormat {
        color: Some("ff0000".to_string()),
        ..format.baseline()
    };
    let patched = apply(&xml, plan_shape_format(&xml, &format, &desired));
    assert!(
        patched.contains(
            "<a:rPr lang=\"en-US\" sz=\"1100\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
             </a:solidFill></a:rPr>"
        ),
        "{patched}"
    );
    assert!(patched.contains(" sz=\"1100\""), "the size stays: {patched}");
}

#[test]
fn an_alignment_is_inserted_and_can_be_cleared_again() {
    let xml = "<p:sp><p:txBody><a:p><a:r><a:t>Body</a:t></a:r></a:p></p:txBody></p:sp>";
    let format = scan_format(xml, 0, xml.len());
    let centered = TextFormat {
        align: Some("center".to_string()),
        ..format.baseline()
    };
    let patched = apply(xml, plan_shape_format(xml, &format, &centered));
    assert!(patched.contains("<a:pPr algn=\"ctr\"/>"), "{patched}");

    let parsed = scan_format(&patched, 0, patched.len());
    assert_eq!(parsed.baseline().align.as_deref(), Some("center"));
    let cleared = TextFormat::default();
    assert!(diff(&parsed, &cleared).changed);
    let final_xml = apply(&patched, plan_shape_format(&patched, &parsed, &cleared));
    assert!(!final_xml.contains("algn="), "the attribute is removed: {final_xml}");
    assert!(final_xml.contains("<a:t>Body</a:t>"), "{final_xml}");
}

#[test]
fn normalize_color_accepts_browser_css_rgb_and_short_hex_forms() {
    assert_eq!(normalize_color("rgb(15, 23, 42)").as_deref(), Some("0f172a"));
    assert_eq!(normalize_color(" RGB( 255 , 0 , 0 ) ").as_deref(), Some("ff0000"));
    assert_eq!(normalize_color("rgba(194, 24, 91, 1)").as_deref(), Some("c2185b"));
    assert_eq!(normalize_color("rgb(255 255 255 / 50%)").as_deref(), Some("ffffff"));
    assert_eq!(normalize_color("#C2185B").as_deref(), Some("c2185b"));
    assert_eq!(normalize_color("#fff").as_deref(), Some("ffffff"));
    assert_eq!(normalize_color("rgba(0, 0, 0, 0)"), None);
    assert_eq!(normalize_color("rgb(broken)"), None);
    assert_eq!(normalize_color("transparent"), None);
}

#[test]
fn renderer_default_color_is_ignored_only_when_the_source_has_no_color() {
    let xml = text_run("<a:rPr lang=\"en-US\" sz=\"1100\"/>", "Body");
    let format = scan_format(&xml, 0, xml.len());
    let default_ink = TextFormat {
        color: Some("0f172a".to_string()),
        ..format.baseline()
    };
    assert_eq!(diff(&format, &default_ink), FormatDiff::default());
    let dark_default_ink = TextFormat {
        color: Some("f8fafc".to_string()),
        ..format.baseline()
    };
    assert_eq!(diff(&format, &dark_default_ink), FormatDiff::default());
    let real_edit = TextFormat {
        color: Some("ff0000".to_string()),
        ..format.baseline()
    };
    assert!(diff(&format, &real_edit).changed);
}

#[test]
fn renderer_default_color_does_not_override_an_explicit_source_color() {
    let xml = text_run(
        "<a:rPr lang=\"en-US\" sz=\"1100\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:rPr>",
        "Body",
    );
    let format = scan_format(&xml, 0, xml.len());
    let changed_to_default = TextFormat {
        color: Some("0f172a".to_string()),
        ..format.baseline()
    };
    assert_eq!(
        diff(&format, &changed_to_default),
        FormatDiff {
            changed: true,
            problem: None,
        }
    );
}

#[test]
fn a_mixed_run_size_is_not_writable_as_one_value() {
    let xml = "<p:sp><p:txBody>\
               <a:p><a:r><a:rPr sz=\"1100\"/><a:t>One</a:t></a:r></a:p>\
               <a:p><a:r><a:rPr sz=\"2400\"/><a:t>Two</a:t></a:r></a:p></p:txBody></p:sp>";
    let format = scan_format(xml, 0, xml.len());
    let desired = TextFormat {
        size_px: Some(24.0),
        ..format.baseline()
    };
    assert_eq!(
        diff(&format, &desired),
        FormatDiff {
            changed: true,
            problem: Some("size"),
        }
    );
}

#[test]
fn a_mixed_paragraph_alignment_is_not_writable_as_one_value() {
    let xml = "<p:sp><p:txBody>\
               <a:p><a:pPr algn=\"l\"/><a:r><a:t>One</a:t></a:r></a:p>\
               <a:p><a:pPr algn=\"ctr\"/><a:r><a:t>Two</a:t></a:r></a:p></p:txBody></p:sp>";
    let format = scan_format(xml, 0, xml.len());
    let desired = TextFormat {
        align: Some("right".to_string()),
        ..format.baseline()
    };
    assert_eq!(
        diff(&format, &desired),
        FormatDiff {
            changed: true,
            problem: Some("align"),
        }
    );
}

#[test]
fn bullet_and_rtl_round_trip_through_scan_and_patch() {
    let xml = "<p:sp><p:txBody><a:bodyPr anchor=\"ctr\" rtlCol=\"0\"/>\
               <a:p><a:pPr algn=\"ctr\"/><a:r><a:t>Body</a:t></a:r></a:p></p:txBody></p:sp>";
    let format = scan_format(xml, 0, xml.len());
    let mut desired = format.baseline();
    assert_eq!(desired.bullet, None);
    assert_eq!(desired.rtl, None);
    desired.bullet = Some("•".to_string());
    desired.rtl = Some(true);
    let patched = apply(xml, plan_shape_format(xml, &format, &desired));
    assert!(
        patched.contains("<a:pPr algn=\"ctr\" rtl=\"1\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr>"),
        "{patched}"
    );
    assert!(
        patched.contains("<a:bodyPr anchor=\"ctr\" rtlCol=\"1\"/>"),
        "bodyPr keeps anchor and updates rtlCol: {patched}"
    );
    let reparsed = scan_format(&patched, 0, patched.len());
    let baseline = reparsed.baseline();
    assert_eq!(baseline.bullet.as_deref(), Some("•"));
    assert_eq!(baseline.rtl, Some(true));
    assert_eq!(baseline.align.as_deref(), Some("center"));
    assert_eq!(diff(&reparsed, &desired), FormatDiff::default());
}
