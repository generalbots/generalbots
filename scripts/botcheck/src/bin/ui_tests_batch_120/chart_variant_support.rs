//! Shared Rust simulation of the chart renderer context/SVG geometry used by
//! the ports of webtest-sheet-charts/10_charts.js.

use regex::Regex;

pub const HIERARCHY: &str = "sheet/js/modules-sheet-advanced/34b_charting_types_hierarchy.js";
pub const VARIANTS: &str = "sheet/js/modules-sheet-advanced/34c_charting_types_variants.js";

#[derive(Clone, Debug)]
pub enum DataVal {
    Num(f64),
    Text(String),
    Null,
    Nan,
}

pub fn nums(values: &[Option<f64>]) -> Vec<DataVal> {
    values
        .iter()
        .map(|value| match value {
            Some(number) => DataVal::Num(*number),
            None => DataVal::Null,
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct VSeries {
    pub label: String,
    pub color: String,
    pub data: Vec<DataVal>,
}

#[derive(Clone, Debug)]
pub struct VCtx {
    pub labels: Vec<String>,
    pub series: Vec<VSeries>,
    pub w: f64,
    pub h: f64,
}

pub fn value_at(series: &VSeries, index: usize) -> f64 {
    match series.data.get(index) {
        Some(DataVal::Num(value)) if value.is_finite() => *value,
        Some(DataVal::Text(text)) => match text.trim().parse::<f64>() {
            Ok(value) if value.is_finite() => value,
            _ => 0.0,
        },
        Some(DataVal::Null) => 0.0,
        _ => 0.0,
    }
}

pub fn variant_ctx() -> VCtx {
    VCtx {
        labels: vec!["Q1".to_string(), "Q2".to_string()],
        series: vec![
            VSeries {
                label: "A".to_string(),
                color: "#0072B2".to_string(),
                data: nums(&[Some(10.0), Some(20.0)]),
            },
            VSeries {
                label: "B".to_string(),
                color: "#E69F00".to_string(),
                data: nums(&[Some(4.0), Some(8.0)]),
            },
        ],
        w: 400.0,
        h: 240.0,
    }
}

pub fn hierarchy_ctx() -> VCtx {
    VCtx {
        labels: vec!["A".to_string(), "B".to_string()],
        series: vec![VSeries {
            label: "S1".to_string(),
            color: "#0072B2".to_string(),
            data: nums(&[Some(25.0), Some(75.0)]),
        }],
        w: 400.0,
        h: 240.0,
    }
}

pub fn n(value: f64) -> f64 {
    if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    }
}

pub fn num_text(value: f64) -> String {
    let rounded = n(value);
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

pub fn svg_rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> String {
    format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        num_text(x),
        num_text(y),
        num_text(w.max(0.0)),
        num_text(h.max(0.0)),
        fill
    )
}

pub fn svg_circle(x: f64, y: f64, radius: f64, fill: &str) -> String {
    format!(
        "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
        num_text(x),
        num_text(y),
        num_text(radius),
        fill
    )
}

pub fn svg_polyline(points: &[(f64, f64)], stroke: &str) -> String {
    let joined: Vec<String> = points
        .iter()
        .map(|(x, y)| format!("{},{}", num_text(*x), num_text(*y)))
        .collect();
    format!(
        "<polyline points=\"{}\" stroke=\"{}\"/>",
        joined.join(" "),
        stroke
    )
}

pub fn svg_path(data: &str, fill: &str) -> String {
    format!("<path d=\"{data}\" fill=\"{fill}\"/>")
}

pub fn svg_text(x: f64, y: f64, value: &str) -> String {
    format!(
        "<text x=\"{}\" y=\"{}\">{}</text>",
        num_text(x),
        num_text(y),
        value
    )
}

pub fn svg_line(x1: f64, y1: f64, x2: f64, y2: f64) -> String {
    format!(
        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
        num_text(x1),
        num_text(y1),
        num_text(x2),
        num_text(y2)
    )
}

pub struct Geo {
    pub pad_l: f64,
    pub pad_t: f64,
    pub plot_w: f64,
    pub plot_h: f64,
}

impl Geo {
    pub fn new(w: f64, h: f64) -> Self {
        Geo {
            pad_l: 44.0,
            pad_t: 26.0,
            plot_w: (w - 58.0).max(10.0),
            plot_h: (h - 58.0).max(10.0),
        }
    }
    pub fn x(&self, index: usize, count: usize) -> f64 {
        if count <= 1 {
            self.pad_l + self.plot_w / 2.0
        } else {
            self.pad_l + (index as f64 / (count - 1) as f64) * self.plot_w
        }
    }
    pub fn band_width(&self, count: usize) -> f64 {
        self.plot_w / count.max(1) as f64
    }
    pub fn band_x(&self, index: usize, count: usize) -> f64 {
        let band = self.band_width(count);
        self.pad_l + index as f64 * band + band / 2.0
    }
}

pub struct Scale {
    pad_t: f64,
    plot_h: f64,
    low: f64,
    span: f64,
    count: usize,
}

impl Scale {
    pub fn new(low: f64, high: f64, geo: &Geo, ticks: usize) -> Self {
        let raw = high - low;
        Scale {
            pad_t: geo.pad_t,
            plot_h: geo.plot_h,
            low,
            span: if raw == 0.0 { 1.0 } else { raw },
            count: if ticks == 0 { 4 } else { ticks },
        }
    }
    pub fn y(&self, value: f64) -> f64 {
        self.pad_t + self.plot_h - ((value - self.low) / self.span) * self.plot_h
    }
    pub fn values(&self) -> Vec<f64> {
        (0..=self.count)
            .map(|i| self.low + (self.span / self.count as f64) * i as f64)
            .collect()
    }
}

pub fn axes(parts: &mut Vec<String>, geo: &Geo, scale: &Scale, labels: &[String]) {
    for value in scale.values() {
        let y = scale.y(value);
        parts.push(svg_line(geo.pad_l, y, geo.pad_l + geo.plot_w, y));
        parts.push(svg_text(geo.pad_l - 4.0, y + 3.0, &num_text(value)));
    }
    parts.push(svg_line(
        geo.pad_l,
        geo.pad_t,
        geo.pad_l,
        geo.pad_t + geo.plot_h,
    ));
    for (index, label) in labels.iter().enumerate() {
        parts.push(svg_text(
            geo.x(index, labels.len()),
            geo.pad_t + geo.plot_h + 12.0,
            label,
        ));
    }
}

pub fn assert_finite_parts(parts: &[String], label: &str) {
    let rx = match Regex::new(r#"([a-zA-Z0-9_-]+)="([^"]*)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad attr regex: {error}");
            return;
        }
    };
    for part in parts {
        for caps in rx.captures_iter(part) {
            let name = match caps.get(1) {
                Some(m) => m.as_str(),
                None => continue,
            };
            let raw = match caps.get(2) {
                Some(m) => m.as_str(),
                None => continue,
            };
            if matches!(
                name,
                "x" | "y" | "x1" | "y1" | "x2" | "y2" | "width" | "height" | "cx" | "cy" | "r" | "opacity"
            ) {
                let number = match raw.parse::<f64>() {
                    Ok(value) => value,
                    Err(_) => f64::NAN,
                };
                assert!(number.is_finite(), "{label}: non-finite {name}={raw}");
            }
        }
    }
}

pub fn rect_attrs(parts: &[String]) -> Vec<(f64, f64, f64, f64)> {
    let rx = match Regex::new(r#"([a-zA-Z0-9_-]+)="([^"]*)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad attr regex: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for part in parts {
        if !part.starts_with("<rect ") {
            continue;
        }
        let mut x = f64::NAN;
        let mut y = f64::NAN;
        let mut w = f64::NAN;
        let mut h = f64::NAN;
        for caps in rx.captures_iter(part) {
            let name = match caps.get(1) {
                Some(m) => m.as_str(),
                None => continue,
            };
            let raw = match caps.get(2) {
                Some(m) => m.as_str(),
                None => continue,
            };
            let value = match raw.parse::<f64>() {
                Ok(value) => value,
                Err(_) => f64::NAN,
            };
            match name {
                "x" => x = value,
                "y" => y = value,
                "width" => w = value,
                "height" => h = value,
                _ => {}
            }
        }
        out.push((x, y, w, h));
    }
    out
}

pub fn assert_non_negative_rects(parts: &[String], label: &str) {
    for (x, y, w, h) in rect_attrs(parts) {
        assert!(
            w >= 0.0 && h >= 0.0,
            "{label}: negative rect dimension ({x}, {y}, {w}, {h})"
        );
    }
}
