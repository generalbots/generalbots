use super::palette_model::{
    chat_prompt_text, rank, row_aria_label, run_nav, App, Command, DeepLink, RankOptions, RankRow,
};
use super::support::{require_file, require_match, require_text, suite};

fn office_catalog() -> Vec<App> {
    vec![
        App {
            id: "docs".into(),
            title: "Docs".into(),
            commands: vec![
                Command {
                    name: "docs.open".into(),
                    label: "Open document".into(),
                    summary: "Open a document by id in the Docs app.".into(),
                    navigation: Some(true),
                    deep_link: Some("app://docs?id={id}".into()),
                    ..Command::default()
                },
                Command {
                    name: "docs.delete".into(),
                    label: "Delete document".into(),
                    summary: "Delete a document. Confirm first.".into(),
                    navigation: Some(false),
                    deep_link: Some("app://docs?file={file_id}".into()),
                    ..Command::default()
                },
                Command {
                    name: "docs.misdirected".into(),
                    label: "Misdirected open".into(),
                    summary: "A navigation template that names another app.".into(),
                    navigation: Some(true),
                    deep_link: Some("app://sheet?id={id}".into()),
                    ..Command::default()
                },
            ],
            ..App::default()
        },
        App {
            id: "sheet".into(),
            title: "Sheet".into(),
            commands: vec![Command {
                name: "sheet.open".into(),
                label: "Open spreadsheet".into(),
                summary: "Open a spreadsheet and read cells.".into(),
                navigation: Some(true),
                deep_link: Some("app://sheet?file_id={file_id}&cell={cell?}".into()),
                ..Command::default()
            }],
            ..App::default()
        },
    ]
}

struct NavPalette {
    apps: Vec<App>,
    open: bool,
    query: String,
    rows: Vec<RankRow>,
    selected: Option<usize>,
    prompt_value: Option<String>,
    prompts: Vec<String>,
    deep_links: Vec<DeepLink>,
    chat_sends: Vec<String>,
    chat_input: String,
}

impl NavPalette {
    fn new(prompt_value: Option<&str>) -> Self {
        Self {
            apps: office_catalog(),
            open: false,
            query: String::new(),
            rows: Vec::new(),
            selected: None,
            prompt_value: prompt_value.map(|value| value.to_string()),
            prompts: Vec::new(),
            deep_links: Vec::new(),
            chat_sends: Vec::new(),
            chat_input: String::new(),
        }
    }

    fn ctrl_k(&mut self) {
        if self.open {
            return;
        }
        self.open = true;
        self.render();
    }

    fn render(&mut self) {
        self.rows = rank(&RankOptions {
            query: &self.query,
            apps: &self.apps,
            focused: "",
            app_filter: "",
            local_commands: &[],
        });
        self.selected = if self.rows.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    fn type_query(&mut self, query: &str) {
        self.query = query.to_string();
        self.render();
    }

    fn select(&mut self, query: &str) {
        self.ctrl_k();
        self.type_query(query);
        assert_eq!(
            self.rows.len(),
            1,
            "{query} resolves to one row: {:?}",
            self.rows.iter().map(row_aria_label).collect::<Vec<_>>()
        );
        self.enter();
    }

    fn enter(&mut self) {
        if !self.open {
            return;
        }
        let Some(index) = self.selected else {
            return;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if let Some(command) = row.command.as_ref() {
            let outcome = run_nav(&row, self.prompt_value.as_deref());
            self.prompts.extend(outcome.prompts);
            self.deep_links.extend(outcome.deep_links);
            if !outcome.consumed {
                self.chat_sends.push(command.name.clone());
                let text = chat_prompt_text(command);
                if self.chat_input.is_empty() {
                    self.chat_input = text;
                }
            }
        }
        self.open = false;
        self.selected = None;
    }
}

fn shipped_contracts() {
    require_file("botui/ui/suite/js/command-palette-nav.js");
    let nav = suite("js/command-palette-nav.js");
    require_text(&nav, "if (!command || command.navigation === false) return null;", "write verb has no navigation intent");
    require_text(
        &nav,
        "var declared = /^app:\\/\\/([^/?#]+)/i.exec(template);",
        "declared app prefix is parsed",
    );
    require_text(&nav, "return target === row.appId ? target : \"\";", "mismatched target app is rejected");
    require_text(
        &nav,
        "if (value == null || String(value).trim() === \"\") return;",
        "blank required value cancels navigation",
    );
    require_text(&nav, "window.openDeepLink(target, params);", "navigation calls the deep-link launcher");
    require_match(&nav, r"window\.GBPaletteNav\s*=\s*\{\s*of:\s*of,\s*run:\s*run\s*\};", "nav API export");
    let palette = suite("js/command-palette.js");
    require_text(
        &palette,
        "if (window.GBPaletteNav && window.GBPaletteNav.run(r, tr)) return;",
        "palette tries navigation before Chat",
    );
    let nav_pos = palette
        .find("window.GBPaletteNav.run(r, tr)")
        .unwrap_or(usize::MAX);
    let chat_pos = palette
        .find("window.GBPaletteChat.send(r.command, tr)")
        .unwrap_or(0);
    assert!(nav_pos < chat_pos, "navigation dispatch precedes Chat send");
    let rank_source = suite("js/command-palette-rank.js");
    require_text(
        &rank_source,
        "return p.charAt(p.length - 1) !== \"?\";",
        "optional deep-link placeholders are skipped",
    );
    let chat = suite("js/command-palette-chat.js");
    require_text(&chat, "cmd.method && cmd.path", "chat builds execute prompt from method/path");
}

#[test]
fn issue_3785_navigation_rows_open_targets_without_touching_chat() {
    shipped_contracts();
    let mut open_doc = NavPalette::new(Some("qa-42"));
    open_doc.select("Open document");
    assert!(open_doc.chat_sends.is_empty(), "Open document issues no Chat send");
    assert_eq!(open_doc.chat_input, "", "Open document leaves the composer untouched");
    assert_eq!(open_doc.prompts.len(), 1, "Open document asks for the required value once");
    assert!(open_doc.prompts[0].contains("id"), "the prompt names the deep-link key");
    assert_eq!(open_doc.deep_links.len(), 1, "Open document calls the deep-link launcher");
    assert_eq!(open_doc.deep_links[0].app, "docs", "Open document targets Docs");
    assert_eq!(
        open_doc.deep_links[0].params.get("id").map(String::as_str),
        Some("qa-42"),
        "the chosen document id reaches the deep link"
    );
    assert!(!open_doc.open, "activating the row closes the palette");

    let mut open_sheet = NavPalette::new(Some("qa-42.xlsx"));
    open_sheet.select("Open spreadsheet");
    assert!(open_sheet.chat_sends.is_empty(), "Open spreadsheet issues no Chat send");
    assert_eq!(open_sheet.chat_input, "", "Open spreadsheet leaves the composer untouched");
    assert_eq!(open_sheet.prompts.len(), 1, "Open spreadsheet asks for the required value once");
    assert_eq!(open_sheet.deep_links.len(), 1, "Open spreadsheet calls the deep-link launcher");
    assert_eq!(open_sheet.deep_links[0].app, "sheet", "Open spreadsheet targets Sheet");
    assert_eq!(
        open_sheet.deep_links[0].params.get("file_id").map(String::as_str),
        Some("qa-42.xlsx"),
        "the chosen spreadsheet file reaches the deep link"
    );
    assert!(
        !open_sheet.deep_links[0].params.contains_key("cell"),
        "an absent optional cell is not sent"
    );
}

#[test]
fn issue_3785_cancel_blank_and_drafts_are_never_overwritten() {
    shipped_contracts();
    let mut cancel = NavPalette::new(None);
    cancel.select("Open document");
    assert!(cancel.deep_links.is_empty(), "cancelling opens no document");
    assert!(cancel.chat_sends.is_empty(), "cancelling issues no Chat send");
    assert_eq!(cancel.chat_input, "", "cancelling leaves the composer untouched");

    let mut blank = NavPalette::new(Some("   "));
    blank.select("Open document");
    assert!(blank.deep_links.is_empty(), "a blank required value opens no document");
    assert!(blank.chat_sends.is_empty(), "a blank required value issues no Chat send");
    assert_eq!(blank.chat_input, "", "a blank required value leaves the composer untouched");

    for label in ["Open document", "Open spreadsheet"] {
        let mut draft = NavPalette::new(Some("qa-42"));
        draft.chat_input = "unsent draft".into();
        draft.select(label);
        assert!(draft.chat_sends.is_empty(), "{label} issues no Chat send over a draft");
        assert_eq!(draft.chat_input, "unsent draft", "{label} keeps the existing Chat draft");
        assert_eq!(draft.deep_links.len(), 1, "{label} still opens the target app");
    }
}

#[test]
fn issue_3785_mismatched_template_and_write_verb_dispositions() {
    shipped_contracts();
    let mut mismatched = NavPalette::new(Some("qa-42"));
    mismatched.select("Misdirected open");
    assert!(mismatched.deep_links.is_empty(), "a mismatched target app opens nothing");
    assert!(mismatched.chat_sends.is_empty(), "a mismatched target app issues no Chat send");
    assert_eq!(mismatched.chat_input, "", "a mismatched target app leaves the composer untouched");

    let mut write = NavPalette::new(Some("qa-42"));
    write.select("Delete document");
    assert!(write.deep_links.is_empty(), "a write verb opens no deep link");
    assert_eq!(
        write.chat_sends,
        vec!["docs.delete".to_string()],
        "a write verb still goes to Chat review once"
    );
    assert!(
        write.chat_input.contains("docs.delete"),
        "the write prompt is staged in the composer"
    );
}
