use botslides_core::sections::plan_section_membership;
use serde_json::json;

fn fixture() -> serde_json::Value {
    json!({
        "order": ["Title", "A", "B", "C", "D"],
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A", "B"]},
            {"id": "results", "name": "Results", "slide_ids": ["C", "D"]}
        ],
        "edit": {"op": "move_slide", "slide_id": "B", "section_id": "results", "to_index": 1}
    })
}

#[test]
fn moves_b_into_results_and_inverse_restores_opening() -> Result<(), String> {
    let planned = plan_section_membership(fixture())?;
    assert_eq!(planned["order"], json!(["Title", "A", "C", "B", "D"]));
    assert_eq!(
        planned["sections"],
        json!([
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "results", "name": "Results", "slide_ids": ["C", "B", "D"]}
        ])
    );
    assert_eq!(planned["membership"]["B"]["section_id"], json!("results"));
    assert_eq!(planned["membership"]["B"]["index"], json!(1));
    assert_eq!(planned["inverse"]["op"], json!("move_slide"));
    let inverse_input = json!({
        "sections": planned["sections"].clone(),
        "edit": planned["inverse"].clone()
    });
    let undone = plan_section_membership(inverse_input)?;
    assert_eq!(undone["order"], json!(["Title", "A", "B", "C", "D"]));
    assert_eq!(
        undone["sections"],
        json!([
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A", "B"]},
            {"id": "results", "name": "Results", "slide_ids": ["C", "D"]}
        ])
    );
    Ok(())
}

#[test]
fn rename_delete_insert_and_validate_return_inverse_edits() -> Result<(), String> {
    let renamed = plan_section_membership(json!({
        "order": ["Title", "A", "B", "C", "D"],
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "results", "name": "Results", "slide_ids": ["B", "C", "D"]}
        ],
        "edit": {"op": "rename_section", "section_id": "results", "name": "Outcomes"}
    }))?;
    assert_eq!(renamed["sections"][1]["name"], json!("Outcomes"));
    assert_eq!(renamed["inverse"]["name"], json!("Results"));

    let deleted = plan_section_membership(json!({
        "sections": [
            {"id": "opening", "name": "Opening", "slides": ["Title", "A"]},
            {"id": "solo", "name": "Solo", "slides": ["B"]},
            {"id": "results", "name": "Results", "slides": ["C", "D"]}
        ],
        "edit": {"op": "delete_slide", "slide_id": "B"}
    }))?;
    assert_eq!(deleted["order"], json!(["Title", "A", "C", "D"]));
    assert_eq!(deleted["sections"].as_array().map(Vec::len), Some(2));
    assert_eq!(deleted["inverse"]["section_name"], json!("Solo"));
    let restored = plan_section_membership(json!({
        "sections": deleted["sections"].clone(),
        "edit": deleted["inverse"].clone()
    }))?;
    assert_eq!(restored["order"], json!(["Title", "A", "B", "C", "D"]));
    assert_eq!(restored["sections"][1]["id"], json!("solo"));

    let inserted = plan_section_membership(json!({
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]}
        ],
        "edit": {"op": "insert_slide", "slide_id": "B", "section_id": "opening", "to_index": 1}
    }))?;
    assert_eq!(inserted["order"], json!(["Title", "B", "A"]));

    let validated = plan_section_membership(json!({
        "order": ["Title", "A"],
        "sections": [{"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]}],
        "edit": {"op": "validate"}
    }))?;
    assert_eq!(validated["membership"]["A"]["section_id"], json!("opening"));
    Ok(())
}

#[test]
fn non_contiguous_sections_keep_slide_order_and_membership() -> Result<(), String> {
    let planned = plan_section_membership(json!({
        "order": ["A", "B", "C", "D"],
        "sections": [
            {"id": "board", "name": "Board", "slide_ids": ["A", "C", "D"]},
            {"id": "appendix", "name": "Appendix", "slide_ids": ["B"]}
        ],
        "edit": {"op": "validate"}
    }))?;
    assert_eq!(planned["order"], json!(["A", "B", "C", "D"]));
    assert_eq!(planned["membership"]["C"]["section_id"], json!("board"));
    assert_eq!(planned["membership"]["B"]["section_id"], json!("appendix"));
    assert_eq!(
        planned["sections"],
        json!([
            {"id": "board", "name": "Board", "slide_ids": ["A", "C", "D"]},
            {"id": "appendix", "name": "Appendix", "slide_ids": ["B"]}
        ])
    );
    Ok(())
}

#[test]
fn refuses_unknown_and_duplicate_ids_without_partial_change() {
    let unknown_edit = plan_section_membership(json!({
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "results", "name": "Results", "slide_ids": ["C", "B", "D"]}
        ],
        "edit": {"op": "move_slide", "slide_id": "missing", "section_id": "results"}
    }))
    .expect_err("unknown slide must fail");
    assert_eq!(unknown_edit, "unknown-slide-id");

    let unknown_section = plan_section_membership(json!({
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]}
        ],
        "edit": {"op": "move_slide", "slide_id": "A", "section_id": "missing"}
    }))
    .expect_err("unknown section must fail");
    assert_eq!(unknown_section, "unknown-section-id");

    let duplicate_slide = plan_section_membership(json!({
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "results", "name": "Results", "slide_ids": ["A", "C"]}
        ],
        "edit": {"op": "validate"}
    }))
    .expect_err("duplicate slide must fail");
    assert_eq!(duplicate_slide, "duplicate-slide-id");

    let duplicate_section = plan_section_membership(json!({
        "sections": [
            {"id": "same", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "same", "name": "Results", "slide_ids": ["C"]}
        ],
        "edit": {"op": "validate"}
    }))
    .expect_err("duplicate section id must fail");
    assert_eq!(duplicate_section, "duplicate-section-id");

    let incomplete = plan_section_membership(json!({
        "order": ["Title", "A", "B"],
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]}
        ],
        "edit": {"op": "validate"}
    }))
    .expect_err("uncovered slide must fail");
    assert_eq!(incomplete, "incomplete-sections");

    let reordered = plan_section_membership(json!({
        "order": ["Title", "A", "C", "B"],
        "sections": [
            {"id": "opening", "name": "Opening", "slide_ids": ["Title", "A"]},
            {"id": "results", "name": "Results", "slide_ids": ["B", "C"]}
        ],
        "edit": {"op": "validate"}
    }))
    .expect_err("section order mismatch must fail");
    assert_eq!(reordered, "section-order-mismatch");

    let unknown_field = plan_section_membership(json!({
        "sections": [],
        "edit": {"op": "validate"},
        "unexpected": true
    }))
    .expect_err("unknown input fields must fail");
    assert_eq!(unknown_field, "invalid-request");
}
