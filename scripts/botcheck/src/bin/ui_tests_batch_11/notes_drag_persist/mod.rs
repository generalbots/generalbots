use std::collections::{BTreeMap, HashMap, HashSet};

use regex::Regex;
use serde_json::{json, Map, Value};

pub const KEY: &str = "gb-sticky-notes";
pub const CARD_W: f64 = 220.0;
pub const CARD_H: f64 = 140.0;
pub const PAD: f64 = 16.0;
pub const GAP: f64 = 12.0;
pub const MAX_ROWS: i32 = 60;
pub const GRID: f64 = 20.0;
pub const THRESHOLD: f64 = 6.0;

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn round(value: f64) -> f64 {
    js_round(value).max(0.0)
}

fn clamp(value: f64) -> f64 {
    value.max(0.0)
}

fn fmt_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}


include!("model.rs");
include!("placement.rs");
include!("engine.rs");


#[cfg(test)]
#[path = "tests.rs"]
mod tests;
