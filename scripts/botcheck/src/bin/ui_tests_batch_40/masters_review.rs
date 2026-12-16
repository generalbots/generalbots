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

pub fn review(state: &MastersState, options: &ReviewOptions) -> Vec<Finding> {
    let deck = deck_size(&options.aspect);
    let mut findings: Vec<Finding> = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();

    let _ = (&state.version, &state.brand.palette, &state.brand.mode, &state.brand.logo_url);
    // Layout and brand findings.
    for layout in &state.layouts {
        let roles_sorted = layout_roles(layout);
        let mut boxes: BTreeMap<String, Geometry> = BTreeMap::new();
        for role in &roles_sorted {
            let Some(box_) = box_of(layout, role) else {
                continue;
            };
            boxes.insert(role.clone(), box_.clone());
            if box_outside(&box_, &deck) {
                let mut finding = default_finding(
                    format!("overflow:{}:{}", layout.id, role),
                    "overflow",
                    "error",
                    "slides-masters-review-overflow",
                    "{layout}: {role} placeholder extends outside the {aspect} slide",
                );
                finding.layout_id = Some(layout.id.clone());
                finding.role = Some(role.clone());
                finding.params.insert("layout".to_string(), layout.name.clone());
                finding.params.insert("role".to_string(), role.clone());
                finding.params.insert("aspect".to_string(), deck.label.clone());
                finding.fix = Some(Fix {
                    kind: "geometry".to_string(),
                    layout_id: Some(layout.id.clone()),
                    role: Some(role.clone()),
                    geometry: Some(clamp_box(&box_, &deck)),
                });
                add_finding(&mut findings, &mut ids, &options.ignored, finding);
            }
        }

        let roles: Vec<String> = roles_sorted
            .iter()
            .filter(|role| boxes.contains_key(*role))
            .cloned()
            .collect();
        for i in 0..roles.len() {
            for j in (i + 1)..roles.len() {
                let a_role = &roles[i];
                let b_role = &roles[j];
                let a = match boxes.get(a_role) {
                    Some(value) => value,
                    None => continue,
                };
                let b = match boxes.get(b_role) {
                    Some(value) => value,
                    None => continue,
                };
                if !overlap(a, b) {
                    continue;
                }
                let (moved_role, moved_box, below) = if a.y <= b.y {
                    (b_role.clone(), b.clone(), a.clone())
                } else {
                    (a_role.clone(), a.clone(), b.clone())
                };
                let new_y = round2(below.y + below.h + GRID);
                let geometry = if new_y + moved_box.h <= deck.h {
                    Some(Geometry {
                        x: moved_box.x,
                        y: new_y,
                        w: moved_box.w,
                        h: moved_box.h,
                    })
                } else {
                    None
                };
                let mut finding = default_finding(
                    format!("collision:{}:{}:{}", layout.id, a_role, b_role),
                    "collision",
                    "error",
                    "slides-masters-review-collision",
                    "{layout}: {a} and {b} placeholders overlap",
                );
                finding.layout_id = Some(layout.id.clone());
                finding.role = Some(a_role.clone());
                finding.params.insert("layout".to_string(), layout.name.clone());
                finding.params.insert("a".to_string(), a_role.clone());
                finding.params.insert("b".to_string(), b_role.clone());
                finding.fix = geometry.map(|geometry| Fix {
                    kind: "geometry".to_string(),
                    layout_id: Some(layout.id.clone()),
                    role: Some(moved_role),
                    geometry: Some(geometry),
                });
                add_finding(&mut findings, &mut ids, &options.ignored, finding);
            }
        }

        let text_roles: Vec<String> = roles
            .iter()
            .filter(|role| {
                matches!(role.as_str(), "title" | "subtitle" | "body")
            })
            .cloned()
            .collect();
        if text_roles.len() > 1 {
            if let Some(dominant) = dominant_start(&text_roles, &boxes) {
                for role in &text_roles {
                    let Some(box_) = boxes.get(role) else {
                        continue;
                    };
                    if (box_.x - dominant).abs() <= TOLERANCE {
                        continue;
                    }
                    let mut finding = default_finding(
                        format!("alignment:{}:{}", layout.id, role),
                        "alignment",
                        "warning",
                        "slides-masters-review-alignment",
                        "{layout}: {role} starts at x={x}, not {margin}",
                    );
                    finding.layout_id = Some(layout.id.clone());
                    finding.role = Some(role.clone());
                    finding.params.insert("layout".to_string(), layout.name.clone());
                    finding.params.insert("role".to_string(), role.clone());
                    finding.params.insert("x".to_string(), box_.x.to_string());
                    finding.params.insert("margin".to_string(), dominant.to_string());
                    finding.fix = Some(Fix {
                        kind: "geometry".to_string(),
                        layout_id: Some(layout.id.clone()),
                        role: Some(role.clone()),
                        geometry: Some(Geometry {
                            x: dominant,
                            y: box_.y,
                            w: box_.w,
                            h: box_.h,
                        }),
                    });
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
            }
        }

        let flat = theme_flat(state, None);
        let mut bindings: Vec<&str> = text_roles.iter().map(|s| s.as_str()).collect();
        bindings.extend(["date", "footer", "number"]);
        for role in bindings {
            let color_key = match role {
                "title" | "body" => "color.dk1",
                "subtitle" | "date" | "footer" | "number" => "color.dk2",
                _ => continue,
            };
            let foreground = match layout.theme_overrides.get(color_key) {
                Some(value) => value.as_str().unwrap_or("").to_string(),
                None => flat
                    .get(color_key)
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string(),
            };
            let background = if !layout.background.is_empty() {
                layout.background.clone()
            } else {
                flat.get("color.lt1")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            let Some(ratio) = contrast(&foreground, &background) else {
                continue;
            };
            if ratio >= MIN_CONTRAST {
                continue;
            }
            let mut finding = default_finding(
                format!("contrast:{}:{}", layout.id, role),
                "contrast",
                "warning",
                "slides-masters-review-contrast",
                "{layout}: {role} contrast {ratio}:1 is below {min}:1",
            );
            finding.layout_id = Some(layout.id.clone());
            finding.role = Some(role.to_string());
            finding.params.insert("layout".to_string(), layout.name.clone());
            finding.params.insert("role".to_string(), role.to_string());
            finding
                .params
                .insert("ratio".to_string(), format!("{ratio:.2}"));
            finding
                .params
                .insert("min".to_string(), MIN_CONTRAST.to_string());
            finding.details = Some(json!({ "ratio": round2(ratio) }));
            add_finding(&mut findings, &mut ids, &options.ignored, finding);
        }
    }

    // Brand font findings.
    let brand = &state.brand;
    let mut allowed: Option<Vec<String>> = None;
    if brand.locked && !brand.fonts.is_empty() {
        allowed = Some(brand.fonts.clone());
    } else if let Some(fonts) = &options.available_fonts {
        allowed = Some(fonts.clone());
    }
    if let Some(allowed_fonts) = allowed {
        if !allowed_fonts.is_empty() {
            let mut theme_ids: Vec<String> = state.themes.keys().cloned().collect();
            theme_ids.sort();
            for theme_id in theme_ids {
                let flat = theme_flat(state, Some(&theme_id));
                let theme_name = state
                    .themes
                    .get(&theme_id)
                    .map(|theme| theme.name.clone())
                    .unwrap_or_default();
                for key in ["font.major", "font.minor"] {
                    let font = flat
                        .get(key)
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string();
                    if font.is_empty() {
                        continue;
                    }
                    let ok = allowed_fonts
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(&font));
                    if ok {
                        continue;
                    }
                    let mut finding = default_finding(
                        format!("font:{theme_id}:{key}"),
                        "font",
                        "warning",
                        "slides-masters-review-font",
                        "{theme}: {key} uses “{font}”, which is not in the approved brand fonts",
                    );
                    finding.theme_id = Some(theme_id.clone());
                    finding.params.insert("theme".to_string(), theme_name);
                    finding.params.insert("key".to_string(), key.to_string());
                    finding.params.insert("font".to_string(), font.clone());
                    finding.details = Some(json!({
                        "font": font,
                        "allowed": allowed_fonts.clone()
                    }));
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
            }
        }
    }

    // Slide content findings.
    let mut slide_keys: Vec<String> = state.slides.keys().cloned().collect();
    for key in options.content.keys() {
        if !slide_keys.contains(key) {
            slide_keys.push(key.clone());
        }
    }
    slide_keys.sort_by_key(|key| key.parse::<i64>().unwrap_or(i64::MAX));
    for slide_key in slide_keys {
        let slide = state.slides.get(&slide_key);
        let values: BTreeMap<String, Value> = match options.content.get(&slide_key) {
            Some(Value::Object(map)) => map.clone(),
            _ => BTreeMap::new(),
        };
        let mut layout_opt = layout_for(state, slide);
        if layout_opt.is_none() {
            if let Some(layout_id) = values.get("layoutId").and_then(|v| v.as_str()) {
                layout_opt = state.layouts.iter().find(|layout| layout.id == layout_id);
            }
        }
        let layout = layout_opt.or_else(|| state.layouts.first());
        let mut role_keys: Vec<String> = values.keys().cloned().collect();
        role_keys.sort();
        for role in role_keys {
            let Some(value) = values.get(&role) else {
                continue;
            };
            let Some(object) = value.as_object() else {
                continue;
            };
            let src = object
                .get("src")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    object
                        .get("media")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                });
            if let Some(src) = src {
                let mut missing = object.get("missing") == Some(&Value::Bool(true));
                if let Some(media) = &options.media {
                    missing = !media.iter().any(|item| item.as_str() == src);
                }
                if missing {
                    let n = slide_key
                        .parse::<i64>()
                        .map(|value| (value + 1).to_string())
                        .unwrap_or_else(|_| slide_key.clone());
                    let mut finding = default_finding(
                        format!("media:{slide_key}:{role}"),
                        "media",
                        "error",
                        "slides-masters-review-media",
                        "Slide {n}: {role} media “{src}” is missing",
                    );
                    finding.slide_key = Some(slide_key.clone());
                    finding.role = Some(role.clone());
                    finding.params.insert("n".to_string(), n);
                    finding.params.insert("role".to_string(), role.clone());
                    finding.params.insert("src".to_string(), src.to_string());
                    finding.details = Some(json!({ "src": src }));
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
                continue;
            }
            let Some(text) = object.get("text").and_then(|v| v.as_str()) else {
                continue;
            };
            let box_ = layout
                .and_then(|layout| box_of(layout, &role))
                .unwrap_or(Geometry {
                    x: 60.0,
                    y: 140.0,
                    w: 840.0,
                    h: 340.0,
                });
            let font_size = object
                .get("fontSize")
                .and_then(|v| v.as_f64())
                .filter(|value| *value > 0.0)
                .unwrap_or(18.0);
            let fit = text_fit(text, box_.w, box_.h, font_size);
            if !fit.overflow {
                continue;
            }
            let n = slide_key
                .parse::<i64>()
                .map(|value| (value + 1).to_string())
                .unwrap_or_else(|_| slide_key.clone());
            let mut finding = default_finding(
                format!("content-overflow:{slide_key}:{role}"),
                "content-overflow",
                "error",
                "slides-masters-review-content-overflow",
                "Slide {n}: {role} text needs {needed}px in a {available}px box — split the content or enlarge the box; the font size is unchanged",
            );
            finding.slide_key = Some(slide_key.clone());
            finding.role = Some(role.clone());
            finding.params.insert("n".to_string(), n);
            finding.params.insert("role".to_string(), role.clone());
            finding
                .params
                .insert("needed".to_string(), fit.needed_height.to_string());
            finding
                .params
                .insert("available".to_string(), fit.available_height.to_string());
            finding.details = Some(json!({
                "lines": fit.lines,
                "neededHeight": fit.needed_height,
                "availableHeight": fit.available_height,
                "overflow": fit.overflow,
                "fontSize": fit.font_size,
                "shrinksFont": fit.shrinks_font
            }));
            add_finding(&mut findings, &mut ids, &options.ignored, finding);
        }
    }

    findings.sort_by(|a, b| {
        let a_error = a.severity == "error";
        let b_error = b.severity == "error";
        if a_error != b_error {
            if a_error {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        } else {
            a.id.cmp(&b.id)
        }
    });
    findings
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub total: usize,
    pub errors: usize,
    pub warnings: usize,
}

pub fn summary(findings: &[Finding]) -> Summary {
    let mut out = Summary {
        total: findings.len(),
        errors: 0,
        warnings: 0,
    };
    for finding in findings {
        if finding.severity == "error" {
            out.errors += 1;
        } else {
            out.warnings += 1;
        }
    }
    out
}

pub fn apply_suggestion(engine: &mut Engine, finding: &Finding) -> bool {
    let Some(fix) = &finding.fix else {
        return false;
    };
    if fix.kind != "geometry" {
        return false;
    }
    let (Some(layout_id), Some(role), Some(geometry)) =
        (&fix.layout_id, &fix.role, &fix.geometry)
    else {
        return false;
    };
    engine.set_placeholder(layout_id, role, geometry.clone());
    true
}

pub fn role_finding<'a>(findings: &'a [Finding], kind: &str) -> Vec<&'a Finding> {
    findings.iter().filter(|item| item.kind == kind).collect()
}
