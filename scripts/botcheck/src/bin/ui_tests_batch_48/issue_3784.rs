use super::palette_model::{
    body_html, parse_query, rank, row_aria_label, run_nav, App, Command, DeepLink, RankOptions,
};
use super::support::{require_file, require_match, require_text, suite};

fn office_catalog() -> Vec<App> {
    let mk = |name: &str, label: &str, summary: &str, deep_link: Option<&str>| Command {
        name: name.into(),
        label: label.into(),
        summary: summary.into(),
        deep_link: deep_link.map(|value| value.to_string()),
        ..Command::default()
    };
    vec![
        App {
            id: "docs".into(),
            title: "Docs".into(),
            commands: vec![
                mk("docs.list", "List documents", "List documents in the workspace.", Some("docs?id={id?}")),
                mk("docs.open", "Open document", "Open a document by id in the Docs app.", Some("docs?id={id}")),
                mk("docs.new", "New document", "Create a blank document.", Some("docs?new=1")),
            ],
            ..App::default()
        },
        App {
            id: "sheet".into(),
            title: "Sheet".into(),
            commands: vec![
                mk("sheet.pivot.create", "Create pivot table", "Create a pivot table from a range.", Some("sheet?pivot=1")),
                mk("sheet.chart.create", "Create chart", "Create a chart from a range.", Some("sheet?chart=1")),
            ],
            ..App::default()
        },
        App {
            id: "slides".into(),
            title: "Slides".into(),
            commands: vec![mk("slides.presenter.start", "Start presenter", "Start the presenter view.", Some("slides?present=1"))],
            ..App::default()
        },
        App {
            id: "mail".into(),
            title: "Mail".into(),
            commands: vec![
                mk("mail.list", "List mail", "List the inbox.", None),
                mk("mail.send", "Send mail", "Send a message.", None),
            ],
            ..App::default()
        },
        App {
            id: "project".into(),
            title: "Project".into(),
            commands: vec![mk("project.tasks.list", "List tasks", "List project tasks.", None)],
            ..App::default()
        },
        App {
            id: "drive".into(),
            title: "Drive".into(),
            commands: vec![mk(
                "drive.view",
                "Open file backup",
                "Preview a docs.open export.",
                Some("drive?f=1"),
            )],
            ..App::default()
        },
    ]
}

struct OfficePalette {
    apps: Vec<App>,
    open: bool,
    query: String,
    app_filter: String,
    rows: Vec<super::palette_model::RankRow>,
    selected: Option<usize>,
    prompts: Vec<String>,
    deep_links: Vec<DeepLink>,
    prompt_value: Option<String>,
}

impl OfficePalette {
    fn new() -> Self {
        Self {
            apps: office_catalog(),
            open: false,
            query: String::new(),
            app_filter: String::new(),
            rows: Vec::new(),
            selected: None,
            prompts: Vec::new(),
            deep_links: Vec::new(),
            prompt_value: Some("doc-42".into()),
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
            app_filter: &self.app_filter,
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

    fn set_filter(&mut self, app_filter: &str) {
        self.app_filter = app_filter.to_string();
        self.render();
    }

    fn labels(&self) -> Vec<String> {
        if !self.open {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(row_aria_label)
            .collect()
    }

    fn result_body(&self) -> String {
        if !self.open {
            return String::new();
        }
        body_html(&self.rows, &self.query, &self.app_filter)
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
        let outcome = run_nav(&row, self.prompt_value.as_deref());
        if outcome.consumed {
            self.prompts.extend(outcome.prompts);
            self.deep_links.extend(outcome.deep_links);
        }
        self.open = false;
        self.selected = None;
    }
}

fn shipped_contracts() {
    require_file("botui/ui/suite/js/command-palette-rank.js");
    let rank_source = suite("js/command-palette-rank.js");
    require_text(&rank_source, "function parseQuery(raw)", "parseQuery export");
    require_text(&rank_source, "var assistant = trimmed.charAt(0) === \"@\";", "leading @ parsing");
    require_text(
        &rank_source,
        "var text = assistant ? trimmed.slice(1).trim() : trimmed;",
        "marker is stripped once",
    );
    require_text(&rank_source, "var qualified = needle.indexOf(\".\") !== -1;", "qualified id mode");
    require_text(
        &rank_source,
        "value = qualified ? nameScore : Math.max(nameScore, labelScore, aliasScore);",
        "assistant mode ignores unrelated prose",
    );
    require_text(
        &rank_source,
        "No command matches \"{query}\". Nothing was sent.",
        "unknown command empty reason",
    );
    require_match(&rank_source, r"parseQuery:\s*parseQuery", "parseQuery is exported");
    let palette = suite("js/command-palette.js");
    require_text(&palette, "describeEmpty(state.query, state.appFilter)", "empty reason rendering");
    require_text(&palette, "gb-palette-app-filter", "app filter control");
    require_text(&palette, "appFilter: state.appFilter", "app filter passed into ranking");
}

#[test]
fn issue_3784_at_commands_parse_and_resolve_office_ids() {
    shipped_contracts();
    let parsed = parse_query("  @ docs.open  ");
    assert!(parsed.assistant, "a leading @ selects assistant mode");
    assert_eq!(parsed.text, "docs.open", "the marker and spacing are stripped from the needle");
    assert_eq!(parsed.needle, "docs.open", "the folded needle is the qualified id");
    assert!(!parse_query("docs.open").assistant, "a bare id stays plain search");
    assert!(suite("js/command-palette-rank.js").contains("function parseQuery("),
        "GBPaletteRank.parseQuery is exported");

    let mut f = OfficePalette::new();
    f.ctrl_k();
    f.type_query("@docs");
    let docs_rows = f.labels();
    assert_eq!(docs_rows.len(), 3, "@docs returns the three Docs commands");
    assert!(
        docs_rows.iter().all(|label| label.contains("Docs · docs.")),
        "@docs rows are Docs commands, not the app row: {docs_rows:?}"
    );
    assert!(
        !f.result_body().contains(">App<"),
        "@docs never renders an application row"
    );

    f.type_query("@sheet");
    assert_eq!(f.labels().len(), 2, "@sheet returns the Sheet commands");
    assert!(
        f.result_body().contains("sheet.pivot.create"),
        "@sheet names sheet.pivot.create"
    );
    assert!(!f.result_body().contains(">App<"), "@sheet never renders an application row");

    f.type_query("@mail");
    let mail_rows = f.labels();
    assert_eq!(mail_rows.len(), 2, "@mail returns the Mail commands");
    assert!(f.result_body().contains("mail.list"), "@mail names mail.list");
    assert!(
        row_aria_label(&f.rows[0]).contains("Mail · mail."),
        "@mail rows are Mail commands"
    );
    drop(mail_rows);
}

#[test]
fn issue_3784_exact_ids_rank_first_and_unknown_ids_explain_empty() {
    shipped_contracts();
    let mut f = OfficePalette::new();
    f.ctrl_k();
    let ids = [
        "docs.list", "docs.open", "docs.new",
        "sheet.pivot.create", "sheet.chart.create",
        "slides.presenter.start",
        "mail.list", "mail.send",
        "project.tasks.list",
    ];
    for id in ids {
        for query in [format!("@{id}"), format!("@ {id}"), id.to_string()] {
            f.type_query(&query);
            let labels = f.labels();
            assert!(
                labels.first().map_or(false, |label| label.contains(id)),
                "exact id ranks first: {query:?}: {labels:?}"
            );
        }
    }

    for query in ["@docs.open", "@ docs.open", "docs.open", "  @DOCS.OPEN  "] {
        f.type_query(query);
        let labels = f.labels();
        assert!(!labels.is_empty(), "query returns a row: {query:?}");
        assert!(
            labels[0].contains("docs.open"),
            "the exact qualified id ranks its own row first: {query:?}: {labels:?}"
        );
        if query.starts_with('@') {
            assert_eq!(
                labels.len(),
                1,
                "assistant mode matches the qualified id, never the prose decoy: {query:?}"
            );
        }
    }

    let before_typing = f.deep_links.len() + f.prompts.len();
    f.type_query("@docs.open");
    assert_eq!(
        f.deep_links.len() + f.prompts.len(),
        before_typing,
        "typing a qualified id never runs or stages the command"
    );
    f.enter();
    assert_eq!(f.prompts.len(), 1, "Enter on a command that needs a value asks for it");
    assert!(
        f.prompts[0].contains("id"),
        "the prompt names the required placeholder"
    );
    assert_eq!(f.deep_links.len(), 1, "Enter on docs.open opens the deep link once");
    assert_eq!(f.deep_links[0].app, "docs", "Enter on docs.open opens Docs");
    assert!(!f.open, "activating a row closes the palette");

    f.ctrl_k();
    f.type_query("@docs.zzz");
    let unknown_body = f.result_body();
    assert!(f.labels().is_empty(), "@docs.zzz returns no unrelated selection");
    assert!(unknown_body.contains("No command matches"),
        "an unknown @ id explains that no command matches");
    assert!(unknown_body.contains("docs.zzz"), "the empty reason names the unknown id");
    assert!(unknown_body.contains("Nothing was sent"),
        "the empty reason states that nothing was sent");
    let before_unknown_enter = f.deep_links.len() + f.prompts.len();
    f.enter();
    assert_eq!(
        f.deep_links.len() + f.prompts.len(),
        before_unknown_enter,
        "Enter on an unknown id never sends anything"
    );

    f.type_query("@zzz-unknown");
    assert!(f.labels().is_empty(), "an unknown @ command returns no unrelated selection");
    assert!(f.result_body().contains("No command matches"),
        "an unknown @ command gets the same explicit empty reason");

    f.type_query("@");
    assert!(!f.rows.is_empty(), "a bare @ lists the available commands");
    assert!(!f.result_body().contains(">Applications<"), "a bare @ never lists applications");
    assert!(
        !f.result_body().contains("gb-palette-kind\">App<"),
        "a bare @ has no app-kind rows"
    );
}

#[test]
fn issue_3784_app_filter_narrows_at_commands() {
    shipped_contracts();
    let mut f = OfficePalette::new();
    f.ctrl_k();
    f.type_query("");
    f.set_filter("mail");
    f.type_query("@docs.open");
    assert!(f.labels().is_empty(), "the app filter still excludes commands from other apps");
    f.type_query("@mail.list");
    let labels = f.labels();
    assert_eq!(labels.len(), 1, "@mail.list resolves inside a Mail-only filter");
    assert!(labels[0].contains("mail.list"), "@mail.list names mail.list");
}
