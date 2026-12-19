use crate::apps_ui::batch_34::folder_root::dom::Rect;
use crate::apps_ui::batch_34::folder_root::overflow::{OverflowEnv, OverflowOptions};
use crate::apps_ui::batch_34::folder_root::support::require;

const SHEET_LONG: &str = "Comando extremamente longo para confirmar que nenhum texto fica cortado";

pub(crate) fn attr(env: &OverflowEnv, el: usize, name: &str) -> String {
    env.dom.attr(el, name).unwrap_or("").to_string()
}

pub(crate) fn entry_labels(env: &OverflowEnv, menu: usize) -> Vec<String> {
    env.entries_for_menu(menu)
        .into_iter()
        .map(|entry| attr(env, entry, "data-command-label"))
        .collect()
}

pub(crate) fn find_by_label(env: &OverflowEnv, menu: usize, label: &str) -> Option<usize> {
    env.entries_for_menu(menu)
        .into_iter()
        .find(|&entry| attr(env, entry, "data-command-label") == label)
}

pub(crate) fn eq_labels(actual: &[String], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, b)| a.as_str() == *b)
}

#[derive(Debug, PartialEq, Eq)]
struct ExerciseResult {
    overflow: bool,
    labels: Vec<String>,
    expanded: String,
    dispatched: usize,
    document_closed: bool,
}

struct SharedToolbar {
    container: usize,
    commands: Vec<usize>,
}

fn build_shared_toolbar(env: &mut OverflowEnv, app: &str, wide: bool) -> SharedToolbar {
    let labels = ["Undo", "Bold", "Align left", "Insert table", "Share"];
    let container = env.dom.create("div");
    env.dom.set_class_name(container, &format!("{app}-toolbar-row {app}-toolbar-row-main"));
    env.set_rect(container, Rect::new(0.0, 200.0, 10.0, 50.0));
    let scroll = if wide { 800.0 } else { 420.0 };
    let client = if wide { 800.0 } else { 200.0 };
    env.set_scroll(container, scroll, client);
    let body = env.dom.body;
    env.dom.append(body, container);
    let mut commands = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let command = env.dom.create("button");
        env.dom.set_attr(command, "aria-label", label);
        let visible = wide || index < 2;
        let left = if visible { index as f64 * 70.0 } else { 210.0 + (index as f64 - 2.0) * 70.0 };
        env.set_rect(command, Rect::new(left, left + 60.0, 12.0, 48.0));
        env.dom.append(container, command);
        commands.push(command);
    }
    let storage = env.dom.create("input");
    env.dom.set_attr(storage, "type", "hidden");
    env.dom.set_id(storage, "fmtColor");
    env.dom.append(container, storage);
    SharedToolbar { container, commands }
}

fn boot_shared(env: &mut OverflowEnv, app: &str) -> Result<(), String> {
    let command_selector = if app == "docs" {
        "button, select, input, .docs-color, [role='button']"
    } else {
        "button, select, input, .sl-color, label, [role='button']"
    };
    let options = OverflowOptions::base(
        app,
        &format!(".{app}-toolbar-row, .{app}-toolbar .toolbar-center"),
        command_selector,
        &format!("{app}-overflow-more"),
        "More commands",
        &format!("{app}-overflow-empty"),
        "No hidden commands",
    );
    env.init(&options)?;
    Ok(())
}

fn exercise(app: &str, wide: bool) -> Result<ExerciseResult, String> {
    let mut env = OverflowEnv::new(SHEET_LONG, false);
    let toolbar = build_shared_toolbar(&mut env, app, wide);
    boot_shared(&mut env, app)?;
    let buttons: Vec<usize> = env
        .dom
        .nodes[toolbar.container]
        .children
        .iter()
        .copied()
        .filter(|&child| env.dom.has_class(child, "toolbar-overflow-btn"))
        .collect();
    require(buttons.len() == 1, format!("{app} must inject one chevron"))?;
    let menu = env
        .dom
        .doc_query_all(".toolbar-overflow-menu")
        .into_iter()
        .next()
        .ok_or_else(|| format!("{app} must create one menu"))?;
    let btn = buttons[0];
    let expanded_initial = attr(&env, btn, "aria-expanded");
    if wide {
        require(!env.dom.has_class(btn, "visible"), format!("{app} wide chevron hidden"))?;
        require(env.dom.nodes[menu].hidden, format!("{app} wide menu hidden"))?;
        return Ok(ExerciseResult {
            overflow: false,
            labels: Vec::new(),
            expanded: expanded_initial,
            dispatched: 0,
            document_closed: env.dom.nodes[menu].hidden,
        });
    }
    require(env.dom.has_class(btn, "visible"), format!("{app} chevron visible"))?;
    require(env.dom.nodes[menu].hidden, format!("{app} menu starts hidden"))?;
    require(attr(&env, btn, "aria-expanded") == "false", format!("{app} expanded starts false"))?;
    env.btn_click(toolbar.container)?;
    require(!env.dom.nodes[menu].hidden, format!("{app} menu opens"))?;
    require(attr(&env, btn, "aria-expanded") == "true", format!("{app} expanded opens"))?;
    let entries = env.entries_for_menu(menu);
    let labels: Vec<String> = entries
        .iter()
        .map(|&entry| env.dom.text_content(entry))
        .collect();
    require(
        eq_labels(&labels, &["Align left", "Insert table", "Share"]),
        format!("{app} hidden commands labels: {labels:?}"),
    )?;
    env.entry_click(entries[1])?;
    require(env.dom.nodes[toolbar.commands[3]].clicks == 1, format!("{app} dispatches command once"))?;
    require(env.dom.nodes[menu].hidden, format!("{app} menu closes after dispatch"))?;
    require(attr(&env, btn, "aria-expanded") == "false", format!("{app} expanded closes"))?;
    env.btn_click(toolbar.container)?;
    require(!env.dom.nodes[menu].hidden, format!("{app} menu reopens"))?;
    env.doc_click()?;
    require(env.dom.nodes[menu].hidden, format!("{app} document click closes"))?;
    require(
        env.t_calls().iter().any(|key| key == &format!("{app}-overflow-more")),
        format!("{app} uses its catalog key"),
    )?;
    Ok(ExerciseResult {
        overflow: true,
        labels,
        expanded: attr(&env, btn, "aria-expanded"),
        dispatched: env.dom.nodes[toolbar.commands[3]].clicks,
        document_closed: env.dom.nodes[menu].hidden,
    })
}

pub fn run_shared_fixture_checks() -> Result<(), String> {
    let docs = exercise("docs", false)?;
    let slides = exercise("slides", false)?;
    require(docs == slides, format!("docs/slides overflow behaviour differs: {docs:?} vs {slides:?}"))?;
    let docs_wide = exercise("docs", true)?;
    let slides_wide = exercise("slides", true)?;
    require(docs_wide == slides_wide, "docs/slides wide hidden chevron parity")?;
    Ok(())
}
