//! Diagrams: flows, the launcher, the desktop layout and system hubs.

use crate::render::{fit, WIDTH};
use crate::tokens;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub detail: String,
}

const MARGIN: f64 = 24.0;
const BOX_H: f64 = 74.0;
const STEP: f64 = 108.0;

fn py_float(value: f64) -> String {
    if value.fract() == 0.0 && value.is_finite() {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn fmt_g(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let negative = value < 0.0;
    let abs = value.abs();
    let exponent = abs.log10().floor() as i32;
    let mut text = if exponent < -4 || exponent >= 6 {
        let formatted = format!("{abs:e}");
        let (mantissa, exp) = match formatted.split_once('e') {
            Some(parts) => parts,
            None => (formatted.as_str(), "0"),
        };
        let mut mantissa_text = mantissa.to_owned();
        if mantissa_text.contains('.') {
            mantissa_text = mantissa_text
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned();
        }
        let exp_value = exp.parse::<i32>().unwrap_or(0);
        format!("{mantissa_text}e{exp_value:+03}")
    } else {
        let decimals = (5 - exponent).max(0) as usize;
        let fixed = format!("{:.*}", decimals, abs);
        if fixed.contains('.') {
            fixed
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        } else {
            fixed
        }
    };
    if negative && text != "0" {
        text.insert(0, '-');
    }
    text
}

pub(crate) fn head(accent: &str, height: f64, aria: &str) -> Result<String, String> {
    let width = fmt_g(WIDTH);
    let height_text = fmt_g(height);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height_text}\" viewBox=\"0 0 {width} {height_text}\" role=\"img\" aria-label=\"{}\">\n{}{}",
        escape(aria),
        tokens::style_block(accent)?,
        format!("  <rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" rx=\"6\" class=\"frame\"/>\n  <rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(WIDTH - 1.0),
            fmt_g(height - 1.0),
            fmt_g(WIDTH - 1.0),
            fmt_g(height - 1.0))
    ))
}

pub fn flow_svg(title: &str, accent: &str, steps: &[Step]) -> Result<String, String> {
    let height = 76.0 + steps.len() as f64 * STEP + 16.0;
    let mut out = head(accent, height, &format!("{title} flow diagram"))?;
    let (label, size) = fit(title, WIDTH - 2.0 * MARGIN - 20.0, 18.0);
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"42\" class=\"text-title\" font-size=\"{}\">{}</text>\n",
        fmt_g(MARGIN),
        fmt_g(size),
        escape(&label)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 58 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN),
        fmt_g(WIDTH - MARGIN)
    ));
    let mut y = 74.0;
    for (index, step) in steps.iter().enumerate() {
        let x = MARGIN + 40.0;
        let width = WIDTH - 2.0 * MARGIN - 40.0;
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" class=\"bg\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width),
            fmt_g(BOX_H)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width),
            fmt_g(BOX_H)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"3\" height=\"{}\" rx=\"1.5\" class=\"accent\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(BOX_H)
        ));
        out.push_str(&format!(
            "  <circle cx=\"{}\" cy=\"{}\" r=\"11\" class=\"accent-soft\"/>\n",
            fmt_g(x - 20.0),
            py_float(y + BOX_H / 2.0)
        ));
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-sm\" text-anchor=\"middle\">{}</text>\n",
            fmt_g(x - 20.0),
            py_float(y + BOX_H / 2.0 + 4.0),
            index + 1
        ));
        let (text, text_size) = fit(&step.label, width - 32.0, 14.0);
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-main\" font-size=\"{}\">{}</text>\n",
            fmt_g(x + 16.0),
            fmt_g(y + 30.0),
            fmt_g(text_size),
            escape(&text)
        ));
        if !step.detail.is_empty() {
            let (detail, detail_size) = fit(&step.detail, width - 32.0, 11.0);
            out.push_str(&format!(
                "  <text x=\"{}\" y=\"{}\" class=\"text-mono\" font-size=\"{}\">{}</text>\n",
                fmt_g(x + 16.0),
                fmt_g(y + 54.0),
                fmt_g(detail_size),
                escape(&detail)
            ));
        }
        if index + 1 < steps.len() {
            let arrow_x = x - 20.0;
            out.push_str(&format!(
                "  <path d=\"M{} {} V{}\" class=\"line\"/>\n",
                fmt_g(arrow_x),
                fmt_g(y + BOX_H),
                fmt_g(y + STEP - 6.0)
            ));
            out.push_str(&format!(
                "  <path d=\"M{} {} L{} {} L{} {} Z\" class=\"arrow-head\"/>\n",
                fmt_g(arrow_x - 4.0),
                fmt_g(y + STEP - 12.0),
                fmt_g(arrow_x),
                fmt_g(y + STEP - 4.0),
                fmt_g(arrow_x + 4.0),
                fmt_g(y + STEP - 12.0)
            ));
        }
        y += STEP;
    }
    out.push_str("</svg>\n");
    Ok(out)
}

pub fn tiles_svg(
    title: &str,
    accent: &str,
    tiles: &[(String, String)],
    columns: usize,
) -> Result<String, String> {
    let rows = (tiles.len() + columns - 1) / columns;
    let height = 70.0 + rows as f64 * 96.0 + 18.0;
    let mut out = head(accent, height, &format!("{title} launcher"))?;
    let (label, size) = fit(title, WIDTH - 2.0 * MARGIN, 18.0);
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"42\" class=\"text-title\" font-size=\"{}\">{}</text>\n",
        fmt_g(MARGIN),
        fmt_g(size),
        escape(&label)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 58 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN),
        fmt_g(WIDTH - MARGIN)
    ));
    let width = (WIDTH - 2.0 * MARGIN - (columns as f64 - 1.0) * 14.0) / columns as f64;
    for (index, (name, category)) in tiles.iter().enumerate() {
        let column = index % columns;
        let row = index / columns;
        let x = MARGIN + column as f64 * (width + 14.0);
        let y = 74.0 + row as f64 * 96.0;
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"82\" rx=\"6\" class=\"bg\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"82\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"28\" height=\"28\" rx=\"6\" class=\"accent-soft\"/>\n",
            fmt_g(x + 12.0),
            fmt_g(y + 14.0)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"12\" height=\"8\" rx=\"2\" class=\"accent\"/>\n",
            fmt_g(x + 20.0),
            fmt_g(y + 24.0)
        ));
        let (text, text_size) = fit(name, width - 56.0, 13.0);
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-main\" font-size=\"{}\">{}</text>\n",
            fmt_g(x + 50.0),
            fmt_g(y + 34.0),
            fmt_g(text_size),
            escape(&text)
        ));
        let (sub, sub_size) = fit(category, width - 24.0, 10.0);
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-xs\" font-size=\"{}\">{}</text>\n",
            fmt_g(x + 12.0),
            fmt_g(y + 66.0),
            fmt_g(sub_size),
            escape(&sub)
        ));
    }
    out.push_str("</svg>\n");
    Ok(out)
}

pub fn layout_svg(
    title: &str,
    accent: &str,
    regions: &[(String, String, String)],
) -> Result<String, String> {
    let height = 70.0 + regions.len() as f64 * 46.0 + 18.0;
    let mut out = head(accent, height, &format!("{title} diagram"))?;
    let (label, size) = fit(title, WIDTH - 2.0 * MARGIN, 18.0);
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"42\" class=\"text-title\" font-size=\"{}\">{}</text>\n",
        fmt_g(MARGIN),
        fmt_g(size),
        escape(&label)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 58 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN),
        fmt_g(WIDTH - MARGIN)
    ));
    let mut y = 74.0;
    for (region_id, label_text, parent) in regions {
        let depth = if parent.is_empty() { 0.0 } else { 1.0 };
        let x = MARGIN + depth * 28.0;
        let width = WIDTH - 2.0 * MARGIN - depth * 28.0;
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"36\" rx=\"6\" class=\"bg\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"36\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-sm\">{}</text>\n",
            fmt_g(x + 14.0),
            fmt_g(y + 23.0),
            escape(label_text)
        ));
        let (code, code_size) = fit(region_id, 220.0, 10.0);
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-mono\" text-anchor=\"end\" font-size=\"{}\">{}</text>\n",
            fmt_g(x + width - 14.0),
            fmt_g(y + 23.0),
            fmt_g(code_size),
            escape(&code)
        ));
        y += 46.0;
    }
    out.push_str("</svg>\n");
    Ok(out)
}

pub fn hub_svg(
    title: &str,
    accent: &str,
    hub: &str,
    satellites: &[Step],
) -> Result<String, String> {
    let per_row = 3usize;
    let rows = ((satellites.len() + per_row - 1) / per_row).max(1);
    let height = 158.0 + (rows as f64 - 1.0) * 110.0 + 80.0 + 22.0;
    let mut out = head(accent, height, &format!("{title} diagram"))?;
    let (label, size) = fit(title, WIDTH - 2.0 * MARGIN, 18.0);
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"42\" class=\"text-title\" font-size=\"{}\">{}</text>\n",
        fmt_g(MARGIN),
        fmt_g(size),
        escape(&label)
    ));
    out.push_str(&format!(
        "  <path d=\"M{} 58 H{}\" class=\"line\"/>\n",
        fmt_g(MARGIN),
        fmt_g(WIDTH - MARGIN)
    ));
    let (hub_label, hub_size) = fit(hub, 320.0, 16.0);
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"72\" width=\"340\" height=\"46\" rx=\"6\" class=\"accent-soft\"/>\n",
        fmt_g(WIDTH / 2.0 - 170.0)
    ));
    out.push_str(&format!(
        "  <rect x=\"{}\" y=\"72\" width=\"340\" height=\"46\" rx=\"6\" class=\"line\"/>\n",
        fmt_g(WIDTH / 2.0 - 170.0)
    ));
    out.push_str(&format!(
        "  <text x=\"{}\" y=\"{}\" class=\"text-title\" text-anchor=\"middle\" font-size=\"{}\">{}</text>\n",
        fmt_g(WIDTH / 2.0),
        fmt_g(72.0 + 29.0),
        fmt_g(hub_size),
        escape(&hub_label)
    ));
    let width = (WIDTH - 2.0 * MARGIN - 2.0 * 14.0) / per_row as f64;
    for (index, step) in satellites.iter().enumerate() {
        let column = index % per_row;
        let row = index / per_row;
        let x = MARGIN + column as f64 * (width + 14.0);
        let y = 158.0 + row as f64 * 110.0;
        out.push_str(&format!(
            "  <path d=\"M{} 118 V{} H{} V{}\" class=\"soft-line\"/>\n",
            fmt_g(WIDTH / 2.0),
            fmt_g(y - 10.0),
            fmt_g(x + width / 2.0),
            fmt_g(y - 2.0)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"80\" rx=\"6\" class=\"bg\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"80\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(x),
            fmt_g(y),
            fmt_g(width)
        ));
        let (text, text_size) = fit(&step.label, width - 24.0, 13.0);
        out.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" class=\"text-main\" font-size=\"{}\">{}</text>\n",
            fmt_g(x + 12.0),
            fmt_g(y + 30.0),
            fmt_g(text_size),
            escape(&text)
        ));
        if !step.detail.is_empty() {
            let (detail, detail_size) = fit(&step.detail, width - 24.0, 10.0);
            out.push_str(&format!(
                "  <text x=\"{}\" y=\"{}\" class=\"text-mono\" font-size=\"{}\">{}</text>\n",
                fmt_g(x + 12.0),
                fmt_g(y + 56.0),
                fmt_g(detail_size),
                escape(&detail)
            ));
        }
    }
    out.push_str("</svg>\n");
    Ok(out)
}
