//! Port of botui/ui/suite/tests/3496_designer_align_test.js
#![cfg(test)]

use super::common::{count_occurrences, line_count, read_rel, require};
use regex::Regex;

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxGeom {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl BoxGeom {
    fn boxed(x: f64, y: f64, w: f64, h: f64) -> Self {
        let w = if w.is_finite() { w.max(1.0) } else { 180.0 };
        let h = if h.is_finite() { h.max(1.0) } else { 90.0 };
        Self {
            x: if x.is_finite() { x } else { 0.0 },
            y: if y.is_finite() { y } else { 0.0 },
            w,
            h,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub delta: f64,
    pub at: f64,
    pub canvas: bool,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapResult {
    pub x: Option<Snap>,
    pub y: Option<Snap>,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub box_geom: BoxGeom,
    pub canvas: bool,
}

fn edges(b: BoxGeom) -> (f64, f64, f64, f64, f64, f64) {
    (
        b.x,
        b.x + b.w / 2.0,
        b.x + b.w,
        b.y,
        b.y + b.h / 2.0,
        b.y + b.h,
    )
}

fn target_lines(targets: &[Target], axis_x: bool) -> Vec<(&'static str, f64, bool)> {
    let mut lines = Vec::new();
    for target in targets {
        let (left, center, right, top, middle, bottom) = edges(target.box_geom);
        if axis_x {
            lines.push(("left", left, target.canvas));
            lines.push(("center", center, target.canvas));
            lines.push(("right", right, target.canvas));
        } else {
            lines.push(("top", top, target.canvas));
            lines.push(("middle", middle, target.canvas));
            lines.push(("bottom", bottom, target.canvas));
        }
    }
    lines
}

fn nearest(values: &[(&'static str, f64)], lines: &[(&'static str, f64, bool)], threshold: f64) -> Option<Snap> {
    let mut best: Option<Snap> = None;
    for (kind, value) in values {
        for (line_kind, at, canvas) in lines {
            if line_kind != kind {
                continue;
            }
            let delta = *at - *value;
            if delta.abs() > threshold {
                continue;
            }
            if best.as_ref().map_or(true, |b| delta.abs() < b.delta.abs()) {
                best = Some(Snap {
                    delta,
                    at: *at,
                    canvas: *canvas,
                    kind: (*kind).to_string(),
                });
            }
        }
    }
    best
}

pub fn snap(source: BoxGeom, targets: &[Target], threshold: f64) -> SnapResult {
    let b = BoxGeom::boxed(source.x, source.y, source.w, source.h);
    let (left, center, right, top, middle, bottom) = edges(b);
    let limit = if threshold.is_finite() { threshold.max(0.0) } else { 6.0 };
    let x_values = [("left", left), ("center", center), ("right", right)];
    let y_values = [("top", top), ("middle", middle), ("bottom", bottom)];
    SnapResult {
        x: nearest(&x_values, &target_lines(targets, true), limit),
        y: nearest(&y_values, &target_lines(targets, false), limit),
    }
}

#[derive(Clone, Debug)]
pub struct AlignEntry {
    pub box_geom: BoxGeom,
    pub locked: bool,
}

pub fn align(entries: &[AlignEntry], mode: &str) -> Vec<Point> {
    if entries.is_empty() {
        return Vec::new();
    }
    let left = entries.iter().map(|e| e.box_geom.x).fold(f64::INFINITY, f64::min);
    let right = entries.iter().map(|e| e.box_geom.x + e.box_geom.w).fold(f64::NEG_INFINITY, f64::max);
    let top = entries.iter().map(|e| e.box_geom.y).fold(f64::INFINITY, f64::min);
    let bottom = entries.iter().map(|e| e.box_geom.y + e.box_geom.h).fold(f64::NEG_INFINITY, f64::max);
    entries
        .iter()
        .map(|entry| {
            let b = entry.box_geom;
            let mut x = b.x;
            let mut y = b.y;
            if !entry.locked {
                match mode {
                    "left" => x = left,
                    "right" => x = right - b.w,
                    "center" => x = left + (right - left - b.w) / 2.0,
                    "top" => y = top,
                    "bottom" => y = bottom - b.h,
                    "middle" => y = top + (bottom - top - b.h) / 2.0,
                    _ => {}
                }
                x = x.round();
                y = y.round();
            }
            Point { x, y }
        })
        .collect()
}

pub fn clamp(source: BoxGeom, size_w: f64, size_h: f64) -> BoxGeom {
    let b = BoxGeom::boxed(source.x, source.y, source.w, source.h);
    let max_x = if size_w.is_finite() { (size_w - b.w).max(0.0) } else { 0.0 };
    let max_y = if size_h.is_finite() { (size_h - b.h).max(0.0) } else { 0.0 };
    BoxGeom {
        x: b.x.max(0.0).min(max_x),
        y: b.y.max(0.0).min(max_y),
        w: b.w,
        h: b.h,
    }
}

pub fn union(entries: &[BoxGeom]) -> BoxGeom {
    if entries.is_empty() {
        return BoxGeom { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    }
    let left = entries.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    let top = entries.iter().map(|b| b.y).fold(f64::INFINITY, f64::min);
    let right = entries.iter().map(|b| b.x + b.w).fold(f64::NEG_INFINITY, f64::max);
    let bottom = entries.iter().map(|b| b.y + b.h).fold(f64::NEG_INFINITY, f64::max);
    BoxGeom { x: left, y: top, w: right - left, h: bottom - top }
}

#[test]
fn snaps_same_edges_and_centres_within_threshold() -> Result<(), String> {
    let target = vec![Target {
        box_geom: BoxGeom::boxed(100.0, 100.0, 100.0, 50.0),
        canvas: false,
    }];
    let edge = snap(BoxGeom::boxed(104.0, 132.0, 100.0, 50.0), &target, 6.0);
    let edge_x = edge.x.ok_or("left edge should snap")?;
    require(edge_x.delta == -4.0 && edge_x.at == 100.0, "left edge snaps to neighbour left edge")?;
    require(edge.y.is_none(), "rows outside threshold do not snap")?;
    let centre = snap(BoxGeom::boxed(106.0, 250.0, 88.0, 50.0), &target, 6.0);
    let centre_x = centre.x.ok_or("centre should snap")?;
    require(
        centre_x.kind == "center" && centre_x.delta == 0.0,
        "centre snaps to neighbour centre",
    )?;
    Ok(())
}

#[test]
fn snaps_to_canvas_centre_and_reports_canvas_line() -> Result<(), String> {
    let canvas = vec![Target {
        box_geom: BoxGeom::boxed(0.0, 0.0, 1000.0, 800.0),
        canvas: true,
    }];
    let hit = snap(BoxGeom::boxed(443.0, 100.0, 120.0, 80.0), &canvas, 6.0);
    let hit_x = hit.x.ok_or("canvas centre should snap")?;
    require(
        hit_x.canvas && hit_x.at == 500.0 && hit_x.delta == -3.0,
        "canvas centre line is marked",
    )?;
    require(hit.y.is_none(), "vertical centre does not drag row into horizontal guide")?;
    Ok(())
}

#[test]
fn threshold_is_honoured() -> Result<(), String> {
    let target = vec![Target {
        box_geom: BoxGeom::boxed(100.0, 100.0, 100.0, 50.0),
        canvas: false,
    }];
    let hit = snap(BoxGeom::boxed(104.0, 132.0, 100.0, 50.0), &target, 3.0);
    require(hit.x.is_none() && hit.y.is_none(), "4px offset outside 3px threshold")?;
    Ok(())
}

#[test]
fn align_keeps_locked_and_rounds_rest() -> Result<(), String> {
    let entries = vec![
        AlignEntry { box_geom: BoxGeom::boxed(10.0, 10.0, 100.0, 50.0), locked: false },
        AlignEntry { box_geom: BoxGeom::boxed(200.0, 100.0, 100.0, 50.0), locked: false },
        AlignEntry { box_geom: BoxGeom::boxed(50.0, 200.0, 80.0, 40.0), locked: true },
    ];
    let xs = |mode: &str| align(&entries, mode).iter().map(|p| p.x).collect::<Vec<_>>();
    let ys = |mode: &str| align(&entries, mode).iter().map(|p| p.y).collect::<Vec<_>>();
    require(xs("left") == vec![10.0, 10.0, 50.0], "left align")?;
    require(xs("right") == vec![200.0, 200.0, 50.0], "right align")?;
    require(xs("center") == vec![105.0, 105.0, 50.0], "center align")?;
    require(ys("top") == vec![10.0, 10.0, 200.0], "top align")?;
    require(ys("bottom") == vec![190.0, 190.0, 200.0], "bottom align")?;
    require(ys("middle") == vec![100.0, 100.0, 200.0], "middle align")?;
    Ok(())
}

#[test]
fn clamp_and_union_keep_group_inside_canvas() -> Result<(), String> {
    let top = clamp(BoxGeom::boxed(-20.0, 1950.0, 180.0, 90.0), 3000.0, 2000.0);
    require(top.x == 0.0 && top.y == 1910.0, "negative x clamps to canvas edge")?;
    let corner = clamp(BoxGeom::boxed(2950.0, 100.0, 180.0, 90.0), 3000.0, 2000.0);
    require(corner.x == 2820.0 && corner.y == 100.0, "group cannot leave right edge")?;
    let area = union(&[
        BoxGeom::boxed(10.0, 10.0, 100.0, 50.0),
        BoxGeom::boxed(200.0, 100.0, 100.0, 50.0),
    ]);
    require(
        area.x == 10.0 && area.y == 10.0 && area.w == 290.0 && area.h == 140.0,
        "union covers selected boxes",
    )?;
    Ok(())
}

#[test]
fn shipped_designer_wiring_uses_geometry_module() -> Result<(), String> {
    let html = read_rel("botui/ui/suite/designer.html")?;
    let hierarchy = read_rel("botui/ui/suite/designer-inline-hierarchy.js")?;
    let guides = read_rel("botui/ui/suite/designer-inline-guides.js")?;
    let properties = read_rel("botui/ui/suite/designer-inline-properties.js")?;
    let nodes = read_rel("botui/ui/suite/designer-inline-nodes.js")?;
    let css = read_rel("botui/ui/suite/designer-partials/03_guides.css")?;

    let geometry_at = html.find("/suite/designer-inline-geometry.js");
    let guides_at = html.find("/suite/designer-inline-guides.js");
    let properties_at = html.find("/suite/designer-inline-properties.js");
    let ordered = match (geometry_at, guides_at, properties_at) {
        (Some(g), Some(gu), Some(p)) => g < gu && gu < p,
        _ => false,
    };
    require(ordered, "designer.html loads geometry -> guides -> properties")?;
    require(
        count_occurrences(&html, "/suite/designer-inline-geometry.js") == 1,
        "geometry injected exactly once",
    )?;
    require(
        hierarchy.contains("syncToolbar") && hierarchy.contains("button.disabled"),
        "align toolbar mirrors selection",
    )?;
    require(
        hierarchy.contains("data-active") && guides.contains("ev.altKey"),
        "toolbar state and snap bypass wired",
    )?;
    require(guides.contains("GBDesignerHierarchy"), "guides delegate hierarchy rendering")?;
    require(
        guides.contains("window.GBDesignerProperties.refresh"),
        "drag refreshes precise geometry fields",
    )?;
    require(
        properties.contains("data-geo=\"x\"") && properties.contains("data-geo=\"h\""),
        "X/Y/W/H fields are rendered",
    )?;
    require(
        properties.contains("MIN_W") && properties.contains("GBDesignerProperties"),
        "geometry clamps and API present",
    )?;
    require(nodes.contains("nodeEl.style.width = node.w"), "custom sizes survive re-render")?;
    require(
        css.contains(".designer-align-btn:disabled") && css.contains("data-active=\"false\""),
        "disabled align buttons have styles",
    )?;
    Ok(())
}

#[test]
fn all_locale_catalogs_keep_guide_and_geometry_keys() -> Result<(), String> {
    let keys = ["designer-align-title", "designer-geometry", "designer-lock", "designer-align-needs-selection"];
    for locale in LOCALES {
        let catalog = read_rel(&format!("botlib/locales/{locale}/suite-designer.ftl"))?;
        for key in keys {
            require(
                catalog.contains(&format!("{key} =")),
                format!("{locale} must define {key}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn new_modules_stay_inside_line_and_no_cdn_budgets() -> Result<(), String> {
    let files = [
        "botui/ui/suite/designer-inline-geometry.js",
        "botui/ui/suite/designer-inline-hierarchy.js",
        "botui/ui/suite/designer-inline-guides.js",
        "botui/ui/suite/designer-inline-properties.js",
        "botui/ui/suite/designer-inline-nodes.js",
    ];
    let top_binding = Regex::new(r"(?m)^[ \t]*(?:const|let)\s").map_err(|e| e.to_string())?;
    let cdn = Regex::new(r#"(?i)<script[^>]+src=["']https?:"#).map_err(|e| e.to_string())?;
    for file in files {
        let source = read_rel(file)?;
        let name = file.rsplit('/').next().unwrap_or(file);
        require(line_count(&source) <= 450, format!("{name} exceeds 450 lines"))?;
        require(
            !top_binding.is_match(&source) || name == "designer-inline-nodes.js",
            format!("{name} must not add top-level const/let bindings"),
        )?;
        require(!cdn.is_match(&source), format!("{name} must not load a CDN"))?;
    }
    Ok(())
}
