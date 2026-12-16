//! Desktop-shell and redirect diagrams.

use crate::diagrams::{escape, fmt_g, head};
use crate::render::{fit, WIDTH};

const MARGIN: f64 = 24.0;

pub fn desktop_svg(
    title: &str,
    accent: &str,
    rail: &[String],
    start: &str,
    search: &str,
) -> Result<String, String> {
    let height = 600.0;
    let mut out = head(accent, height, &format!("{title} desktop"))?;
    out.push_str("  <rect x=\"0.5\" y=\"0.5\" width=\"959\" height=\"599\" rx=\"6\" class=\"bg\"/>\n");
    out.push_str("  <rect x=\"0.5\" y=\"0.5\" width=\"72\" height=\"556\" class=\"frame\" stroke=\"none\"/>\n");
    out.push_str("  <path d=\"M72.5 0.5 V556\" class=\"line\"/>\n");
    for (index, _item) in rail.iter().take(7).enumerate() {
        let y = 30 + index * 62;
        let class = if index == 0 { "accent-soft" } else { "pill" };
        out.push_str(&format!(
            "  <rect x=\"16\" y=\"{y}\" width=\"40\" height=\"40\" rx=\"6\" class=\"{class}\"/>\n"
        ));
        out.push_str(&format!(
            "  <rect x=\"24\" y=\"{}\" width=\"24\" height=\"12\" rx=\"3\" class=\"accent\" style=\"fill-opacity:.55\"/>\n",
            y + 14
        ));
    }
    out.push_str("  <rect x=\"92\" y=\"24\" width=\"844\" height=\"512\" rx=\"6\" class=\"bg\"/>\n");
    out.push_str("  <rect x=\"92\" y=\"24\" width=\"844\" height=\"512\" rx=\"6\" class=\"line\"/>\n");
    out.push_str("  <path d=\"M92 66 H936\" class=\"line\"/>\n");
    let rail_first = match rail.first() {
        Some(item) => item.as_str(),
        None => title,
    };
    let (label, size) = fit(rail_first, 420.0, 14.0);
    out.push_str(&format!(
        "  <text x=\"108\" y=\"52\" class=\"text-main\" font-size=\"{}\">{}</text>\n",
        fmt_g(size),
        escape(&label)
    ));
    for index in 0..3 {
        out.push_str(&format!(
            "  <circle cx=\"{}\" cy=\"45\" r=\"4\" class=\"skeleton\"/>\n",
            920 - index * 14
        ));
    }
    for row in 0..9 {
        let y = 88 + row * 47;
        let width = if row % 2 == 1 { 0.52 } else { 0.38 };
        out.push_str(&format!(
            "  <rect x=\"108\" y=\"{y}\" width=\"{}\" height=\"9\" rx=\"4\" class=\"skeleton\"/>\n",
            (700.0 * width) as i64
        ));
        out.push_str(&format!(
            "  <rect x=\"108\" y=\"{}\" width=\"{}\" height=\"7\" rx=\"3\" class=\"skeleton-soft\"/>\n",
            y + 16,
            (700.0 * width * 0.6) as i64
        ));
    }
    out.push_str("  <rect x=\"0.5\" y=\"556\" width=\"959\" height=\"43.5\" rx=\"6\" class=\"chrome\"/>\n");
    out.push_str("  <path d=\"M0.5 556 H959.5\" class=\"line\"/>\n");
    let (start_label, start_size) = fit(start, 60.0, 12.0);
    out.push_str("  <rect x=\"12\" y=\"564\" width=\"66\" height=\"27\" rx=\"6\" class=\"accent\"/>\n");
    out.push_str(&format!(
        "  <text x=\"45\" y=\"582\" class=\"on-accent\" text-anchor=\"middle\" font-size=\"{}\">{}</text>\n",
        fmt_g(start_size),
        escape(&start_label)
    ));
    let (search_label, search_size) = fit(search, 200.0, 12.0);
    out.push_str("  <rect x=\"90\" y=\"564\" width=\"220\" height=\"27\" rx=\"6\" class=\"pill\"/>\n");
    out.push_str(&format!(
        "  <text x=\"102\" y=\"582\" class=\"muted\" font-size=\"{}\">{}</text>\n",
        fmt_g(search_size),
        escape(&search_label)
    ));
    for index in 0..3 {
        out.push_str(&format!(
            "  <circle cx=\"{}\" cy=\"577\" r=\"6\" class=\"skeleton\"/>\n",
            900 - index * 26
        ));
    }
    out.push_str("</svg>\n");
    Ok(out)
}

pub fn redirect_svg(
    title: &str,
    accent: &str,
    source: &str,
    target: &str,
    detail: &str,
) -> Result<String, String> {
    let height = 300.0;
    let mut out = head(accent, height, &format!("{title} now opens {target}"))?;
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"42\" class=\"text-title\" font-size=\"18\">{}</text>\n",
        fmt_g(MARGIN),
        escape(title)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 58 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN),
        fmt_g(WIDTH - MARGIN)
    ));
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"92\" width=\"330\" height=\"72\" rx=\"6\" class=\"bg\"/>\n",
        fmt_g(MARGIN)
    ));
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"92\" width=\"330\" height=\"72\" rx=\"6\" class=\"line\"/>\n",
        fmt_g(MARGIN)
    ));
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"122\" class=\"text-main\">{}</text>\n",
        fmt_g(MARGIN + 18.0),
        escape(title)
    ));
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"146\" class=\"text-mono\">{}</text>\n",
        fmt_g(MARGIN + 18.0),
        escape(source)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 128 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN + 340.0),
        fmt_g(MARGIN + 520.0)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 121 L{} 128 L{} 135 Z\" class=\"arrow-head\"/>\n",
        fmt_g(MARGIN + 512.0),
        fmt_g(MARGIN + 524.0),
        fmt_g(MARGIN + 512.0)
    ));
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"92\" width=\"330\" height=\"72\" rx=\"6\" class=\"accent-soft\"/>\n",
        fmt_g(MARGIN + 540.0)
    ));
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"92\" width=\"330\" height=\"72\" rx=\"6\" class=\"line\"/>\n",
        fmt_g(MARGIN + 540.0)
    ));
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"122\" class=\"text-main\">{}</text>\n",
        fmt_g(MARGIN + 558.0),
        escape(target)
    ));
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"146\" class=\"text-mono\">{}</text>\n",
        fmt_g(MARGIN + 558.0),
        escape(detail)
    ));
    out.push_str("</svg>\n");
    Ok(out)
}
