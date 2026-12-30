use super::charts_core::{Mount, TranslateMode};
use super::charts_world::ChartsWorld;
use super::support::{require_text, suite};
use std::collections::BTreeSet;

fn open_columns_world(mode: TranslateMode) -> Result<ChartsWorld, String> {
    let mut world = ChartsWorld::new(true, mode);
    world.open_editor(None, 0.0)?;
    Ok(world)
}

fn css_rule<'a>(css: &'a str, selector: &str) -> &'a str {
    let needle = format!("{selector} {{");
    let at = match css.find(&needle) {
        Some(index) => index,
        None => return "",
    };
    let rest = &css[at..];
    match rest.find('}') {
        Some(end) => &rest[..=end],
        None => rest,
    }
}

fn all_value_labels(world: &ChartsWorld) -> Result<Vec<String>, String> {
    let rows = world.rows_count()? - 1;
    let series = world.header_cells()? - 1;
    let mut out = Vec::new();
    for row in 0..rows {
        for series_index in 0..series {
            out.push(world.input_aria(world.value_input_id(row, series_index)?)?);
        }
    }
    Ok(out)
}

#[test]
fn header_and_rows_share_one_column_template_and_stylesheet_contract() -> Result<(), String> {
    let world = open_columns_world(TranslateMode::Default)?;
    assert_eq!(
        world.grid_template()?,
        "repeat(2, minmax(var(--gbch-track-min, 132px), 1fr))"
    );
    assert_eq!(world.grid_cols()?, "2");
    assert_eq!(world.rows_count()?, 4);
    assert_eq!(world.header_cells()?, 2);
    for row in 0..3 {
        assert_eq!(world.body_row_children(row)?, 2);
    }

    let css = suite("slides/slides-charts.css")?;
    let grid_rule = css_rule(&css, ".gbch-grid");
    let row_rule = css_rule(&css, ".gbch-grid-row");
    let cell_rule = css_rule(&css, ".gbch-grid-cell");
    let field_rule = css_rule(&css, ".gbch-grid-row input");
    assert!(grid_rule.contains("overflow-x: auto"));
    assert!(row_rule.contains("display: grid"));
    assert!(row_rule.contains("grid-template-columns: var(--gbch-template"));
    assert!(row_rule.contains("min-width: calc(var(--gbch-cols"));
    assert!(!row_rule.contains("display: flex"));
    assert!(!cell_rule.contains("min-width: 130px"));
    assert!(!field_rule.contains("max-width: 130px"));
    assert!(field_rule.contains("width: 100%"));
    assert!(css.contains(".gbch-grid { --gbch-track-min: 112px; }"));
    Ok(())
}

#[test]
fn each_series_header_owns_its_data_column() -> Result<(), String> {
    let mut world = open_columns_world(TranslateMode::Default)?;
    world.click_add_series()?;
    world.click_add_series()?;
    assert_eq!(world.header_cells()?, 4);
    for row in 0..3 {
        assert_eq!(world.body_row_children(row)?, 4);
    }
    for (index, name) in ["Alpha", "Beta", "Gamma"].iter().enumerate() {
        let id = world.name_input_id(index)?;
        world.fire_input(id, name)?;
    }
    let writes = [
        (0_usize, 0_usize, "11"),
        (0, 1, "22"),
        (0, 2, "33"),
        (1, 0, "44"),
        (1, 1, "55"),
        (1, 2, "66"),
    ];
    for (row, series_index, value) in writes {
        let id = world.value_input_id(row, series_index)?;
        world.fire_input(id, value)?;
    }
    world.click_footer("slides-charts-save")?;
    let saved = world.last_saved()?;
    let names: Vec<String> = saved.series.iter().map(|item| item.name.clone()).collect();
    assert_eq!(names.join(","), "Alpha,Beta,Gamma");
    assert_eq!(saved.series[0].values[0], 11.0);
    assert_eq!(saved.series[1].values[0], 22.0);
    assert_eq!(saved.series[2].values[0], 33.0);
    assert_eq!(saved.series[0].values[1], 44.0);
    assert_eq!(saved.series[1].values[1], 55.0);
    assert_eq!(saved.series[2].values[1], 66.0);
    assert!(world.grid_template()?.starts_with("repeat(4,"));
    world.close_dialog()?;
    Ok(())
}

#[test]
fn numeric_fields_announce_category_and_series() -> Result<(), String> {
    let mut world = open_columns_world(TranslateMode::ValueLabelled)?;
    world.click_add_series()?;
    world.click_add_series()?;
    for (index, name) in ["Revenue", "Costs", "Margin"].iter().enumerate() {
        let id = world.name_input_id(index)?;
        world.fire_input(id, name)?;
    }
    let category0 = world.category_input_id(0)?;
    world.fire_input(category0, "January")?;
    let category1 = world.category_input_id(1)?;
    world.fire_input(category1, "February")?;

    let cell = world.value_input_id(0, 0)?;
    assert_eq!(
        world.input_aria(cell)?,
        "LOC Value for Revenue, January",
        "cell labels series and category via catalog"
    );
    assert!(
        world
            .seen_keys()
            .iter()
            .any(|key| key == "slides-charts-value-labelled"),
        "label comes from catalog key"
    );
    assert_eq!(
        world.input_aria(world.name_input_id(1)?)?,
        "Series 2 name"
    );
    assert_eq!(world.remove_button_label(1)?, "Remove series 2");
    assert_eq!(world.input_aria(world.category_input_id(0)?)?, "Category 1");

    let labels = all_value_labels(&world)?;
    assert_eq!(labels.len(), 9, "three series by three categories");
    assert!(!labels.iter().any(|label| label == "Value"));
    let unique: BTreeSet<&String> = labels.iter().collect();
    assert_eq!(unique.len(), labels.len(), "every value field is distinct");

    let rename = world.name_input_id(0)?;
    world.fire_input(rename, "Receita")?;
    let same_cell = world.value_input_id(0, 0)?;
    assert_eq!(same_cell, cell, "renaming relabels in place");
    assert_eq!(
        world.input_aria(cell)?,
        "LOC Value for Receita, January"
    );

    let blank = world.name_input_id(2)?;
    world.fire_input(blank, "")?;
    let blank_cell = world.value_input_id(0, 2)?;
    assert_eq!(
        world.input_aria(blank_cell)?,
        "LOC Value for Series 3, January",
        "empty series name falls back to number"
    );
    world.close_dialog()?;
    Ok(())
}

#[test]
fn removal_keeps_series_association_and_six_series_scroll() -> Result<(), String> {
    let mut world = open_columns_world(TranslateMode::Default)?;
    world.click_add_series()?;
    world.click_add_series()?;
    for (index, name) in ["A", "B", "C"].iter().enumerate() {
        let id = world.name_input_id(index)?;
        world.fire_input(id, name)?;
    }
    for (row, values) in [(0_usize, ["1", "2", "3"]), (1, ["4", "5", "6"])] {
        for (series_index, value) in values.iter().enumerate() {
            let id = world.value_input_id(row, series_index)?;
            world.fire_input(id, value)?;
        }
    }
    world.click_remove_series(1)?;
    assert_eq!(world.header_cells()?, 3);
    assert_eq!(world.input_value(world.name_input_id(0)?)?, "A");
    assert_eq!(world.input_value(world.name_input_id(1)?)?, "C");
    assert_eq!(world.remove_button_label(1)?, "Remove series 2");
    world.click_footer("slides-charts-save")?;
    let saved = world.last_saved()?;
    let names: Vec<String> = saved.series.iter().map(|item| item.name.clone()).collect();
    assert_eq!(names.join(","), "A,C");
    assert_eq!(saved.series[0].values[0], 1.0);
    assert_eq!(saved.series[0].values[1], 4.0);
    assert_eq!(saved.series[1].values[0], 3.0);
    assert_eq!(saved.series[1].values[1], 6.0);
    world.close_dialog()?;

    let mut wide = open_columns_world(TranslateMode::Default)?;
    for _ in 0..5 {
        wide.click_add_series()?;
    }
    assert_eq!(wide.header_cells()?, 7);
    for row in 0..3 {
        assert_eq!(wide.body_row_children(row)?, 7);
    }
    assert!(wide.grid_template()?.starts_with("repeat(7,"));
    assert_eq!(wide.grid_cols()?, "7");
    let labels = all_value_labels(&wide)?;
    assert_eq!(labels.len(), 18);
    let unique: BTreeSet<&String> = labels.iter().collect();
    assert_eq!(unique.len(), labels.len());
    let last_cell = wide.value_input_id(2, 5)?;
    assert_eq!(wide.input_aria(last_cell)?, "Value for Series 6, Q3");
    assert_eq!(wide.overlay_parent(), Mount::Host);
    wide.close_dialog()?;
    Ok(())
}

#[test]
fn slides_charts_columns_source_contracts() -> Result<(), String> {
    let editor = suite("slides/modules/82_charts_editor.js")?;
    for needle in [
        "function seriesLabel(working, index)",
        "function categoryLabel(working, index)",
        "function ariaLabel(node, key, fallback, params)",
        "function syncLabels() {",
        "\"slides-charts-series-name-n\"",
        "\"Series { $n } name\"",
        "\"slides-charts-remove-series\"",
        "\"Remove series { $n }\"",
        "\"slides-charts-category-n\"",
        "\"Category { $n }\"",
        "\"slides-charts-value-labelled\"",
        "\"Value for { $series }, { $category }\"",
        "working.series.splice(index, 1); redraw(true);",
        "var remove = U.button(\"slides-charts-remove\", \"Remove\", function () {",
        "label.appendChild(input);",
        "cell.appendChild(input);",
        "cell.appendChild(remove);",
    ] {
        require_text(&editor, needle, "charts editor columns")?;
    }
    let state = suite("slides/modules/75_charts_state.js")?;
    for needle in [
        "var categories = strArray(raw.categories);",
        "var rawSeries = Array.isArray(raw.series) ? raw.series : [];",
        "while (values.length < categories.length) values.push(0);",
        "name: source.name === undefined || source.name === null ? \"\" : String(source.name),",
    ] {
        require_text(&state, needle, "charts state normalization")?;
    }
    let css = suite("slides/slides-charts.css")?;
    for needle in [
        "display: grid;",
        "grid-template-columns: var(--gbch-template, minmax(132px, 1fr));",
        "min-width: calc(var(--gbch-cols, 1) * (var(--gbch-track-min) + 6px));",
        "overflow-x: auto;",
        ".gbch-grid { --gbch-track-min: 112px; }",
    ] {
        require_text(&css, needle, "charts stylesheet")?;
    }
    Ok(())
}
