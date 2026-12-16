//! Rust port of `issue_3803_sheet_sidebar_inspector_offline.js`.
//!
//! #3803 — sidebar tools open in their own inspector beside the grid; deferred
//! replies are versioned so stale successes, failures, close, dismissal and
//! workbook switches cannot overwrite the latest choice or clear the grid.

use super::common::{read_repo, Checks, LOCALES};
use super::sheet_sidebar_model::SidebarEnv;
use regex::Regex;

const SHEET_HTML_REL: &str = "botui/ui/suite/sheet/sheet.html";
const LOADER_REL: &str = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const SIDEBAR_REL: &str = "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js";
const CSS_REL: &str = "botui/ui/suite/sheet/css/19_panel_inspector.css";

fn check_grid(checks: &mut Checks, env: &SidebarEnv, window: usize, expected: &str) {
    checks.check(
        env.grid_html(window) == expected && env.grid_html(window).contains("A1"),
        "the live grid node was replaced",
    );
}

fn check_open(checks: &mut Checks, env: &SidebarEnv, window: usize, label: &str) {
    checks.check(env.drawer_open(window), "the inspector stayed hidden");
    checks.check(
        env.drawer_aria_hidden(window) == "false",
        "the inspector is not exposed",
    );
    if !label.is_empty() {
        checks.check(
            env.title(window) == label,
            format!("wrong selected tool in the inspector title: {} (want {label})", env.title(window)),
        );
    }
}

fn check_closed(checks: &mut Checks, env: &SidebarEnv, window: usize) {
    checks.check(!env.drawer_open(window), "the dismissed inspector is still open");
    checks.check(
        env.drawer_aria_hidden(window) == "true",
        "the dismissed inspector is still exposed",
    );
    checks.check(
        env.body_text(window).trim().is_empty() && env.body_html(window).trim().is_empty(),
        "a late response reopened the dismissed inspector",
    );
}

pub fn check() -> Result<(), String> {
    let html = read_repo(SHEET_HTML_REL)?;
    let loader = read_repo(LOADER_REL)?;
    let sidebar = read_repo(SIDEBAR_REL)?;
    let css = read_repo(CSS_REL)?;
    let mut checks = Checks::new();

    let content_at = html.find("id=\"sheet-content\"");
    let drawer_at = html.find("id=\"sheet-panel-drawer\"");
    checks.check(
        matches!((content_at, drawer_at), (Some(content), Some(drawer)) if drawer > content),
        "the drawer must be a sibling after #sheet-content",
    );
    checks.matches(
        &html,
        r#"(?s)id="sheet-panel-drawer".*?data-sheet-panel-close="1""#,
        "the drawer has no close control",
    );
    checks.contains(&html, "/suite/sheet/css/19_panel_inspector.css", "the inspector stylesheet is not linked");
    checks.contains(&html, "01_sidebar_panel.js", "the inspector loader is not loaded");
    checks.matches(&sidebar, r"SheetPanelDrawer\.open", "openSheetPanel no longer delegates to the inspector");
    checks.contains(&loader, "panel.mount(body, html)", "the inspector loader must mount fragments through SheetAdvancedPanel");

    let back_re = Regex::new(r"(?m)^sheet-panel-back\s*=\s*\S")
        .map_err(|error| format!("locale regex: {error}"))?;
    for lang in LOCALES {
        let text = read_repo(&format!("botlib/locales/{lang}/ui-apps-runtime.ftl"))?;
        checks.check(back_re.is_match(&text), format!("{lang} is missing sheet-panel-back"));
    }

    checks.matches(
        &css,
        r"(?s)\.sheet-main\s*>\s*\.sheet-inspector.*?flex:\s*0 0",
        "the wide inspector does not dock beside the grid",
    );
    checks.matches(
        &css,
        r"\.sheet-inspector\[hidden\]\s*\{\s*display:\s*none",
        "the closed inspector is not removed from layout",
    );
    checks.matches(
        &css,
        r"(?s)@media\s*\(max-width:\s*760px\).*?\.sheet-main\s*>\s*\.sheet-inspector.*?position:\s*absolute",
        "phones do not get a dismissible inspector sheet",
    );
    checks.matches(&css, r"max-block-size:\s*70dvh", "the phone inspector has no height cap");
    checks.check(
        Regex::new(r"min-block-size:\s*44px")
            .map(|re| re.is_match(&css))
            .unwrap_or(false)
            && Regex::new(r"min-inline-size:\s*44px")
                .map(|re| re.is_match(&css))
                .unwrap_or(false),
        "the inspector actions are not 44px targets",
    );

    let mut env = SidebarEnv::new();
    let first_grid = env.grid_html(0).to_string();
    let second_grid = env.grid_html(1).to_string();

    env.open_panel(0, "named-ranges");
    check_grid(&mut checks, &env, 0, &first_grid);
    check_open(&mut checks, &env, 0, "Named Ranges");
    checks.check(env.aria_busy(0) == Some("true"), "loading state is not announced as busy");
    checks.check(env.body_text(0).contains("Loading"), "loading text is missing");
    checks.check(env.fragments("named-ranges") == 1, "the drawer did not request the tool once");
    checks.check(env.last_method("named-ranges") == Some("POST"), "the fragment request is not a POST");
    env.reply("named-ranges", "<div class=\"ss-panel\" id=\"named-ranges-panel\">Ranges</div>", true, 200);
    check_grid(&mut checks, &env, 0, &first_grid);
    check_open(&mut checks, &env, 0, "Named Ranges");
    checks.check(env.body_text(0).contains("Ranges"), "the fragment did not mount in the drawer");
    checks.check(env.aria_busy(0).is_none(), "loading state was not cleared");

    env.open_panel(0, "named-ranges");
    env.open_panel(0, "charts");
    check_grid(&mut checks, &env, 0, &first_grid);
    check_open(&mut checks, &env, 0, "Charts");
    checks.check(env.fragments("charts") == 1, "Charts was not requested");
    env.reply("charts", "<div class=\"ss-panel\" id=\"charts-panel\">Charts newest</div>", true, 200);
    checks.check(env.body_text(0).contains("Charts newest"), "the newest panel did not mount");
    env.reply("named-ranges", "<div class=\"ss-panel\" id=\"named-ranges-panel\">Ranges stale</div>", true, 200);
    checks.check(env.body_text(0).contains("Charts newest"), "a stale earlier success overwrote the latest panel");
    checks.check(!env.body_text(0).contains("Ranges stale"), "the stale fragment leaked into the inspector");
    check_open(&mut checks, &env, 0, "Charts");
    check_grid(&mut checks, &env, 0, &first_grid);

    env.open_panel(0, "named-ranges");
    env.open_panel(0, "charts");
    env.fail("charts", 503);
    check_open(&mut checks, &env, 0, "Charts");
    checks.check(env.body_text(0).contains("Error loading panel"), "the latest failure is not explained");
    checks.check(env.body_text(0).contains("HTTP 503"), "the failure reason is missing");
    checks.check(env.retry(0) == Some("charts"), "Retry targets the wrong tool");
    env.reply("named-ranges", "<div class=\"ss-panel\" id=\"named-ranges-panel\">Ranges stale</div>", true, 200);
    checks.check(!env.body_text(0).contains("Ranges stale"), "an older success replaced the latest failure");
    let before = env.fragments("charts");
    env.click_retry(0);
    checks.check(env.fragments("charts") == before + 1, "Retry did not send one new request");
    env.reply("charts", "<div class=\"ss-panel\" id=\"charts-panel\">Charts retried</div>", true, 200);
    checks.check(env.body_text(0).contains("Charts retried"), "Retry did not mount the panel");
    check_grid(&mut checks, &env, 0, &first_grid);

    env.open_panel(0, "validations");
    check_grid(&mut checks, &env, 0, &first_grid);
    env.close(0);
    check_closed(&mut checks, &env, 0);
    check_grid(&mut checks, &env, 0, &first_grid);
    env.reply("validations", "<div class=\"ss-panel\" id=\"validations-panel\">Too late</div>", true, 200);
    check_closed(&mut checks, &env, 0);
    check_grid(&mut checks, &env, 0, &first_grid);

    env.open_panel(0, "protection");
    env.close(0);
    env.reject("protection", "offline");
    check_closed(&mut checks, &env, 0);
    check_grid(&mut checks, &env, 0, &first_grid);

    env.open_panel(0, "array-formulas");
    env.set_workbook(0, "book-2");
    env.invalidate_for_target("book-2");
    check_closed(&mut checks, &env, 0);
    env.reply("array-formulas", "<div class=\"ss-panel\" id=\"array-formulas-panel\">Old book</div>", true, 200);
    check_closed(&mut checks, &env, 0);
    checks.check(!env.body_text(0).contains("Old book"), "the old workbook's panel mounted after the switch");
    check_grid(&mut checks, &env, 0, &first_grid);

    env.set_workbook(0, "book-1");
    env.open_panel(0, "external-links");
    env.open_panel(1, "charts");
    check_open(&mut checks, &env, 0, "External Links");
    check_open(&mut checks, &env, 1, "Charts");
    check_grid(&mut checks, &env, 0, &first_grid);
    check_grid(&mut checks, &env, 1, &second_grid);
    env.reply("charts", "<div class=\"ss-panel\" id=\"charts-panel\">Second window charts</div>", true, 200);
    checks.check(env.body_text(1).contains("Second window charts"), "the second window did not mount its panel");
    checks.check(env.body_text(0).contains("Loading"), "the first window was changed by the second window's reply");
    env.reply("external-links", "<div class=\"ss-panel\" id=\"external-links-panel\">First window links</div>", true, 200);
    checks.check(env.body_text(0).contains("First window links"), "the first window did not mount its own panel");
    checks.check(env.body_text(1).contains("Second window charts"), "the second window was overwritten");
    check_grid(&mut checks, &env, 0, &first_grid);
    check_grid(&mut checks, &env, 1, &second_grid);

    env.set_empty_workbook(0);
    let before = env.calls_len();
    env.open_panel(0, "conditional-formats");
    checks.check(env.calls_len() == before, "an empty workbook still requested a fragment");
    check_grid(&mut checks, &env, 0, &first_grid);
    check_open(&mut checks, &env, 0, "Conditional Formatting");
    checks.check(env.body_text(0).contains("Load a spreadsheet first"), "the empty state is missing its explanation");
    checks.check(env.close_button(0), "the empty state has no way back to the grid");
    env.click_back(0);
    check_closed(&mut checks, &env, 0);
    check_grid(&mut checks, &env, 0, &first_grid);

    env.set_workbook(0, "book-1");
    env.open_panel(0, "named-ranges");
    env.reply("named-ranges", "<div class=\"ss-panel\" id=\"named-ranges-panel\">Ranges</div>", true, 200);
    check_open(&mut checks, &env, 0, "Named Ranges");
    env.press_escape(0);
    check_closed(&mut checks, &env, 0);
    check_grid(&mut checks, &env, 0, &first_grid);

    checks.finish("issue_3803_sheet_sidebar_inspector")
}
