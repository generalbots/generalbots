use super::docs_eq_model::{
    describe, esc, is_balanced, latex_to_mathml, limits, math_wrap, palette, templates,
};
use super::support::{read, require_text};
use regex::Regex;
use std::time::Instant;

const SOURCE: &str = "botui/ui/suite/docs/modules/38_equations_latex.js";

fn count(haystack: &str, needle: &str) -> usize {
    haystack.match_indices(needle).count()
}

fn source_line(src: &str, needle: &str) -> (usize, String) {
    for (index, line) in src.lines().enumerate() {
        if line.contains(needle) {
            return (index + 1, line.to_string());
        }
    }
    (0, String::new())
}

fn render(latex: &str) -> String {
    latex_to_mathml(Some(latex), false, None)
}

fn without_display(value: &str) -> String {
    match Regex::new(r#"display="(inline|block)""#) {
        Ok(re) => re.replace(value, "").to_string(),
        Err(_) => value.to_string(),
    }
}

#[test]
fn source_exports_pure_api_and_limits() {
    let source = read(SOURCE);
    for export in [
        "NS.esc = esc;",
        "NS.mathWrap = mathWrap;",
        "NS.latexToMathml = latexToMathml;",
        "NS.isBalanced = isBalanced;",
        "NS.describe = describe;",
        "NS.LIMITS = LIMITS;",
        "NS.PALETTE = PALETTE;",
        "NS.TEMPLATES = TEMPLATES;",
    ] {
        require_text(&source, export, &format!("export {export}"));
    }
    assert!(!palette().is_empty());
    assert!(!templates().is_empty());
    let caps = limits();
    assert_eq!(caps.input, 2000);
    assert_eq!(caps.depth, 12);
    assert_eq!(caps.nodes, 400);
}

#[test]
fn escaping_handles_html_characters_and_nullish() {
    assert_eq!(esc(Some("&<>\"'")), "&amp;&lt;&gt;&quot;&#39;");
    assert_eq!(esc(None), "");
    assert_eq!(esc(Some("")), "");
}

#[test]
fn latex_structures_render_to_mathml_nodes() {
    let square = render("x^2");
    assert!(square.contains("<msup>"));
    assert!(square.contains("<mi>x</mi>") && square.contains("<mn>2</mn>"));

    let frac = render("\\frac{a}{b}");
    assert!(frac.contains("<mfrac>"));
    assert_eq!(count(&frac, "<mrow>"), 3);

    let root = render("\\sqrt{x}");
    assert!(root.contains("<msqrt>"));
    assert!(root.contains("<mi>x</mi>"));

    let tex = "\\begin{matrix}a & b \\\\ c & d\\end{matrix}";
    let matrix = render(tex);
    assert_eq!(count(&matrix, "<mtable>"), 1);
    assert_eq!(count(&matrix, "<mtr>"), 2);
    assert_eq!(count(&matrix, "<mtd>"), 4);
    assert!(matrix.contains("<mi>a</mi>") && matrix.contains("<mi>d</mi>"));

    let last_cell = match matrix.rfind("<mtd>") {
        Some(index) => &matrix[index..],
        None => "",
    };
    assert!(
        !last_cell.contains("<mi>end</mi>") && !last_cell.contains("matrix"),
        "end marker must not leak into last cell"
    );

    let cases = render("\\begin{cases}x & x\\ge 0 \\\\ -x & x<0\\end{cases}");
    assert_eq!(count(&cases, "fence=\"true\""), 2);
    assert!(cases.contains("<mtable>") && cases.contains("<mo>&lt;</mo>"));

    let sum = render("\\sum_{i=1}^{n} i^2");
    assert!(sum.contains("<munderover>"));
    assert!(sum.contains("<mo largeop=\"true\">∑</mo>"));
    assert!(sum.contains("<msup>"));

    let symbols = render("\\times \\alpha");
    assert!(symbols.contains("<mo>×</mo>"));
    assert!(symbols.contains("<mi>α</mi>"));

    let braces = render("\\left\\{x\\right\\}");
    assert_eq!(count(&braces, "<mo stretchy=\"true\">{</mo>"), 1);
    assert_eq!(count(&braces, "<mo stretchy=\"true\">}</mo>"), 1);
    assert!(!braces.contains("\\"));
    let dots = render("\\left.x\\right.");
    assert!(!dots.contains("<mo stretchy=\"true\">.</mo>"));
    let parens = render("\\left(x\\right)");
    assert!(parens.contains("<mo stretchy=\"true\">(</mo>"));
    assert!(parens.contains("<mo stretchy=\"true\">)</mo>"));

    let text = render("\\text{a<b}");
    assert!(text.contains("<mtext>a&lt;b</mtext>"));
    assert!(!text.contains("<mi>"));

    let unknown = render("\\foobar");
    assert!(unknown.contains("<mi>foobar</mi>"));
}

#[test]
fn balance_checks_braces_and_environment_names() {
    assert!(is_balanced(Some("{a}{b}")));
    assert!(is_balanced(Some("\\begin{matrix}x\\end{matrix}")));
    assert!(!is_balanced(Some("{a")));
    assert!(!is_balanced(Some("a}")));
    assert!(!is_balanced(Some("\\begin{matrix}x")));
    assert!(is_balanced(Some("\\{")));
    assert!(!is_balanced(Some("{x\\}")));
    assert!(is_balanced(Some("\\left\\{x\\right\\}")));
    assert!(!is_balanced(Some("\\begin{matrix}x\\end{cases}")));
    assert!(is_balanced(Some(
        "\\begin{matrix}\\begin{cases}x\\end{cases}\\end{matrix}"
    )));
}

#[test]
fn describe_and_wrapper_are_deterministic_and_mode_specific() {
    let a = describe(Some("x^2"));
    let b = describe(Some("x^2"));
    assert!(!a.is_empty());
    assert_eq!(a, b);
    assert!(a.contains("x^2"));
    assert_ne!(describe(Some("y^3")), a);

    let inline = math_wrap("X", false, None);
    let block = math_wrap("X", true, None);
    let labelled = math_wrap("X", false, Some("a\"b"));
    assert!(inline.contains("display=\"inline\""));
    assert!(block.contains("display=\"block\""));
    assert!(labelled.contains("aria-label=\"a&quot;b\""));

    let inline_mathml = latex_to_mathml(Some("x"), false, None);
    let block_mathml = latex_to_mathml(Some("x"), true, None);
    assert!(inline_mathml.contains("display=\"inline\""));
    assert!(block_mathml.contains("display=\"block\""));
    assert_eq!(without_display(&inline_mathml), without_display(&block_mathml));
}

#[test]
fn budgets_bound_deep_and_oversized_inputs() {
    let deep = format!("{}x{}", "{".repeat(5000), "}".repeat(5000));
    let start = Instant::now();
    let deep_out = latex_to_mathml(Some(&deep), false, None);
    let elapsed = start.elapsed();
    assert!(deep_out.starts_with("<math"));
    assert!(deep_out.len() < 1000);
    assert!(elapsed.as_millis() < 5000);

    let huge = format!("{}SENTINEL", "x".repeat(5000));
    let huge_out = latex_to_mathml(Some(&huge), false, None);
    assert!(!huge_out.contains("SENTINEL"));
    assert!(count(&huge_out, "<mi>") <= 400);
}

#[test]
fn static_helpers_stay_private_and_caps_gate_recursion() {
    let src = read(SOURCE);
    for needle in [
        "function budget(state)",
        "function parseCommand(tex, i, depth, state)",
        "function parseMatrix(tex, start, env, depth, state)",
    ] {
        require_text(&src, needle, &format!("source defines {needle}"));
    }
    for needle in ["NS.parseCommand", "NS.parseMatrix", "NS.budget"] {
        assert!(!src.contains(needle), "{needle} must stay private to the IIFE");
    }
    for needle in [
        "state.count <= LIMITS.nodes",
        "depth > LIMITS.depth",
        ".slice(0, LIMITS.input)",
        "if (!budget(state)",
    ] {
        require_text(&src, needle, &format!("budget gate {needle}"));
    }
    require_text(&src, "out += \"<mtable>\"", "parseMatrix emits mtable");
    require_text(&src, "body.split", "matrix splits rows");
    require_text(&src, ".slice(0, 20)", "rows capped at 20");
    require_text(&src, ".split(\"&\").slice(0, 10)", "cells capped at 10");
    let (line_no, line_text) = source_line(&src, "j + 5");
    assert!(line_no > 0 && line_text.contains("end{"));
}
