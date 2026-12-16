//! Rust port of botui/ui/suite/tests/3433_docs_page_numbers_test.js.
//!
//! Reimplements the measured-block pagination fixture (three 400px blocks on
//! A4), page numbering store/template/label helpers, export disclosure and
//! pagination query logic from the shipped Docs structure/layout modules. The
//! real modules are also read to keep the source contract anchored.

use serde_json::{json, Value};

use super::common::{check, regex, suite_file, translate};

#[derive(Clone, Debug)]
struct Block {
    tag: String,
    id: String,
    height: f64,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryMode {
    Initial,
    WithFooter,
}

#[derive(Clone, Debug)]
struct Zone {
    text: String,
}

struct Article {
    children: Vec<Block>,
    mode: QueryMode,
    page_refs: Vec<Block>,
}

impl Article {
    fn fixture() -> Self {
        Self {
            children: vec![
                Block { tag: "H1".to_string(), id: "sec-1".to_string(), height: 400.0, text: "Introduction".to_string() },
                Block { tag: "P".to_string(), id: "gb-block-1".to_string(), height: 400.0, text: "Body text".to_string() },
                Block { tag: "H2".to_string(), id: "sec-2".to_string(), height: 400.0, text: "Second heading".to_string() },
            ],
            mode: QueryMode::Initial,
            page_refs: vec![Block { tag: "SPAN".to_string(), id: "ref".to_string(), height: 10.0, text: "4".to_string() }],
        }
    }

    fn query_selector(&self, selector: &str) -> Option<Zone> {
        if self.mode == QueryMode::WithFooter {
            if selector.contains("data-gb-page-numbering") {
                return Some(Zone { text: "Page {page} of {pages}".to_string() });
            }
            if selector == ".docs-footer-zone" {
                return Some(Zone { text: "Page {page} of {pages}".to_string() });
            }
        }
        None
    }

    fn query_selector_all(&self, selector: &str) -> Vec<Block> {
        if self.mode == QueryMode::WithFooter && selector == "[data-gb-field-format='page']" {
            return self.page_refs.clone();
        }
        Vec::new()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PageConfig {
    enabled: bool,
    placement: String,
    start: i64,
    format: String,
}

#[derive(Clone, Debug, Default)]
struct Store {
    values: std::collections::HashMap<String, Value>,
}

impl Store {
    fn read(&self, key: &str) -> Option<Value> {
        self.values.get(key).cloned()
    }

    fn write(&mut self, key: &str, value: Value) {
        self.values.insert(key.to_string(), value);
    }
}

fn clamp_start(value: &str) -> i64 {
    let parsed = value.trim().parse::<i64>().unwrap_or(1);
    parsed.clamp(1, 9999)
}

fn page_config(store: &Store, article: &Article) -> PageConfig {
    let mut cfg = PageConfig {
        enabled: false,
        placement: "footer".to_string(),
        start: 1,
        format: "n".to_string(),
    };
    let stored = store.read("pageNumbering");
    let stored_exists = stored.as_ref().map(Value::is_object).unwrap_or(false);
    if let Some(value) = stored.as_ref().filter(|_| stored_exists) {
        cfg.enabled = value.get("enabled").and_then(Value::as_bool) == Some(true);
        cfg.placement = match value.get("placement").and_then(Value::as_str) {
            Some("header") => "header",
            Some("none") => "none",
            _ => "footer",
        }
        .to_string();
        let start_value = match value.get("start") {
            Some(Value::Number(number)) => number.as_i64().unwrap_or(1).to_string(),
            Some(Value::String(text)) => text.clone(),
            _ => "1".to_string(),
        };
        cfg.start = clamp_start(&start_value);
        cfg.format = match value.get("format").and_then(Value::as_str) {
            Some("page-n") => "page-n",
            Some("page-n-of-total") => "page-n-of-total",
            _ => "n",
        }
        .to_string();
    }
    let zone = article.query_selector("[data-gb-page-numbering='1']");
    if let Some(zone) = zone {
        cfg.enabled = true;
        if !stored_exists {
            cfg.placement = "footer".to_string();
            if zone.text.contains("{pages}") {
                cfg.format = "page-n-of-total".to_string();
            } else if zone.text.trim() != "{page}" {
                cfg.format = "page-n".to_string();
            } else {
                cfg.format = "n".to_string();
            }
        }
    }
    cfg
}

fn normalize_tokens(template: &str) -> String {
    let page = regex(r"(?i)\{\s*\$?page\s*\}");
    let pages = regex(r"(?i)\{\s*\$?pages\s*\}");
    let first = page.replace_all(template, "{page}");
    pages.replace_all(&first, "{pages}").into_owned()
}

fn page_template(cfg: &PageConfig) -> String {
    let template = match cfg.format.as_str() {
        "page-n-of-total" => translate(
            "docs-page-numbers-template-page-of",
            Some("Page { $page } of { $pages }"),
            &[],
        ),
        "page-n" => translate("docs-page-numbers-template-page", Some("Page { $page }"), &[]),
        _ => return "{page}".to_string(),
    };
    normalize_tokens(&template)
}

#[derive(Clone, Debug)]
struct Target {
    number: String,
    text: String,
    prefix: String,
    page: String,
}

fn target_label(target: &Target, format: &str) -> String {
    if format == "page" {
        return if target.page.is_empty() { String::new() } else { target.page.clone() };
    }
    let prefix = &target.prefix;
    let number = &target.number;
    let text = &target.text;
    if format == "text" {
        return text.clone();
    }
    if format == "number" {
        if number.is_empty() {
            return text.clone();
        }
        return if prefix.is_empty() {
            number.clone()
        } else {
            format!("{prefix} {number}")
        };
    }
    if !number.is_empty() && !text.is_empty() {
        return if prefix.is_empty() {
            format!("{number} {text}")
        } else {
            format!("{prefix} {number}: {text}")
        };
    }
    if !text.is_empty() {
        text.clone()
    } else if !number.is_empty() {
        number.clone()
    } else {
        prefix.clone()
    }
}

fn geometry_height() -> f64 {
    // A4 portrait (794x1123) with 96px margins, 32px header and 40px footer.
    1123.0 - 96.0 - 40.0 - (96.0 + 32.0)
}

fn paginate_article(article: &Article, start_number: i64) -> (usize, std::collections::HashMap<String, i64>) {
    let capacity = geometry_height();
    let mut pages: Vec<Vec<(String, f64, bool)>> = Vec::new();
    let mut current: Vec<(String, f64, bool)> = Vec::new();
    let mut used = 0.0;
    let mut index = 0usize;
    while index < article.children.len() {
        let block = &article.children[index];
        let heading = regex(r"^H[1-6]$").is_match(&block.tag);
        let keep_with_next = heading;
        let next_height = if keep_with_next && index + 1 < article.children.len() {
            article.children[index + 1].height
        } else {
            0.0
        };
        let need = block.height + next_height;
        if used > 0.0 && used + need > capacity + 0.5 {
            pages.push(std::mem::take(&mut current));
            used = 0.0;
        }
        current.push((block.id.clone(), block.height, false));
        used += block.height;
        index += 1;
    }
    if !current.is_empty() {
        pages.push(current);
    }
    let mut page_map = std::collections::HashMap::new();
    let page_count = pages.len();
    for (offset, lines) in pages.iter().enumerate() {
        let number = start_number + offset as i64;
        for (id, _, _) in lines {
            page_map.entry(id.clone()).or_insert(number);
        }
    }
    (page_count, page_map)
}

fn needs_pagination(article: &Article) -> bool {
    article.query_selector("[data-gb-field-format='page'], [data-gb-page-numbering='1']").is_some()
}

fn prepare_export(store: &Store, article: &Article, format: &str, page_map: &mut Option<std::collections::HashMap<String, i64>>) -> Option<String> {
    let cfg = page_config(store, article);
    let (_, map) = paginate_article(article, cfg.start);
    *page_map = Some(map);
    let has_page_refs = article.query_selector("[data-gb-field-format='page']").is_some();
    let marked = article.query_selector("[data-gb-page-numbering='1']").is_some();
    if cfg.enabled && cfg.placement != "none" && !marked {
        return Some(translate(
            "docs-page-numbers-export-not-applied",
            Some("Page numbering is configured but not applied to the document yet; apply it before exporting."),
            &[],
        ));
    }
    if format == "pdf" || format == "docx" {
        if has_page_refs {
            return Some(translate(
                "docs-page-numbers-export-refs",
                Some("Page cross-references use the editor pagination; the exported file may paginate differently."),
                &[],
            ));
        }
        return None;
    }
    if cfg.enabled || has_page_refs {
        return Some(translate(
            "docs-page-numbers-export-unpaged",
            Some("This format does not paginate; page numbers and page cross-references are exported as the editor text."),
            &[],
        ));
    }
    None
}

#[test]
fn issue_3433_docs_page_numbers_fixture() {
    let mut store = Store::default();
    store.write(
        "pageNumbering",
        json!({"enabled": true, "placement": "footer", "start": 3, "format": "page-n-of-total"}),
    );
    let mut article = Article::fixture();
    let cfg = page_config(&store, &article);

    let bare = page_template(&PageConfig { format: "n".to_string(), ..cfg.clone() });
    check(bare == "{page}", "the bare format stores a PAGE token");
    let page_n = page_template(&PageConfig { format: "page-n".to_string(), ..cfg.clone() });
    check(page_n == "Page {page}", "the page format stores a PAGE token with a label");
    let page_total = page_template(&PageConfig { format: "page-n-of-total".to_string(), ..cfg.clone() });
    check(
        page_total == "Page {page} of {pages}",
        "the page-of-total format stores PAGE and NUMPAGES tokens",
    );

    let computed = Target {
        page: "7".to_string(),
        number: "2.1".to_string(),
        text: "Intro".to_string(),
        prefix: "Figure".to_string(),
    };
    check(target_label(&computed, "page") == "7", "a page cross-reference renders the computed page");
    let uncomputed = Target { page: String::new(), ..computed };
    check(target_label(&uncomputed, "page") == "", "a page cross-reference never invents a number");

    let (total_pages, page_map) = paginate_article(&article, cfg.start);
    check(total_pages == 2, "three measured blocks flow onto two pages");
    check(page_map.get("sec-1") == Some(&3), "the first page honours the starting number 3");
    check(page_map.get("sec-2") == Some(&4), "the second page continues from 4");
    check(page_map.get("sec-2").map(|value| value.to_string()).as_deref() == Some("4"),
        "pageOf returns the computed page for a target");
    let round_trip = page_config(&store, &article);
    check(
        round_trip.start == 3 && round_trip.placement == "footer" && round_trip.format == "page-n-of-total",
        "the page numbering settings round-trip through the document store",
    );
    check(!needs_pagination(&article), "an article without page fields is not repaginated on every edit");

    let mut page_map: Option<std::collections::HashMap<String, i64>> = None;
    let unapplied = prepare_export(&store, &article, "pdf", &mut page_map);
    check(
        unapplied.as_deref().map(|text| text.contains("not applied")).unwrap_or(false),
        "configured but unapplied page numbering is disclosed before export",
    );

    article.mode = QueryMode::WithFooter;
    let pdf_notice = prepare_export(&store, &article, "pdf", &mut page_map);
    check(pdf_notice.is_none(), "an applied footer with no page references needs no PDF warning");
    let html_notice = prepare_export(&store, &article, "html", &mut page_map);
    check(
        html_notice.as_deref().map(|text| text.contains("does not paginate")).unwrap_or(false),
        "an unpaged export discloses that page numbers are plain editor text",
    );
    let refs = article.query_selector_all("[data-gb-field-format='page']");
    check(refs.len() == 1 && refs[0].text == "4", "page-format field fixture remains queryable");
}

#[test]
fn issue_3433_docs_modules_source_contract() {
    let modules = [
        "docs/modules/42_structure_core.js",
        "docs/modules/43_structure_numbering.js",
        "docs/modules/44_structure_fields.js",
        "docs/modules/44b_page_numbers.js",
        "docs/modules/75_layout_state.js",
        "docs/modules/76_layout_geometry.js",
        "docs/modules/77_layout_rules.js",
        "docs/modules/78_layout_paginate.js",
        "docs/modules/79_layout_headers.js",
        "docs/modules/81_layout_nav_ui.js",
    ];
    for module in modules {
        let source = suite_file(module);
        check(!source.is_empty(), &format!("module shipped: {module}"));
    }
    let page_numbers = suite_file("docs/modules/44b_page_numbers.js");
    for needle in [
        "NS.pageConfig = pageConfig;",
        "NS.pageTemplate = function (cfg)",
        "NS.paginateArticle = function ()",
        "NS.prepareExport = function (format)",
        "docs-page-numbers-export-not-applied",
        "docs-page-numbers-export-unpaged",
        "not applied to the document yet",
        "This format does not paginate",
    ] {
        check(
            page_numbers.contains(needle),
            &format!("44b_page_numbers.js lost contract: {needle}"),
        );
    }
    let fields = suite_file("docs/modules/44_structure_fields.js");
    check(
        fields.contains("if (format === \"page\") return target.page ? String(target.page) : \"\";"),
        "page field labels never invent a page number",
    );
    let geometry = suite_file("docs/modules/76_layout_geometry.js");
    check(geometry.contains("a4: { width: 794, height: 1123 }"), "A4 geometry stays documented");
}
