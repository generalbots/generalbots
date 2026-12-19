use super::support::{first_capture, regex};
use std::fs;

pub(super) fn catalog(i18n: &str, key: &str) -> Vec<String> {
    let pattern = regex(&format!(
        r#"\(\s*"{key}"\s*,\s*"([^"]*)"\s*,?\s*\)"#,
        key = key.replace('.', "\\.")
    ));
    pattern
        .captures_iter(i18n)
        .filter_map(|item| item.get(1).map(|value| value.as_str().to_string()))
        .collect()
}

pub(super) fn attr(tag: &str, name: &str) -> Option<String> {
    let pattern = regex(&format!(r#"\b{name}="([^"]*)""#, name = ::regex::escape(name)));
    pattern
        .captures(tag)
        .and_then(|item| item.get(1).map(|value| value.as_str().to_string()))
}

pub(super) fn number(pattern: &str, source: &str, label: &str) -> f64 {
    let found = first_capture(source, pattern, label);
    found
        .get(1)
        .and_then(|value| value.as_str().parse::<f64>().ok())
        .unwrap_or_else(|| { assert!(false, "could not read {label}"); unreachable!() })
}

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) row_height: f64,
    pub(super) col_width: f64,
    pub(super) font_size: f64,
    pub(super) rows_per_page: f64,
}

impl Geometry {
    pub(super) fn pages(&self, rows: f64) -> f64 {
        (rows / self.rows_per_page).ceil().max(1.0)
    }
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

pub(super) fn geometry(
    orientation: &str,
    percent: f64,
    page_width: f64,
    page_height: f64,
    margin: f64,
    row_height: f64,
    col_width: f64,
    font_size: f64,
    rows_per_page: f64,
    writer_min: f64,
    writer_max: f64,
) -> Geometry {
    let portrait = orientation != "landscape";
    let width = if portrait { page_width } else { page_height };
    let height = if portrait { page_height } else { page_width };
    let factor = clamp(percent / 100.0, writer_min, writer_max);
    let row = row_height * factor;
    let per_page = clamp(((height - 2.0 * margin - 18.0) / row).floor(), 1.0, rows_per_page * 2.0);
    Geometry {
        width,
        height,
        row_height: row,
        col_width: col_width * factor,
        font_size: font_size * factor,
        rows_per_page: per_page,
    }
}

pub(super) fn request_factor(raw: Option<&str>, min_percent: f64, max_percent: f64) -> Option<f64> {
    let raw = match raw {
        Some(value) => value,
        None => return Some(1.0),
    };
    let text = raw.trim();
    if text.is_empty() {
        return Some(1.0);
    }
    let stripped = text.trim_end_matches('%').trim();
    let value = stripped.parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    if value >= min_percent && value <= max_percent {
        return Some(value / 100.0);
    }
    if value >= 0.1 && value <= 1.0 {
        return Some(value);
    }
    None
}

pub(super) fn writer_factor(factor: Option<f64>, writer_min: f64, writer_max: f64) -> f64 {
    match factor {
        Some(value) if value.is_finite() => clamp(value, writer_min, writer_max),
        _ => 1.0,
    }
}

pub(super) fn print_handler_source() -> String {
    let dir = super::support::repo_root().join("botserver/crates/botsheet/src/handlers");
    let entries = fs::read_dir(&dir).unwrap_or_else(|error| { assert!(false, "{}: {error}", dir.display()); unreachable!() });
    let mut defining = Vec::new();
    for entry in entries {
        let path = entry.unwrap_or_else(|error| { assert!(false, "handler entry: {error:?}"); unreachable!() }).path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); unreachable!() });
        if regex(r"fn handle_print_preview\b").is_match(&source) {
            defining.push(source);
        }
    }
    assert_eq!(
        defining.len(),
        1,
        "exactly one print-preview handler must exist"
    );
    defining.remove(0)
}

