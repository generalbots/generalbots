use crate::apps_ui::batch_34::folder_root::dom::Rect;
use crate::apps_ui::batch_34::folder_root::overflow::{OverflowEnv, OverflowOptions};
use crate::apps_ui::batch_34::folder_root::overflow_fixtures::{attr, entry_labels, find_by_label, eq_labels};
use crate::apps_ui::batch_34::folder_root::support::require;

const SHEET_LONG: &str = "Comando extremamente longo para confirmar que nenhum texto fica cortado";

struct SheetParts {
    main: usize,
    second: usize,
    format: usize,
    family: usize,
    size: usize,
    bold: usize,
    align: usize,
    share: usize,
    split: usize,
    color: usize,
    storage: usize,
}

fn row(env: &mut OverflowEnv, app: usize, class: &str, width: f64, scroll: f64) -> usize {
    let element = env.dom.create("div");
    env.dom.set_class_name(element, class);
    env.set_rect(element, Rect::new(0.0, width, 0.0, 40.0));
    env.set_scroll(element, scroll, width);
    env.dom.append(app, element);
    element
}

struct SheetCommand {
    tag: &'static str,
    id: &'static str,
    label: &'static str,
    left: f64,
    hidden: bool,
    attrs: Vec<(&'static str, &'static str)>,
}

fn sheet_command(env: &mut OverflowEnv, parent: usize, options: SheetCommand) -> usize {
    let element = env.dom.create(options.tag);
    if !options.id.is_empty() {
        env.dom.set_id(element, options.id);
    }
    env.dom.set_attr(element, "aria-label", options.label);
    env.dom.set_text(element, options.label);
    let rect = if options.hidden {
        Rect::new(400.0 + options.left, 460.0 + options.left, 0.0, 40.0)
    } else {
        Rect::new(options.left, options.left + 60.0, 0.0, 40.0)
    };
    env.set_rect(element, rect);
    for (name, value) in options.attrs {
        env.dom.set_attr(element, name, value);
    }
    env.dom.append(parent, element);
    element
}

fn build_sheet(env: &mut OverflowEnv) -> SheetParts {
    let app = env.dom.create("div");
    env.dom.set_id(app, "sheet-app");
    let body = env.dom.body;
    env.dom.append(body, app);
    let main = row(env, app, "sheet-toolbar-row sheet-toolbar-row-main", 200.0, 900.0);
    let second = row(env, app, "sheet-toolbar-row sheet-toolbar-row-main", 200.0, 700.0);
    env.dom.set_id(second, "sheetSecond");
    sheet_command(env, second, SheetCommand {
        tag: "button", id: "secondShare", label: "Share", left: 210.0, hidden: false,
        attrs: vec![("data-command-priority", "10")],
    });
    let format = row(env, app, "sheet-toolbar-row sheet-toolbar-row-format", 200.0, 200.0);
    let family = sheet_command(env, format, SheetCommand {
        tag: "select", id: "fontFamilySelect", label: "Font family", left: 0.0, hidden: false,
        attrs: vec![("aria-label", "Font family")],
    });
    env.dom.nodes[family].inner_html = "<option value=\"Arial\">Arial</option><option value=\"Georgia\">Georgia</option>".into();
    env.dom.nodes[family].value = "Georgia".into();
    let size = sheet_command(env, format, SheetCommand {
        tag: "input", id: "fontSizeInput", label: "Font size", left: 60.0, hidden: false, attrs: vec![],
    });
    env.dom.nodes[size].value = "11".into();
    let search = sheet_command(env, main, SheetCommand {
        tag: "input", id: "sheetSearch", label: "Search", left: 0.0, hidden: false,
        attrs: vec![("type", "search")],
    });
    env.dom.nodes[search].value = String::new();
    let bold = sheet_command(env, main, SheetCommand {
        tag: "button", id: "boldBtn", label: "Bold", left: 70.0, hidden: true,
        attrs: vec![
            ("data-gb-command", "sheet.bold"), ("aria-pressed", "true"),
            ("data-gb-shortcut", "Control+B"), ("data-command-group", "format"),
            ("data-command-group-label", "Format"), ("data-command-priority", "10"),
            ("data-gb-icon", "bold"),
        ],
    });
    let align = sheet_command(env, main, SheetCommand {
        tag: "button", id: "alignLeftBtn", label: "Align left", left: 140.0, hidden: false,
        attrs: vec![
            ("data-gb-command", "sheet.align-left"), ("data-command-group", "format"),
            ("data-command-group-label", "Format"), ("data-command-priority", "20"),
            ("data-command-disabled-reason", "Align left is unavailable"),
        ],
    });
    env.dom.nodes[align].disabled = true;
    let share = sheet_command(env, main, SheetCommand {
        tag: "button", id: "shareBtn", label: "Share", left: 210.0, hidden: false,
        attrs: vec![
            ("data-command-group", "actions"), ("data-command-group-label", "Actions"),
            ("data-command-priority", "30"),
        ],
    });
    let split = sheet_command(env, main, SheetCommand {
        tag: "button", id: "splitPrimary", label: "Split command", left: 280.0, hidden: false,
        attrs: vec![("data-gb-split", "true"), ("data-command-priority", "40")],
    });
    sheet_command(env, main, SheetCommand {
        tag: "button", id: "adminBtn", label: "Admin only", left: 350.0, hidden: false,
        attrs: vec![("data-gb-permission", "admin"), ("data-command-priority", "5")],
    });
    sheet_command(env, main, SheetCommand {
        tag: "button", id: "longBtn", label: "", left: 420.0, hidden: false,
        attrs: vec![("data-i18n-aria-label", "long-command"), ("data-command-priority", "50")],
    });
    let color = sheet_command(env, main, SheetCommand {
        tag: "button", id: "fillColorTrigger", label: "Fill color", left: 490.0, hidden: false,
        attrs: vec![("data-gb-color-for", "fillColorBtn"), ("data-command-priority", "60")],
    });
    let storage = env.dom.create("input");
    env.dom.set_id(storage, "fillColorBtn");
    env.dom.set_attr(storage, "type", "hidden");
    env.dom.append(main, storage);
    SheetParts { main, second, format, family, size, bold, align, share, split, color, storage }
}

fn boot_sheet(env: &mut OverflowEnv, narrow: bool) -> Result<(), String> {
    env.set_narrow(narrow);
    let mut options = OverflowOptions::base(
        "sheet",
        ".sheet-toolbar-row, .sheet-toolbar-row .toolbar-center",
        "button, select, input, label.sheet-color, [role='button']",
        "sheet-overflow-more",
        "More commands",
        "sheet-overflow-empty",
        "No hidden commands",
    );
    options.type_panel = true;
    env.init(&options)?;
    Ok(())
}

fn json_labels(labels: &[String]) -> String {
    labels.join("|")
}

pub fn run_sheet_fixture_checks() -> Result<(), String> {
    // Narrow: typography panel stays behind typePanel.
    let mut env = OverflowEnv::new(SHEET_LONG, true);
    let parts = build_sheet(&mut env);
    boot_sheet(&mut env, true)?;
    let btn = env.dom.query(parts.main, ".toolbar-overflow-btn").ok_or_else(|| "sheet chevron".to_string())?;
    let menu = env.menu_for(parts.main).ok_or_else(|| "sheet menu".to_string())?;
    require(env.dom.has_class(btn, "visible"), "sheet chevron visible on overflow")?;
    env.btn_click(parts.main)?;
    let labels = entry_labels(&env, menu);
    require(labels.contains(&"Font family".to_string()), "format row reachable on phone")?;
    require(labels.contains(&"Font size".to_string()), "font size reachable on phone")?;
    require(!labels.contains(&"Search".to_string()), "search stays landmark")?;
    let nav = env.entries_for_menu(menu);
    require(nav.len() >= 2, "sheet nav has at least two commands")?;
    let first_nav = nav.first().copied();
    let second_nav = nav.get(1).copied();
    let last_nav = nav.last().copied();
    require(env.dom.active_element == first_nav, "opening focuses first command")?;
    env.menu_keydown(parts.main, "ArrowDown")?;
    require(env.dom.active_element == second_nav, "ArrowDown moves next")?;
    env.menu_keydown(parts.main, "End")?;
    require(env.dom.active_element == last_nav, "End reaches last command")?;
    env.menu_keydown(parts.main, "Home")?;
    require(env.dom.active_element == first_nav, "Home returns first")?;
    let size_entry = find_by_label(&env, menu, "Font size").ok_or_else(|| "Font size entry".to_string())?;
    env.entry_click(size_entry)?;
    require(env.dom.query(menu, ".sheet-type-panel").is_some(), "type panel opens behind flag")?;
    require(!env.dom.nodes[menu].hidden, "panel keeps menu open")?;
    env.menu_keydown(parts.main, "Escape")?;
    require(env.dom.query(menu, ".sheet-type-panel").is_none(), "Escape dismisses panel first")?;
    require(!env.dom.nodes[menu].hidden, "menu survives first Escape")?;
    env.menu_keydown(parts.main, "Escape")?;
    require(env.dom.nodes[menu].hidden, "second Escape closes menu")?;
    require(env.dom.active_element == Some(btn), "Escape returns focus to chevron")?;

    // Wide: shared metadata, grouping, priority, permissions.
    let mut env = OverflowEnv::new(SHEET_LONG, false);
    let parts = build_sheet(&mut env);
    boot_sheet(&mut env, false)?;
    let btn = env.dom.query(parts.main, ".toolbar-overflow-btn").ok_or_else(|| "sheet chevron".to_string())?;
    env.btn_click(parts.main)?;
    let menu = env.menu_for(parts.main).ok_or_else(|| "sheet menu".to_string())?;
    let labels = entry_labels(&env, menu);
    require(
        labels.len() >= 5 && eq_labels(&labels[..5], &["Bold", "Align left", "Share", "Split command", SHEET_LONG]),
        format!("sheet priority labels: {labels:?}"),
    )?;
    require(!labels.contains(&"Admin only".to_string()), "denied permission absent")?;
    require(labels.contains(&"Fill color".to_string()), "colour trigger reachable")?;
    require(!json_labels(&labels).ends_with("Command"), "no placeholder label invented")?;
    let groups: Vec<String> = env.dom.query_all(menu, ".tb-overflow-group-label").into_iter().map(|el| env.dom.text_content(el)).collect();
    require(eq_labels(&groups, &["Format", "Actions"]), format!("sheet groups: {groups:?}"))?;
    let bold = find_by_label(&env, menu, "Bold").ok_or_else(|| "bold entry".to_string())?;
    require(attr(&env, bold, "role") == "menuitemcheckbox", "bold checkbox role")?;
    require(attr(&env, bold, "aria-checked") == "true", "bold checked state")?;
    require(env.dom.query(bold, ".tb-overflow-check").is_some(), "checked mark exists")?;
    require(attr(&env, bold, "aria-keyshortcuts") == "Control+B", "bold shortcut attr")?;
    let shortcut = env.dom.query(bold, ".tb-overflow-shortcut").ok_or_else(|| "bold shortcut".to_string())?;
    require(env.dom.text_content(shortcut) == "Ctrl+B", "shortcut text Ctrl+B")?;
    require(attr(&env, bold, "data-command-group") == "format", "bold group attr")?;
    require(attr(&env, bold, "data-command-priority") == "10", "bold priority attr")?;
    let icon = env.dom.query(bold, ".tb-overflow-icon").ok_or_else(|| "bold icon".to_string())?;
    require(attr(&env, icon, "data-icon") == "bold", "bold icon data")?;
    let align = find_by_label(&env, menu, "Align left").ok_or_else(|| "align entry".to_string())?;
    require(attr(&env, align, "aria-disabled") == "true", "align disabled attr")?;
    let reason = env.dom.query(align, ".tb-overflow-reason").ok_or_else(|| "align reason".to_string())?;
    require(env.dom.text_content(reason) == "Align left is unavailable", "disabled reason text")?;
    let long = find_by_label(&env, menu, SHEET_LONG).ok_or_else(|| "long entry".to_string())?;
    require(env.dom.text_content(long).contains(SHEET_LONG), "long localized label not truncated")?;

    // Dispatch once and preserve ids.
    let mut env = OverflowEnv::new(SHEET_LONG, false);
    let parts = build_sheet(&mut env);
    boot_sheet(&mut env, false)?;
    let btn = env.dom.query(parts.main, ".toolbar-overflow-btn").ok_or_else(|| "sheet chevron".to_string())?;
    env.btn_click(parts.main)?;
    let menu = env.menu_for(parts.main).ok_or_else(|| "sheet menu".to_string())?;
    for (label, source) in [("Share", parts.share), ("Split command", parts.split), ("Fill color", parts.color)] {
        let entry = find_by_label(&env, menu, label).ok_or_else(|| format!("{label} entry"))?;
        env.entry_click(entry)?;
        require(env.dom.nodes[source].clicks == 1, format!("{label} dispatches once"))?;
    }
    require(env.dom.doc_query_all("#splitPrimary").len() == 1, "no cloned split id")?;
    require(env.dom.doc_query_all("#fillColorBtn").len() == 1, "storage field stays unique")?;
    require(!env.dom.nodes[parts.storage].hidden, "storage field untouched")?;

    // Independent menus and observer release.
    let mut env = OverflowEnv::new(SHEET_LONG, false);
    let parts = build_sheet(&mut env);
    boot_sheet(&mut env, false)?;
    let all_buttons = env.dom.doc_query_all(".toolbar-overflow-btn");
    let menus = env.dom.doc_query_all(".toolbar-overflow-menu");
    let main_buttons: Vec<usize> = all_buttons
        .into_iter()
        .filter(|&btn| {
            env.dom.nodes[btn]
                .parent
                .map(|parent| env.dom.has_class(parent, "sheet-toolbar-row-main"))
                .unwrap_or(false)
        })
        .collect();
    require(main_buttons.len() == 2, "two editors get two chevrons")?;
    require(menus.len() >= 2, "each toolbar row gets menu")?;
    let first_menu = env.menu_for(parts.main).ok_or_else(|| "first menu".to_string())?;
    let second_menu = env.menu_for(parts.second).ok_or_else(|| "second menu".to_string())?;
    require(
        env.dom.nodes[main_buttons[0]].id != env.dom.nodes[main_buttons[1]].id,
        "stable button ids unique per instance",
    )?;
    require(env.dom.nodes[first_menu].id != env.dom.nodes[second_menu].id, "menu ids unique per instance")?;
    env.btn_click(parts.main)?;
    env.btn_click(parts.second)?;
    require(env.dom.nodes[first_menu].hidden, "opening one menu closes other")?;
    require(!env.dom.nodes[second_menu].hidden, "second editor owns open menu")?;
    let metrics = env.metrics(parts.second).ok_or_else(|| "second metrics".to_string())?;
    require(metrics.expanded && metrics.items > 0, "second metrics expanded")?;
    let observer = env
        .observers
        .iter()
        .position(|item| item.target == parts.second)
        .ok_or_else(|| "second observer missing".to_string())?;
    let before_menus = env.dom.doc_query_all(".toolbar-overflow-menu").len();
    let before_buttons = env.dom.doc_query_all(".toolbar-overflow-btn").len();
    require(env.destroy(parts.second), "destroy returns true")?;
    require(env.observers[observer].disconnected, "destroy releases observer")?;
    require(env.dom.doc_query_all(".toolbar-overflow-menu").len() == before_menus - 1, "destroy removes menu")?;
    require(env.dom.doc_query_all(".toolbar-overflow-btn").len() == before_buttons - 1, "destroy removes chevron")?;
    let _ = parts.family;
    let _ = parts.size;
    let _ = parts.bold;
    let _ = parts.align;
    let _ = parts.format;
    Ok(())
}

