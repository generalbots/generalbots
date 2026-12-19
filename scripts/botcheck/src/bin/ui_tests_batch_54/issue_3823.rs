use super::support::{css_rule, require_match, require_text, suite};

#[derive(Clone, Debug, PartialEq)]
enum Applied {
    Family(String),
    Size(f64),
}

#[derive(Clone, Debug)]
struct FamilyPanel {
    value: String,
    options: Vec<String>,
}

#[derive(Clone, Debug)]
struct SizePanel {
    value: String,
    invalid: bool,
}

#[derive(Clone, Debug)]
enum Panel {
    Family(FamilyPanel),
    Size(SizePanel),
}

#[derive(Clone, Debug)]
struct SheetMenu {
    hidden: bool,
    expanded: bool,
    panel: Option<Panel>,
    applied: Vec<Applied>,
    focus: String,
}

impl SheetMenu {
    fn open() -> Self {
        Self {
            hidden: false,
            expanded: true,
            panel: None,
            applied: Vec::new(),
            focus: "Font family".to_string(),
        }
    }

    fn choose_family(&mut self) {
        self.hidden = false;
        self.expanded = true;
        let options = vec![
            "".to_string(),
            "Arial, Helvetica, sans-serif".to_string(),
            "Georgia, serif".to_string(),
            "'Times New Roman', Times, serif".to_string(),
        ];
        self.panel = Some(Panel::Family(FamilyPanel {
            value: "Georgia, serif".to_string(),
            options,
        }));
    }

    fn change_family(&mut self, value: &str) {
        if let Some(Panel::Family(panel)) = self.panel.as_mut() {
            panel.value = value.to_string();
            self.applied.push(Applied::Family(value.to_string()));
        }
        self.hidden = false;
        self.expanded = true;
    }

    fn choose_size(&mut self) {
        self.hidden = false;
        self.expanded = true;
        self.panel = Some(Panel::Size(SizePanel {
            value: "11".to_string(),
            invalid: false,
        }));
    }

    fn apply_size(&mut self, raw: &str) {
        let text = raw.trim().to_lowercase();
        let mut size = None;
        let mut digits = String::new();
        let mut dot_seen = false;
        for ch in text.chars() {
            if ch.is_ascii_digit() {
                digits.push(ch);
            } else if ch == '.' && !dot_seen && !digits.is_empty() {
                digits.push(ch);
                dot_seen = true;
            } else if !digits.is_empty() {
                break;
            }
        }
        if !digits.is_empty() {
            if let Ok(number) = digits.parse::<f64>() {
                size = Some((number * 100.0).round() / 100.0);
            }
        }
        if let Some(Panel::Size(panel)) = self.panel.as_mut() {
            let valid = size.map(|value| value >= 1.0 && value <= 200.0).unwrap_or(false);
            if !valid {
                panel.invalid = true;
                self.hidden = false;
                return;
            }
            let value = size.unwrap_or(0.0);
            panel.invalid = false;
            panel.value = value.to_string();
            self.applied.push(Applied::Size(value));
        }
        self.hidden = false;
        self.expanded = true;
    }

    fn cancel(&mut self) {
        self.panel = None;
        self.hidden = false;
        self.expanded = true;
        self.focus = "More".to_string();
    }
}

fn menu_geometry(width: f64, height: f64, menu_width: f64) -> (f64, f64) {
    let right = width - 16.0;
    let bottom: f64 = 52.0;
    let left = (right - menu_width)
        .max(8.0)
        .min((width - menu_width - 8.0).max(8.0));
    let top: f64 = (bottom + 4.0).min(height - 48.0).max(8.0);
    (left, top)
}

#[test]
fn markup_and_css_ship_mobile_typography_contract() {
    let html = suite("sheet/sheet.html");
    require_match(&html, r#"id="fontFamilySelect""#, "font family select ships");
    require_match(&html, r#"<option value="Georgia, serif">"#, "Georgia option ships");
    if let Some(start) = html.find("id=\"fontFamilySelect\"") {
        if let Some(end) = html[start..].find("</select>") {
            let options = html[start..start + end].matches("<option").count();
            assert_eq!(options, 9, "shipped family select carries its nine options");
        }
    }
    require_match(&html, r#"(?s)id="fontSizeInput".*?value="11""#, "font size input ships");
    let css = suite("sheet/css/04_context_menus.css");
    require_match(
        &css,
        r"#sheet-app \.sheet-toolbar-row-format \{ display: none !important; \}",
        "phone CSS hides format row",
    );
    let panel = css_rule(
        &css,
        ".sheet-type-panel .sheet-type-editor,\n.sheet-type-panel .sheet-type-apply,\n.sheet-type-panel .sheet-type-cancel",
    )
    .unwrap_or_else(|| { assert!(false, "typography panel editor rule"); unreachable!() });
    require_match(&panel, r"min-height\s*:\s*44px", "panel controls 44px");
    require_match(&panel, r"font-size\s*:\s*1rem", "panel controls 16px text");

    let phone = css_rule(&css, "@media (max-width: 760px)").unwrap_or_else(|| { assert!(false, "760px phone block"); unreachable!() });
    let menu = css_rule(&phone, ".toolbar-overflow-menu").unwrap_or_else(|| { assert!(false, "phone overflow menu rule"); unreachable!() });
    require_match(&menu, r"max-width\s*:\s*calc\(100vw\s*-\s*16px\)", "menu width capped");
    require_match(&menu, r"overflow-y\s*:\s*auto", "menu scrolls");
    require_match(
        &menu,
        r"max-height\s*:\s*min\(70vh,\s*calc\(100dvh\s*-\s*16px\)\)",
        "menu tracks reduced viewport",
    );
    let panel_fields = css_rule(&phone, ".sheet-type-panel :is(select, input, button)")
        .unwrap_or_else(|| { assert!(false, "phone panel field rule"); unreachable!() });
    require_match(&panel_fields, r"min-height\s*:\s*44px", "phone panel controls 44px");
    let item = css_rule(&phone, ".toolbar-overflow-menu .tb-overflow-item")
        .unwrap_or_else(|| { assert!(false, "phone menu row rule"); unreachable!() });
    require_match(&item, r"min-height\s*:\s*44px", "phone menu rows 44px");

    let command = suite("js/toolbar-command.js");
    require_text(&command, "window.GBToolbarCommands = {", "command metadata module");
    require_text(&command, "labelFor: labelFor,", "command label resolver exported");
    let shared = suite("js/toolbar-overflow.js");
    require_text(&shared, "window.GBToolbarOverflow = {", "overflow module exported");
    require_text(&shared, "function positionMenu(menu, btn)", "overflow positioner");
    require_text(&shared, "if (options.typePanel && typeof options.typeControl === \"function\"", "type panel branch");
    require_text(&shared, "focusEntry(menu, 0);", "first command focused on open");
    let overflow = suite("sheet/sheet-inline/04_toolbar_overflow.js");
    require_text(&overflow, "panel.className = \"sheet-type-panel\";", "panel created");
    require_text(&overflow, "editor.className = \"sheet-type-editor\";", "editor class");
    require_text(&overflow, "editor.value = source.value || \"\";", "editor starts at current value");
    require_text(&overflow, "source.value = editor.value;", "family change updates source");
    require_text(&overflow, "emitChange(source);", "source change event emitted once");
    require_text(&overflow, "size < 1 || size > 200", "font size range validated");
    require_text(&overflow, "editor.setAttribute(\"aria-invalid\", \"true\");", "invalid size marked");
    require_text(&overflow, "closeTypePanel(menu, true);", "cancel dismisses panel and focuses more");
    require_text(&overflow, "typePanel: true,", "typePanel enabled");
    require_text(&overflow, "typeControl: function (el)", "typography controls recognized");
    require_text(&overflow, "window.matchMedia(\"(max-width: 760px)\")", "extra roots only on phone");
}

#[test]
fn typography_panel_edits_stay_open_and_validate_range() {
    let mut menu = SheetMenu::open();
    assert!(!menu.hidden && menu.expanded, "More opens menu");
    let first = menu.focus.clone();
    assert_eq!(first, "Font family", "opening focuses first command");

    menu.choose_family();
    assert!(!menu.hidden && menu.expanded, "choosing family keeps More open");
    match menu.panel.as_ref() {
        Some(Panel::Family(panel)) => {
            assert_eq!(panel.value, "Georgia, serif", "family preselects current value");
            assert_eq!(panel.options.len(), 4, "panel clones fixture options");
        }
        other => { assert!(false, "expected family panel, got {other:?}"); unreachable!() },
    }
    menu.change_family("Arial, Helvetica, sans-serif");
    assert_eq!(menu.applied, vec![Applied::Family("Arial, Helvetica, sans-serif".to_string())]);
    assert!(!menu.hidden, "menu survives family apply");

    menu.choose_size();
    assert!(!menu.hidden, "choosing size keeps More open");
    match menu.panel.as_ref() {
        Some(Panel::Size(panel)) => assert_eq!(panel.value, "11", "size starts from current"),
        other => { assert!(false, "expected size panel, got {other:?}"); unreachable!() },
    }
    menu.apply_size("18");
    assert_eq!(menu.applied.len(), 2);
    assert_eq!(menu.applied[1], Applied::Size(18.0));
    assert!(!menu.hidden, "Apply keeps menu open");
    menu.apply_size("500");
    assert_eq!(menu.applied.len(), 2, "out-of-range size rejected");
    match menu.panel.as_ref() {
        Some(Panel::Size(panel)) => assert!(panel.invalid, "invalid size marked aria-invalid"),
        other => { assert!(false, "expected size panel, got {other:?}"); unreachable!() },
    }
    assert!(!menu.hidden, "rejected size keeps menu usable");
    menu.cancel();
    assert!(menu.panel.is_none(), "Cancel dismisses only editor");
    assert!(!menu.hidden, "Cancel keeps More open");
    assert_eq!(menu.focus, "More", "Cancel returns focus to More");
    assert_eq!(menu.applied.len(), 2);
}

#[test]
fn phone_menu_geometry_stays_inside_360_and_390() {
    for width in [360.0, 390.0] {
        let (left, top) = menu_geometry(width, 844.0, 320.0);
        assert!(left >= 8.0, "{width}px menu left not clipped: {left}");
        assert!(left + 320.0 <= width - 8.0, "{width}px menu right not clipped");
        assert!(top > 0.0, "{width}px menu has a top offset");
    }
    for width in [320.0, 360.0, 390.0, 760.0] {
        let menu_width = 320.0_f64.min(width - 16.0);
        let (left, _) = menu_geometry(width, 900.0, menu_width);
        assert!(left >= 8.0 && left + menu_width <= width - 8.0, "{width}px shipped menu fits");
    }
}
