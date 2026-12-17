use super::sheet_scenarios_model::{capture, cell, reset_cell, Env, Selection};
use super::support::{require_text, suite};
use serde_json::json;

#[test]
fn scenarios_save_validation_round_trip_and_storage_failure() {
    let scenarios = suite("sheet/js/modules-sheet-advanced/42_structured_scenarios.js");
    let core = suite("sheet/js/modules-sheet-advanced/38_structured_core.js");
    let geometry = suite("sheet/js/modules-sheet-advanced/37a_structured_geometry.js");
    let commit = suite("sheet/js/modules-sheet-advanced/38a_structured_commit.js");
    assert!(!geometry.is_empty() && !commit.is_empty());
    for key in [
        "sheet-structured-scenario-name",
        "sheet-structured-scenario-description",
        "sheet-structured-scenario-add-cells",
    ] {
        require_text(&scenarios, &format!("\"{key}\""), key);
    }
    require_text(&scenarios, "\"sheet-structured-scenario-name\", \"Scenario name\"", "name label");
    require_text(&scenarios, "\"sheet-structured-scenario-description\", \"Description\"", "description label");
    require_text(&scenarios, "\"sheet-structured-scenario-add-cells\", \"Add cells (comma-separated)\"", "cells label");
    require_text(&scenarios, "\"ss-structured-scenario-name-error\"", "name error class");
    require_text(&scenarios, "\"ss-structured-scenario-cells-error\"", "cells error class");
    require_text(&scenarios, "scenario-cell-chip ss-structured-btn", "removable chip class");
    require_text(&scenarios, "ref + \" · \" + shown + \" ×\"", "chip shows ref and value");
    require_text(&scenarios, "S.save(next) !== true", "save failure is checked");
    require_text(&scenarios, "\"Could not save the scenario in this browser. Try again.\"", "save failure message");
    require_text(&scenarios, "\"A scenario named “{name}” already exists.\"", "duplicate name message");
    require_text(&scenarios, "\"Give the scenario a name.\"", "required name message");
    require_text(&scenarios, "\"Choose at least one cell to save.\"", "missing cells message");
    require_text(&scenarios, "\"Cell “{ref}” was not found. Check the reference.\"", "invalid ref message");
    require_text(&scenarios, "\"Cell “{ref}” is already in the list.\"", "duplicate ref message");
    require_text(&core, "localStorage.setItem(storageKey(), JSON.stringify(next));", "stored JSON");
    require_text(&core, "String(data.value) !== \"\"", "falsy values preserved");
    // Shipped capture() lives in the scenarios module (#3808) and rejects bad refs there.
    require_text(&scenarios, "Error(\"invalid reference: \" + ref)", "capture rejects invalid refs");

    // 1. Save asks for name/description and starts from the selection.
    let mut env = Env::new();
    env.set_cell("A1", cell(json!(0)));
    env.set_cell("B1", cell(json!("20")));
    env.set_selection(Some(Selection {
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 1,
    }));
    let dialog = env.open_scenarios();
    assert_eq!(dialog.input_count(), 3);
    let texts = dialog.chips(&env);
    assert_eq!(texts.len(), 2, "selection did not become two chips: {texts:?}");
    assert!(texts[0].contains("A1 · 0"), "numeric zero chip lost its value: {}", texts[0]);
    assert!(texts[1].contains("B1 · 20"), "text chip lost its value: {}", texts[1]);
    assert_eq!(dialog.empty_state_count(&env), 1, "expected exactly one empty state");

    // 2. Empty save explains the scenario fields, not goal seek.
    let mut env = Env::new();
    env.set_selection(None);
    let mut dialog = env.open_scenarios();
    dialog.save(&mut env);
    assert!(dialog.name_error.contains("name"), "missing scenario name error: {}", dialog.name_error);
    assert!(!dialog.name_error.contains("numeric"), "goal-seek error leaked: {}", dialog.name_error);
    assert!(
        dialog.cells_error.contains("at least one cell"),
        "missing cell-set error: {}",
        dialog.cells_error
    );
    assert_eq!(env.stored_scenarios().len(), 0, "invalid save stored a scenario");

    // 3. Invalid and duplicate refs are rejected without partial storage.
    let mut env = Env::new();
    env.set_cell("A1", cell(json!(0)));
    env.set_cell("B1", cell(json!("20")));
    let mut dialog = env.open_scenarios();
    dialog.add_input = "A1,invalid,B1".to_string();
    dialog.add_cells();
    assert!(dialog.cells_error.contains("invalid"), "invalid ref not explained: {}", dialog.cells_error);
    assert!(dialog.cells_error.contains("not found"), "invalid ref reason missing: {}", dialog.cells_error);
    assert_eq!(dialog.chips(&env).len(), 1, "invalid paste partially changed cell set");
    assert_eq!(env.stored_scenarios().len(), 0, "invalid paste stored a scenario");
    dialog.add_input = "B1".to_string();
    dialog.add_cells();
    assert_eq!(dialog.chips(&env).len(), 2, "valid paste was not added");
    assert_eq!(dialog.cells_error, "", "error survived a valid add");
    dialog.add_input = "B1".to_string();
    dialog.add_cells();
    assert!(
        dialog.cells_error.contains("already in the list"),
        "duplicate ref not explained: {}",
        dialog.cells_error
    );
    assert_eq!(dialog.chips(&env).len(), 2, "duplicate ref changed cell set");
    dialog.remove_chip(1);
    assert_eq!(dialog.chips(&env).len(), 1, "removing a chip did not update cell set");
    assert!(dialog.chips(&env)[0].contains("A1"), "removed wrong chip");

    // 4. Duplicate scenario names are rejected and keep the form.
    let mut env = Env::new();
    env.set_cell("A1", cell(json!("55")));
    let mut dialog = env.open_scenarios();
    dialog.name = "Budget".to_string();
    dialog.description = "Base case".to_string();
    dialog.save(&mut env);
    assert_eq!(env.stored_scenarios().len(), 1, "first scenario was not stored");
    assert_eq!(env.stored_scenarios()[0].description, "Base case");
    assert_eq!(dialog.empty_state_count(&env), 0, "empty state survived a save");
    dialog.name = "budget".to_string();
    dialog.save(&mut env);
    assert!(
        dialog.name_error.contains("already exists"),
        "duplicate name not explained: {}",
        dialog.name_error
    );
    assert_eq!(env.stored_scenarios().len(), 1, "duplicate name stored another scenario");
    assert_eq!(dialog.name, "budget", "duplicate save cleared the name");

    // 5. Zero, blank, false, negative and decimal values round-trip.
    let mut env = Env::new();
    env.set_cell("A1", cell(json!(0)));
    env.set_cell("B1", cell(json!("")));
    env.set_cell("C1", cell(json!(false)));
    env.set_cell("D1", cell(json!(-1.5)));
    env.set_cell("E1", cell(json!(2.25)));
    env.set_cell("F1", cell(json!("20")));
    let captured = capture(&env, &["A1", "B1", "C1", "D1", "E1", "F1"].map(String::from))
        .unwrap_or_else(|error| { assert!(false, "valid refs: {error:?}"); unreachable!() });
    let values: Vec<String> = captured.iter().map(|(_, value)| value.clone()).collect();
    assert_eq!(values.join("|"), "0||false|-1.5|2.25|20", "capture lost values");
    let invalid = capture(&env, &["A1".to_string(), "invalid".to_string()]);
    assert_eq!(invalid, Err("invalid".to_string()), "capture silently accepted invalid ref");

    let mut env = Env::new();
    env.set_cell("A1", cell(json!(0)));
    env.set_cell("B1", cell(json!("20")));
    env.set_selection(Some(Selection {
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 1,
    }));
    let mut dialog = env.open_scenarios();
    dialog.name = "Zero budget".to_string();
    dialog.save(&mut env);
    let saved = env.stored_scenarios();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].values.len(), 2, "not every cell was stored");
    assert_eq!(saved[0].values[0].value, "0", "zero stored as empty string");
    assert_eq!(saved[0].values[1].value, "20", "text value not stored");
    assert_eq!(
        env.stored_scenarios()[0].values[1].value,
        "20",
        "reopened state lost the value"
    );

    // 6. Storage failure keeps every form value and reports the failure.
    let mut env = Env::new();
    env.set_cell("A1", cell(json!(0)));
    let mut dialog = env.open_scenarios();
    dialog.name = "Retry me".to_string();
    dialog.description = "Keep this description".to_string();
    env.storage.failed = true;
    dialog.save(&mut env);
    env.storage.failed = false;
    assert!(
        dialog.status.contains("Could not save"),
        "storage failure reported as success: {}",
        dialog.status
    );
    assert!(dialog.status_error, "storage failure must be an error status");
    assert!(!dialog.status.contains("saved."), "failure still claimed saved: {}", dialog.status);
    assert_eq!(dialog.name, "Retry me", "storage failure cleared name");
    assert_eq!(dialog.description, "Keep this description", "storage failure cleared description");
    assert_eq!(dialog.chips(&env).len(), 1, "storage failure cleared cell set");
    assert_eq!(env.stored_scenarios().len(), 0, "storage failure persisted a scenario");
    dialog.save(&mut env);
    assert_eq!(env.stored_scenarios().len(), 1, "retry after storage failure did not save");
    assert!(
        dialog.status.contains("Retry me saved"),
        "retry did not report success: {}",
        dialog.status
    );
    assert!(!dialog.status_error, "successful retry must not be an error status");

    reset_cell(&mut env, "A1", json!(1));
    assert_eq!(env.cell_value_string(0, 0), "1");
}
