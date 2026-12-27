//! Clipboard HTML parsing tests (#787, #4836).
use super::*;

#[test]
fn parses_basic_html_table() {
    let html = "<table><tr><td>A1</td><td>B1</td></tr><tr><td>A2</td><td>42</td></tr></table>";
    let grid = parse_html_table(html);
    assert_eq!(grid.len(), 2);
    assert_eq!(grid[0].len(), 2);
    assert_eq!(grid[0][0].value, "A1");
    assert_eq!(grid[0][1].value, "B1");
    assert_eq!(grid[1][1].value, "42");
}

#[test]
fn parses_th_headers_and_styles() {
    let html = "<table><tr><th style=\"font-weight:bold\">Name</th><th>Qty</th></tr><tr><td>x</td><td>1</td></tr></table>";
    let grid = parse_html_table(html);
    assert_eq!(grid[0][0].value, "Name");
    assert_eq!(grid[0][0].style.as_deref(), Some("font-weight:bold"));
    assert_eq!(grid[1][0].value, "x");
}

#[test]
fn handles_colspan() {
    let html =
        "<table><tr><td colspan=\"2\">wide</td></tr><tr><td>a</td><td>b</td></tr></table>";
    let grid = parse_html_table(html);
    assert_eq!(grid[0].len(), 2);
    assert_eq!(grid[0][0].value, "wide");
}

#[test]
fn keeps_spaced_styles_non_formula_metadata_and_entities() {
    let html = concat!(
        "<table><tr><td style=\"font-weight: bold; background-color: #ff0000; ",
        "mso-number-format: &quot;0\\.00&quot;\" data-formula=\"=SUM(A1:A2)\">",
        "1 &amp; 2&nbsp;units</td></tr></table>"
    );
    let grid = parse_html_table(html);
    let cell = &grid[0][0];
    assert_eq!(cell.value, "1 & 2 units");
    assert_eq!(cell.formula.as_deref(), Some("=SUM(A1:A2)"));
    assert_eq!(cell.format.as_deref(), Some("0.00"));
    let style = style_for(cell.style.as_deref(), "formats").expect("style parsed");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.background.as_deref(), Some("#ff0000"));
    assert!(style.border.is_none(), "raw CSS is not stored as a border");
}

#[test]
fn style_for_drops_styling_for_values_and_formulas_modes() {
    assert!(style_for(Some("font-weight: bold"), "values").is_none());
    assert!(style_for(Some("font-weight: bold"), "formulas").is_none());
    let style = style_for(
        Some("font-family: Arial; font-size: 12pt; font-style: italic; color: #123456; text-align: right; border-bottom: 1px solid #000"),
        "all",
    )
    .expect("all includes formatting");
    assert_eq!(style.font_family.as_deref(), Some("Arial"));
    assert_eq!(style.font_size, Some(16));
    assert_eq!(style.font_style.as_deref(), Some("italic"));
    assert_eq!(style.color.as_deref(), Some("#123456"));
    assert_eq!(style.text_align.as_deref(), Some("right"));
    assert_eq!(style.border.as_deref(), Some("1px solid #000"));
}

#[test]
fn reads_optional_source_origin_metadata() {
    let html = concat!(
        "<table data-gb-paste-special=\"1\" data-gb-source-start-row=\"2\" ",
        "data-gb-source-start-col=\"5\"><tr><td>x</td></tr></table>"
    );
    assert_eq!(parse_html_source_origin(html), Some((2, 5)));
    assert_eq!(parse_html_source_origin("<table><tr><td>x</td></tr></table>"), None);
}
