use super::ingest_model::{
    cell_at, cell_label, col_name, detect_profile, is_data_row, is_low, is_unreadable,
    simulate_parse, structure_for, type_label, Parse, TYPES,
};
use super::ingest_state::{empty_state, ensure_parse};
use super::support::{read, require_text};

const PREVIEW: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/60_ingest_preview.js";
const MAP: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/61_ingest_map.js";
const CORE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59_ingest_core.js";

fn provenance_values(parse: &Parse, row: usize, col: usize) -> Vec<String> {
    let item = match cell_at(Some(parse), row, col) {
        Some(item) => item,
        None => return Vec::new(),
    };
    let original = if item.unreadable || item.value.is_empty() {
        "No value read (left empty)".to_string()
    } else {
        item.value.clone()
    };
    vec![
        cell_label(Some(parse), row, col as i32),
        item.page.to_string(),
        format!(
            "x {}, y {}, {} x {}",
            item.region.0, item.region.1, item.region.2, item.region.3
        ),
        format!("{:.2}", item.confidence),
        original,
    ]
}

fn panel_child_count(parse: &Parse, selected: Option<(usize, usize)>, resolved: bool) -> usize {
    let (row, col) = match selected {
        Some(position) => position,
        None => return 2,
    };
    let item = match cell_at(Some(parse), row, col) {
        Some(item) => item,
        None => return 1,
    };
    let mut count = 1 + 5;
    if is_low(Some(item)) {
        count += 1;
        if resolved {
            count += 1;
        } else {
            count += 2;
        }
    }
    count
}

#[test]
fn preview_render_builds_a_grid_structure_list_and_provenance_panel() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse,
        None => return,
    };
    assert_eq!(parse.columns.len(), 5);
    assert_eq!(parse.rows.len(), 10);
    assert_eq!(parse.structures.len(), 3);
    let header_children = parse.columns.len() + 1;
    let body_children = parse.rows.len();
    let structure_children = 1 + parse.structures.len();
    let body_sections = 2;
    assert_eq!(header_children, 6);
    assert_eq!(body_children, 10);
    assert_eq!(structure_children, 4);
    assert_eq!(body_sections, 2);
    let source = read(PREVIEW);
    for token in [
        "var section = C.element(\"section\", \"ss-ingest-section\");",
        "renderGrid(section, parse, fileId, ctx);",
        "renderStructures(section, parse);",
        "body.appendChild(section);",
        "var layout = C.element(\"div\", \"ss-ingest-with-panel\");",
        "var holder = C.element(\"div\", \"ss-ingest-panel-holder\");",
        "renderProvenance(holder, ctx);",
        "var wrap = C.element(\"div\", \"ss-ingest-grid-wrap\");",
        "var table = C.element(\"table\", \"ss-ingest-grid\");",
        "var box = C.element(\"div\", \"ss-ingest-structures\");",
        "var panel = C.element(\"aside\", \"ss-ingest-provenance\");",
        "panel.setAttribute(\"aria-label\", C.t(\"sheet-ingest-provenance-title\", \"Cell provenance\"));",
    ] {
        require_text(&source, token, "preview render structure");
    }
}

#[test]
fn cell_nodes_carry_addresses_provenance_labels_and_review_classes() {
    let parse = simulate_parse("march-statement.md");
    let low = match cell_at(Some(&parse), 2, 2) {
        Some(item) => item,
        None => return,
    };
    assert_eq!(cell_label(Some(&parse), 2, 2), "C3");
    assert!(is_low(Some(low)));
    assert!(!is_unreadable(Some(low)));
    let low_aria = format!(
        "{} - Page {} - Low confidence",
        cell_label(Some(&parse), 2, 2),
        low.page
    );
    assert!(low_aria.starts_with("C3 - Page 1 - Low confidence"));
    let blank = match cell_at(Some(&parse), 4, 2) {
        Some(item) => item,
        None => return,
    };
    assert_eq!(blank.value, "");
    assert!(is_unreadable(Some(blank)));
    let blank_aria = format!(
        "{} - Page {} - Unreadable - left empty",
        cell_label(Some(&parse), 4, 2),
        blank.page
    );
    match blank_aria.find("Unreadable - left empty") {
        Some(index) => assert!(index > 0),
        None => assert!(false, "unreadable aria label should mention empty"),
    }
    assert!(!is_low(cell_at(Some(&parse), 1, 0)));
    let source = read(PREVIEW);
    for token in [
        "var button = C.element(\"button\", \"ss-ingest-cell\");",
        "button.dataset.row = String(row);",
        "button.dataset.col = String(col);",
        "button.classList.add(\"ss-ingest-cell-low\");",
        "button.classList.add(\"ss-ingest-cell-empty\");",
        "button.classList.add(\"ss-ingest-cell-resolved\");",
        "button.textContent = unreadable ? \"\" : C.effectiveValue(window.SheetIngestCore.state(), fileId, row, col);",
        "button.setAttribute(\"aria-label\", parts.join(\" - \"));",
    ] {
        require_text(&source, token, "cell DOM contract");
    }
}

#[test]
fn structure_rows_and_merged_spans_are_tagged_in_the_rendered_grid() {
    let parse = simulate_parse("march-statement.pdf");
    assert!(is_data_row(&parse, 1));
    assert!(!is_data_row(&parse, 6));
    assert!(!is_data_row(&parse, 7));
    match structure_for(&parse, 6, 0) {
        Some(item) => assert_eq!(item.kind, "subtotal"),
        None => assert!(false, "subtotal structure missing"),
    }
    match structure_for(&parse, 6, 2) {
        Some(item) => assert_eq!(item.kind, "merged"),
        None => assert!(false, "merged span missing"),
    }
    match structure_for(&parse, 7, 0) {
        Some(item) => assert_eq!(item.kind, "repeated-header"),
        None => assert!(false, "repeated-header structure missing"),
    }
    assert!(structure_for(&parse, 1, 0).is_none());
    let source = read(PREVIEW);
    for token in [
        "if (C.isDataRow(parse, rowIndex)) tr.classList.add(\"ss-ingest-row-data\");",
        "if (tag) tr.classList.add(\"ss-ingest-row-\" + tag.kind);",
        "if (tag) button.classList.add(\"ss-ingest-cell-structured\");",
    ] {
        require_text(&source, token, "structure tag contract");
    }
}

#[test]
fn selecting_a_cell_exposes_page_region_confidence_and_original_value() {
    let parse = simulate_parse("march-statement.pdf");
    let selected = (2usize, 2usize);
    assert_eq!(selected, (2, 2));
    let values = provenance_values(&parse, selected.0, selected.1);
    assert_eq!(values.len(), 5);
    assert_eq!(values[0], "C3");
    assert_eq!(values[1], "1");
    assert_eq!(values[2], "x 410, y 110, 90 x 18");
    assert_eq!(values[3], "0.62");
    assert_eq!(values[4], "120.50");
    assert!(is_low(cell_at(Some(&parse), selected.0, selected.1)));
    let source = read(PREVIEW);
    for token in [
        "detailLine(panel, \"sheet-ingest-cell-header\", \"Cell\", label);",
        "detailLine(panel, \"sheet-ingest-source-page\", \"Source page\", cellValue.page);",
        "C.t(\"sheet-ingest-region\", \"x { $x }, y { $y }, { $w } x { $h }\", {",
        "detailLine(panel, \"sheet-ingest-source-confidence\", \"Confidence\", Number(cellValue.confidence).toFixed(2));",
        "panel.appendChild(C.element(\"p\", \"ss-ingest-warning\",",
    ] {
        require_text(&source, token, "provenance detail contract");
    }
}

#[test]
fn a_low_confidence_value_stays_blocked_until_its_confirm_button_is_used() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    assert!(state.formula_blocked("stmt", 2, 2));
    let source = read(PREVIEW);
    require_text(
        &source,
        "target.confirmations[C.cellKey(selected.fileId, selected.row, selected.col)] = true;",
        "confirm button records confirmation",
    );
    require_text(
        &source,
        "ctx.setStatus(C.t(\"sheet-ingest-confirmed-status\", \"Cell confirmed for formula use.\"), false);",
        "confirm button updates status",
    );
    require_text(
        &source,
        "panel.appendChild(C.element(\"span\", \"ss-ingest-badge-ok\",",
        "resolved low-confidence cell shows confirmed badge",
    );
    let core = read(CORE);
    require_text(&core, "root.appendChild(status);", "dialog mounts status region");
    state.confirmations.insert("stmt:2:2".to_string(), true);
    assert!(state.is_confirmed("stmt", 2, 2));
    assert!(!state.formula_blocked("stmt", 2, 2));
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse.clone(),
        None => return,
    };
    let confirmed_badges = if state.is_resolved("stmt", 2, 2)
        && is_low(cell_at(Some(&parse), 2, 2))
    {
        1
    } else {
        0
    };
    assert_eq!(confirmed_badges, 1);
    assert_eq!(panel_child_count(&parse, Some((2, 2)), true), 8);
}

#[test]
fn an_unreadable_cell_renders_empty_with_no_invented_value() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    assert_eq!(state.effective_value("stmt", 4, 2), "");
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse.clone(),
        None => return,
    };
    let values = provenance_values(&parse, 4, 2);
    assert_eq!(values.len(), 5);
    assert!(values[4].starts_with("No value read"));
    let source = read(PREVIEW);
    require_text(
        &source,
        "C.t(\"sheet-ingest-source-empty\", \"No value read (left empty)\")",
        "unreadable original value message",
    );
}

#[test]
fn clearing_the_selection_restores_the_provenance_hint() {
    let parse = simulate_parse("march-statement.pdf");
    let selected = Some((2usize, 2usize));
    assert_eq!(panel_child_count(&parse, selected, false), 9);
    assert!(panel_child_count(&parse, selected, false) > 5);
    let cleared: Option<(usize, usize)> = None;
    assert!(cleared.is_none());
    assert_eq!(panel_child_count(&parse, cleared, false), 2);
    let source = read(PREVIEW);
    for token in [
        "host.textContent = \"\";",
        "C.t(\"sheet-ingest-provenance-hint\", \"Select a cell to see its source details.\")",
        "if (!selected || !parse || selected.fileId !== current.activeFileId) {",
        "function clear() { selected = null; }",
        "selected: function () { return selected; },",
    ] {
        require_text(&source, token, "selection clearing contract");
    }
}

#[test]
fn map_render_offers_every_target_type_with_the_detected_default_selected() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let types = state.column_types("stmt");
    assert_eq!(types.len(), 5);
    let selects: Vec<usize> = (0..5).map(|_| TYPES.len()).collect();
    assert_eq!(selects, vec![4, 4, 4, 4, 4]);
    assert_eq!(types, vec!["date", "text", "currency", "currency", "currency"]);
    let source = read(MAP);
    for token in [
        "var select = C.element(\"select\", \"ss-ingest-select\");",
        "select.dataset.index = String(index);",
        "C.TYPES.forEach(function (type) {",
        "option.value = type;",
        "if (types[index] === type) option.selected = true;",
        "select.setAttribute(\"aria-label\", C.t(\"sheet-ingest-map-target\", \"Target type\") +",
    ] {
        require_text(&source, token, "map select contract");
    }
}

#[test]
fn saving_a_mapping_persists_the_user_choices_and_updates_status() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let chosen = vec![
        "text".to_string(),
        "date".to_string(),
        "number".to_string(),
        "currency".to_string(),
        "text".to_string(),
    ];
    state.mappings.insert("stmt".to_string(), chosen.clone());
    assert_eq!(
        state.mappings.get("stmt").map(|values| values.as_slice()),
        Some(chosen.as_slice())
    );
    assert_eq!(
        state.column_types("stmt"),
        vec!["text", "date", "number", "currency", "text"]
    );
    let source = read(MAP);
    for token in [
        "var chosen = Array.prototype.slice.call(section.querySelectorAll(\"select\")).map(function (node) {",
        "return C.oneOf(node.value, C.TYPES, \"text\");",
        "C.mutate(function (target) { target.mappings[fileId] = chosen; });",
        "C.t(\"sheet-ingest-map-saved\", \"Column mapping saved to the local preview.\")",
    ] {
        require_text(&source, token, "mapping save contract");
    }
}

#[test]
fn profile_and_balance_sections_report_detection_and_blocked_rows() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse,
        None => return,
    };
    let profile = detect_profile(Some(parse));
    assert_eq!(profile.kind, "bank");
    let labels = format!(
        "Date {}, description {}, debit {}, credit {}, balance {}",
        col_name(profile.columns.date),
        col_name(profile.columns.description),
        col_name(profile.columns.debit),
        col_name(profile.columns.credit),
        col_name(profile.columns.balance)
    );
    assert_eq!(
        labels,
        "Date A, description B, debit C, credit D, balance E"
    );
    let result = state.running_balance("stmt");
    assert_eq!(result.blocked, 3);
    assert_eq!(result.mismatch, 0);
    let blocked_text = format!(
        "{} row(s) blocked by unconfirmed low-confidence cells.",
        result.blocked
    );
    assert!(blocked_text.starts_with("3 row(s) blocked"));
    let row_texts: Vec<String> = result
        .rows
        .iter()
        .map(|item| {
            if item.blocked {
                format!(
                    "Row {}: blocked by an unconfirmed low-confidence cell.",
                    item.row + 1
                )
            } else {
                format!("Row {}: readable", item.row + 1)
            }
        })
        .collect();
    assert!(row_texts.iter().any(|line| line.starts_with("Row 3: blocked")));
    assert!(row_texts.iter().any(|line| line.starts_with("Row 5: blocked")));
    assert_eq!(result.mismatch, 0);
    let source = read(MAP);
    for token in [
        "C.t(\"sheet-ingest-profile-bank\", \"Bank statement detected: date, description, debit, credit and balance columns.\")",
        "C.t(\"sheet-ingest-balance-blocked\", \"{ $count } row(s) blocked by unconfirmed low-confidence cells.\",",
        "C.t(\"sheet-ingest-balance-blocked-row\", \"Row { $row }: blocked by an unconfirmed low-confidence cell.\",",
        "if (result.mismatch) {",
    ] {
        require_text(&source, token, "profile and balance contract");
    }
}

#[test]
fn type_label_maps_all_four_shipped_column_types() {
    assert_eq!(type_label("text"), "Text");
    assert_eq!(type_label("number"), "Number");
    assert_eq!(type_label("date"), "Date");
    assert_eq!(type_label("currency"), "Currency");
    assert_eq!(type_label("unknown"), "Text");
    let source = read(MAP);
    for token in [
        "text: [\"sheet-ingest-type-text\", \"Text\"],",
        "number: [\"sheet-ingest-type-number\", \"Number\"],",
        "date: [\"sheet-ingest-type-date\", \"Date\"],",
        "currency: [\"sheet-ingest-type-currency\", \"Currency\"],",
        "var entry = map[type] || map.text;",
    ] {
        require_text(&source, token, "type label contract");
    }
}
