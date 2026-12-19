//! Pure timeline/patch helpers mirrored from `15_anim_engine.js`.

use super::anim_state_model::Effect;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct TimelineItem {
    pub effect: Effect,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
}

impl TimelineItem {
    pub fn to_value(&self) -> Value {
        json!({
            "effect": self.effect.to_value(),
            "start": self.start,
            "end": self.end,
            "duration": self.duration
        })
    }
}

pub fn timeline(list: &[Effect]) -> Vec<TimelineItem> {
    let mut out: Vec<TimelineItem> = Vec::new();
    let mut group_end = 0.0f64;
    let mut prev_start = 0.0f64;
    let mut prev_end = 0.0f64;
    for (index, fx) in list.iter().enumerate() {
        let dur = if fx.duration.is_finite() { fx.duration.max(0.0) } else { 0.0 };
        let delay = if fx.delay.is_finite() { fx.delay.max(0.0) } else { 0.0 };
        let start = if fx.start == "with" {
            prev_start + delay
        } else if fx.start == "after" {
            prev_end + delay
        } else {
            group_end + delay
        };
        let end = start + dur;
        out.push(TimelineItem { effect: fx.clone(), start, end, duration: dur });
        prev_start = start;
        prev_end = end;
        if fx.start == "click" || index == 0 {
            group_end = end;
        } else {
            group_end = group_end.max(end);
        }
    }
    out
}

pub fn total_of(list: &[Effect]) -> f64 {
    let mut max = 0.0f64;
    for item in timeline(list) {
        max = max.max(item.end);
    }
    max
}

fn ease(p: f64, name: &str) -> f64 {
    if name == "linear" {
        return p;
    }
    if name == "ease-in" {
        return p * p;
    }
    if name == "ease-out" {
        return 1.0 - (1.0 - p) * (1.0 - p);
    }
    if name == "ease-in-out" {
        return if p < 0.5 {
            2.0 * p * p
        } else {
            1.0 - (-2.0 * p + 2.0) * (-2.0 * p + 2.0) / 2.0
        };
    }
    p * p * (3.0 - 2.0 * p)
}

fn vec_delta(fx: &Effect, p: f64) -> (f64, f64) {
    let dir = if fx.direction.is_empty() { "left" } else { fx.direction.as_str() };
    let d = if fx.effect == "fly-out" || fx.effect == "fly" { 60.0 } else { 40.0 };
    let sx = if dir == "left" { -d } else if dir == "right" { d } else { 0.0 };
    let sy = if dir == "up" { -d } else if dir == "down" { d } else { 0.0 };
    (sx * (1.0 - p), sy * (1.0 - p))
}

fn path_point(fx: &Effect, p: f64) -> (f64, f64) {
    let path = &fx.path;
    let q = 1.0 - p;
    let x = q * q * path.x1 + 2.0 * q * p * path.cx + p * p * path.x2;
    let y = q * q * path.y1 + 2.0 * q * p * path.cy + p * p * path.y2;
    (x * 100.0, y * 100.0)
}

fn format_num(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

pub fn patch_for(fx: &Effect, p: f64, mode: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let cat = if fx.category.is_empty() { "entrance" } else { fx.category.as_str() };
    let id = fx.effect.as_str();
    if mode == "initial" {
        if cat == "entrance" {
            out.insert("opacity".to_string(), "0".to_string());
        } else if cat == "motion" {
            let (x, y) = path_point(fx, 0.0);
            out.insert(
                "transform".to_string(),
                format!("translate({}px,{}px)", format_num(x), format_num(y)),
            );
        }
        return out;
    }
    if mode == "final" || p >= 1.0 {
        if cat == "exit" {
            out.insert("opacity".to_string(), "0".to_string());
        } else if cat == "motion" {
            let (x, y) = path_point(fx, 1.0);
            out.insert(
                "transform".to_string(),
                format!("translate({}px,{}px)", format_num(x), format_num(y)),
            );
        }
        return out;
    }
    let eased = ease(p, &fx.easing);
    if cat == "entrance" {
        if id == "fly" || id == "wipe" {
            let (x, y) = vec_delta(fx, eased);
            out.insert("opacity".to_string(), format_num(eased));
            out.insert(
                "transform".to_string(),
                format!("translate({}px,{}px)", format_num(x), format_num(y)),
            );
        } else if id == "zoom" {
            out.insert("opacity".to_string(), format_num(eased));
            out.insert("transform".to_string(), format!("scale({})", format_num(0.4 + 0.6 * eased)));
        } else {
            out.insert("opacity".to_string(), format_num(eased));
        }
    } else if cat == "exit" {
        if id == "fly-out" || id == "wipe" {
            let (x, y) = vec_delta(fx, eased);
            out.insert("opacity".to_string(), format_num(1.0 - eased));
            out.insert(
                "transform".to_string(),
                format!("translate({}px,{}px)", format_num(-x), format_num(-y)),
            );
        } else {
            out.insert("opacity".to_string(), format_num(1.0 - eased));
        }
    } else if cat == "emphasis" {
        let amount = (eased * std::f64::consts::PI).sin();
        if id == "spin" {
            out.insert("transform".to_string(), format!("rotate({}deg)", format_num(amount * 360.0)));
        } else if id == "grow" {
            out.insert("transform".to_string(), format!("scale({})", format_num(1.0 + 0.25 * amount)));
        } else {
            out.insert("transform".to_string(), format!("scale({})", format_num(1.0 + 0.08 * amount)));
        }
    } else if cat == "motion" {
        let (x, y) = path_point(fx, eased);
        out.insert(
            "transform".to_string(),
            format!("translate({}px,{}px)", format_num(x), format_num(y)),
        );
    }
    out
}

