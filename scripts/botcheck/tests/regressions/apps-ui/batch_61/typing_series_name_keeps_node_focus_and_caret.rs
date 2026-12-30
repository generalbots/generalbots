use super::charts_core::{Mount, TranslateMode};
use super::charts_world::ChartsWorld;
use super::support::{require_text, suite};

fn open_focus_world() -> Result<ChartsWorld, String> {
    let mut world = ChartsWorld::new(true, TranslateMode::Default);
    world.open_editor(None, 0.0)?;
    Ok(world)
}

fn assert_steps_keep_node(steps: &[super::charts_core::Step]) -> Result<(), String> {
    for step in steps {
        if !step.focus_ok {
            return Err(format!("focus lost after {:?}", step.ch));
        }
        if !step.mounted_ok {
            return Err(format!("input detached after {:?}", step.ch));
        }
        if !step.caret_ok {
            return Err(format!(
                "caret mismatch after {:?}: {}..{} wanted {}",
                step.ch, step.selection_start, step.selection_end, step.caret
            ));
        }
    }
    Ok(())
}

#[test]
fn typing_series_name_keeps_node_focus_and_caret() -> Result<(), String> {
    let mut world = open_focus_world()?;
    assert_eq!(world.rows_count()?, 4, "header plus three categories");
    let name_id = world.name_input_id(0)?;
    let category_id = world.category_input_id(0)?;
    let value_id = world.value_input_id(0, 0)?;
    let frame_id = world.frame_id()?;
    let first_svg = world.svg_id()?;

    let typed = world.type_into(name_id, "Receita")?;
    assert_steps_keep_node(&typed.steps)?;
    assert_eq!(typed.value, "Receita");
    assert_eq!(typed.caret, 7);
    assert_eq!(world.name_input_id(0)?, name_id, "name node stays mounted");
    assert_eq!(world.frame_id()?, frame_id, "preview panel not rebuilt");
    assert_ne!(world.svg_id()?, first_svg, "preview chart refreshed in place");
    assert!(
        world.legend_labels()?.iter().any(|label| label == "Receita"),
        "legend shows typed series name"
    );

    world.set_selection(name_id, 3, 5)?;
    let fixed = world.rewrite_selection(name_id, "e")?;
    assert_steps_keep_node(&fixed)?;
    assert_eq!(world.input_value(name_id)?, "Receta");
    assert_eq!(world.input_selection(name_id)?, (4, 4));
    assert!(
        world.legend_labels()?.iter().any(|label| label == "Receta"),
        "legend follows mid-string correction"
    );

    world.composition_event(name_id, "compositionstart")?;
    let composed = world.type_into(name_id, "Recetas")?;
    assert_steps_keep_node(&composed.steps)?;
    world.composition_event(name_id, "compositionend")?;
    assert_eq!(world.name_input_id(0)?, name_id, "IME keeps original input");
    assert_eq!(world.input_value(name_id)?, "Recetas");
    assert!(
        world.legend_labels()?.iter().any(|label| label == "Recetas"),
        "legend follows composed name"
    );

    let category_typed = world.type_into(category_id, "Janeiro")?;
    assert_steps_keep_node(&category_typed.steps)?;
    assert_eq!(category_typed.value, "Janeiro");

    let value_typed = world.type_into(value_id, "12.5")?;
    assert_steps_keep_node(&value_typed.steps)?;
    assert_eq!(value_typed.value, "12.5");
    assert_eq!(value_typed.caret, 4);
    assert_eq!(world.category_input_id(0)?, category_id);
    assert_eq!(world.value_input_id(0, 0)?, value_id);
    assert_eq!(world.name_input_id(0)?, name_id);

    assert!(world.footer_has("slides-charts-save")?, "footer exposes Save");
    world.click_footer("slides-charts-save")?;
    let saved = world.last_saved()?;
    assert_eq!(saved.series[0].name, "Recetas", "saved series name");
    assert_eq!(saved.categories[0], "Janeiro", "saved category");
    assert_eq!(saved.series[0].values[0], 12.5, "saved decimal value");
    assert_eq!(world.overlay_parent(), Mount::Host);
    world.close_dialog()?;
    Ok(())
}

#[test]
fn slides_charts_focus_source_contracts() -> Result<(), String> {
    let editor = suite("slides/modules/82_charts_editor.js")?;
    for needle in [
        "if (structure === true) {",
        "api.body.textContent = \"\";",
        "E.compose(api, working, existing, holder);",
        "if (typeof holder.refreshPreview === \"function\") holder.refreshPreview();",
        "if (typeof holder.refreshA11y === \"function\") holder.refreshA11y();",
        "api.setStatus(\"slides-charts-status-preview\", \"Preview updated\");",
        "working.series[index].name = input.value;",
        "syncLabels();",
        "redraw(false);",
        "cell.addEventListener(\"input\", function () {",
        "working.series[seriesIndex].values[rowIndex] = C.num(cell.value, 0);",
    ] {
        require_text(&editor, needle, "charts editor in-place refresh")?;
    }
    let panels = suite("slides/modules/83_charts_editor_panels.js")?;
    for needle in [
        "function render() {",
        "frame.textContent = \"\";",
        "var svg = C.materialize(C.build(working, { theme: E.theme(), width: 440, height: 260 }));",
        "holder.refreshPreview = render;",
        "holder.refreshA11y = renderWarnings;",
        "if (working.a11y.showDataTable) {",
    ] {
        require_text(&panels, needle, "charts preview refresh")?;
    }
    Ok(())
}
