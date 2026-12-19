use super::masters_model::{layout_for, Engine, Geometry, Layout, MastersState, ROLES};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const MIN_CONTRAST: f64 = 4.5;
const GRID: f64 = 8.0;
const TOLERANCE: f64 = 2.0;

#[derive(Clone, Debug)]
pub struct DeckSize {
    pub w: f64,
    pub h: f64,
    pub label: String,
}

pub fn deck_size(aspect: &str) -> DeckSize {
    match aspect {
        "4:3" => DeckSize {
            w: 720.0,
            h: 540.0,
            label: "4:3".to_string(),
        },
        _ => DeckSize {
            w: 960.0,
            h: 540.0,
            label: "16:9".to_string(),
        },
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub kind: String,
    pub layout_id: Option<String>,
    pub role: Option<String>,
    pub geometry: Option<Geometry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub id: String,
    pub kind: String,
    pub severity: String,
    pub layout_id: Option<String>,
    pub slide_key: Option<String>,
    pub role: Option<String>,
    pub theme_id: Option<String>,
    pub message_key: String,
    pub fallback: String,
    pub params: BTreeMap<String, String>,
    pub details: Option<Value>,
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, Default)]
pub struct ReviewOptions {
    pub aspect: String,
    pub ignored: BTreeSet<String>,
    pub content: BTreeMap<String, Value>,
    pub media: Option<Vec<String>>,
    pub available_fonts: Option<Vec<String>>,
}

pub fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn parse_color(value: &str) -> Option<[f64; 3]> {
    let text = value.trim();
    let hex_re = Regex::new(r"(?i)^#([0-9a-f]{3}|[0-9a-f]{6})$").ok()?;
    if let Some(caps) = hex_re.captures(text) {
        let raw = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let hex = if raw.len() == 3 {
            let bytes = raw.as_bytes();
            format!(
                "{}{}{}{}{}{}",
                bytes[0] as char,
                bytes[0] as char,
                bytes[1] as char,
                bytes[1] as char,
                bytes[2] as char,
                bytes[2] as char
            )
        } else {
            raw.to_string()
        };
        let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f64;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f64;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f64;
        return Some([r, g, b]);
    }
    let rgb_re = Regex::new(r"(?i)rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)").ok()?;
    let caps = rgb_re.captures(text)?;
    let r = caps.get(1)?.as_str().parse::<f64>().ok()?;
    let g = caps.get(2)?.as_str().parse::<f64>().ok()?;
    let b = caps.get(3)?.as_str().parse::<f64>().ok()?;
    Some([r, g, b])
}

pub fn luminance(rgb: [f64; 3]) -> f64 {
    let channels = rgb.map(|channel| {
        let value = channel / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}

pub fn contrast(foreground: &str, background: &str) -> Option<f64> {
    let a = parse_color(foreground)?;
    let b = parse_color(background)?;
    let la = luminance(a);
    let lb = luminance(b);
    Some((la.max(lb) + 0.05) / (la.min(lb) + 0.05))
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextFit {
    pub lines: i64,
    pub needed_height: f64,
    pub available_height: f64,
    pub overflow: bool,
    pub font_size: f64,
    pub shrinks_font: bool,
}

pub fn text_fit(text: &str, width: f64, height: f64, font_size: f64) -> TextFit {
    let font = if font_size > 0.0 { font_size } else { 18.0 };
    let line_height = 1.2;
    let char_width_ratio = 0.55;
    let box_w = width.max(1.0);
    let box_h = height.max(1.0);
    let per_line = (box_w / (font * char_width_ratio)).floor().max(1.0);
    let mut lines: i64 = 0;
    for paragraph in text.split('\n') {
        let len = paragraph.chars().count() as f64;
        lines += (len / per_line).ceil().max(1.0) as i64;
    }
    let needed = lines as f64 * font * line_height;
    TextFit {
        lines,
        needed_height: round2(needed),
        available_height: round2(box_h),
        overflow: needed > box_h + 0.5,
        font_size: font,
        shrinks_font: false,
    }
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

fn box_of(layout: &Layout, role: &str) -> Option<Geometry> {
    let geometry = layout.placeholders.get(role)?;
    if !finite(geometry.x)
        || !finite(geometry.y)
        || !finite(geometry.w)
        || !finite(geometry.h)
    {
        return None;
    }
    if geometry.w <= 0.0 || geometry.h <= 0.0 {
        return None;
    }
    Some(geometry.clone())
}

fn clamp_box(geometry: &Geometry, deck: &DeckSize) -> Geometry {
    let w = geometry.w.min(deck.w - GRID * 2.0).max(GRID);
    let h = geometry.h.min(deck.h - GRID * 2.0).max(GRID);
    let x = geometry.x.max(GRID).min(deck.w - GRID - w);
    let y = geometry.y.max(GRID).min(deck.h - GRID - h);
    Geometry {
        x: round2((x / GRID).round() * GRID),
        y: round2((y / GRID).round() * GRID),
        w: round2(w),
        h: round2(h),
    }
}

fn box_outside(box_: &Geometry, deck: &DeckSize) -> bool {
    box_.x < 0.0
        || box_.y < 0.0
        || box_.x + box_.w > deck.w + TOLERANCE
        || box_.y + box_.h > deck.h + TOLERANCE
}

fn overlap(a: &Geometry, b: &Geometry) -> bool {
    let width = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let height = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    width > TOLERANCE && height > TOLERANCE
}

fn role_order(role: &str) -> usize {
    ROLES
        .iter()
        .position(|name| *name == role)
        .unwrap_or(ROLES.len())
}

fn layout_roles(layout: &Layout) -> Vec<String> {
    let mut roles: Vec<String> = layout
        .placeholders
        .keys()
        .filter(|role| role_order(role) < ROLES.len())
        .cloned()
        .collect();
    roles.sort_by(|a, b| {
        role_order(a)
            .cmp(&role_order(b))
            .then_with(|| a.cmp(b))
    });
    roles
}

fn dominant_start(roles: &[String], boxes: &BTreeMap<String, Geometry>) -> Option<f64> {
    let mut best: Option<(f64, usize)> = None;
    for candidate in roles {
        let Some(candidate_box) = boxes.get(candidate) else {
            continue;
        };
        let count = roles
            .iter()
            .filter(|other| match boxes.get(*other) {
                Some(other_box) => (other_box.x - candidate_box.x).abs() <= TOLERANCE,
                None => false,
            })
            .count();
        let replace = match best {
            None => true,
            Some((best_x, best_count)) => {
                count > best_count || (count == best_count && candidate_box.x < best_x)
            }
        };
        if replace {
            best = Some((candidate_box.x, count));
        }
    }
    best.map(|(x, _)| x)
}

fn default_finding(
    id: String,
    kind: &str,
    severity: &str,
    message_key: &str,
    fallback: &str,
) -> Finding {
    Finding {
        id,
        kind: kind.to_string(),
        severity: severity.to_string(),
        layout_id: None,
        slide_key: None,
        role: None,
        theme_id: None,
        message_key: message_key.to_string(),
        fallback: fallback.to_string(),
        params: BTreeMap::new(),
        details: None,
        fix: None,
    }
}

fn theme_flat(state: &MastersState, theme_id: Option<&str>) -> BTreeMap<String, Value> {
    let id = theme_id.unwrap_or(state.default_theme_id.as_str());
    match state.themes.get(id) {
        Some(theme) => theme.flat.clone(),
        None => BTreeMap::new(),
    }
}

fn add_finding(
    findings: &mut Vec<Finding>,
    ids: &mut BTreeSet<String>,
    ignored: &BTreeSet<String>,
    finding: Finding,
) {
    if ignored.contains(&finding.id) {
        return;
    }
    if ids.insert(finding.id.clone()) {
        findings.push(finding);
    }
}

#[path = "masters_review/part2.rs"]
mod part2;

pub use self::part2::*;
