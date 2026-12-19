//! Minimal editor toolbar fixture mirroring the command palette offline harness.

use super::palette_model::{rank, row_html, App, Command, LocalCommand, RankOptions, RankRow, RowKind};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct OfficeControl {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
    pub(crate) shortcut: &'static str,
    pub(crate) disabled: bool,
}

pub(crate) const DOCS_CONTROLS: &[OfficeControl] = &[
    OfficeControl { id: "docs.toggle-sidebar", label: "Toggle sidebar", shortcut: "", disabled: false },
    OfficeControl { id: "docs.undo", label: "Undo", shortcut: "Control+Z", disabled: false },
    OfficeControl { id: "docs.redo", label: "Redo", shortcut: "Control+Y Control+Shift+Z", disabled: false },
    OfficeControl { id: "docs.page-break", label: "Insert Page Break", shortcut: "Control+Enter", disabled: false },
    OfficeControl { id: "docs.activity", label: "Activity log", shortcut: "", disabled: false },
    OfficeControl { id: "docs.versions", label: "Version history", shortcut: "", disabled: false },
    OfficeControl { id: "docs.bold", label: "Bold", shortcut: "Control+B", disabled: false },
    OfficeControl { id: "docs.italic", label: "Italic", shortcut: "Control+I", disabled: false },
    OfficeControl { id: "docs.underline", label: "Underline", shortcut: "Control+U", disabled: false },
    OfficeControl { id: "docs.strikethrough", label: "Strikethrough", shortcut: "", disabled: true },
    OfficeControl { id: "docs.font-colour", label: "Font colour", shortcut: "", disabled: false },
    OfficeControl { id: "docs.highlight", label: "Highlight colour", shortcut: "", disabled: false },
    OfficeControl { id: "docs.align-left", label: "Align left", shortcut: "", disabled: false },
    OfficeControl { id: "docs.align-center", label: "Align centre", shortcut: "", disabled: false },
    OfficeControl { id: "docs.align-right", label: "Align right", shortcut: "", disabled: false },
    OfficeControl { id: "docs.align-justify", label: "Justify", shortcut: "", disabled: false },
    OfficeControl { id: "docs.bulleted-list", label: "Bulleted list", shortcut: "", disabled: false },
    OfficeControl { id: "docs.numbered-list", label: "Numbered list", shortcut: "", disabled: false },
    OfficeControl { id: "docs.insert-table", label: "Insert table", shortcut: "", disabled: false },
    OfficeControl { id: "docs.insert-image", label: "Insert image", shortcut: "", disabled: false },
    OfficeControl { id: "docs.insert-link", label: "Insert link", shortcut: "", disabled: false },
    OfficeControl { id: "docs.ai-assistant", label: "AI assistant", shortcut: "", disabled: false },
    OfficeControl { id: "docs.comments", label: "Comments", shortcut: "", disabled: false },
];

pub(crate) const MAIL_CONTROLS: &[OfficeControl] = &[
    OfficeControl { id: "mail.bold", label: "Bold", shortcut: "Control+B", disabled: false },
    OfficeControl { id: "mail.italic", label: "Italic", shortcut: "Control+I", disabled: false },
    OfficeControl { id: "mail.underline", label: "Underline", shortcut: "Control+U", disabled: false },
    OfficeControl { id: "mail.bulleted-list", label: "Bullet list", shortcut: "", disabled: false },
    OfficeControl { id: "mail.numbered-list", label: "Numbered list", shortcut: "", disabled: false },
    OfficeControl { id: "mail.attach", label: "Attach file", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-link", label: "Insert link", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-image", label: "Insert image", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-template", label: "Insert template", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-signature", label: "Insert signature", shortcut: "", disabled: false },
];

pub(crate) const MAIL_CONTROLS_PT: &[OfficeControl] = &[
    OfficeControl { id: "mail.bold", label: "Negrito", shortcut: "Control+B", disabled: false },
    OfficeControl { id: "mail.italic", label: "Itálico", shortcut: "Control+I", disabled: false },
    OfficeControl { id: "mail.underline", label: "Sublinhado", shortcut: "Control+U", disabled: false },
    OfficeControl { id: "mail.bulleted-list", label: "Lista com marcadores", shortcut: "", disabled: false },
    OfficeControl { id: "mail.numbered-list", label: "Lista numerada", shortcut: "", disabled: false },
    OfficeControl { id: "mail.attach", label: "Anexar arquivo", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-link", label: "Inserir link", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-image", label: "Inserir imagem", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-template", label: "Inserir modelo", shortcut: "", disabled: false },
    OfficeControl { id: "mail.insert-signature", label: "Inserir assinatura", shortcut: "", disabled: false },
];

fn office_catalog() -> Vec<App> {
    let mk = |name: &str, label: &str, summary: &str| Command {
        name: name.into(),
        label: label.into(),
        summary: summary.into(),
        ..Command::default()
    };
    vec![
        App {
            id: "docs".into(),
            title: "Docs".into(),
            commands: vec![
                mk(
                    "docs.track_changes.accept_reject",
                    "Accept or reject change",
                    "Accept or reject one tracked change (undo: one batch entry).",
                ),
                mk(
                    "docs.track_changes.list",
                    "List tracked changes",
                    "List tracked changes for this document.",
                ),
            ],
            ..App::default()
        },
        App {
            id: "sheet".into(),
            title: "Sheet".into(),
            commands: vec![
                mk(
                    "sheet.format.apply",
                    "Format cells",
                    "Apply number format, bold, colour or alignment to a range.",
                ),
                mk(
                    "sheet.pivot.create",
                    "Create pivot table",
                    "Create a pivot table; insert table rows into the source range.",
                ),
                mk(
                    "sheet.import",
                    "Import spreadsheet",
                    "Import a file from Drive; attach file path in the request.",
                ),
            ],
            ..App::default()
        },
        App {
            id: "mail".into(),
            title: "Mail".into(),
            commands: vec![
                mk("mail.list", "List mail", "List the inbox."),
                mk("mail.send", "Send mail", "Send a message."),
            ],
            ..App::default()
        },
    ]
}

#[derive(Clone, Debug)]
pub(crate) struct ControlState {
    pub(crate) id: String,
    label: String,
    shortcut: String,
    pub(crate) live_disabled: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct WindowState {
    pub(crate) controls: Vec<ControlState>,
    pub(crate) closed: bool,
}

pub(crate) struct EditorFixture {
    apps: Vec<App>,
    open: bool,
    pub(crate) active_window: String,
    pub(crate) windows: BTreeMap<String, WindowState>,
    query: String,
    pub(crate) rows: Vec<RankRow>,
    selected: Option<usize>,
    pub(crate) clicks: Vec<String>,
    pub(crate) chat_input: String,
    pub(crate) deep_links: usize,
}

impl EditorFixture {
    pub(crate) fn new(with_toolbar: bool) -> Self {
        let mut fixture = Self {
            apps: office_catalog(),
            open: false,
            active_window: String::new(),
            windows: BTreeMap::new(),
            query: String::new(),
            rows: Vec::new(),
            selected: None,
            clicks: Vec::new(),
            chat_input: String::new(),
            deep_links: 0,
        };
        if with_toolbar {
            fixture.add_window("docs", DOCS_CONTROLS);
            fixture.add_window("mail", MAIL_CONTROLS);
        }
        fixture
    }

    pub(crate) fn add_window(&mut self, app_id: &str, controls: &[OfficeControl]) {
        let mapped = controls
            .iter()
            .map(|control| ControlState {
                id: control.id.to_string(),
                label: control.label.to_string(),
                shortcut: control.shortcut.to_string(),
                live_disabled: control.disabled,
            })
            .collect();
        self.windows.insert(
            app_id.to_string(),
            WindowState {
                controls: mapped,
                closed: false,
            },
        );
    }

    fn app_title(&self, app_id: &str) -> String {
        self.apps
            .iter()
            .find(|app| app.id == app_id)
            .map(|app| app.title.clone())
            .unwrap_or_else(|| app_id.to_string())
    }

    fn collect_local(&self) -> Vec<LocalCommand> {
        let focused = self.active_window.as_str();
        if focused.is_empty() {
            return Vec::new();
        }
        let Some(window) = self.windows.get(focused) else {
            return Vec::new();
        };
        if window.closed {
            return Vec::new();
        }
        let prefix = format!("{focused}.");
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for control in &window.controls {
            if !control.id.starts_with(&prefix) || !seen.insert(control.id.clone()) {
                continue;
            }
            rows.push(LocalCommand {
                id: control.id.clone(),
                app_id: focused.to_string(),
                app_title: self.app_title(focused),
                label: control.label.clone(),
                shortcut: control.shortcut.clone(),
                disabled: control.live_disabled,
            });
        }
        rows
    }

    fn render(&mut self) {
        let locals = self.collect_local();
        self.rows = rank(&RankOptions {
            query: &self.query,
            apps: &self.apps,
            focused: &self.active_window,
            app_filter: "",
            local_commands: &locals,
        });
        self.selected = if self.rows.is_empty() { None } else { Some(0) };
    }

    pub(crate) fn ctrl_k(&mut self) {
        if self.open {
            self.open = false;
            self.selected = None;
            return;
        }
        self.open = true;
        self.render();
    }

    pub(crate) fn type_query(&mut self, query: &str) {
        self.query = query.to_string();
        self.render();
    }

    pub(crate) fn first_html(&self) -> String {
        self.rows.first().map(row_html).unwrap_or_default()
    }

    pub(crate) fn first_local_id(&self) -> String {
        self.rows
            .first()
            .and_then(|row| {
                if row.kind == RowKind::Local {
                    row.local_id.clone()
                } else {
                    None
                }
            })
            .unwrap_or_default()
    }

    pub(crate) fn enter(&mut self) {
        if !self.open {
            return;
        }
        let row = self
            .selected
            .and_then(|index| self.rows.get(index).cloned());
        self.open = false;
        self.selected = None;
        let Some(row) = row else {
            return;
        };
        if row.kind != RowKind::Local {
            return;
        }
        self.run_local(&row);
    }

    fn run_local(&mut self, row: &RankRow) {
        if row.aria_disabled {
            return;
        }
        if self.active_window != row.app_id {
            return;
        }
        let Some(window) = self.windows.get_mut(&row.app_id) else {
            return;
        };
        if window.closed {
            return;
        }
        let Some(id) = row.local_id.as_deref() else {
            return;
        };
        let Some(control) = window.controls.iter_mut().find(|item| item.id == id) else {
            return;
        };
        if control.live_disabled {
            return;
        }
        self.clicks.push(id.to_string());
    }
}
