//! Scan contract: what a paragraph is, where its runs live, and where the four
//! rectangle numbers of a shape live (#2041, #3268).

use super::scan::{paragraph_texts, paragraphs, scan_shapes, Paragraph};

fn shape(paragraphs: &str) -> String {
    format!("<p:sp><p:txBody>{paragraphs}</p:txBody></p:sp>")
}

fn geometry_shape(x: &str, y: &str, cx: &str, cy: &str, body: &str) -> String {
    format!(
        "<p:sp><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></p:spPr>\
         <p:txBody>{body}</p:txBody></p:sp>"
    )
}

fn first_paragraph(xml: &str) -> Paragraph {
    scan_shapes(xml)
        .into_iter()
        .next()
        .and_then(|shape| shape.paragraphs.into_iter().next())
        .expect("one scanned paragraph")
}

#[test]
fn paragraphs_are_scanned_without_their_properties() {
    let xml = shape(
        "<a:p><a:pPr algn=\"ctr\"/><a:r><a:t>One</a:t></a:r></a:p>\
         <a:p><a:r><a:t>Two</a:t></a:r></a:p>",
    );
    let texts: Vec<String> = scan_shapes(&xml)
        .into_iter()
        .flat_map(|shape| shape.paragraphs)
        .map(|paragraph| paragraph.text)
        .collect();
    assert_eq!(texts, vec!["One".to_string(), "Two".to_string()]);
}

#[test]
fn empty_paragraphs_are_dropped_consistently() {
    let xml = shape(
        "<a:p><a:r><a:t>Kept</a:t></a:r></a:p>\
         <a:p><a:r><a:t>   </a:t></a:r></a:p>",
    );
    let scanned = scan_shapes(&xml);
    assert_eq!(scanned[0].paragraphs.len(), 1, "blank lines are not modelled");
    assert_eq!(paragraphs(&xml).len(), 2, "the raw scan still sees both");
}

#[test]
fn table_text_is_not_part_of_the_model() {
    let xml = format!(
        "{}<p:graphicFrame><a:tbl><a:tr><a:tc><a:txBody>\
         <a:p><a:r><a:t>Cell</a:t></a:r></a:p>\
         </a:txBody></a:tc></a:tr></a:tbl></p:graphicFrame>",
        shape("<a:p><a:r><a:t>Body</a:t></a:r></a:p>")
    );
    assert_eq!(
        paragraph_texts(&xml),
        vec!["Body".to_string()],
        "a table cell is not shape text"
    );
    assert_eq!(paragraphs(&xml).len(), 2, "the raw scan sees both");
}

#[test]
fn table_cells_are_not_mistaken_for_text_runs() {
    let xml = shape("<a:p><a:r><a:t>Cell</a:t></a:r></a:p>");
    let paragraph = first_paragraph(&xml);
    assert_eq!(paragraph.runs.len(), 1);
    let (start, end) = paragraph.runs[0];
    assert_eq!(&xml[start..end], "Cell");
}

#[test]
fn entities_survive_a_round_trip() {
    let text = "Rice & beans <fresh> \"daily\"";
    assert_eq!(super::scan::unescape_xml(&super::scan::escape_xml(text)), text);
}

#[test]
fn geometry_ranges_point_at_the_four_numbers() {
    let xml = geometry_shape("12700", "25400", "381000", "190500", "");
    let shape = scan_shapes(&xml).into_iter().next().expect("shape");
    let geometry = shape.geometry.expect("geometry");
    assert_eq!(geometry.emu, (12700, 25400, 381000, 190500));

    let value = |range: (usize, usize)| &xml[range.0..range.1];
    assert_eq!(value(geometry.off.0), "12700");
    assert_eq!(value(geometry.off.1), "25400");
    assert_eq!(value(geometry.ext.0), "381000");
    assert_eq!(value(geometry.ext.1), "190500");
}

#[test]
fn a_shape_without_a_rectangle_has_no_geometry() {
    let xml = shape("<a:p><a:r><a:t>No xfrm</a:t></a:r></a:p>");
    assert!(scan_shapes(&xml)[0].geometry.is_none());
}

#[test]
fn geometry_does_not_swallow_an_extension_list() {
    // `a:extLst`/`a:ext uri=...` share the `<a:ext` prefix; only the `cx`/`cy`
    // numbers of the `a:xfrm` rectangle may be patched.
    let xml = geometry_shape(
        "0",
        "0",
        "100",
        "200",
        "",
    )
    .replace(
        "</p:spPr>",
        "</p:spPr><p:extLst><a:ext uri=\"{X}\"><a14:m/></a:ext></p:extLst>",
    );
    let geometry = scan_shapes(&xml)
        .into_iter()
        .next()
        .and_then(|shape| shape.geometry)
        .expect("geometry");
    let value = |range: (usize, usize)| &xml[range.0..range.1];
    assert_eq!(value(geometry.ext.0), "100");
    assert_eq!(value(geometry.ext.1), "200");
}

#[test]
fn shapes_inside_a_group_are_flagged() {
    let grouped = format!(
        "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1\" cy=\"1\"/></a:xfrm></p:grpSpPr>{}</p:grpSp>",
        shape("<a:p><a:r><a:t>Grouped</a:t></a:r></a:p>")
    );
    let scanned = scan_shapes(&grouped);
    assert_eq!(scanned.len(), 1, "the group itself is not a p:sp");
    assert!(scanned[0].grouped, "a child of p:grpSp uses group coordinates");

    let loose = shape("<a:p><a:r><a:t>Loose</a:t></a:r></a:p>");
    assert!(!scan_shapes(&loose)[0].grouped);
}

#[test]
fn a_text_box_flag_marks_an_empty_shape_as_text() {
    let xml = "<p:sp><p:spPr/><p:nvSpPr><p:cNvSpPr txBox=\"1\"/></p:nvSpPr><p:txBody><a:p/></p:txBody></p:sp>";
    let shape = scan_shapes(xml).into_iter().next().expect("shape");
    assert!(shape.text_shape);
    assert!(shape.paragraphs.is_empty());
}

#[test]
fn a_field_paragraph_is_marked_as_a_field() {
    let xml = shape(
        "<a:p><a:fld id=\"{GUID}\" type=\"slidenum\"><a:rPr/><a:t>1</a:t></a:fld></a:p>",
    );
    let paragraph = first_paragraph(&xml);
    assert!(paragraph.field, "a:fld is not editable plain text");
    assert_eq!(paragraph.text, "1");
}

#[test]
fn duplicate_shape_ids_are_detected_within_a_slide() {
    let xml = "<p:sld><p:spTree>\
        <p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"A\"/></p:nvSpPr></p:sp>\
        <p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"B\"/></p:nvSpPr></p:sp>\
        </p:spTree></p:sld>";
    assert_eq!(super::scan::duplicate_shape_id(xml), Some(4));
    let unique = xml.replace("id=\"4\" name=\"B\"", "id=\"5\" name=\"B\"");
    assert_eq!(super::scan::duplicate_shape_id(&unique), None);
}

#[test]
fn duplicate_persisted_ids_cover_all_drawing_object_kinds() {
    use super::scan::{shape_identity_issue, ShapeIdentityIssue};
    let shape = "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"Shape\"/></p:nvSpPr></p:sp>";
    let duplicates = [
        "<p:pic><p:nvPicPr><p:cNvPr id=\"7\" name=\"Picture\"/></p:nvPicPr></p:pic>",
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"7\" name=\"Group\"/></p:nvGrpSpPr></p:grpSp>",
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"7\" name=\"Chart\"/></p:nvGraphicFramePr><c:chart/></p:graphicFrame>",
        "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"7\" name=\"Connector\"/></p:nvCxnSpPr></p:cxnSp>",
    ];
    for other in duplicates {
        let xml = format!("<p:sld><p:spTree>{shape}{other}</p:spTree></p:sld>");
        assert_eq!(
            shape_identity_issue(&xml),
            Some(ShapeIdentityIssue::Duplicate(7)),
            "{other}"
        );
    }
    let unique = format!(
        "<p:sld><p:spTree>{}{}</p:spTree></p:sld>",
        shape,
        duplicates[0].replace("id=\"7\"", "id=\"8\"")
    );
    assert_eq!(shape_identity_issue(&unique), None);
}

#[test]
fn malformed_and_missing_persisted_ids_are_reported() {
    use super::scan::{duplicate_shape_id, shape_identity_issue, ShapeIdentityIssue};
    for bad in ["", "abc", "-1", "4.5", "4294967296", "+4"] {
        let xml = format!(
            "<p:sld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"{bad}\" name=\"Bad\"/></p:nvSpPr></p:sp></p:spTree></p:sld>"
        );
        let issue = shape_identity_issue(&xml).expect("malformed id must fail closed");
        assert!(matches!(&issue, ShapeIdentityIssue::Malformed(_)), "{bad}: {issue:?}");
        assert!(issue.describe().contains("malformed p:cNvPr/@id"), "{bad}");
        assert_eq!(duplicate_shape_id(&xml), None);
    }
    let missing = "<p:sld><p:spTree><p:pic><p:nvPicPr><p:cNvPr name=\"No id\"/></p:nvPicPr></p:pic></p:spTree></p:sld>";
    assert!(matches!(
        shape_identity_issue(missing),
        Some(ShapeIdentityIssue::Malformed(_))
    ));
}

#[test]
fn malformed_group_nesting_is_reported() {
    assert!(!super::scan::group_nesting_unresolved(
        "<p:grpSp><p:sp/></p:grpSp>"
    ));
    assert!(super::scan::group_nesting_unresolved(
        "<p:grpSp><p:sp/>"
    ));
    assert!(super::scan::group_nesting_unresolved(
        "</p:grpSp><p:sp/>"
    ));
}

#[test]
fn paragraph_runs_record_unescaped_lengths() {
    let xml = shape(
        "<a:p><a:r><a:t>Q&amp;1</a:t></a:r><a:r><a:t> bold</a:t></a:r></a:p>",
    );
    let paragraph = first_paragraph(&xml);
    assert_eq!(paragraph.text, "Q&1 bold");
    assert_eq!(paragraph.run_lengths, vec![3, 5]);
    assert_eq!(paragraph.run_lengths.iter().sum::<usize>(), paragraph.text.len());
}

#[test]
fn single_run_diff_rejects_edits_spanning_runs() {
    use super::paragraphs::single_run_edit;
    let runs = vec![4, 6];
    let inside_second = single_run_edit("Bold plain", "Bold plan!", &runs)
        .expect("edit inside second run");
    assert_eq!(inside_second.run, 1);
    let across_runs = single_run_edit("Bold plain", "Changed text", &runs);
    assert!(across_runs.is_none(), "cross-run edit must be refused");
}
