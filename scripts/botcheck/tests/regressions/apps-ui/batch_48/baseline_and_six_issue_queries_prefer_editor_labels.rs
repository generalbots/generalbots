use super::editor_fixture::{EditorFixture, DOCS_CONTROLS, MAIL_CONTROLS, MAIL_CONTROLS_PT};
use super::palette_model::row_aria_label;
use super::support::{require_file, require_match, require_text, suite};

fn shipped_contracts() {
    require_file("botui/ui/suite/js/command-palette-editor.js");
    require_file("botui/ui/suite/js/command-palette-rank.js");
    require_file("botui/ui/suite/js/command-registry.js");
    let editor = suite("js/command-palette-editor.js");
    require_text(&editor, "root.querySelectorAll(\"[data-gb-command]\")", "collects decorated controls");
    require_text(&editor, "if (!commandId || appIdOf(commandId) !== focused) continue;", "only focused app controls");
    require_text(&editor, "var label = node.getAttribute(\"aria-label\");", "local label comes from aria-label");
    require_text(&editor, "var keys = node.getAttribute(\"aria-keyshortcuts\");", "local shortcut comes from aria-keyshortcuts");
    require_text(&editor, "if (node.getAttribute(\"aria-disabled\") === \"true\") return true;", "disabled snapshot");
    require_text(&editor, "if (!row || row.disabled) return false;", "disabled row never runs");
    require_text(&editor, "function stillCurrent(row)", "candidate state rechecked");
    require_text(&editor, "if (windowRoot(row.appId) !== row.instance) return false;", "closed/switched window rejected");
    require_text(&editor, "if (isDisabled(element)) return false;", "live disabled control rechecked");
    require_text(&editor, "element.click();", "activation clicks the real control");
    require_text(&editor, "data-command=\"", "local row carries data-command");
    require_text(&editor, "gb-palette-keys", "shortcut is rendered on the row");
    require_text(&editor, "window.GBPaletteEditor = {", "editor API export");
    let palette = suite("js/command-palette.js");
    require_text(&palette, "localCommands: window.GBPaletteEditor", "palette includes local editor commands");
    require_text(&palette, "GBPaletteEditor.run(r)", "local row activation uses the editor runner");
    let rank_source = suite("js/command-palette-rank.js");
    require_text(&rank_source, "if (!assistant && needle) {", "local commands only outside assistant mode");
    require_text(&rank_source, "if (!!a.local !== !!b.local) return a.local ? -1 : 1;", "exact local label wins ties");
    require_match(&rank_source, r"local:\s*true", "local row is marked local");
    let registry = suite("js/command-registry.js");
    require_text(&registry, "data-gb-command=", "registry documents decorated toolbar commands");
    require_text(&registry, "\"mail.attach\"", "mail.attach is registered");
    require_text(&registry, "\"mail.insert-signature\"", "mail.insert-signature is registered");
    let pt = super::support::read("botlib/locales/pt-BR/email.ftl");
    require_text(&pt, "mail-command-bold = Negrito", "pt-BR Bold label");
    require_text(&pt, "mail-command-attach = Anexar arquivo", "pt-BR Attach file label");
    require_text(&pt, "mail-command-insert-signature = Inserir assinatura", "pt-BR Insert signature label");
}

#[test]
fn issue_3787_baseline_and_six_issue_queries_prefer_editor_labels() {
    shipped_contracts();
    let mut baseline = EditorFixture::new(false);
    baseline.active_window = "docs".into();
    baseline.ctrl_k();
    baseline.type_query("Bold");
    assert!(
        baseline.first_html().contains("sheet.format.apply"),
        "fixture reproduces the unrelated Bold suggestion without a toolbar: {}",
        baseline.first_html()
    );
    baseline.type_query("Insert table");
    assert!(
        baseline.first_html().contains("sheet.pivot.create"),
        "fixture reproduces the unrelated Insert table suggestion without a toolbar"
    );

    let mut f = EditorFixture::new(true);
    let cases = [
        ("docs", "Undo", "docs.undo", "Docs"),
        ("docs", "Bold", "docs.bold", "Docs"),
        ("docs", "Insert table", "docs.insert-table", "Docs"),
        ("docs", "Version history", "docs.versions", "Docs"),
        ("mail", "Attach file", "mail.attach", "Mail"),
        ("mail", "Insert signature", "mail.insert-signature", "Mail"),
    ];
    f.ctrl_k();
    for (app, query, id, app_title) in cases {
        f.active_window = app.into();
        f.type_query(query);
        assert!(!f.rows.is_empty(), "{query} returns a row");
        assert_eq!(
            f.first_local_id(),
            id,
            "{query} suggests the real toolbar command"
        );
        let aria = f.rows.first().map(row_aria_label).unwrap_or_default();
        assert!(
            aria.starts_with(query),
            "{query} row starts with its toolbar label: {aria}"
        );
        assert!(
            aria.contains(app_title),
            "{query} row names the editor destination: {aria}"
        );
        assert!(
            !aria.contains("Sheet") && !f.first_html().contains("sheet."),
            "{query} never suggests an unrelated Sheet command: {aria} / {}",
            f.first_html()
        );
    }
}

#[test]
fn issue_3787_toolbar_inventory_and_localized_mail_controls_resolve() {
    shipped_contracts();
    let mut f = EditorFixture::new(true);
    f.ctrl_k();
    for (app, controls) in [("docs", DOCS_CONTROLS), ("mail", MAIL_CONTROLS)] {
        f.active_window = app.into();
        for control in controls {
            f.type_query(control.label);
            assert_eq!(
                f.first_local_id(),
                control.id,
                "inventory: {app} {:?} names {}",
                control.label,
                control.id
            );
            if !control.shortcut.is_empty() {
                assert!(
                    f.first_html().contains(control.shortcut),
                    "inventory: {} keeps its shortcut {}",
                    control.id,
                    control.shortcut
                );
            }
        }
    }

    let mut pt = EditorFixture::new(false);
    pt.add_window("mail", MAIL_CONTROLS_PT);
    pt.ctrl_k();
    pt.active_window = "mail".into();
    for control in MAIL_CONTROLS_PT {
        pt.type_query(control.label);
        assert_eq!(
            pt.first_local_id(),
            control.id,
            "pt-BR inventory: {:?} names {}",
            control.label,
            control.id
        );
        let aria = pt.rows.first().map(row_aria_label).unwrap_or_default();
        assert!(
            aria.starts_with(control.label),
            "pt-BR row starts with {:?}: {aria}",
            control.label
        );
        assert!(aria.contains("Mail"), "pt-BR row names the Mail destination");
    }
}

#[test]
fn issue_3787_local_activation_respects_live_state_and_disabled_controls() {
    shipped_contracts();
    let mut f = EditorFixture::new(true);
    f.ctrl_k();
    f.active_window = "docs".into();
    f.type_query("Bold");
    f.enter();
    assert_eq!(f.clicks.len(), 1, "Enter clicks the real Bold control once");
    assert_eq!(
        f.clicks.last().map(String::as_str),
        Some("docs.bold"),
        "the clicked control is docs.bold"
    );
    assert_eq!(f.chat_input, "", "a local action never writes to the Chat draft");
    assert_eq!(f.deep_links, 0, "a local action never opens a deep link");

    let before_stale = f.clicks.len();
    f.ctrl_k();
    f.active_window = "docs".into();
    f.type_query("Undo");
    f.active_window = "mail".into();
    f.enter();
    assert_eq!(
        f.clicks.len(),
        before_stale,
        "a switched editor prevents the stale Docs command"
    );

    f.ctrl_k();
    f.active_window = "docs".into();
    f.type_query("Strikethrough");
    assert_eq!(
        f.first_local_id(),
        "docs.strikethrough",
        "a disabled exact local label still names the real command"
    );
    assert!(
        f.rows.first().map(|row| row.aria_disabled).unwrap_or(false),
        "the disabled toolbar command is marked disabled"
    );
    let before_disabled = f.clicks.len();
    f.enter();
    assert_eq!(f.clicks.len(), before_disabled, "a disabled local command runs nothing");
    assert_eq!(f.chat_input, "", "a disabled local command never falls back to Chat");

    f.ctrl_k();
    f.active_window = "docs".into();
    f.type_query("Bold");
    if let Some(window) = f.windows.get_mut("docs") {
        if let Some(control) = window.controls.iter_mut().find(|item| item.id == "docs.bold") {
            control.live_disabled = true;
        }
    }
    let before_live = f.clicks.len();
    f.enter();
    assert_eq!(
        f.clicks.len(),
        before_live,
        "a control disabled after collection runs nothing"
    );
    assert_eq!(f.chat_input, "", "a live-disabled local command never falls back to Chat");
    if let Some(window) = f.windows.get_mut("docs") {
        if let Some(control) = window.controls.iter_mut().find(|item| item.id == "docs.bold") {
            control.live_disabled = false;
        }
    }

    let before_close = f.clicks.len();
    f.ctrl_k();
    f.active_window = "docs".into();
    f.type_query("Version history");
    if let Some(window) = f.windows.get_mut("docs") {
        window.closed = true;
    }
    f.enter();
    assert_eq!(
        f.clicks.len(),
        before_close,
        "a closed editor window prevents the stale command"
    );
}
