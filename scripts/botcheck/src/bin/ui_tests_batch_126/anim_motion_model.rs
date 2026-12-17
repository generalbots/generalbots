//! Rust mirror of `slides/modules/16b_anim_motion.js` motion-path editor.

use super::anim_state_model::MotionPath;

pub const GUIDE: f64 = 0.25;

pub struct MotionDot {
    pub point: String,
    pub keydown_handlers: usize,
}

pub struct MotionEditor {
    pub points: MotionPath,
    pub snap: bool,
    pub dots: Vec<MotionDot>,
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn clamp(value: f64) -> f64 {
    value.max(0.0).min(1.0)
}

fn snap(value: f64, on: bool) -> f64 {
    if on {
        js_round(value / GUIDE) * GUIDE
    } else {
        js_round(value * 100.0) / 100.0
    }
}

impl MotionEditor {
    pub fn new(points: MotionPath) -> Self {
        let dots = ["start", "control", "end"]
            .iter()
            .map(|key| MotionDot { point: (*key).to_string(), keydown_handlers: 1 })
            .collect();
        MotionEditor { points, snap: true, dots }
    }

    pub fn dot(&self, point: &str) -> Option<&MotionDot> {
        self.dots.iter().find(|dot| dot.point == point)
    }

    pub fn coords(&self, key: &str) -> (f64, f64) {
        if key == "start" {
            (self.points.x1, self.points.y1)
        } else if key == "control" {
            (self.points.cx, self.points.cy)
        } else {
            (self.points.x2, self.points.y2)
        }
    }

    fn set_coords(&mut self, key: &str, x: f64, y: f64) {
        if key == "start" {
            self.points.x1 = x;
            self.points.y1 = y;
        } else if key == "control" {
            self.points.cx = x;
            self.points.cy = y;
        } else {
            self.points.x2 = x;
            self.points.y2 = y;
        }
    }

    pub fn keydown(&mut self, point: &str, key: &str, shift: bool) -> bool {
        if self.dot(point).is_none() {
            return false;
        }
        let step = if shift { GUIDE } else { 0.05 };
        let (mut x, mut y) = self.coords(point);
        if key == "ArrowLeft" {
            x = clamp(x - step);
        } else if key == "ArrowRight" {
            x = clamp(x + step);
        } else if key == "ArrowUp" {
            y = clamp(y - step);
        } else if key == "ArrowDown" {
            y = clamp(y + step);
        } else {
            return false;
        }
        self.set_coords(point, snap(x, self.snap), snap(y, self.snap));
        true
    }
}
