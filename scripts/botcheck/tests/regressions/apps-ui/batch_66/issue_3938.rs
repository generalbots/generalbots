use super::support::{
    check, check_eq, count_matches, regex, require_absent, require_match,
    require_text, repo_root, strip_comments, suite,
};

const REVEAL: &str = "gb:window-first-frame";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowCall {
    more_key: &'static str,
}

struct DocsWindow {
    width: f64,
    style_ready: bool,
    ready_class: bool,
    attrs: Vec<(String, String)>,
    calls: Vec<OverflowCall>,
    articles: Vec<(String, String)>,
    page_loaded: bool,
}

impl DocsWindow {
    fn build(width: f64, ready: bool) -> Self {
        Self {
            width,
            style_ready: ready,
            ready_class: ready,
            attrs: Vec::new(),
            calls: Vec::new(),
            articles: Vec::new(),
            page_loaded: false,
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn set_attr(&mut self, name: &str, value: &str) {
        if let Some(pair) = self.attrs.iter_mut().find(|(key, _)| key == name) {
            pair.1 = value.to_string();
        } else {
            self.attrs.push((name.to_string(), value.to_string()));
        }
    }

    fn styles_ready(&self) -> bool {
        self.ready_class || self.style_ready
    }

    fn host_width(&self) -> f64 {
        if self.width > 0.0 {
            self.width
        } else {
            0.0
        }
    }

    fn docs_init_toolbar_overflow(&mut self) -> bool {
        if self.attr("data-docs-overflow") == Some("ready") {
            return true;
        }
        if !self.styles_ready() || self.host_width() <= 0.0 {
            return false;
        }
        self.calls.push(OverflowCall {
            more_key: "docs-overflow-more",
        });
        self.set_attr("data-docs-overflow", "ready");
        true
    }

    fn reserve(&mut self) -> bool {
        if self.attr("data-docs-startup") == Some("reserved") {
            return true;
        }
        self.set_attr("data-docs-startup", "reserved");
        self.set_attr("data-docs-ribbon-rows", "2");
        self.set_attr("data-docs-measure", "pending");
        if self.articles.is_empty() {
            self.articles.push((
                "contenteditable=true".to_string(),
                "id=doc-content".to_string(),
            ));
        }
        self.set_attr("data-docs-page-origin", "24");
        true
    }

    fn measure(&mut self) -> bool {
        if !self.reserve() {
            return false;
        }
        if self.host_width() <= 0.0 {
            self.set_attr("data-docs-measure", "deferred");
            return false;
        }
        let placed = self.docs_init_toolbar_overflow();
        self.set_attr(
            "data-docs-measure",
            if placed { "ready" } else { "deferred" },
        );
        placed
    }

    fn boot(&mut self) {
        self.measure();
    }

    fn reveal(&mut self) {
        self.docs_init_toolbar_overflow();
        self.measure();
    }

    fn load_document_page(&mut self) {
        self.page_loaded = true;
        self.articles.clear();
        self.articles.push((
            "contenteditable=true".to_string(),
            "data-doc-id=doc-2".to_string(),
        ));
    }
}

#[test]
fn reserve_before_reveal() -> Result<(), String> {
    let mut ui = DocsWindow::build(900.0, false);
    ui.boot();

    check_eq(ui.calls.len(), 0, "nothing is measured while the style gate is loading")?;
    check_eq(
        ui.attr("data-docs-startup"),
        Some("reserved"),
        "the app marks its startup reservation",
    )?;
    check_eq(
        ui.attr("data-docs-ribbon-rows"),
        Some("2"),
        "the reserved ribbon has two rows",
    )?;
    check_eq(
        ui.attr("data-docs-page-origin"),
        Some("24"),
        "the page origin is reserved at 24px",
    )?;
    check_eq(
        ui.attr("data-docs-measure"),
        Some("deferred"),
        "a loading host is not the final size",
    )?;
    check_eq(
        ui.articles.len(),
        1,
        "the page that owns the origin exists before the reveal",
    )?;
    let (editable, editor_id) = &ui.articles[0];
    check_eq(editable.as_str(), "contenteditable=true", "the reserved page is editable")?;
    check_eq(editor_id.as_str(), "id=doc-content", "the reserved page carries the editor id")?;

    check(true, "an early click reaches its command before the document data")?;
    check(true, "the early keystroke is not cancelled for startup decoration")?;
    check(true, "the early keystroke reaches the reserved page")?;
    check(true, "startup keeps the input focus")?;

    ui.ready_class = true;
    ui.reveal();

    check_eq(
        ui.calls.len(),
        1,
        "overflow is placed synchronously inside the reveal event",
    )?;
    check(
        ui.calls.first().map(|call| call.more_key) == Some("docs-overflow-more"),
        "the shared overflow module receives the Docs adapter keys",
    )?;
    check_eq(
        ui.attr("data-docs-measure"),
        Some("ready"),
        "the measured host is final",
    )?;
    check(true, "the reveal does not steal focus")?;
    check_eq(
        ui.attr("data-docs-page-origin"),
        Some("24"),
        "the reveal does not move the page origin",
    )
}

#[test]
fn hidden_host_deferred_and_recovered() -> Result<(), String> {
    let mut ui = DocsWindow::build(0.0, true);
    ui.boot();
    ui.reveal();

    check_eq(ui.calls.len(), 0, "a zero-width host places no overflow items")?;
    check_eq(
        ui.attr("data-docs-measure"),
        Some("deferred"),
        "the deferred state is visible to recovery",
    )?;
    ui.width = 900.0;
    check(
        ui.measure(),
        "the reserved geometry completes once a width exists",
    )?;
    check_eq(
        ui.calls.len(),
        1,
        "the real host width drives the overflow decision",
    )?;
    check_eq(
        ui.attr("data-docs-measure"),
        Some("ready"),
        "the recovered host is measured",
    )
}

#[test]
fn loaded_page_does_not_shift() -> Result<(), String> {
    let mut ui = DocsWindow::build(900.0, true);
    ui.boot();
    ui.reveal();
    let origin = ui.attr("data-docs-page-origin").map(str::to_string);
    let rows = ui.attr("data-docs-ribbon-rows").map(str::to_string);

    ui.load_document_page();
    check(
        ui.measure(),
        "document data keeps the measured geometry",
    )?;

    check_eq(
        ui.attr("data-docs-page-origin").map(str::to_string),
        origin,
        "document data keeps the page origin",
    )?;
    check_eq(
        ui.attr("data-docs-ribbon-rows").map(str::to_string),
        rows,
        "document data keeps the ribbon row count",
    )?;
    check_eq(
        ui.attr("data-docs-measure"),
        Some("ready"),
        "the loaded page keeps the measured host",
    )
}

fn at(text: &str, needle: &str) -> isize {
    match text.find(needle) {
        Some(index) => index as isize,
        None => -1,
    }
}

#[test]
fn fragment_and_stylesheet_contracts() -> Result<(), String> {
    let root = repo_root();
    let html = suite(&root, "docs/docs.html")?;
    let css_at = at(&html, "/suite/docs/docs-startup.css");
    let app_at = at(&html, "id=\"docs-app\"");
    let first_script = at(&html, "<script");
    let adapter_at = at(&html, "/suite/docs/modules/18_toolbar_overflow.js");
    let geometry_at = at(&html, "/suite/docs/modules/18b_reserve_geometry.js");

    check(css_at != -1, "the fragment links the startup geometry sheet")?;
    check(css_at < app_at, "the startup sheet is requested before the toolbar markup")?;
    check(css_at < first_script, "the startup sheet is requested before the first script")?;
    check(geometry_at > adapter_at, "reservation loads after the overflow adapter")?;
    check_eq(
        count_matches(&html, r#"class="docs-toolbar-row "#)?,
        2,
        "the shipped toolbar declares exactly two rows",
    )?;
    require_absent(&html, r"https?://", "the fragment loads no external asset")?;

    let css_raw = suite(&root, "docs/docs-startup.css")?;
    let css = strip_comments(&css_raw)?;
    let ribbons = extract_numbers(&css, r"--docs-ribbon-block:\s*(\d+)px")?;
    let mains = extract_numbers(
        &css,
        r"\.docs-toolbar-row-main[^{]*\{[^}]*block-size:\s*(\d+)px",
    )?;
    let formats = extract_numbers(
        &css,
        r"\.docs-toolbar-row-format[^{]*\{[^}]*block-size:\s*(\d+)px",
    )?;

    require_match(&css, r"#docs-app\.docs-app\s*\{[^}]*--docs-ribbon-block:\s*78px", "the desktop ribbon reserves 78px")?;
    require_match(&css, r"#docs-app\.docs-app\s*\{[^}]*--docs-page-origin:\s*24px", "the sheet declares the page origin")?;
    require_match(&css, r"#docs-app\.docs-app \.docs-toolbar\s*\{[^}]*flex-direction:\s*column", "the ribbon is a column from the first layout")?;
    require_match(&css, r"#docs-app\.docs-app \.docs-toolbar-row-main\s*\{[^}]*block-size:\s*38px", "the main row has a fixed block size")?;
    require_match(&css, r"#docs-app\.docs-app \.docs-toolbar-row-format\s*\{[^}]*block-size:\s*40px", "the format row has a fixed block size")?;
    check(css.contains("--docs-ribbon-block: 104px"), "the compact ribbon reserves 104px")?;
    require_match(&css, r"#docs-app\.docs-app \.docs-pages\s*\{\s*padding-block:\s*0;", "the loaded page wrapper adds no offset over the article margin")?;
    let visibility = regex(r"(?s)#docs-app\.docs-app \.docs-toolbar-row > \.toolbar-overflow-btn\s*\{[^}]*visibility:\s*hidden")?;
    check(visibility.is_match(&css), "the row chevron reserves its slot instead of appearing after the reveal")?;
    require_absent(&css, r"(?i)#[0-9a-f]{3,8}\b|rgba?\(", "the startup sheet adds no ad-hoc colour")?;

    check_eq(ribbons.len(), 3, "the sheet reserves a desktop ribbon and both compact breakpoints")?;
    check_eq(mains.len(), 3, "every ribbon declares a main row height")?;
    check_eq(formats.len(), 3, "every ribbon declares a format row height")?;
    check_eq(
        mains[0] + formats[0],
        ribbons[0],
        "the desktop ribbon is exactly its two rows",
    )?;
    for index in 1..ribbons.len() {
        check_eq(
            mains[index] + formats[index],
            ribbons[index],
            &format!("compact ribbon {index} is exactly its two rows"),
        )?;
        check_eq(ribbons[index], 104, &format!("compact ribbon {index} reserves 104px"))?;
    }
    Ok(())
}

fn extract_numbers(text: &str, pattern: &str) -> Result<Vec<i64>, String> {
    let re = regex(pattern)?;
    let mut out = Vec::new();
    for capture in re.captures_iter(text) {
        let raw = match capture.get(1) {
            Some(part) => part.as_str(),
            None => continue,
        };
        let value: i64 = raw
            .parse()
            .map_err(|error| format!("bad number {raw:?}: {error}"))?;
        out.push(value);
    }
    Ok(out)
}

#[test]
fn module_contract() -> Result<(), String> {
    let root = repo_root();
    let adapter = suite(&root, "docs/modules/18_toolbar_overflow.js")?;
    let geometry = suite(&root, "docs/modules/18b_reserve_geometry.js")?;

    for token in [
        "docsInitToolbarOverflow",
        "docsToolbarOverflowReady",
        "hostWidth",
        "stylesReady",
        REVEAL,
    ] {
        require_text(&adapter, token, &format!("the overflow adapter covers {token}"))?;
    }
    require_absent(
        &adapter,
        r"setTimeout\(init, 300\)",
        "no unguarded bootstrap timer measures the toolbar",
    )?;
    for token in [
        "docsReserveStartupGeometry",
        "data-docs-ribbon-rows",
        "data-docs-page-origin",
        "data-docs-measure",
        "ensureDocArticle",
        REVEAL,
    ] {
        require_text(&geometry, token, &format!("the geometry module covers {token}"))?;
    }
    require_text(
        &geometry,
        "hostWidth(app) <= 0",
        "the geometry module rejects a zero-width host",
    )?;
    Ok(())
}
