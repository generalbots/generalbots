use crate::apps_ui::batch_34::folder_root::dom::Rect;
use crate::apps_ui::batch_34::folder_root::overflow::{shortcut_text, OverflowEnv, OverflowOptions};
use crate::apps_ui::batch_34::folder_root::overflow_fixtures::{attr, entry_labels, find_by_label, eq_labels};
use crate::apps_ui::batch_34::folder_root::support::require;

const XRM_LONG: &str = "Comando muito longo para confirmar que o menu não corta o texto";

struct XrmParts {
    record: usize,
    editor_toolbar: usize,
    search: usize,
    create: usize,
    toggle: usize,
    refresh: usize,
    disabled: usize,
    status: usize,
}

struct XrmCommand {
    tag: &'static str,
    id: &'static str,
    label: &'static str,
    left: f64,
    attrs: Vec<(&'static str, &'static str)>,
}

fn xrm_element(env: &mut OverflowEnv, parent: Option<usize>, tag: &str, class: &str, width: Option<f64>, scroll: Option<f64>) -> usize {
    let node = env.dom.create(tag);
    if !class.is_empty() {
        env.dom.set_class_name(node, class);
    }
    if let Some(width) = width {
        env.set_rect(node, Rect::new(0.0, width, 0.0, 36.0));
        env.set_scroll(node, scroll.unwrap_or(width), width);
    }
    if let Some(parent) = parent {
        env.dom.append(parent, node);
    }
    node
}

fn xrm_command(env: &mut OverflowEnv, parent: usize, options: XrmCommand) -> usize {
    let node = env.dom.create(options.tag);
    if !options.id.is_empty() {
        env.dom.set_id(node, options.id);
    }
    env.dom.set_attr(node, "aria-label", options.label);
    env.dom.set_text(node, options.label);
    env.set_rect(node, Rect::new(400.0 + options.left, 460.0 + options.left, 0.0, 36.0));
    for (name, value) in options.attrs {
        env.dom.set_attr(node, name, value);
    }
    env.dom.append(parent, node);
    node
}

fn build_xrm(env: &mut OverflowEnv) -> XrmParts {
    let body = env.dom.body;
    let app = xrm_element(env, Some(body), "div", "xrm-container", None, None);
    let record = xrm_element(env, Some(app), "div", "cp-toolbar", Some(200.0), Some(900.0));
    let search = xrm_command(env, record, XrmCommand {
        tag: "input", id: "cp-search", label: "Search campaigns", left: 0.0,
        attrs: vec![("type", "search"), ("class", "grid-search")],
    });
    env.dom.nodes[search].value = String::new();
    let create = xrm_command(env, record, XrmCommand {
        tag: "button", id: "campaign-new-btn", label: "New campaign", left: 60.0,
        attrs: vec![
            ("data-command-priority", "10"), ("data-command-group", "actions"),
            ("data-command-group-label", "Actions"), ("data-gb-icon", "plus"),
        ],
    });
    let toggle = xrm_command(env, record, XrmCommand {
        tag: "button", id: "pipeline-view-board", label: "Board", left: 120.0,
        attrs: vec![
            ("aria-pressed", "true"), ("data-command-priority", "15"),
            ("data-command-group", "actions"), ("data-command-group-label", "Actions"),
        ],
    });
    let refresh = xrm_command(env, record, XrmCommand {
        tag: "button", id: "cp-refresh", label: "Refresh", left: 180.0,
        attrs: vec![
            ("aria-keyshortcuts", "Control+R"), ("data-command-priority", "20"),
            ("data-command-group", "actions"), ("data-command-group-label", "Actions"),
        ],
    });
    let disabled = xrm_command(env, record, XrmCommand {
        tag: "button", id: "cp-export", label: "Export", left: 240.0,
        attrs: vec![
            ("data-command-priority", "25"), ("data-command-disabled-reason", "Nothing to export"),
            ("data-command-group", "actions"), ("data-command-group-label", "Actions"),
        ],
    });
    env.dom.nodes[disabled].disabled = true;
    let status = xrm_command(env, record, XrmCommand {
        tag: "select", id: "cp-status", label: "All statuses", left: 300.0,
        attrs: vec![
            ("data-command-priority", "30"), ("data-command-group", "filters"),
            ("data-command-group-label", "Filters"),
        ],
    });
    xrm_command(env, record, XrmCommand {
        tag: "button", id: "cp-admin", label: "Admin tools", left: 360.0,
        attrs: vec![("data-gb-permission", "admin"), ("data-command-priority", "5")],
    });
    xrm_command(env, record, XrmCommand {
        tag: "button", id: "cp-long", label: "", left: 420.0,
        attrs: vec![("data-i18n-aria-label", "long-command"), ("data-command-priority", "40")],
    });
    let editor = xrm_element(env, Some(body), "div", "", None, None);
    env.dom.set_id(editor, "xp-editor");
    let editor_toolbar = xrm_element(env, Some(editor), "div", "xp-toolbar", Some(200.0), Some(700.0));
    env.dom.set_id(editor_toolbar, "xp-toolbar");
    xrm_command(env, editor_toolbar, XrmCommand {
        tag: "button", id: "xp-save", label: "Save", left: 20.0,
        attrs: vec![("data-command-priority", "10")],
    });
    xrm_command(env, editor_toolbar, XrmCommand {
        tag: "select", id: "xp-pipeline", label: "Pipeline", left: 80.0,
        attrs: vec![("data-command-priority", "20")],
    });
    xrm_command(env, editor_toolbar, XrmCommand {
        tag: "button", id: "xp-close", label: "Cancel", left: 140.0,
        attrs: vec![("data-command-priority", "30")],
    });
    XrmParts { record, editor_toolbar, search, create, toggle, refresh, disabled, status }
}

fn boot_xrm(env: &mut OverflowEnv) -> Result<(), String> {
    let selector = "button, select, input, label, [role='button']";
    let mut compact = OverflowOptions::preset("compactRecord");
    compact.roots = ".cp-toolbar, .pipeline-toolbar, .xrm-list-header .list-filters".into();
    compact.more_key = "xrm-overflow-more".into();
    compact.more_fallback = "More commands".into();
    compact.empty_key = "xrm-overflow-empty".into();
    compact.empty_fallback = "No hidden commands".into();
    compact.command_selector = selector.into();
    env.init(&compact)?;
    let mut editor = OverflowOptions::preset("twoRowEditor");
    editor.roots = "#xp-editor .xp-toolbar".into();
    editor.more_key = "xrm-overflow-more".into();
    editor.more_fallback = "More commands".into();
    editor.empty_key = "xrm-overflow-empty".into();
    editor.empty_fallback = "No hidden commands".into();
    editor.command_selector = selector.into();
    env.init(&editor)?;
    Ok(())
}

pub fn run_xrm_fixture_checks() -> Result<(), String> {
    let mut env = OverflowEnv::new(XRM_LONG, false);
    let parts = build_xrm(&mut env);
    boot_xrm(&mut env)?;
    let btn = env.dom.query(parts.record, ".toolbar-overflow-btn").ok_or_else(|| "xrm chevron".to_string())?;
    let menu = env.menu_for(parts.record).ok_or_else(|| "xrm menu".to_string())?;
    require(env.dom.has_class(btn, "visible"), "XRM chevron visible")?;
    env.btn_click(parts.record)?;
    let labels = entry_labels(&env, menu);
    require(
        eq_labels(&labels, &["New campaign", "Board", "Refresh", "Export", "All statuses", XRM_LONG]),
        format!("XRM priority labels: {labels:?}"),
    )?;
    require(!labels.contains(&"Search campaigns".to_string()), "search remains landmark")?;
    require(!labels.contains(&"Admin tools".to_string()), "permission-denied command absent")?;
    let groups: Vec<String> = env.dom.query_all(menu, ".tb-overflow-group-label").into_iter().map(|el| env.dom.text_content(el)).collect();
    require(eq_labels(&groups, &["Actions", "Filters"]), format!("XRM groups: {groups:?}"))?;
    let board = find_by_label(&env, menu, "Board").ok_or_else(|| "Board entry".to_string())?;
    require(attr(&env, board, "role") == "menuitemcheckbox", "Board checkbox role")?;
    require(attr(&env, board, "aria-checked") == "true", "Board checked")?;
    let refresh = find_by_label(&env, menu, "Refresh").ok_or_else(|| "Refresh entry".to_string())?;
    let shortcut = env.dom.query(refresh, ".tb-overflow-shortcut").ok_or_else(|| "refresh shortcut".to_string())?;
    require(env.dom.text_content(shortcut) == "Ctrl+R", "Refresh shortcut Ctrl+R")?;
    let exported = find_by_label(&env, menu, "Export").ok_or_else(|| "Export entry".to_string())?;
    require(attr(&env, exported, "aria-disabled") == "true", "Export disabled")?;
    let reason = env.dom.query(exported, ".tb-overflow-reason").ok_or_else(|| "export reason".to_string())?;
    require(env.dom.text_content(reason) == "Nothing to export", "Export reason")?;
    let create = find_by_label(&env, menu, "New campaign").ok_or_else(|| "New campaign entry".to_string())?;
    let icon = env.dom.query(create, ".tb-overflow-icon").ok_or_else(|| "create icon".to_string())?;
    require(attr(&env, icon, "data-icon") == "plus", "create icon plus")?;
    env.entry_click(create)?;
    require(env.dom.nodes[parts.create].clicks == 1, "XRM command dispatches once")?;
    require(env.dom.nodes[parts.search].value.is_empty(), "search state untouched")?;

    // Independently boot a fresh env for the editor toolbar.
    let mut env = OverflowEnv::new(XRM_LONG, false);
    let parts = build_xrm(&mut env);
    boot_xrm(&mut env)?;
    let editor_btn = env.dom.query(parts.editor_toolbar, ".toolbar-overflow-btn").ok_or_else(|| "editor chevron".to_string())?;
    let editor_menu = env.menu_for(parts.editor_toolbar).ok_or_else(|| "editor menu".to_string())?;
    require(!env.dom.nodes[editor_menu].id.is_empty(), "editor menu stable id")?;
    env.btn_click(parts.editor_toolbar)?;
    require(!env.dom.nodes[editor_menu].hidden, "editor menu opens")?;
    let labels = entry_labels(&env, editor_menu);
    require(eq_labels(&labels, &["Save", "Pipeline", "Cancel"]), format!("editor labels: {labels:?}"))?;
    let observer = env
        .observers
        .iter()
        .position(|item| item.target == parts.editor_toolbar)
        .ok_or_else(|| "editor observer missing".to_string())?;
    require(env.destroy(parts.editor_toolbar), "destroy editor toolbar")?;
    require(env.observers[observer].disconnected, "editor observer released")?;
    require(
        !env.dom.doc_query_all(".toolbar-overflow-menu").contains(&editor_menu),
        "editor menu removed",
    )?;
    let _ = (editor_btn, parts.toggle, parts.refresh, parts.disabled, parts.status);
    Ok(())
}

pub fn run_preset_checks() -> Result<(), String> {
    let compact = OverflowOptions::preset("compactRecord");
    let editor = OverflowOptions::preset("twoRowEditor");
    require(compact.layout == "compactRecord" && compact.rows == 1, "compactRecord preset")?;
    require(editor.layout == "twoRowEditor" && editor.rows == 2 && editor.two_row, "twoRowEditor preset")?;
    require(shortcut_text("Control+R") == "Ctrl+R", "shortcut text mapping")?;
    Ok(())
}
