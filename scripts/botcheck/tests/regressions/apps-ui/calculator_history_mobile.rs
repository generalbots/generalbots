//! Offline Botcheck contracts for #4451: Calculator History opens in Standard,
//! Convert and Scientific on narrow layouts without a viewport-only hide.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4451_calculator_history_mobile`.

use std::fs;
use std::path::Path;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn require(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn require_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let first = source
        .find(start)
        .unwrap_or_else(|| panic!("{label}: missing start `{start}`"));
    let tail = &source[first + start.len()..];
    let last = tail
        .find(end)
        .unwrap_or_else(|| panic!("{label}: missing end `{end}`"));
    &tail[..last]
}

fn css_block<'a>(source: &'a str, selector: &str) -> &'a str {
    let marker = format!("{selector} {{");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("missing CSS rule `{selector}`"))
        + marker.len();
    let end = source[start..]
        .find('}')
        .unwrap_or_else(|| panic!("unterminated CSS rule `{selector}`"))
        + start;
    &source[start..end]
}

fn container_query<'a>(source: &'a str) -> &'a str {
    let marker = "@container gb-calc (max-width: 720px) {";
    let start = source
        .find(marker)
        .expect("missing 720px calculator container query")
        + marker.len();
    let mut depth = 1usize;
    for (index, byte) in source[start..].bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[start..start + index];
                }
            }
            _ => {}
        }
    }
    panic!("unterminated 720px calculator container query");
}

#[test]
fn history_uses_one_visibility_contract_in_every_mode() {
    let base_css = read("botui/ui/suite/calculator/calculator.css");
    let history_css = read("botui/ui/suite/calculator/calculator-history.css");
    let markup = read("botui/ui/suite/calculator/calculator.html");

    require(
        &markup,
        "/suite/calculator/calculator-history.css?v=3",
        "history stylesheet is loaded",
    );
    let base_at = markup
        .find("/suite/calculator/calculator.css?v=6")
        .expect("calculator stylesheet missing");
    let history_at = markup
        .find("/suite/calculator/calculator-history.css?v=3")
        .expect("history stylesheet missing");
    assert!(base_at < history_at, "history stylesheet loads after base styles");

    require(
        &base_css,
        ".gb-calc [hidden] {\n  display: none !important;\n}",
        "hidden attribute owns pane visibility",
    );
    require(&base_css, "container-type: inline-size;", "calculator size container");
    require(&base_css, "container-name: gb-calc;", "named calculator container");
    require(&base_css, ".gb-calc-shell {", "calculator layout shell");
    require(
        css_block(&history_css, ".gb-calc-history"),
        "display: flex;",
        "pane display is not mode-dependent",
    );
    require(&history_css, "flex-direction: column;", "vertical pane");
    require_absent(&history_css, ":not([hidden])", "no mode-specific hidden override");
    require_absent(&history_css, "display: none", "history CSS never hides the open pane");

    let scientific_pane = css_block(&history_css, ".gb-calc.is-scientific .gb-calc-history");
    require_absent(scientific_pane, "display", "scientific adjusts layout only");
    require(
        scientific_pane,
        "max-height: min(50%, 220px);",
        "scientific desktop stacked pane height",
    );

    let responsive = container_query(&history_css);
    require(&responsive, ".gb-calc .gb-calc-history,", "shared narrow history selector");
    require(
        &responsive,
        ".gb-calc.is-scientific .gb-calc-history {",
        "scientific uses the same narrow sheet",
    );
    require_absent(&base_css, "@media (max-width: 720px)", "no viewport hide");
    require_absent(&history_css, "@media (max-width: 720px)", "no viewport hide");
}

#[test]
fn narrow_history_pane_fits_width_height_and_long_labels() {
    let base_css = read("botui/ui/suite/calculator/calculator.css");
    let history_css = read("botui/ui/suite/calculator/calculator-history.css");
    let responsive = container_query(&history_css);

    for needle in [
        "width: auto;",
        "max-width: 100%;",
        "max-height: min(50%, 20rem);",
        "border-top: 1px solid var(--id-line);",
        "background: var(--id-surface-solid);",
        "box-shadow: var(--id-shadow-float);",
    ] {
        require(&responsive, needle, "narrow history sheet geometry");
    }
    require_absent(&responsive, "position: absolute;", "history never covers the keypad");
    require(&responsive, "flex-direction: column;", "narrow pane and keypad stack in flow");
    require(&responsive, "overflow-y: auto;", "short windows scroll the calculator controls");
    let controls = css_block(&history_css, ".gb-calc-main > :is(.gb-calc-standard, .gb-calc-converter)");
    require(controls, "flex: 1 0 auto;", "compact controls keep intrinsic height");
    require(controls, "min-height: min-content;", "all keypad rows contribute to scrolling");
    require(css_block(&history_css, ".gb-calc-main"), "overflow-y: auto;", "short wide panes scroll too");
    require(css_block(&history_css, ".gb-calc-main > .gb-calc-standard"), "overflow: visible;", "no nested keypad scroll");
    let markup = read("botui/ui/suite/calculator/calculator.html");
    for panel in ["gb-calc-pad", "gb-panel-scientific", "gb-calc-converter"] {
        require(&markup, &format!("aria-controls=\"{panel}\""), "tab references an existing panel");
        require(&markup, &format!("id=\"{panel}\""), "calculator panel ID");
    }
    require(
        css_block(&history_css, ".gb-calc-history-list"),
        "overflow-y: auto;",
        "history entries scroll inside the pane",
    );
    require(
        css_block(&history_css, ".gb-calc-history-list"),
        "overscroll-behavior: contain;",
        "history scroll stays inside the pane",
    );
    require(
        css_block(&history_css, ".gb-calc-history-item"),
        "overflow-wrap: anywhere;",
        "long localized history rows wrap",
    );
    require(
        css_block(&history_css, ".gb-calc-history-head"),
        "flex-wrap: wrap;",
        "long localized history headings wrap",
    );

    require(
        css_block(&base_css, ".gb-calc-tabs,\n.gb-calc-tools"),
        "flex-wrap: wrap;",
        "localized toolbar controls wrap in every mode",
    );
    require(
        css_block(&base_css, ".gb-calc-expr"),
        "box-sizing: border-box;",
        "expression input stays inside its frame",
    );
    require(
        css_block(&base_css, ".gb-calc-input,\n.gb-calc-select"),
        "box-sizing: border-box;",
        "converter inputs stay inside their frame",
    );
    require(
        css_block(&base_css, ".gb-calc-pad"),
        "overflow-y: auto;",
        "keypad stays reachable on short heights",
    );
    require(&base_css, "min-width: 44px;", "coarse pointer tab/tool target");
    require(&base_css, "min-height: 44px;", "coarse pointer tab/tool height");

    let coarse_history = history_css
        .split("@media (any-pointer: coarse)")
        .nth(1)
        .unwrap_or("");
    require(&coarse_history, "min-height: 44px;", "history touch target");
    require(
        &history_css,
        "box-shadow: var(--id-focus);",
        "history focus ring token",
    );
}

#[test]
fn trigger_reflects_expanded_state_and_dismissal_keeps_focus_visible() {
    let markup = read("botui/ui/suite/calculator/calculator.html");
    let render = read("botui/ui/suite/calculator/modules/02_render.js");
    let events = read("botui/ui/suite/calculator/modules/03_events.js");

    let trigger = markup
        .lines()
        .find(|line| line.contains("id=\"gb-calc-history-btn\""))
        .expect("history trigger missing");
    require(trigger, "aria-controls=\"gb-calc-history\"", "trigger controls pane");
    require(trigger, "aria-expanded=\"false\"", "trigger starts collapsed");
    require(trigger, "data-i18n=\"attendant-history\"", "localized trigger name");
    require(
        &markup,
        "data-i18n-aria-label=\"attendant-history\"",
        "localized pane name",
    );
    require(&markup, "class=\"gb-calc-shell\"", "shell wraps pane and keypad");

    require(
        &render,
        "if (panel) panel.hidden = !app.state.historyOpen;",
        "pane follows closed state in every mode",
    );
    require(
        &render,
        "toggle.setAttribute(\"aria-expanded\", app.state.historyOpen ? \"true\" : \"false\");",
        "trigger announces expanded state",
    );
    require(
        &render,
        "var focusInside = panel && active && typeof panel.contains === \"function\" && panel.contains(active);",
        "render detects focus inside the pane",
    );
    require(
        &render,
        "if (focusInside && !app.state.historyOpen && toggle && typeof toggle.focus === \"function\") {",
        "closing returns focus to the visible trigger",
    );

    require(&events, "function closeHistory() {", "one dismissal path");
    require(
        &events,
        "if (e.key === \"Escape\" && app.state.historyOpen) {",
        "Escape dismisses the open pane",
    );
    require(
        &events,
        "if (panel && e.target && typeof panel.contains === \"function\" && panel.contains(e.target)) {",
        "Escape only dismisses from inside the pane",
    );
    require(&events, "closeHistory();", "Escape uses dismissal path");
    require(
        &events,
        "if (toggle && typeof toggle.focus === \"function\") toggle.focus();",
        "dismissal focuses the visible trigger",
    );
}

#[test]
fn opening_resizing_or_dismissing_never_clears_or_reevaluates_entries() {
    let state = read("botui/ui/suite/calculator/modules/01_state.js");
    let render = read("botui/ui/suite/calculator/modules/02_render.js");
    let events = read("botui/ui/suite/calculator/modules/03_events.js");
    let init = read("botui/ui/suite/calculator/modules/99_init.js");

    let render_history = between(
        &render,
        "app.renderHistory = function () {",
        "function convertTemperature",
        "renderHistory",
    );
    for forbidden in ["GBCalcEngine", "evaluate(", "clearHistory", "pushHistory", "writeStore"] {
        require_absent(render_history, forbidden, "rendering history is read-only");
    }

    let toggle = between(
        &events,
        "var histBtn = box.querySelector(\"#gb-calc-history-btn\");",
        "var histClear = box.querySelector(\"#gb-calc-history-clear\");",
        "history trigger handler",
    );
    require(
        toggle,
        "app.state.historyOpen = !app.state.historyOpen;",
        "trigger only toggles state",
    );
    require(toggle, "app.renderHistory();", "trigger redraws pane");
    for forbidden in ["clearHistory", "pushHistory", "evaluate(", "GBCalcEngine", "writeStore"] {
        require_absent(toggle, forbidden, "opening/closing never touches entries");
    }

    let dismiss = between(
        &events,
        "function closeHistory() {",
        "function bindPadClicks(box) {",
        "closeHistory",
    );
    require(dismiss, "app.state.historyOpen = false;", "dismissal only closes");
    require(dismiss, "app.renderHistory();", "dismissal redraws without mutation");
    for forbidden in ["clearHistory", "pushHistory", "evaluate(", "GBCalcEngine"] {
        require_absent(dismiss, forbidden, "dismissal never clears or evaluates");
    }

    let modules = format!("{state}\n{render}\n{events}");
    require_absent(&modules, "ResizeObserver", "resizing leaves calculation and history modules alone");
    require_absent(&modules, "addEventListener(\"resize\"", "no double-quoted resize handler");
    require_absent(&modules, "addEventListener('resize'", "no single-quoted resize handler");
    let focus_observer = between(&init, "new ResizeObserver(function () {", "focusObserver.observe(box);", "resize focus observer");
    require(focus_observer, "box.contains(focused)", "resize adjusts focus within its own calculator");
    require(focus_observer, "focused.scrollIntoView({ block: \"nearest\", inline: \"nearest\" });", "resize reveals the focused control");
    require(focus_observer, "focusObserver.disconnect();", "resize observer detaches with the calculator");
    for forbidden in ["render", "evaluate", "clearHistory", "pushHistory", "writeStore"] {
        require_absent(focus_observer, forbidden, "resize observer only scrolls focus");
    }

    require(
        &state,
        "value: entry && typeof entry.value === \"number\" && isFinite(entry.value) ? entry.value : null,",
        "history keeps the exact stored value",
    );
    require(
        &state,
        "mode: entry && entry.mode ? String(entry.mode) : app.state.tab,",
        "history keeps the producing mode",
    );
    require(
        &events,
        "if (typeof item.value === \"number\" && isFinite(item.value)) {",
        "stored raw value wins on reuse",
    );
    require(&events, "return String(item.value);", "reuse keeps full precision");
    require(
        &events,
        "if (item.mode === \"standard\" || item.mode === \"scientific\") {",
        "edit restores stored mode",
    );
    require(
        &events,
        "if (item.angle === \"deg\" || item.angle === \"rad\") {",
        "edit restores stored angle",
    );
    require(&events, "var start = input.selectionStart;", "reuse inserts at caret");
    require(
        &events,
        "app.state.justEvaluated = false;\n    insertAtCaret(historyValue(item));",
        "reuse resets continuation without re-evaluating stored entries",
    );
}

#[test]
fn desktop_layout_and_720px_breakpoint_are_container_scoped() {
    let base_css = read("botui/ui/suite/calculator/calculator.css");
    let history_css = read("botui/ui/suite/calculator/calculator-history.css");

    require(
        css_block(&history_css, ".gb-calc-history"),
        "width: 220px;",
        "desktop keeps the side-by-side pane width",
    );
    require(&base_css, "container-type: inline-size;", "calculator width drives layout");
    require(&base_css, "container-name: gb-calc;", "named container query");
    require(
        css_block(&base_css, ".gb-calc-shell"),
        "display: flex;",
        "desktop shell layout remains flex",
    );

    let breakpoint = "@container gb-calc (max-width: 720px)";
    require(&history_css, breakpoint, "720px calculator breakpoint");
    assert_eq!(
        history_css.matches(breakpoint).count(),
        1,
        "one shared 720px breakpoint drives every mode"
    );
    require_absent(&history_css, "max-width: 721px", "breakpoint boundary stays 720px");
}

#[test]
fn history_labels_stay_localized_in_all_ten_catalogs() {
    for locale in LOCALES {
        let attendant = read(&format!("botlib/locales/{locale}/ui-attendant.ftl"));
        let apps = read(&format!("botlib/locales/{locale}/apps.ftl"));
        let common = read(&format!("botlib/locales/{locale}/common.ftl"));
        for (source, prefix) in [
            (&attendant, "attendant-history = "),
            (&apps, "calculator-history-empty = "),
            (&apps, "calculator-edit-expression = "),
            (&apps, "calculator-insert-result = "),
            (&apps, "calculator-explain = "),
            (&common, "action-clear = "),
        ] {
            assert!(
                source.lines().any(|line| line.starts_with(prefix)),
                "{locale} catalog missing `{}`",
                prefix.trim_end_matches(' ')
            );
        }
        assert!(!apps.contains("auto-"), "{locale} must not invent auto keys");
    }
}
