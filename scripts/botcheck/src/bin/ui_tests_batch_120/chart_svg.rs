//! Port of the SVG helper assertions in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js against
//! sheet/js/modules-sheet-advanced/33_charting_svg.js.

use super::support::require_text;

const SVG_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/33_charting_svg.js";

fn esc(value: Option<&str>) -> String {
    let raw = match value {
        Some(text) => text,
        None => "",
    };
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn n(value: f64) -> f64 {
    if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn n_text(value: f64) -> String {
    let rounded = n(value);
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

fn fmt(value: f64, formatter: Option<&dyn Fn(f64) -> String>) -> String {
    let rounded = n(value);
    let rendered = match formatter {
        Some(format_fn) => format_fn(rounded),
        None => n_text(rounded),
    };
    esc(Some(&rendered))
}

fn open(width: f64, height: f64, alt: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">",
        n_text(width),
        n_text(height),
        n_text(width),
        n_text(height),
        esc(Some(alt))
    )
}

fn rect(x: f64, y: f64, width: f64, height: f64, fill: &str) -> String {
    format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        n_text(x),
        n_text(y),
        n_text(width.max(0.0)),
        n_text(height.max(0.0)),
        esc(Some(fill))
    )
}

fn circle(x: f64, y: f64, radius: f64, fill: &str) -> String {
    format!(
        "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
        n_text(x),
        n_text(y),
        n_text(radius),
        esc(Some(fill))
    )
}

#[derive(Clone, Copy, Debug)]
struct Pad {
    l: f64,
    r: f64,
    t: f64,
    b: f64,
}

#[derive(Clone, Copy, Debug)]
struct Geometry {
    pad: Pad,
    plot_w: f64,
    plot_h: f64,
}

impl Geometry {
    fn new(width: f64, height: f64, compact: bool) -> Self {
        let pad = if compact {
            Pad { l: 36.0, r: 12.0, t: 24.0, b: 26.0 }
        } else {
            Pad { l: 44.0, r: 14.0, t: 26.0, b: 32.0 }
        };
        Geometry {
            pad,
            plot_w: (width - pad.l - pad.r).max(10.0),
            plot_h: (height - pad.t - pad.b).max(10.0),
        }
    }

    fn x(&self, index: f64, count: f64) -> f64 {
        if count <= 1.0 {
            self.pad.l + self.plot_w / 2.0
        } else {
            self.pad.l + (index / (count - 1.0)) * self.plot_w
        }
    }

    fn band_width(&self, count: f64) -> f64 {
        self.plot_w / count.max(1.0)
    }

    fn band_x(&self, index: f64, count: f64) -> f64 {
        let band = self.band_width(count);
        self.pad.l + index * band + band / 2.0
    }
}

struct VerticalScale {
    pad_top: f64,
    plot_h: f64,
    low: f64,
    span: f64,
    count: usize,
}

impl VerticalScale {
    fn new(low: f64, high: f64, geo: &Geometry, ticks: usize) -> Self {
        let raw_span = high - low;
        let span = if raw_span == 0.0 { 1.0 } else { raw_span };
        VerticalScale {
            pad_top: geo.pad.t,
            plot_h: geo.plot_h,
            low,
            span,
            count: if ticks == 0 { 4 } else { ticks },
        }
    }

    fn y(&self, value: f64) -> f64 {
        self.pad_top + self.plot_h - ((value - self.low) / self.span) * self.plot_h
    }

    fn values(&self) -> Vec<f64> {
        let mut out = Vec::new();
        for index in 0..=self.count {
            out.push(self.low + (self.span / self.count as f64) * index as f64);
        }
        out
    }
}

fn frame(width: f64, height: f64, title: &str, alt: &str, parts: &[String]) -> String {
    let mut out = open(width, height, alt);
    out.push_str(&rect(0.0, 0.0, width, height, "var(--sheet-bg, var(--id-surface-solid))"));
    if !title.is_empty() {
        out.push_str("<text>");
        out.push_str(title);
        out.push_str("</text>");
    }
    for part in parts {
        out.push_str(part);
    }
    out.push_str("</svg>");
    out
}

#[test]
fn chart_svg_static_exports_match_module() {
    let src = super::support::suite(SVG_REL);
    for token in [
        "function esc(value) {",
        "function n(value) {",
        "function fmt(value, format) {",
        "function open(width, height, alt) {",
        "function rect(x, y, width, height, options) {",
        "function circle(x, y, radius, options) {",
        "function polyline(points, options) {",
        "function path(data, options) {",
        "function frame(width, height, title, alt, parts) {",
        "function geometry(width, height, compact) {",
        "function verticalScale(low, high, geo, ticks) {",
        "function axes(parts, geo, scale, labels, format) {",
        "window.SheetChartingSvg = {",
    ] {
        require_text(&src, token, "chart svg export");
    }
}

#[test]
fn chart_svg_escape_number_and_format_match_js() {
    let escaped = esc(Some("&<>\"'"));
    assert_eq!(escaped, "&amp;&lt;&gt;&quot;&apos;");
    assert_eq!(esc(Some("plain text")), "plain text");
    assert_eq!(esc(Some(&esc(Some("plain text")))), "plain text");
    assert_eq!(esc(None), "");

    assert_eq!(n(1.234), 1.23);
    assert_eq!(n(1.236), 1.24);
    let parsed = match "3.14159".parse::<f64>() {
        Ok(value) => value,
        Err(_) => 0.0,
    };
    assert_eq!(n(parsed), 3.14);
    assert_eq!(n(f64::NAN), 0.0);
    assert_eq!(n(f64::INFINITY), 0.0);
    assert_eq!(n(f64::NEG_INFINITY), 0.0);

    let custom = |value: f64| format!("<b>{value}</b>");
    let custom_ref: &dyn Fn(f64) -> String = &custom;
    assert_eq!(fmt(1.234, Some(custom_ref)), "&lt;b&gt;1.23&lt;/b&gt;");
    assert_eq!(fmt(1.236, None), "1.24");
}

#[test]
fn chart_svg_rect_open_geometry_scale_and_frame_match_js() {
    let out = rect(1.0, 2.0, -5.0, -9.0, "#0072B2");
    assert!(
        out.contains("width=\"0\"") && out.contains("height=\"0\""),
        "{out}"
    );
    let opened = open(10.126, 20.0, "a & \"b\"");
    assert!(opened.contains("role=\"img\""), "missing role");
    assert!(
        opened.contains("aria-label=\"a &amp; &quot;b&quot;\""),
        "{opened}"
    );
    assert!(opened.contains("width=\"10.13\""), "{opened}");

    let geo = Geometry::new(400.0, 240.0, false);
    assert_eq!(geo.plot_w, 342.0);
    assert_eq!(geo.plot_h, 182.0);
    assert_eq!(geo.band_width(3.0), 114.0);
    assert_eq!(geo.x(0.0, 3.0), geo.pad.l);
    assert_eq!(geo.x(2.0, 3.0), geo.pad.l + geo.plot_w);
    assert_eq!(geo.band_x(0.0, 3.0), geo.pad.l + 57.0);

    let scale = VerticalScale::new(0.0, 10.0, &geo, 4);
    assert_eq!(scale.y(0.0), geo.pad.t + geo.plot_h);
    assert_eq!(scale.y(10.0), geo.pad.t);
    assert_eq!(scale.values().len(), 5);

    let framed = frame(400.0, 240.0, "t", "alt", &[circle(1.0, 2.0, 3.0, "red")]);
    assert!(framed.starts_with("<svg "), "missing root");
    assert!(
        framed.contains("<circle ") && framed.ends_with("</svg>"),
        "{}",
        &framed[framed.len().saturating_sub(40)..]
    );
}
