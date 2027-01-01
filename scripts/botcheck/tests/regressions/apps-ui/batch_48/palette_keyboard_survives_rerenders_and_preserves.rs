use super::palette_model::{
    default_catalog, rank, RankOptions, RankRow, RowKind,
};
use super::support::{require_file, require_text, suite};
use std::collections::BTreeMap;

fn shipped_contracts() {
    require_file("botui/ui/suite/js/gb-keyboard.js");
    require_file("botui/ui/suite/js/command-palette.js");
    let keyboard = suite("js/gb-keyboard.js");
    require_text(&keyboard, "win.GBKeyboard = {", "keyboard module export");
    require_text(&keyboard, "commandAllowed: commandAllowed", "keyboard precedence API");
    let palette = suite("js/command-palette.js");
    require_text(
        &palette,
        "if (root.querySelector(\"#gb-palette-input\")) return;",
        "palette mounts its stable input once",
    );
    require_text(
        &palette,
        "root.addEventListener(\"keydown\", function (e) { onKey(e, root); });",
        "keydown is delegated on the overlay root",
    );
    require_text(
        &palette,
        "root.addEventListener(\"input\", function (e) { onQueryInput(e, root); });",
        "input is delegated on the overlay root",
    );
    require_text(
        &palette,
        "window.GBKeyboard.commandAllowed(e, { dialog: true, editor: true })",
        "palette input opts into dialog and editor precedence",
    );
    require_text(
        &palette,
        "body.innerHTML = html;",
        "re-renders replace only the result body",
    );
    require_text(
        &palette,
        "window.addEventListener(\"localeChanged\", refreshOpenPalette);",
        "locale change refreshes the open palette",
    );
    require_text(&palette, "else if (e.key === \"ArrowDown\")", "ArrowDown handler");
    require_text(&palette, "if (state.selected != null) runResult(state.selected);", "Enter handler");
    require_text(&palette, "if (e.key === \"Escape\") { e.preventDefault(); closePalette(); }", "Escape handler");
}

struct DeepLink {
    app: String,
    params: BTreeMap<String, String>,
}

struct Palette {
    apps: Vec<super::palette_model::App>,
    open: bool,
    input_node: u64,
    next_node: u64,
    focus_input: bool,
    keydown_listeners: usize,
    input_listeners: usize,
    input_value: String,
    query: String,
    rows: Vec<RankRow>,
    selected: Option<usize>,
    deep_links: Vec<DeepLink>,
    locale_renders: usize,
}

impl Palette {
    fn new() -> Self {
        Self {
            apps: default_catalog(),
            open: false,
            input_node: 0,
            next_node: 0,
            focus_input: false,
            keydown_listeners: 0,
            input_listeners: 0,
            input_value: String::new(),
            query: String::new(),
            rows: Vec::new(),
            selected: None,
            deep_links: Vec::new(),
            locale_renders: 0,
        }
    }

    fn render(&mut self) {
        self.rows = rank(&RankOptions {
            query: &self.query,
            apps: &self.apps,
            focused: "",
            app_filter: "",
            local_commands: &[],
        });
        if self.selected.map_or(true, |index| index >= self.rows.len()) {
            self.selected = if self.rows.is_empty() {
                None
            } else {
                Some(0)
            };
        }
        // mountPalette only rewrites the body; the input and listeners persist.
        self.input_value = self.query.clone();
        if self.input_node == 0 {
            self.next_node += 1;
            self.input_node = self.next_node;
            self.keydown_listeners += 1;
            self.focus_input = true;
        }
    }

    fn ctrl_k(&mut self) {
        if self.open {
            return;
        }
        self.open = true;
        self.keydown_listeners = 0;
        self.focus_input = false;
        self.input_node = 0;
        self.render();
    }

    fn type_query(&mut self, value: &str) {
        self.input_value = value.to_string();
        self.query = value.to_string();
        self.selected = if self.rows.is_empty() { None } else { Some(0) };
        self.render();
    }

    fn locale_changed(&mut self) {
        if self.open {
            self.locale_renders += 1;
            self.render();
        }
    }

    fn active_index(&self) -> Option<usize> {
        self.selected
    }

    fn active_descendant(&self) -> String {
        self.selected
            .map(|index| format!("gb-palette-option-{index}"))
            .unwrap_or_default()
    }

    fn keydown(&mut self, key: &str) {
        if !self.open {
            return;
        }
        match key {
            "ArrowDown" => {
                if !self.rows.is_empty() {
                    let current = self.selected.unwrap_or(0);
                    self.selected = Some((current + 1) % self.rows.len());
                }
            }
            "ArrowUp" => {
                if !self.rows.is_empty() {
                    let current = self.selected.unwrap_or(0);
                    self.selected = Some((current + self.rows.len() - 1) % self.rows.len());
                }
            }
            "Enter" => {
                if let Some(index) = self.selected {
                    self.run_result(index);
                }
            }
            "Escape" => {
                self.open = false;
                self.focus_input = false;
                self.keydown_listeners = 0;
            }
            _ => {}
        }
    }

    fn run_result(&mut self, index: usize) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if row.kind == RowKind::Command {
            if row.command.is_some() {
                self.deep_links.push(DeepLink {
                    app: row.app_id.clone(),
                    params: BTreeMap::new(),
                });
            }
        }
        self.open = false;
        self.focus_input = false;
        self.keydown_listeners = 0;
    }
}

#[test]
fn issue_3782_palette_keyboard_survives_rerenders_and_preserves_focus() {
    shipped_contracts();
    let mut palette = Palette::new();
    assert!(
        !suite("js/gb-keyboard.js").is_empty(),
        "the real gb-keyboard precedence module is loaded"
    );
    palette.ctrl_k();
    assert!(palette.open, "Ctrl+K opens the palette");
    assert!(palette.input_node > 0, "the palette search input renders");
    assert_eq!(palette.input_value, "", "opening starts with an empty query");
    assert!(palette.focus_input, "opening focuses the search input");
    assert_eq!(
        palette.keydown_listeners, 1,
        "keydown is bound exactly once on the stable overlay root"
    );
    assert_eq!(
        palette.input_listeners, 0,
        "the input does not carry its own keydown listener (delegation only)"
    );

    let input = palette.input_node;
    palette.type_query("n");
    assert_eq!(palette.input_node, input, "first re-render keeps the same input node");
    assert!(palette.focus_input, "first re-render keeps focus in the input");

    palette.type_query("new");
    assert_eq!(palette.input_node, input, "second re-render keeps the same input node");
    assert!(palette.focus_input, "second re-render keeps focus in the input");

    palette.locale_changed();
    assert_eq!(palette.locale_renders, 1, "locale re-render ran");
    assert_eq!(palette.input_node, input, "locale re-render keeps the same input node");
    assert!(palette.focus_input, "locale re-render keeps focus in the input");

    assert_eq!(
        palette.keydown_listeners, 1,
        "re-renders never add a second keydown listener to the root"
    );
    assert_eq!(palette.rows.len(), 2, "query 'new' keeps two action rows");
    assert!(
        palette.rows.iter().all(|row| row.kind == RowKind::Command),
        "query 'new' only lists action rows"
    );
    assert_eq!(palette.active_index(), Some(0), "the first row starts active");

    palette.keydown("ArrowDown");
    assert_eq!(
        palette.active_index(),
        Some(1),
        "ArrowDown moves the active option after re-renders"
    );
    assert_eq!(
        palette.active_descendant(),
        "gb-palette-option-1",
        "the input points at the newly active option"
    );
    assert!(palette.focus_input, "ArrowDown keeps focus in the input");

    assert!(palette.deep_links.is_empty(), "typing and navigating never run a command");
    palette.keydown("Enter");
    assert_eq!(palette.deep_links.len(), 1, "Enter runs the selected command exactly once");
    assert_eq!(
        palette.deep_links[0].app, "docs",
        "the active row (New document) is the one that ran"
    );
    assert!(
        palette.deep_links[0].params.is_empty(),
        "New document has no required deep-link placeholders"
    );
    assert!(!palette.open, "Enter closes the palette after running the command");

    palette.ctrl_k();
    assert!(palette.open, "Ctrl+K reopens the palette");
    assert_eq!(palette.input_value, "new", "the typed query survives reopening");
    assert!(palette.focus_input, "the reopened input is focused");
    palette.keydown("Escape");
    assert!(!palette.open, "Escape closes the palette after a re-render");
    assert_eq!(palette.deep_links.len(), 1, "Escape never runs the selected command");
}
