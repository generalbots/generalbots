use super::support::{regex, require, require_absent, require_text, suite};

const WORKBOOK_NAME: &str = "Workbook 4133";
const WORKBOOK_ID: &str = "wb-4133";

const DECK_LIST_HTML: &str = r#"<div class="sl-sidebar" id="presentation-list-sidebar"><div class="sl-sidebar-header"><h3>Apresentações</h3><button type="button">+ Nova</button></div><div class="sl-sidebar-body"><div class="sl-metadata-card" data-slides-deck-id="deck-review"><div>Review deck</div><div>3 slide(s) • Atualizado 10/12/2026 09:00</div></div><div class="sl-metadata-card" data-slides-deck-id="deck-q3"><div>Q3 results</div><div>2 slide(s) • Atualizado 09/12/2026 18:00</div></div></div></div>"#;

const STALE_DECK_LIST_HTML: &str = r#"<div class="sl-sidebar" id="presentation-list-sidebar"><div class="sl-sidebar-header"><h3>Apresentações</h3></div><div class="sl-sidebar-body"><div class="sl-metadata-card" data-slides-deck-id="deck-old"><div>Old deck from a previous open</div><div>1 slide(s)</div></div></div></div>"#;

const SHEET_SIDEBAR_HTML: &str = r#"<div class="ss-sidebar"><div class="ss-sidebar-header"><h3>My Sheets</h3><button>+ New</button></div><div class="ss-sidebar-body"><div class="ss-metadata-card" data-sheet-id="wb-4133" data-updated-at="2026-12-10T09:00:00Z"><div class="ss-card-name">Workbook 4133</div><div>2 sheet(s)</div></div></div></div>"#;

const BROWSER_SHELL_HTML: &str = r#"<div class="sl-files-browser" data-slides-files-browser="1"><div class="sl-file-actions" role="toolbar"></div><div class="sl-files-list" data-slides-files-list="1"></div></div>"#;

struct Panel {
    uid: usize,
    id: &'static str,
    content: String,
    display: &'static str,
}

struct DeckRequest {
    seq: usize,
}

struct AppModel {
    sheet_files: Panel,
    slides_files: Panel,
    slides_thumbs: Panel,
    deck_requests: Vec<DeckRequest>,
    request_seq: usize,
    saves: Vec<String>,
    tab_store: Option<String>,
}

impl AppModel {
    fn new() -> Self {
        Self {
            sheet_files: Panel {
                uid: 1,
                id: "sidebar-files",
                content: SHEET_SIDEBAR_HTML.to_string(),
                display: "flex",
            },
            slides_files: Panel {
                uid: 2,
                id: "slides-sidebar-files",
                content: DECK_LIST_HTML.to_string(),
                display: "none",
            },
            slides_thumbs: Panel {
                uid: 3,
                id: "sidebar-thumbs",
                content: String::new(),
                display: "flex",
            },
            deck_requests: Vec::new(),
            request_seq: 0,
            saves: Vec::new(),
            tab_store: None,
        }
    }

    fn click_slides_thumbs(&mut self) {
        self.slides_thumbs.display = "flex";
        self.slides_files.display = "none";
    }

    fn click_slides_files(&mut self) {
        self.slides_files.display = "flex";
        self.slides_thumbs.display = "none";
        self.slides_files.content = BROWSER_SHELL_HTML.to_string();
        self.request_seq += 1;
        self.deck_requests.push(DeckRequest {
            seq: self.request_seq,
        });
    }

    fn resolve_deck(&mut self, index: usize, html: &str) -> Result<(), String> {
        let seq = match self.deck_requests.get(index) {
            Some(request) => request.seq,
            None => return Err(format!("deck request {index} is missing")),
        };
        if seq == self.request_seq {
            self.slides_files.content = html.to_string();
        }
        Ok(())
    }

    fn click_sheet_files_tab(&mut self) {
        // The loaded sheet sidebar modules only act on tabs inside the Sheet window.
    }

    fn press_ctrl_s_slides(&mut self) -> bool {
        false
    }

    fn press_ctrl_s_sheet(&mut self) -> bool {
        self.saves.push(WORKBOOK_ID.to_string());
        true
    }

    fn init_sidebar(&mut self) {
        let saved = match &self.tab_store {
            Some(value) => value.as_str(),
            None => "",
        };
        if saved == "files" {
            self.click_slides_files();
        }
    }

    fn global_files_uids(&self) -> Vec<usize> {
        let mut result = Vec::new();
        if self.sheet_files.id == "sidebar-files" {
            result.push(self.sheet_files.uid);
        }
        if self.slides_files.id == "sidebar-files" {
            result.push(self.slides_files.uid);
        }
        if self.slides_thumbs.id == "sidebar-files" {
            result.push(self.slides_thumbs.uid);
        }
        result
    }
}

fn deck_ids(content: &str) -> Result<Vec<String>, String> {
    let pattern = regex(r#"data-slides-deck-id="([^"]+)""#)?;
    let mut ids = Vec::new();
    for captures in pattern.captures_iter(content) {
        if let Some(value) = captures.get(1) {
            ids.push(value.as_str().to_string());
        }
    }
    Ok(ids)
}

fn has_sheet_markup(content: &str) -> bool {
    [
        "ss-sidebar",
        "ss-metadata-card",
        "ss-sidebar-header",
        "ss-empty-hint",
    ]
    .iter()
    .any(|marker| content.contains(marker))
}

fn sheet_metadata_rows(content: &str) -> usize {
    content.matches("class=\"ss-metadata-card\"").count()
}

fn deck_list_ok(app: &AppModel) -> Result<(), String> {
    let ids = deck_ids(&app.slides_files.content)?;
    require(
        ids.join(",") == "deck-review,deck-q3",
        "deck list contains only the review and Q3 cards",
    )
}

#[test]
fn issue_4133_slides_files_scope_offline() -> Result<(), String> {
    let slides_html = suite("slides/slides.html")?;
    require_text(
        &slides_html,
        "id=\"slides-sidebar-files\"",
        "slides.html declares the Slides-owned Files panel",
    )?;
    require_absent(
        &slides_html,
        "id=\"sidebar-files\"",
        "slides.html no longer declares the shared #sidebar-files id",
    )?;
    require_text(
        &slides_html,
        "04c_sidebar_files.js",
        "slides.html loads the scoped Files module",
    )?;
    let sheet_html = suite("sheet/sheet.html")?;
    require_text(
        &sheet_html,
        "id=\"sidebar-files\"",
        "sheet.html keeps the Sheet-owned #sidebar-files id",
    )?;
    let slides_files = suite("slides/modules/04c_sidebar_files.js")?;
    for needle in [
        "root.closest('[id^=\"window-body-\"]')",
        "PANEL_SELECTOR = '[data-sidebar-content=\"files\"]'",
        "function clearForeign(panel)",
        "if (seq !== requestSeq || filesPanel() !== panel) return;",
        "if (which === \"files\") refresh();",
        "window.initSidebar = initSidebar;",
    ] {
        require_text(&slides_files, needle, "scoped Slides Files source contract")?;
    }
    let sheet_sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js")?;
    require_text(
        &sheet_sidebar_a,
        "if (body && !_sheetOwnsBody(body)) return { body: null, inst: null, winId: null, foreign: true };",
        "sheet context rejects foreign windows",
    )?;
    let sheet_sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js")?;
    for needle in [
        "if (!body || !_sheetOwnsBody(body)) return;",
        "e.preventDefault();",
        "saveSheet(t);",
    ] {
        require_text(&sheet_sidebar_b, needle, "sheet Ctrl+S ownership contract")?;
    }

    let mut app = AppModel::new();

    require(
        sheet_metadata_rows(&app.sheet_files.content) == 1,
        "the Sheet window starts with its own workbook row",
    )?;
    require(
        app.sheet_files.content.contains("My Sheets"),
        "the Sheet catalogue carries its own header",
    )?;
    deck_list_ok(&app)?;
    require(
        !has_sheet_markup(&app.slides_files.content),
        "no Sheet row is inside the Slides panel",
    )?;

    let prevented = app.press_ctrl_s_slides();
    require(
        app.saves.is_empty(),
        "Ctrl+S in the Slides window does not save the workbook",
    )?;
    require(
        !prevented,
        "Ctrl+S in the Slides window is left to Slides",
    )?;
    deck_list_ok(&app)?;
    require(
        !has_sheet_markup(&app.slides_files.content),
        "a Slides Ctrl+S paints no My Sheets row",
    )?;

    for _round in 0..3 {
        let requests_before = app.deck_requests.len();
        app.click_slides_thumbs();
        require(
            app.slides_thumbs.display == "flex",
            "the thumbnail rail is shown",
        )?;
        require(
            app.slides_files.display == "none",
            "the Files panel is hidden",
        )?;
        app.click_slides_files();
        require(
            app.slides_files.display == "flex",
            "Files is shown again",
        )?;
        require(
            app.slides_thumbs.display == "none",
            "the thumbnail rail is hidden",
        )?;
        require(
            app.deck_requests.len() == requests_before + 1,
            "opening Files requests the deck list",
        )?;
        let last = app.deck_requests.len() - 1;
        app.resolve_deck(last, DECK_LIST_HTML)?;
        deck_list_ok(&app)?;
        require(
            !has_sheet_markup(&app.slides_files.content),
            "no Sheet row leaks while switching",
        )?;
        require(
            !app.slides_files.content.contains("My Sheets"),
            "the Sheet header never appears",
        )?;
        require(
            !app.slides_files.content.contains("+ New"),
            "the New Sheet control never appears",
        )?;
        require(
            !app.slides_files.content.contains(WORKBOOK_NAME),
            "the open workbook name never appears",
        )?;
    }

    app.click_slides_thumbs();
    app.click_slides_files();
    let older_request = app.deck_requests.len() - 1;
    app.click_slides_thumbs();
    app.click_slides_files();
    let newer_request = app.deck_requests.len() - 1;
    require(
        newer_request == older_request + 1,
        "two Files activations leave two pending deck requests",
    )?;
    app.resolve_deck(newer_request, DECK_LIST_HTML)?;
    app.resolve_deck(older_request, STALE_DECK_LIST_HTML)?;
    deck_list_ok(&app)?;
    require(
        !app.slides_files
            .content
            .contains("Old deck from a previous open"),
        "a delayed reply cannot resurrect a previous deck list",
    )?;
    require(
        !has_sheet_markup(&app.slides_files.content),
        "the delayed reply never injects Sheet rows",
    )?;

    app.slides_files.content = app.sheet_files.content.clone();
    require(
        has_sheet_markup(&app.slides_files.content),
        "the fixture can hand Sheet markup to the Slides panel",
    )?;
    app.click_slides_thumbs();
    app.click_slides_files();
    require(
        !has_sheet_markup(&app.slides_files.content),
        "opening Files clears foreign Sheet markup",
    )?;
    let last = app.deck_requests.len() - 1;
    app.resolve_deck(last, DECK_LIST_HTML)?;
    deck_list_ok(&app)?;
    require(
        app.slides_files.content.contains("Apresentações"),
        "the restored list carries deck metadata",
    )?;

    let decks_before_sheet_tab = app.deck_requests.len();
    app.click_sheet_files_tab();
    require(
        app.deck_requests.len() == decks_before_sheet_tab,
        "the Sheet Files tab does not request the deck list",
    )?;
    deck_list_ok(&app)?;
    require(
        app.slides_files.display == "flex",
        "the Sheet tab does not hide the Slides Files panel",
    )?;

    let prevented = app.press_ctrl_s_sheet();
    require(
        prevented,
        "Ctrl+S in the Sheet window is claimed by Sheet",
    )?;
    require(
        app.saves.len() == 1,
        "Ctrl+S in the Sheet window saves once",
    )?;
    require(
        app.saves[0] == WORKBOOK_ID,
        "the save targets the workbook bound to the Sheet window",
    )?;
    deck_list_ok(&app)?;

    app.tab_store = Some("files".to_string());
    let decks_before_restore = app.deck_requests.len();
    app.init_sidebar();
    require(
        app.deck_requests.len() == decks_before_restore + 1,
        "restoring the Files tab requests the deck list once",
    )?;
    let last = app.deck_requests.len() - 1;
    app.resolve_deck(last, DECK_LIST_HTML)?;
    deck_list_ok(&app)?;

    let global_files = app.global_files_uids();
    require(
        global_files.len() == 1,
        "only the Sheet window keeps the #sidebar-files id",
    )?;
    require(
        global_files[0] == app.sheet_files.uid,
        "the global #sidebar-files resolves to the Sheet panel",
    )?;
    require(
        app.slides_files.id == "slides-sidebar-files",
        "the Slides panel has its own id",
    )?;
    Ok(())
}
