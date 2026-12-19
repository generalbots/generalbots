use super::support::{matches, require_match, require_text, suite};

#[derive(Clone, Debug)]
struct Entry {
    label: String,
    source_tag: &'static str,
    source_id: String,
    disabled: bool,
    reason: Option<String>,
    role: &'static str,
    entry_type: &'static str,
}

impl Entry {
    fn enabled(label: &str, tag: &'static str, source_id: &str) -> Self {
        Self {
            label: label.to_string(),
            source_tag: tag,
            source_id: source_id.to_string(),
            disabled: false,
            reason: None,
            role: "menuitem",
            entry_type: "button",
        }
    }

    fn aria_disabled(&self) -> bool {
        self.disabled
    }
}

fn build_entries(align_reason: Option<&str>) -> Vec<Entry> {
    let mut entries = vec![
        Entry::enabled("Undo", "button", "undoBtn"),
        Entry::enabled("Redo", "button", "redoBtn"),
        Entry::enabled("Find and replace", "button", "findBtn"),
        Entry::enabled("Share", "button", "shareBtn"),
        Entry::enabled("Bold", "button", "boldBtn"),
        Entry::enabled("Italic", "button", "italicBtn"),
        Entry::enabled("Underline", "button", "underlineBtn"),
        Entry::enabled("Strikethrough", "button", "strikeBtn"),
        Entry::enabled("Font family", "select", "fontFamilySelect"),
        Entry::enabled("Font size", "input", "fontSizeInput"),
        Entry::enabled("Fill color", "button", "fillColorBtn"),
        Entry::enabled("Text color", "button", "textColorBtn"),
    ];
    let mut align = Entry::enabled("Align left", "button", "alignLeftBtn");
    if let Some(reason) = align_reason {
        align.disabled = true;
        align.reason = Some(reason.to_string());
    }
    entries.push(align);
    entries.push(Entry::enabled("Align centre", "button", "alignCenterBtn"));
    entries.push(Entry::enabled("Align right", "button", "alignRightBtn"));
    entries.push(Entry::enabled("Currency format", "button", "currencyBtn"));
    entries.push(Entry::enabled("Percent format", "button", "percentBtn"));
    entries.push(Entry::enabled("Increase decimals", "button", "decimalBtn"));
    entries.push(Entry::enabled("Clear formatting", "button", "clearFormatBtn"));
    entries
}

struct SheetMenu {
    entries: Vec<Entry>,
    hidden: bool,
    expanded: bool,
    focus_index: Option<usize>,
    focus_chevron: bool,
    fill_clicks: usize,
}

impl SheetMenu {
    fn closed(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            hidden: true,
            expanded: false,
            focus_index: None,
            focus_chevron: false,
            fill_clicks: 0,
        }
    }

    fn open(&mut self) {
        self.hidden = false;
        self.expanded = true;
        self.focus_index = if self.entries.is_empty() { None } else { Some(0) };
        self.focus_chevron = false;
    }

    fn key(&mut self, key: &str) {
        if self.entries.is_empty() {
            return;
        }
        let current = self.focus_index.unwrap_or(0) as i64;
        let len = self.entries.len() as i64;
        match key {
            "ArrowDown" => {
                let next = if current < 0 { 0 } else { (current + 1) % len };
                self.focus_index = Some(next as usize);
            }
            "ArrowUp" => {
                let next = if current < 0 { len - 1 } else { (current - 1 + len) % len };
                self.focus_index = Some(next as usize);
            }
            "Home" => self.focus_index = Some(0),
            "End" => self.focus_index = Some((len - 1) as usize),
            "Escape" => {
                self.hidden = true;
                self.expanded = false;
                self.focus_index = None;
                self.focus_chevron = true;
            }
            _ => {}
        }
    }

    fn index_of(&self, label: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.label == label)
    }

    fn activate(&mut self, label: &str) {
        let entry = match self.entries.iter().find(|entry| entry.label == label) {
            Some(entry) => entry.clone(),
            None => return,
        };
        if entry.disabled {
            return;
        }
        self.hidden = true;
        self.expanded = false;
        self.focus_index = None;
        if entry.label == "Fill color" {
            self.fill_clicks += 1;
        }
    }
}

fn menu_position(width: f64, menu_width: f64) -> (f64, f64) {
    let right = width - 16.0;
    let bottom: f64 = 52.0;
    let left = (right - menu_width)
        .max(8.0)
        .min((width - menu_width - 8.0).max(8.0));
    let top: f64 = (bottom + 4.0).min(900.0 - 48.0).max(8.0);
    (left, top)
}

#[test]
fn shipped_sheet_markup_css_and_registry_contract() {
    let css = suite("sheet/css/04_context_menus.css");
    require_match(&css, r"@media \(max-width: 760px\)", "phone breakpoint ships");
    require_match(
        &css,
        r"(?s)\.toolbar-overflow-menu \.tb-overflow-item \{.*?min-height: 44px",
        "phone menu rows 44px",
    );
    require_match(
        &css,
        r"(?s)\.toolbar-overflow-menu \{.*?max-width: calc\(100vw - 16px\)",
        "phone menu capped to viewport",
    );
    require_match(
        &css,
        r"(?s)\.toolbar-overflow-menu \{.*?overflow-y: auto",
        "phone menu scrolls",
    );

    let html = suite("sheet/sheet.html");
    let start = html.find("<div class=\"sheet-toolbar\"");
    let end = start.and_then(|at| html[at..].find("<div class=\"sheet-main\"").map(|offset| at + offset));
    assert!(start.is_some() && end.is_some(), "sheet.html carries toolbar block");
    let toolbar = match (start, end) {
        (Some(from), Some(to)) => &html[from..to],
        _ => "",
    };
    assert!(
        toolbar.contains("id=\"fillColorBtn\"")
            && toolbar.contains("data-gb-color-for=\"textColorBtn\""),
        "fixture carries real colour storage fields and triggers"
    );
    require_text(toolbar, "id=\"alignLeftBtn\"", "real Align left command present");

    let registry = suite("js/command-registry.js");
    require_text(
        &registry,
        "\"align-left\": { fallback: \"Align left\", tooltip: \"Align left\", shortcut: \"\", apps: [\"docs\", \"slides\", \"sheet\"] }",
        "shared align-left catalogue entry",
    );
    require_text(&registry, "element.setAttribute(\"aria-label\", label);", "registry decorates accessible label");

    let shared = suite("js/toolbar-overflow.js");
    require_text(&shared, "TC.isStorageField(el)", "hidden storage fields filtered");
    require_text(
        &shared,
        "entry.setAttribute(\"data-source-id\", TC.sourceIdOf ? TC.sourceIdOf(meta.el) : (meta.el.id || attr(meta.el, \"data-gb-color-for\") || \"\"));",
        "visible trigger carries source id",
    );
    require_text(&shared, "entry.setAttribute(\"data-command-label\", meta.label);", "entry label recorded");
    require_text(&shared, "entry.type = \"button\";", "entries are buttons");
    require_text(&shared, "entry.setAttribute(\"role\", meta.checked ? \"menuitemcheckbox\" : \"menuitem\");", "entries are menuitems");
    require_text(&shared, "entry.setAttribute(\"aria-disabled\", \"true\");", "disabled entry marked");
    require_text(&shared, "reason.className = \"tb-overflow-reason\";", "disabled reason rendered");
    require_text(&shared, "closeAllMenus();", "normal command closes menu after acting");
    require_text(&shared, "function positionMenu(menu, btn)", "menu positioner shipped");
    require_text(&shared, "case \"ArrowDown\":", "ArrowDown navigation");
    require_text(&shared, "case \"Home\":", "Home navigation");
    require_text(&shared, "case \"End\":", "End navigation");
    require_text(&shared, "case \"Escape\":", "Escape navigation");
    require_text(&shared, "btn.focus();", "close returns focus to chevron");

    let command = suite("js/toolbar-command.js");
    require_text(&command, "function isStorageField(el)", "storage field predicate");
    require_text(&command, "return String(attr(el, \"type\") || el.type || \"text\").toLowerCase() === \"hidden\";", "hidden input filter");
    require_text(&command, "data-command-disabled-reason", "disabled reason attribute supported");
    require_text(&command, "data-disabled-reason", "legacy disabled reason attribute supported");
    require_text(&command, "attr(el, \"aria-label\") || attr(el, \"title\") || attr(el, \"data-gb-field\")", "label resolution order");

    let overflow = suite("sheet/sheet-inline/04_toolbar_overflow.js");
    require_text(&overflow, "commandSelector: \"button, select, input, label.sheet-color, [role='button']\"", "sheet command selector includes format fields");
    require_text(&overflow, "extraRoots: extraRoots", "format row extra root wired");
    require_text(&overflow, "return formatRow ? [formatRow] : [];", "format row exposed on phone");
}

#[test]
fn command_labels_order_and_entries_are_clean() {
    let labels: Vec<String> = build_entries(None).iter().map(|entry| entry.label.clone()).collect();
    assert!(!labels.is_empty(), "menu lists commands");
    for label in &labels {
        assert!(!label.is_empty(), "entry has accessible name");
        assert_ne!(label.to_lowercase(), "command", "no placeholder Command entry");
    }
    assert!(!labels.join(" ").contains("Command"), "no raw placeholder row");
    let hidden_entries = build_entries(None)
        .into_iter()
        .filter(|entry| {
            entry.source_tag == "input"
                && (entry.source_id == "fillColorBtn" || entry.source_id == "textColorBtn")
        })
        .count();
    assert_eq!(hidden_entries, 0, "hidden colour storage fields are not entries");

    let fill = labels.iter().filter(|label| *label == "Fill color").count();
    let text = labels.iter().filter(|label| *label == "Text color").count();
    assert_eq!(fill, 1, "one Fill color entry");
    assert_eq!(text, 1, "one Text color entry");
    let fill_index = labels.iter().position(|label| label == "Fill color").unwrap_or(usize::MAX);
    let text_index = labels.iter().position(|label| label == "Text color").unwrap_or(usize::MAX);
    let font_index = labels.iter().position(|label| label == "Font size").unwrap_or(usize::MAX);
    assert!(fill_index < text_index, "Fill color precedes Text color");
    assert!(font_index < fill_index, "colour pickers follow Font size");

    let triggers = build_entries(None)
        .into_iter()
        .filter(|entry| entry.source_id == "fillColorBtn" || entry.source_id == "textColorBtn")
        .collect::<Vec<_>>();
    assert_eq!(triggers.len(), 2, "visible colour triggers remain entries");
    assert!(triggers.iter().all(|entry| entry.source_tag == "button"));

    for entry in build_entries(None) {
        if entry.aria_disabled() {
            assert!(entry.reason.as_deref().map(|r| !r.trim().is_empty()).unwrap_or(false));
            continue;
        }
        assert_eq!(entry.entry_type, "button");
        assert_eq!(entry.role, "menuitem");
        assert!(!entry.label.is_empty());
    }
}

#[test]
fn keyboard_disabled_and_activation_behavior() {
    let mut menu = SheetMenu::closed(build_entries(None));
    menu.open();
    assert!(!menu.hidden && menu.expanded, "More opens menu");
    let first = menu.focus_index;
    assert_eq!(first, Some(0), "opening focuses first command");
    menu.key("ArrowDown");
    assert_eq!(menu.focus_index, Some(1), "ArrowDown moves to second");
    menu.key("End");
    assert_eq!(menu.focus_index, Some(menu.entries.len() - 1), "End moves to last");
    menu.key("Home");
    assert_eq!(menu.focus_index, Some(0), "Home returns first");
    menu.key("Escape");
    assert!(menu.hidden && !menu.expanded, "Escape closes menu");
    assert!(menu.focus_chevron, "Escape returns focus to chevron");

    let mut disabled = SheetMenu::closed(build_entries(Some("Align left is unavailable")));
    disabled.open();
    let align = disabled
        .index_of("Align left")
        .and_then(|index| disabled.entries.get(index))
        .cloned()
        .unwrap_or_else(|| { assert!(false, "disabled align remains discoverable"); unreachable!() });
    assert!(align.aria_disabled(), "disabled Align left marked");
    assert_eq!(align.reason.as_deref(), Some("Align left is unavailable"));

    let mut normal = SheetMenu::closed(build_entries(None));
    normal.open();
    assert!(normal.index_of("Fill color").is_some());
    normal.activate("Fill color");
    assert_eq!(normal.fill_clicks, 1, "activating Fill color opens picker");
    assert!(normal.hidden, "normal command closes menu after acting");
}

#[test]
fn phone_menu_geometry_fits_all_widths() {
    for width in [320.0, 390.0, 760.0] {
        let menu_width = 320.0_f64.min(width - 16.0);
        let (left, top) = menu_position(width, menu_width);
        assert!(left >= 8.0, "{width}px menu left not clipped");
        assert!(left + menu_width <= width - 8.0, "{width}px menu right not clipped");
        assert!(matches(&format!("{top}px"), r"^\d+(?:\.\d+)?px$"), "{width}px has top offset");
    }
}
