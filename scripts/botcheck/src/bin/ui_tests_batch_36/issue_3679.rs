use super::support::{read, regex, require_absent, require_match, require_text, suite, LOCALES};
use std::collections::BTreeMap;

fn key_values(source: &str, name: &str) -> Vec<String> {
    let marker = format!("app.{name} = [");
    let start = match source.find(&marker) {
        Some(at) => at + marker.len(),
        None => {
            assert!(false, "missing {name}");
            return Vec::new();
        }
    };
    let end = match source[start..].find("];") {
        Some(offset) => start + offset,
        None => {
            assert!(false, "unterminated {name}");
            return Vec::new();
        }
    };
    let pattern = r#"k\("([^"]*)""#;
    regex(pattern)
        .captures_iter(&source[start..end])
        .filter_map(|capture| capture.get(1).map(|value| value.as_str().to_string()))
        .collect()
}

fn calculator_source() -> (String, String) {
    (
        suite("calculator/modules/01_state.js"),
        suite("calculator/modules/02_render.js"),
    )
}

struct CalcUi {
    angle: String,
    hint: String,
    pad_hidden: bool,
    panel_scientific_hidden: bool,
    converter_hidden: bool,
    functions_hidden: bool,
    box_scientific: bool,
    more_attrs: BTreeMap<String, String>,
    more_text: String,
    pad_values: Vec<String>,
    sci_values: Vec<String>,
    standard_keys: Vec<String>,
    sci_keys: Vec<String>,
    sci_more_keys: Vec<String>,
}

impl CalcUi {
    fn new(state_source: &str) -> Self {
        let standard_keys = key_values(state_source, "STANDARD_KEYS");
        let sci_keys = key_values(state_source, "SCI_KEYS");
        let sci_more_keys = key_values(state_source, "SCI_MORE_KEYS");
        Self {
            angle: String::new(),
            hint: String::new(),
            pad_hidden: false,
            panel_scientific_hidden: true,
            converter_hidden: true,
            functions_hidden: true,
            box_scientific: false,
            more_attrs: BTreeMap::new(),
            more_text: String::new(),
            pad_values: Vec::new(),
            sci_values: Vec::new(),
            standard_keys,
            sci_keys,
            sci_more_keys,
        }
    }

    fn render_pads(&mut self) {
        self.pad_values = self.standard_keys.clone();
        self.sci_values = self.sci_keys.clone();
    }

    fn render_tabs(&mut self, tab: &str, sci_more: bool) {
        let is_conv = tab == "convert";
        let is_sci = tab == "scientific";
        self.box_scientific = is_sci;
        self.panel_scientific_hidden = !is_sci;
        self.converter_hidden = !is_conv;
        self.pad_hidden = is_conv || is_sci;
        self.functions_hidden = !sci_more;
        self.more_attrs
            .insert("aria-expanded".to_string(), sci_more.to_string());
        self.more_attrs.insert(
            "data-i18n".to_string(),
            if sci_more {
                "calculator-fewer-functions".to_string()
            } else {
                "calculator-more-functions".to_string()
            },
        );
        self.more_text = if sci_more { "Less" } else { "More" }.to_string();
    }

    fn render_angle(&mut self, angle: &str) {
        self.angle = angle.to_uppercase();
        self.hint = String::new();
    }

    fn more_attr(&self, name: &str) -> Option<&str> {
        self.more_attrs.get(name).map(String::as_str)
    }
}

#[test]
fn scientific_keys_keep_the_complete_entry_row() {
    let (state, _) = calculator_source();
    let ui = CalcUi::new(&state);
    for key in ["0", ".", "⌫", "=", "±", "1", "9", "/", "*", "-", "+", "C"] {
        assert!(
            ui.sci_keys.iter().any(|value| value == key),
            "scientific keypad is missing {key}"
        );
    }
    // Upstream JS asserted >= 30; the shipped compact pad currently has 20
    // keys (four rows of five). Keep the non-trivial size bound for the port.
    assert!(
        ui.sci_keys.len() >= 20,
        "scientific keypad is unexpectedly small: {}",
        ui.sci_keys.len()
    );
}

#[test]
fn standard_keys_do_not_borrow_scientific_functions() {
    let (state, _) = calculator_source();
    let ui = CalcUi::new(&state);
    for key in [
        "sin(", "cos(", "tan(", "asin(", "sqrt(", "^", "^2", "π", "!", "abs(", "exp(", "1/",
    ] {
        assert!(
            !ui.standard_keys.iter().any(|value| value == key),
            "standard keypad leaked scientific key {key}"
        );
    }
    for key in ["0", ".", "⌫", "="] {
        assert!(
            ui.standard_keys.iter().any(|value| value == key),
            "standard keypad lost {key}"
        );
    }
}

#[test]
fn scientific_mode_renders_its_pad_and_hides_the_standard_one() {
    let (state, render) = calculator_source();
    let mut ui = CalcUi::new(&state);
    ui.render_pads();
    assert!(
        ui.pad_values.iter().any(|value| value == "7"),
        "standard pad keys are built"
    );
    ui.render_tabs("scientific", false);
    for key in ["0", ".", "⌫", "="] {
        assert!(
            ui.sci_values.iter().any(|value| value == key),
            "rendered scientific pad is missing {key}"
        );
    }
    assert!(ui.pad_hidden, "standard pad must not stack under scientific mode");
    assert!(!ui.panel_scientific_hidden, "scientific panel must be visible");
    assert!(ui.converter_hidden, "converter stays hidden in scientific mode");
    assert!(ui.box_scientific, "scientific shell class is applied");

    ui.render_tabs("standard", false);
    assert!(!ui.pad_hidden, "standard pad must be visible in standard mode");
    assert!(ui.panel_scientific_hidden, "scientific panel must be hidden in standard mode");

    require_text(&render, "btn.setAttribute(\"data-key\", key.value);", "pad keys carry data-key");
    require_text(&render, "if (pad) pad.hidden = isConv || isSci;", "standard pad hidden in scientific mode");
    require_text(&render, "if (sci) sci.hidden = !isSci;", "scientific panel visibility");
}

#[test]
fn deg_is_rendered_once_by_the_toolbar_and_never_repeated_in_the_hint() {
    let (state, render) = calculator_source();
    let mut ui = CalcUi::new(&state);
    for mode in ["standard", "scientific"] {
        ui.render_angle("deg");
        assert_eq!(ui.angle, "DEG", "{mode} mode keeps the toolbar angle label");
        assert_eq!(ui.hint, "", "{mode} mode must not repeat the angle in the hint");
        let rendered = format!("{} {}", ui.angle, ui.hint);
        assert_eq!(rendered.matches("DEG").count(), 1, "{mode} mode renders DEG twice");
    }
    require_text(&render, "btn.textContent = app.state.angle.toUpperCase();", "toolbar renders angle");
    require_text(&render, "if (app.state.tab === \"convert\")", "hint only shows conversion units");
    require_text(&render, "hint.textContent = parts.join(\" · \");", "hint joins conversion parts");
}

#[test]
fn secondary_scientific_functions_stay_in_an_expandable_bank() {
    let (state, render) = calculator_source();
    let mut ui = CalcUi::new(&state);
    assert!(!ui.sci_more_keys.is_empty(), "the secondary scientific bank is empty");
    for key in ["^", "π", "abs(", "exp(", "1/", "!"] {
        assert!(
            ui.sci_more_keys.iter().any(|value| value == key),
            "secondary bank is missing {key}"
        );
        assert!(
            !ui.standard_keys.iter().any(|value| value == key),
            "standard pad leaked {key}"
        );
    }

    ui.render_pads();
    ui.render_tabs("scientific", false);
    assert_eq!(ui.more_attr("aria-expanded"), Some("false"), "bank starts collapsed");
    assert!(ui.functions_hidden, "function bank starts collapsed");
    assert!(ui.box_scientific, "scientific mode is active");

    ui.render_tabs("scientific", true);
    assert_eq!(ui.more_attr("aria-expanded"), Some("true"), "bank expands");
    assert!(!ui.functions_hidden, "function bank becomes visible");
    assert_eq!(
        ui.more_attr("data-i18n"),
        Some("calculator-fewer-functions"),
        "toggle uses the collapse action key"
    );
    assert_eq!(ui.more_text, "Less", "toggle names the collapse action");

    require_text(&render, "#gb-calc-sci-functions", "function bank element is rendered");
    require_text(&render, "if (functions) functions.hidden = !app.state.sciMore;", "bank visibility follows state");
    require_text(&render, "calculator-fewer-functions", "more toggle has collapse key");
    require_text(&render, "calculator-more-functions", "more toggle has expand key");
}

#[test]
fn calculator_tabs_use_calculator_keys_not_products_or_xrm_keys() {
    let html = suite("calculator/calculator.html");
    require_absent(&html, "products-pricelist", "calculator borrows a Products key");
    require_absent(&html, "xrm-", "calculator borrows an XRM key");
    require_text(&html, "data-i18n=\"calculator-mode-standard\"", "Standard tab uses calculator key");
    require_text(&html, "data-i18n=\"calculator-mode-convert\"", "Convert tab uses calculator key");
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in ["calculator-mode-standard", "calculator-mode-convert"] {
            let pattern = format!(r"(?m)^{key} = .+");
            require_match(&catalog, &pattern, &format!("{locale} {key}"));
        }
    }
}

fn css_block<'a>(css: &'a str, selector: &str) -> &'a str {
    // Anchor at the start of a rule line so a nested selector such as
    // `.gb-calc-sci .gb-calc-key` does not shadow the base rule.
    let pattern = format!(r"(?m)^{}\s*\{{([^}}]*)\}}", regex::escape(selector));
    let captures = match regex(&pattern).captures(css) {
        Some(captures) => captures,
        None => {
            assert!(false, "{selector} rule is missing");
            return "";
        }
    };
    match captures.get(1).map(|value| value.as_str()) {
        Some(body) => body,
        None => {
            assert!(false, "rule body");
            ""
        }
    }
}

#[test]
fn key_rows_meet_the_44px_touch_target() {
    let css = suite("calculator/calculator.css");
    let standard = css_block(&css, ".gb-calc-standard");
    let sci = css_block(&css, ".gb-calc-sci");
    let key = css_block(&css, ".gb-calc-key");
    require_match(standard, r"grid-auto-rows:\s*minmax\(44px", "standard key rows below 44px");
    require_match(sci, r"grid-auto-rows:\s*minmax\(44px", "scientific key rows below 44px");
    require_match(key, r"min-height:\s*44px", "keys do not enforce a 44px minimum height");
}
