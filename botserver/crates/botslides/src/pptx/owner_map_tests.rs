//! #4846 — merged PPTX table row insertion keeps every span intact, refuses a
//! boundary that crosses a vertical span, and shares one planner with WASM.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::table_merged::{
    boundary_crosses_span, build_table_occupancy, plan_merged_row_insert, GridOwner,
    MergedRowInsertRefusal, TableSpanCell,
};
use super::table_merged_codec::{
    decode_table_merged_request, encode_table_merged_plan, encode_table_merged_refusal,
    encode_table_merged_request, plan_merged_row_insert_text,
};
use super::test_support::{full_deck, model, part, source_of};
use super::{load_pptx, model_slides, ModelSlide, ModelTable};

fn cell(text: &str, attrs: &str, style: &str) -> String {
    format!(
        "<a:tc{attrs}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr b=\"1\" sz=\"1400\"/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr>{style}</a:tcPr></a:tc>"
    )
}

fn span(attrs: &str) -> String {
    format!(
        "<a:tc{attrs}><a:txBody><a:bodyPr/><a:lstStyle/><a:p/></a:txBody><a:tcPr/></a:tc>"
    )
}

fn merged_table_xml() -> String {
    let grid = "<a:gridCol w=\"127000\"/><a:gridCol w=\"254000\"/><a:gridCol w=\"381000\"/>";
    let header_style = "<a:solidFill><a:srgbClr val=\"112233\"/></a:solidFill><a:lnB w=\"6350\"/>";
    let body_style = "<a:solidFill><a:srgbClr val=\"D9EAF7\"/></a:solidFill>";
    let rows = [
        format!(
            "<a:tr h=\"300000\">{}{}{}</a:tr>",
            cell("Name", " gridSpan=\"2\"", header_style),
            span(" hMerge=\"1\""),
            cell("C1", "", header_style)
        ),
        format!(
            "<a:tr h=\"300000\">{}{}{}</a:tr>",
            cell("A2", " rowSpan=\"2\"", body_style),
            cell("B2", "", body_style),
            cell("C2", "", body_style)
        ),
        format!(
            "<a:tr h=\"300000\">{}{}{}</a:tr>",
            span(" vMerge=\"1\""),
            cell("B3", "", body_style),
            cell("C3", "", body_style)
        ),
        format!(
            "<a:tr h=\"300000\">{}{}{}</a:tr>",
            cell("A4", " id=\"old-a4\"", body_style),
            cell("B4", "", body_style),
            cell("C4", "", body_style)
        ),
    ];
    format!(
        "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"762000\" cy=\"1200000\"/></p:xfrm>\
         <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\">\
         <a:tbl><a:tblPr firstRow=\"1\"/><a:tblGrid>{grid}</a:tblGrid>{}</a:tbl>\
         </a:graphicData></a:graphic></p:graphicFrame>",
        rows.concat()
    )
}

fn fixture_deck() -> Vec<u8> {
    let table = merged_table_xml();
    full_deck(&[&table], &[None])
}

fn imported_model(original: &[u8]) -> Vec<ModelSlide> {
    let imported = load_pptx(original).expect("import merged fixture");
    model_slides(&imported)
}

fn fixture_descriptors() -> Vec<TableSpanCell> {
    let origin = |row: usize, col: usize, grid_span: usize, row_span: usize| TableSpanCell {
        row,
        col,
        grid_span,
        row_span,
        h_merge: false,
        v_merge: false,
    };
    let cont = |row: usize, col: usize, h_merge: bool, v_merge: bool| TableSpanCell {
        row,
        col,
        grid_span: 1,
        row_span: 1,
        h_merge,
        v_merge,
    };
    vec![
        origin(0, 0, 2, 1),
        cont(0, 1, true, false),
        origin(0, 2, 1, 1),
        origin(1, 0, 1, 2),
        origin(1, 1, 1, 1),
        origin(1, 2, 1, 1),
        cont(2, 0, false, true),
        origin(2, 1, 1, 1),
        origin(2, 2, 1, 1),
        origin(3, 0, 1, 1),
        origin(3, 1, 1, 1),
        origin(3, 2, 1, 1),
    ]
}

fn row_keys(model: &ModelSlide) -> Vec<Vec<String>> {
    model.tables[0].rows.clone()
}

#[test]
fn planner_builds_owner_map_and_inserts_before_row_four() {
    let cells = fixture_descriptors();
    let plan = plan_merged_row_insert(4, 3, &cells, 3, &[]).expect("safe boundary");
    assert_eq!(plan.template_row, 3, "ordinary row 4 supplies styling");
    assert_eq!(plan.owners_before.len(), 12);
    assert_eq!(plan.owners_after.len(), 15);
    assert_eq!(
        plan.owners_before[1],
        GridOwner { row: 0, col: 0, origin: false },
        "A1:B1 continuation points to A1"
    );
    assert_eq!(
        plan.owners_before[3],
        GridOwner { row: 1, col: 0, origin: true },
        "A2 origin"
    );
    assert_eq!(
        plan.owners_before[6],
        GridOwner { row: 1, col: 0, origin: false },
        "A3 continuation points to A2"
    );
    for col in 0..3 {
        assert_eq!(
            plan.owners_after[3 * 3 + col],
            GridOwner { row: 3, col, origin: true },
            "new row is unmerged"
        );
    }
    assert_eq!(
        plan.owners_after[4 * 3 + 2],
        GridOwner { row: 4, col: 2, origin: true },
        "old row 4 shifted to row 5"
    );
    assert_eq!(
        plan.row_ids,
        vec![
            "r0".to_string(),
            "r1".to_string(),
            "r2".to_string(),
            "new-row-3".to_string(),
            "r3".to_string(),
        ]
    );
}

#[test]
fn planner_refuses_boundary_through_vertical_span() {
    let error = plan_merged_row_insert(4, 3, &fixture_descriptors(), 2, &[])
        .expect_err("A2:A3 blocks insertion before row 3");
    assert_eq!(
        error,
        MergedRowInsertRefusal::CrossesVerticalSpan {
            row: 1,
            col: 0,
            end_row: 3,
            before: 2,
        }
    );
    assert_eq!(error.code(), "crosses-vertical-span");
}

#[test]
fn planner_rejects_overlap_zero_span_overflow_and_missing_template() {
    let mut overlapping = fixture_descriptors();
    overlapping.push(TableSpanCell {
        row: 0,
        col: 1,
        grid_span: 1,
        row_span: 1,
        h_merge: false,
        v_merge: false,
    });
    assert!(matches!(
        build_table_occupancy(4, 3, &overlapping),
        Err(MergedRowInsertRefusal::OverlappingOwners { row: 0, col: 1 })
    ));

    let mut zero = fixture_descriptors();
    zero[0].grid_span = 0;
    assert!(matches!(
        build_table_occupancy(4, 3, &zero),
        Err(MergedRowInsertRefusal::ZeroSpan { row: 0, col: 0 })
    ));

    assert!(matches!(
        build_table_occupancy(usize::MAX, 2, &[]),
        Err(MergedRowInsertRefusal::GridSizeOverflow)
    ));
    assert_eq!(boundary_crosses_span(usize::MAX, 2, 3), None);
    assert!(matches!(
        build_table_occupancy(1_001, 1, &[]),
        Err(MergedRowInsertRefusal::GridTooLarge)
    ));

    let missing_template = [TableSpanCell {
        row: 0,
        col: 0,
        grid_span: 2,
        row_span: 2,
        h_merge: false,
        v_merge: false,
    }];
    assert_eq!(
        plan_merged_row_insert(2, 2, &missing_template, 0, &[]).expect_err("no ordinary row"),
        MergedRowInsertRefusal::MissingTemplate
    );

    let mut bad_continuation = fixture_descriptors();
    bad_continuation[6].v_merge = false;
    bad_continuation[6].h_merge = true;
    assert!(matches!(
        build_table_occupancy(4, 3, &bad_continuation),
        Err(MergedRowInsertRefusal::MalformedContinuation { row: 2, col: 0 })
    ));
}

#[test]
fn text_protocol_matches_native_plan_and_refusal() {
    let cells = fixture_descriptors();
    let encoded = encode_table_merged_request(4, 3, 3, &[], &cells);
    let (rows, cols, before, row_ids, decoded) =
        decode_table_merged_request(&encoded).expect("decode request");
    assert_eq!((rows, cols, before), (4, 3, 3));
    assert!(row_ids.is_empty());
    assert_eq!(decoded, cells);
    let native = plan_merged_row_insert(4, 3, &cells, 3, &[]).expect("plan");
    assert_eq!(
        plan_merged_row_insert_text(&encoded),
        encode_table_merged_plan(&native)
    );
    assert_eq!(
        plan_merged_row_insert_text(&encoded),
        plan_merged_row_insert_text(&encoded),
        "deterministic"
    );

    let refused_input = encode_table_merged_request(4, 3, 2, &[], &cells);
    let refused = plan_merged_row_insert(4, 3, &cells, 2, &[]).expect_err("crossing");
    assert_eq!(
        plan_merged_row_insert_text(&refused_input),
        encode_table_merged_refusal(refused)
    );
    assert!(plan_merged_row_insert_text(&refused_input).starts_with("refused\tcrosses-vertical-span\n"));
    assert_eq!(
        plan_merged_row_insert_text("bad\n"),
        "refused\tmalformed-encoding\n"
    );
}

#[test]
fn native_preserve_inserts_row_before_row_four_and_preserves_merges() {
    let original = fixture_deck();
    let mut model = imported_model(&original);
    assert_eq!(
        row_keys(&model[0]),
        vec![
            vec!["Name".to_string(), "".to_string(), "C1".to_string()],
            vec!["A2".to_string(), "B2".to_string(), "C2".to_string()],
            vec!["".to_string(), "B3".to_string(), "C3".to_string()],
            vec!["A4".to_string(), "B4".to_string(), "C4".to_string()],
        ]
    );
    model[0].tables = vec![ModelTable {
        rows: vec![
            vec!["Name".to_string(), "".to_string(), "C1".to_string()],
            vec!["A2".to_string(), "B2".to_string(), "C2".to_string()],
            vec!["".to_string(), "B3".to_string(), "C3".to_string()],
            vec!["".to_string(), "New".to_string(), "".to_string()],
            vec!["A4".to_string(), "B4".to_string(), "C4".to_string()],
        ],
    }];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("safe row insertion must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(xml.matches("<a:tr").count(), 5, "five rows: {xml}");
    assert_eq!(xml.matches("<a:gridCol").count(), 3, "three grid columns");
    assert_eq!(xml.matches("<a:t>New</a:t>").count(), 1, "B4 is New");
    assert!(xml.contains("<a:gridCol w=\"127000\"/>"), "widths preserved");
    assert!(xml.contains("<a:gridCol w=\"254000\"/>"), "widths preserved");
    assert!(xml.contains("<a:gridCol w=\"381000\"/>"), "widths preserved");
    assert_eq!(xml.matches("gridSpan=\"2\"").count(), 1, "A1:B1 preserved");
    assert_eq!(xml.matches("rowSpan=\"2\"").count(), 1, "A2:A3 preserved");
    assert_eq!(xml.matches("hMerge=\"1\"").count(), 1, "horizontal continuation kept");
    assert_eq!(xml.matches("vMerge=\"1\"").count(), 1, "vertical continuation kept");
    assert!(
        xml.contains("<a:solidFill><a:srgbClr val=\"112233\"/></a:solidFill>"),
        "header fill unchanged: {xml}"
    );
    let new_row_at = xml.find("<a:t>New</a:t>").expect("new cell");
    let new_row_start = xml[..new_row_at].rfind("<a:tr").expect("new row start");
    let new_row_end = xml[new_row_at..]
        .find("</a:tr>")
        .map(|offset| new_row_at + offset + "</a:tr>".len())
        .expect("new row close");
    let new_row = &xml[new_row_start..new_row_end];
    assert!(
        !new_row.contains("id=\"old-a4\"") && !new_row.contains("id=\"old-b4\""),
        "fresh cells clear old identifiers: {new_row}"
    );
    assert!(
        new_row.contains("<a:solidFill><a:srgbClr val=\"D9EAF7\"/></a:solidFill>"),
        "fresh row clones ordinary row styling: {new_row}"
    );
    assert!(
        !xml.contains("<a:t>B4</a:t>\n<a:t>New</a:t>"),
        "old B4 text is not carried into the new row"
    );
    let original_xml = part(&original, "ppt/slides/slide1.xml");
    assert!(original_xml.contains("<a:t>B4</a:t>"), "old row 4 preserved");
    assert!(xml.contains("<a:t>B4</a:t>"), "prior row 4 remains as row 5");
    assert!(xml.contains("id=\"old-a4\""), "old cell identity preserved");

    let reopened = load_pptx(&patched).expect("reopen patched table");
    let data = reopened.slides[0].elements[0]
        .content
        .table_data
        .as_ref()
        .expect("table data");
    assert_eq!((data.rows, data.cols), (5, 3));
    assert_eq!(data.cells[3][1].content, "New");
    assert_eq!(data.cells[3][0].content, "");
    assert_eq!(data.cells[4][0].content, "A4");
    assert_eq!(data.cells[0][0].colspan, 2);
    assert_eq!(data.cells[1][0].rowspan, 2);
}

#[test]
fn native_preserve_refuses_insertion_inside_vertical_span_without_writing() {
    let original = fixture_deck();
    let mut model = imported_model(&original);
    model[0].tables = vec![ModelTable {
        rows: vec![
            vec!["Name".to_string(), "".to_string(), "C1".to_string()],
            vec!["A2".to_string(), "B2".to_string(), "C2".to_string()],
            vec!["".to_string(), "New".to_string(), "".to_string()],
            vec!["".to_string(), "B3".to_string(), "C3".to_string()],
            vec!["A4".to_string(), "B4".to_string(), "C4".to_string()],
        ],
    }];
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.slides_patched, 0);
            assert_eq!(report.warning_codes(), "table_grid_merged");
        }
        other => panic!("crossing a vertical span must refuse: {other:?}"),
    }
    assert_eq!(part(&original, "ppt/slides/slide1.xml"), part(&fixture_deck(), "ppt/slides/slide1.xml"));
}

#[test]
fn native_preserve_refuses_missing_ordinary_template_row() {
    let table = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"254000\" cy=\"254000\"/></p:xfrm>\
        <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl>\
        <a:tblGrid><a:gridCol w=\"127000\"/><a:gridCol w=\"127000\"/></a:tblGrid>\
        <a:tr><a:tc gridSpan=\"2\" rowSpan=\"2\"><a:txBody><a:p><a:r><a:t>All</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>\
        <a:tc hMerge=\"1\"><a:txBody><a:p/></a:txBody><a:tcPr/></a:tc></a:tr>\
        <a:tr><a:tc vMerge=\"1\"><a:txBody><a:p/></a:txBody><a:tcPr/></a:tc>\
        <a:tc vMerge=\"1\"><a:txBody><a:p/></a:txBody><a:tcPr/></a:tc></a:tr>\
        </a:tbl></a:graphicData></a:graphic></p:graphicFrame>";
    let original = full_deck(&[table], &[None]);
    let mut model = model(Vec::new());
    model.tables = vec![ModelTable {
        rows: vec![
            vec!["All".to_string(), "".to_string()],
            vec!["".to_string(), "".to_string()],
            vec!["".to_string(), "".to_string()],
        ],
    }];
    match preserve_pptx(&original, &source_of(&original), &[model]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "table_grid_merged");
        }
        other => panic!("missing safe template must refuse: {other:?}"),
    }
}
