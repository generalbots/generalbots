//! Offline Rust botcheck regression for the committed HR and Retail child
//! work under epic #4438 (#4441 internal vacancy truthfulness and #4443
//! Retail mobile tables). Source-only checks: no Node, Python, server or
//! browser execution.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const HR_KEYS: [&str; 14] = [
    "hr-internal-vacancies",
    "hr-add-internal-vacancy",
    "hr-internal-vacancies-empty",
    "hr-vacancies-unavailable",
    "hr-vacancy-internal",
    "hr-vacancy-public-posting",
    "hr-vacancy-public-unavailable",
    "hr-vacancy-applications-unavailable",
    "hr-internal-vacancy-note",
    "hr-vacancy-title-required",
    "hr-vacancy-department-required",
    "hr-save-internal-vacancy",
    "hr-pipeline-unavailable-note",
    "hr-pipeline-load-failed-note",
];

const RETAIL_KEYS: [&str; 9] = [
    "retail-table-region-branches",
    "retail-table-region-stock",
    "retail-table-region-promotions",
    "retail-table-region-suppliers",
    "retail-table-region-replenishment",
    "retail-col-on-hand",
    "retail-col-reserved",
    "retail-col-available",
    "retail-col-min",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn require(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "missing {label}: {needle}"
    );
}

fn forbid(haystack: &str, needle: &str, label: &str) {
    assert!(
        !haystack.contains(needle),
        "unexpected {label}: {needle}"
    );
}

#[test]
fn internal_vacancies_validate_truthfully_and_do_not_invent_publication() {
    let recruitment = read("botserver/crates/bothr/src/recruitment.rs");
    require(&recruitment, "VACANCY_DEPARTMENTS", "known department list");
    require(&recruitment, "pub fn clean_position", "vacancy title validation");
    require(&recruitment, "pub fn clean_department", "vacancy department validation");
    require(
        &recruitment,
        "known.eq_ignore_ascii_case(&text)",
        "department comparison is normalized",
    );
    require(
        &recruitment,
        "The selected department is not available for internal vacancies.",
        "unknown department is rejected",
    );

    let handlers = read("botserver/crates/bothr/src/handlers.rs");
    require(
        &handlers,
        "crate::recruitment::clean_position",
        "create route validates the title",
    );
    require(
        &handlers,
        "crate::recruitment::clean_department",
        "create route validates the department",
    );
    require(
        &handlers,
        "StatusCode::UNPROCESSABLE_ENTITY",
        "invalid vacancy input is a typed rejection",
    );
    require(
        &handlers,
        "\"visibility\": \"internal\"",
        "saved vacancy stays internal",
    );

    let publish = read("botserver/crates/bothr/src/recruitment_publish.rs");
    require(
        &publish,
        "\"screening\": Value::Null",
        "unmeasured screening stage stays unavailable",
    );
    require(
        &publish,
        "\"interview\": Value::Null",
        "unmeasured interview stage stays unavailable",
    );
    require(
        &publish,
        "\"hired\": Value::Null",
        "unmeasured hired stage stays unavailable",
    );

    let ui = read("botui/ui/suite/hr/modules/04_recruitment.js");
    require(
        &ui,
        "renderPipeline(null);",
        "failed load renders unavailable pipeline",
    );
    require(
        &ui,
        "Number.isSafeInteger(job.candidates) && job.candidates >= 0 ? job.candidates : null",
        "missing candidate count stays unavailable",
    );
    require(
        &ui,
        "hr-vacancy-saved",
        "save confirmation describes an internal vacancy",
    );
    require(
        &ui,
        "hr-vacancy-not-found",
        "missing selected vacancy explains its availability",
    );
    require(
        &ui,
        "viewJob(id)",
        "View opens the selected vacancy details",
    );
    require(
        &ui,
        "jobsData.find(",
        "details bind to the stored job row",
    );
    require(
        &ui,
        "DEPARTMENTS.some(function (dept) { return dept.value === department; })",
        "department must be chosen explicitly",
    );
    require(
        &ui,
        "returnFocus: origin",
        "details dialog restores its originating View button",
    );
    forbid(&ui, "renderPipeline({});", "invented zero pipeline");
    forbid(&ui, "Job posted", "invented public posting confirmation");
    forbid(&ui, "location: '—'", "invented vacancy location");

    let html = read("botui/ui/suite/hr/hr.html");
    require(
        &html,
        "data-i18n=\"hr-internal-vacancies\"",
        "recruitment panel names internal vacancies",
    );
    require(
        &html,
        "data-i18n=\"hr-add-internal-vacancy\"",
        "post action describes an internal vacancy",
    );
}

#[test]
fn retail_tables_have_scroll_regions_and_stay_inside_their_pane() {
    let html = read("botui/ui/suite/retail/retail.html");
    for key in [
        "retail-table-region-branches",
        "retail-table-region-stock",
        "retail-table-region-promotions",
        "retail-table-region-suppliers",
    ] {
        require(
            &html,
            &format!("data-i18n-aria-label=\"{key}\""),
            "named table scroll region",
        );
    }
    assert!(
        html.matches("class=\"retail-table-scroll\" role=\"region\" tabindex=\"0\"")
            .count()
            >= 4,
        "each Retail table must be a focusable scroll region"
    );
    for label in [
        "data-i18n=\"retail-col-on-hand\"",
        "data-i18n=\"retail-col-reserved\"",
        "data-i18n=\"retail-col-available\"",
        "data-i18n=\"retail-col-min\"",
        "data-i18n=\"products-sku\"",
        "data-i18n=\"retail-replenish-branch\"",
    ] {
        require(&html, label, "stock column label");
    }
    require(
        &html,
        "retail-layout.js?v=1",
        "Retail layout helper is loaded",
    );

    let css = read("botui/ui/suite/retail/retail.css");
    require(
        &css,
        "container-type:inline-size;container-name:retail",
        "Retail reflows on its own pane width",
    );
    require(
        &css,
        ".retail-table-scroll{max-width:100%;overflow-x:auto",
        "wide tables scroll locally",
    );
    require(
        &css,
        ".retail-table-scroll:focus-visible{outline:none;box-shadow:var(--id-focus)}",
        "table scroll region has keyboard focus",
    );
    require(
        &css,
        ".retail-table-stock{min-width:820px}",
        "Stock keeps every column reachable",
    );
    require(
        &css,
        ".retail-replenish-table{min-width:860px}",
        "Replenishment keeps every column reachable",
    );
    require(
        &css,
        ".retail-content{flex:1;min-height:0;min-width:0;overflow-y:auto;overflow-x:hidden",
        "Retail content owns vertical scrolling without page-wide overflow",
    );
    require(
        &css,
        "@container retail (max-width: 768px)",
        "compact rules follow the Retail frame",
    );
    require(
        &css,
        ".retail-header{flex-wrap:wrap;gap:8px;padding:10px 12px}",
        "compact header wraps without a nested vertical scroller",
    );
    require(
        &html,
        "<div class=\"retail-content\">\n        <header class=\"retail-header\">",
        "the header scrolls with Retail panels in short windows",
    );
    assert!(
        !css.lines().any(|line| {
            let rule = line.trim_start();
            (rule.starts_with(".retail-header{") || rule.starts_with(".retail-stats{"))
                && rule.contains("max-height:")
        }),
        "filters and metrics must grow with their content"
    );
    require(
        &css,
        ".retail-replenish-controls{display:flex;flex-wrap:wrap;align-items:flex-end",
        "replenishment controls wrap inside the pane",
    );
    require(
        &css,
        ".retail-replenish-details li{margin-bottom:8px;overflow-wrap:anywhere}",
        "long replenishment explanation wraps",
    );
}

#[test]
fn replenishment_and_modal_actions_preserve_context_on_compact_screens() {
    let replenishment = read("botui/ui/suite/retail/retail-replenishment.js");
    require(
        &replenishment,
        "Object.keys(params).reduce",
        "translated replenishment placeholders are resolved",
    );
    require(
        &replenishment,
        "\\\\$?",
        "translated placeholders accept Fluent and legacy catalog syntax",
    );
    require(
        &replenishment,
        "class=\"retail-table-scroll\" role=\"region\" tabindex=\"0\"",
        "generated replenishment table is a keyboard scroll region",
    );
    require(
        &replenishment,
        "retail-table-region-replenishment",
        "replenishment scroll region has an accessible name",
    );
    require(
        &replenishment,
        "retail-replenish-table",
        "replenishment table has a minimum width for all outputs",
    );
    require(
        &replenishment,
        "retail-replenish-basis",
        "demand basis cells wrap instead of clipping",
    );
    require(
        &replenishment,
        "retail-replenish-sku",
        "SKU stays labeled",
    );
    require(
        &replenishment,
        "retail-replenish-branch",
        "branch stays labeled",
    );

    let layout = read("botui/ui/suite/retail/retail-layout.js");
    require(&layout, "function revealTab(tab)", "tab reveal helper");
    require(
        &layout,
        "strip.scrollLeft +=",
        "selected tab is scrolled into view",
    );
    require(&layout, "function beforeModal()", "modal scroll/focus capture");
    require(&layout, "function afterModal()", "modal scroll/focus restore");
    require(
        &layout,
        "returnFocus.focus({ preventScroll: true });",
        "focus returns without moving the restored scroll",
    );
    require(&layout, "global.GBRetailLayout =", "layout helper is scoped");

    let script = read("botui/ui/suite/retail/retail.js");
    for key in ["products-in-stock", "products-low-stock", "products-out-of-stock",
                "retail-stock-reading-missing", "retail-stock-unlimited"] {
        require(&script, &format!("label('{key}'"), "localized stock state");
    }
    require(
        &script,
        "window.GBRetailLayout.revealTab(btn)",
        "tab switch reveals the selected tab",
    );
    require(
        &script,
        "window.GBRetailLayout.beforeModal()",
        "modal open captures context",
    );
    require(
        &script,
        "window.GBRetailLayout.afterModal()",
        "modal close restores context",
    );
}

#[test]
fn epic_hr_and_retail_strings_exist_in_all_ten_locales() {
    for locale in LOCALES {
        let hr = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in HR_KEYS {
            require(
                &hr,
                &format!("{key} ="),
                "HR locale key",
            );
        }
        let apps = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in RETAIL_KEYS {
            require(
                &apps,
                &format!("{key} ="),
                "Retail locale key",
            );
        }
    }
}

#[test]
fn compact_stock_and_replenishment_keep_branch_identity_when_panned() {
    let css = read("botui/ui/suite/retail/retail.css");
    require(&css, "container: retail-scroll / inline-size", "measure the scroll region");
    require(&css, "@container retail-scroll (max-width: 860px)", "narrow table region");
    require(&css, ":first-child:not([colspan])", "exclude full-width status rows");
    require(&css, "position: sticky", "pin the row identity");
    require(&css, "inset-inline-start: 0", "follow the reading direction");
    for (file, branch) in [
        ("retail.js", "escapeHtml(s.branch_name||stockBranch(s))"),
        ("retail-replenishment.js", "esc(plan.branchName)"),
    ] {
        let source = read(&format!("botui/ui/suite/retail/{file}"));
        require(&source, r#"class="retail-row-branch" aria-hidden="true""#, "visual duplicate");
        require(&source, branch, "escape the branch label");
    }
}
