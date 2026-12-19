use super::support::{between, require_text, suite, utf16_len};

#[test]
fn static_typing_hot_path_contract_matches_shipped_modules() {
    let editor = suite("docs/modules/03_editor.js");
    let save = suite("docs/modules/02_save.js");
    let layout = suite("docs/modules/04_ui_a_layout.js");
    let boot = suite("docs/modules/00_boot.js");
    let init = suite("docs/modules/99_init.js");

    let input_handler = between(
        &editor,
        "article.addEventListener(\"input\", function (e) {",
        "article.addEventListener(\"blur\", function () {",
        "03_editor input handler",
    );
    require_text(&input_handler, "docsQueueArticleSave(article)", "input queues save");
    require_text(&input_handler, "scheduleDocsMeasure()", "input schedules one deferred measurement");
    assert!(!input_handler.contains("article.innerHTML"), "no synchronous whole-article serialization");
    assert!(!input_handler.contains("updatePageCount()"), "no synchronous page-height measurement");
    assert!(!input_handler.contains("getPlainTextLength"), "no whole-document text read");

    let before_input = between(
        &editor,
        "article.addEventListener(\"beforeinput\", function (e) {",
        "article.addEventListener(\"input\", function (e) {",
        "03_editor beforeinput handler",
    );
    assert!(
        !before_input.contains("getPlainTextLength")
            && before_input.contains("docsCachedTextLength(article)"),
        "beforeinput uses cached plain-text length"
    );

    let measure_now = between(
        &editor,
        "function docsMeasureNow() {",
        "function scheduleDocsMeasure() {",
        "docsMeasureNow",
    );
    require_text(
        measure_now,
        "var measuredHeight = article.scrollHeight;",
        "measurement tick reads scrollHeight itself once per flush",
    );
    require_text(
        measure_now,
        "updatePageCount(measuredHeight)",
        "single measured height feeds page counter",
    );
    require_text(
        measure_now,
        "docsMeasurePageLayout(article, measuredHeight)",
        "single measured height feeds page guides",
    );
    require_text(
        &layout,
        "function renderPageGuides(article, measuredHeight)",
        "page guides accept shared measured height",
    );

    require_text(&save, "function docsArticleContent(article, docId) {", "deferred content provider");
    require_text(&save, "function scheduleSaveArticle(article, title) {", "keystroke-safe save helper");
    require_text(&save, "docsResolveContent(entry.content)", "flush resolves deferred body");
    require_text(&save, "function capturePendingSaves() {", "pending body capture before switch");
    require_text(&boot, "capturePendingSaves();", "boot captures pending body before replacement");
    require_text(&init, "capturePendingSaves()", "init captures pending body before open");

    require_text(&editor, "function scheduleDocsMeasure() {", "coalesced measurement scheduler");
    require_text(
        &editor,
        "window.requestIdleCallback(docsMeasureNow",
        "measurement yields to idle slot when available",
    );
    require_text(&editor, "DOCS_MEASURE_DEBOUNCE_MS", "measurement debounce is a named constant");

    let guides = between(
        &layout,
        "function watchPageGuides() {",
        "function docsAfterContentLoad(article) {",
        "watchPageGuides",
    );
    let shared_tick = guides.find("scheduleDocsMeasure()");
    let fallback_tick = guides.find("timer = setTimeout(function () {");
    assert!(shared_tick.is_some(), "page guides reuse shared measurement tick");
    assert!(
        fallback_tick.is_none()
            || matches!(
                (shared_tick, fallback_tick),
                (Some(shared), Some(fallback)) if shared < fallback
            ),
        "shared tick is primary path; local timer is only fallback"
    );
}

struct HotPathModel {
    html: String,
    text: String,
    pending_html: Option<String>,
    pending_save: Option<usize>,
    captured_body: Option<String>,
    reads_html: usize,
    reads_text: usize,
    reads_scroll: usize,
    reads_box: usize,
    layout_ticks: usize,
    requests: Vec<String>,
    page_count: String,
    guide: String,
    cached_len: usize,
    text_length_stale: bool,
    doc_id: String,
    is_connected: bool,
    selection: (usize, usize),
    pending_edit: Option<(String, usize, usize, usize)>,
    edits: Vec<(usize, String, usize)>,
    collab: bool,
}

impl HotPathModel {
    fn new(html: &str, doc_id: &str, selection: (usize, usize), collab: bool) -> Self {
        let text = strip_tags(html);
        let cached = utf16_len(&text);
        let mut app = Self {
            html: html.to_string(),
            text,
            pending_html: None,
            pending_save: None,
            captured_body: None,
            reads_html: 0,
            reads_text: 0,
            reads_scroll: 0,
            reads_box: 0,
            layout_ticks: 0,
            requests: Vec::new(),
            page_count: String::new(),
            guide: String::new(),
            cached_len: cached,
            text_length_stale: false,
            doc_id: if doc_id == "current" {
                "doc-minted-3725".to_string()
            } else {
                doc_id.to_string()
            },
            is_connected: true,
            selection,
            pending_edit: None,
            edits: Vec::new(),
            collab,
        };
        app.measure_initial();
        app.reads_html = 0;
        app.reads_text = 0;
        app.reads_scroll = 0;
        app.reads_box = 0;
        app
    }

    fn measure_initial(&mut self) {
        self.reads_scroll += 1;
        self.update_page_count(Some(2100));
    }

    fn update_page_count(&mut self, measured_height: Option<usize>) {
        let height = match measured_height {
            Some(value) => value,
            None => {
                self.reads_scroll += 1;
                2100
            }
        };
        let pages = ((height as f64 / 1123.0).ceil() as usize).max(1);
        self.page_count = format!("{pages} page{}", if pages == 1 { "" } else { "s" });
    }

    fn set_html(&mut self, value: &str) {
        self.html = value.to_string();
    }

    fn set_text(&mut self, value: &str) {
        self.text = value.to_string();
    }

    fn before_input(&mut self, input_type: &str, selection: (usize, usize)) {
        self.selection = selection;
        self.pending_edit = Some((
            input_type.to_string(),
            selection.0,
            selection.1,
            self.cached_len,
        ));
    }

    fn input(&mut self, html_for_save: Option<&str>) {
        if let Some(value) = html_for_save {
            self.html = value.to_string();
        }
        let mut next_length_known = false;
        if self.collab {
            if let Some((input_type, start, end, old_len)) = self.pending_edit.take() {
                let new_len = utf16_len(&self.text);
                let payload: Option<(usize, String, usize)> =
                    if start == end && new_len < old_len && input_type.contains("delete") {
                        Some((self.selection.0, String::new(), old_len - new_len))
                    } else {
                        let remove = end.saturating_sub(start).min(old_len);
                        let inserted_end =
                            new_len as isize - old_len as isize + end as isize;
                        let content = if inserted_end > start as isize {
                            super::support::utf16_slice(&self.text, start, inserted_end as usize)
                        } else {
                            String::new()
                        };
                        if !content.is_empty() || remove > 0 {
                            Some((start, content, remove))
                        } else {
                            None
                        }
                    };
                if let Some((position, content, remove)) = payload {
                    self.edits.push((position, content.clone(), remove));
                    self.cached_len = old_len + utf16_len(&content) - remove;
                    next_length_known = true;
                }
            }
        } else {
            self.pending_edit = None;
        }
        self.pending_html = Some(self.html.clone());
        self.pending_save = Some(0);
        self.text_length_stale = !next_length_known;
    }

    fn capture_pending_saves(&mut self) {
        if self.pending_save.is_some()
            && self.captured_body.is_none()
            && self.pending_html.is_some()
        {
            self.reads_html += 1;
            self.captured_body = self.pending_html.clone();
        }
    }

    fn flush(&mut self) {
        if let Some(body) = self.captured_body.take() {
            self.requests.push(body);
        } else if self.is_connected && self.pending_save.is_some() {
            self.reads_html += 1;
            let body = self.pending_html.clone().unwrap_or_default();
            self.requests.push(body);
        }
        self.pending_save = None;
        if self.text_length_stale {
            self.reads_text += 1;
            self.cached_len = utf16_len(&self.text);
            self.text_length_stale = false;
        }
        if self.pending_html.is_some() {
            self.reads_scroll += 1;
            self.layout_ticks += 1;
            self.update_page_count(Some(2100));
            self.guide = "Page 2 of 2".to_string();
        }
    }
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

#[test]
fn typing_burst_defers_reads_and_flush_measures_once() {
    let mut app = HotPathModel::new("<p>hello</p>", "doc-3725", (0, 0), false);
    let big = format!("<p>{}</p>", "x".repeat(400_000));
    for i in 1..=120 {
        app.before_input("insertText", (0, 0));
        app.set_html(&format!("{big}<p>typing {i}</p>"));
        app.set_text(&format!("hello typing {i}"));
        app.input(None);
    }
    assert_eq!(app.reads_html, 0, "typing 120 keys does not serialize the article");
    assert_eq!(app.reads_text, 0, "typing 120 keys does not read full document text");
    assert_eq!(app.reads_scroll, 0, "typing 120 keys does not measure scrollHeight");
    assert_eq!(app.reads_box, 0, "typing 120 keys does not read bounding boxes");
    assert_eq!(app.layout_ticks, 0, "typing 120 keys schedules but does not run layout tick");

    app.flush();
    assert_eq!(app.reads_html, 1, "debounced flush serializes article exactly once");
    assert_eq!(app.reads_text, 1, "flush refreshes cached plain-text length exactly once");
    assert_eq!(app.reads_scroll, 1, "debounced measurement reads scrollHeight exactly once");
    assert_eq!(app.layout_ticks, 1, "debounced measurement runs layout tick exactly once");
    assert_eq!(app.requests.len(), 1, "120 keystrokes produce one save request");
    assert_eq!(
        app.requests[0],
        format!("{big}<p>typing 120</p>"),
        "single save carries latest body"
    );
    assert!(app.page_count.starts_with("2 page"), "page counter refreshed from single measurement");
    assert!(app.guide.contains("Page 2 of 2"), "page guides render from same measurement");
}

#[test]
fn document_switch_captures_pending_body_before_detach() {
    let mut app = HotPathModel::new("<p>before switch</p>", "doc-3725", (0, 0), false);
    app.set_html("<p>edited before switch</p>");
    app.input(None);
    assert_eq!(app.reads_html, 0, "keystroke before switch does not serialize");
    app.capture_pending_saves();
    assert_eq!(app.reads_html, 1, "switch captures pending body once while DOM connected");
    app.is_connected = false;
    app.flush();
    assert_eq!(app.requests.len(), 1, "captured body reaches server after detach");
    assert_eq!(
        app.requests[0], "<p>edited before switch</p>",
        "captured switch body is the edited document"
    );

    let mut legacy = HotPathModel::new("<p>legacy</p>", "current", (0, 0), false);
    assert_ne!(legacy.doc_id, "current", "legacy current id resolved before provider binds");
    legacy.input(None);
    legacy.capture_pending_saves();
    assert_eq!(legacy.reads_html, 1, "resolved id still captures pending body once");
}

#[test]
fn collaboration_keystroke_keeps_pre_edit_caret_without_serializing() {
    let mut app = HotPathModel::new("<p>hello</p>", "doc-3725", (3, 3), true);
    app.before_input("insertText", (3, 3));
    app.set_html("<p>helXlo</p>");
    app.set_text("helXlo");
    app.input(Some("<p>helXlo</p>"));
    assert_eq!(app.edits.len(), 1, "one collaboration edit emitted for keystroke");
    let edit = &app.edits[0];
    assert!(
        edit.0 == 3 && edit.1 == "X" && edit.2 == 0,
        "edit uses pre-edit caret position and inserted run"
    );
    assert_eq!(app.reads_html, 0, "collaboration keystroke does not serialize article");
    assert!(app.is_connected, "article stays in DOM while typing");
}
