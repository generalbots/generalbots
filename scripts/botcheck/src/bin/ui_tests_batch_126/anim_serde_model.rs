//! Manual JSON conversion for the animation state mirror (std/serde_json
//! only, no serde derive imports).

use super::anim_state_model::{DeckState, Effect, MotionPath, SlideData, Transition};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn num_of(value: &Value, key: &str, fallback: f64) -> f64 {
    match value.get(key).and_then(Value::as_f64) {
        Some(number) => number,
        None => fallback,
    }
}

fn str_of(value: &Value, key: &str, fallback: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => fallback.to_string(),
    }
}

impl MotionPath {
    pub fn to_value(&self) -> Value {
        json!({
            "x1": self.x1,
            "y1": self.y1,
            "cx": self.cx,
            "cy": self.cy,
            "x2": self.x2,
            "y2": self.y2
        })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        Some(MotionPath {
            x1: num_of(value, "x1", 0.0),
            y1: num_of(value, "y1", 0.0),
            cx: num_of(value, "cx", 0.5),
            cy: num_of(value, "cy", 0.0),
            x2: num_of(value, "x2", 1.0),
            y2: num_of(value, "y2", 0.0),
        })
    }
}

impl Effect {
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "elementId": self.element_id,
            "effect": self.effect,
            "category": self.category,
            "duration": self.duration,
            "delay": self.delay,
            "easing": self.easing,
            "start": self.start,
            "direction": self.direction,
            "path": self.path.to_value(),
            "levels": self.levels
        })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let element_id = match value.get("elementId") {
            Some(Value::String(text)) => Some(text.clone()),
            _ => None,
        };
        let path = match value.get("path").and_then(MotionPath::from_value) {
            Some(path) => path,
            None => MotionPath::default(),
        };
        let mut levels: Vec<i64> = Vec::new();
        if let Some(rows) = value.get("levels").and_then(Value::as_array) {
            for row in rows {
                if let Some(number) = row.as_i64() {
                    levels.push(number);
                }
            }
        }
        Some(Effect {
            id: str_of(value, "id", ""),
            element_id,
            effect: str_of(value, "effect", ""),
            category: str_of(value, "category", ""),
            duration: num_of(value, "duration", 0.0),
            delay: num_of(value, "delay", 0.0),
            easing: str_of(value, "easing", "ease"),
            start: str_of(value, "start", ""),
            direction: str_of(value, "direction", "left"),
            path,
            levels,
        })
    }
}

impl Transition {
    pub fn to_value(&self) -> Value {
        json!({
            "type": self.kind,
            "duration": self.duration,
            "direction": self.direction,
            "easing": self.easing,
            "advance": self.advance,
            "seconds": self.seconds
        })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        Some(Transition {
            kind: str_of(value, "type", "fade"),
            duration: num_of(value, "duration", 500.0),
            direction: str_of(value, "direction", "left"),
            easing: str_of(value, "easing", "ease"),
            advance: str_of(value, "advance", "click"),
            seconds: num_of(value, "seconds", 5.0),
        })
    }
}

impl SlideData {
    pub fn to_value(&self) -> Value {
        let effects: Vec<Value> = self.effects.iter().map(|fx| fx.to_value()).collect();
        let transition = match &self.transition {
            Some(value) => value.to_value(),
            None => Value::Null,
        };
        json!({ "effects": effects, "transition": transition })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let mut effects: Vec<Effect> = Vec::new();
        if let Some(rows) = value.get("effects").and_then(Value::as_array) {
            for row in rows {
                if let Some(fx) = Effect::from_value(row) {
                    effects.push(fx);
                }
            }
        }
        let transition = match value.get("transition") {
            Some(Value::Object(_)) => value.get("transition").and_then(Transition::from_value),
            _ => None,
        };
        Some(SlideData { effects, transition })
    }
}

impl DeckState {
    pub fn to_value(&self) -> Value {
        let mut slides: Map<String, Value> = Map::new();
        for (key, slide) in &self.slides {
            slides.insert(key.clone(), slide.to_value());
        }
        json!({
            "reduceMotion": self.reduce_motion,
            "slides": Value::Object(slides),
            "defaultTransition": self.default_transition.to_value()
        })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let mut slides: BTreeMap<String, SlideData> = BTreeMap::new();
        if let Some(rows) = value.get("slides").and_then(Value::as_object) {
            for (key, row) in rows {
                let slide = match SlideData::from_value(row) {
                    Some(slide) => slide,
                    None => SlideData { effects: Vec::new(), transition: None },
                };
                slides.insert(key.clone(), slide);
            }
        }
        let default_transition = match value.get("defaultTransition").and_then(Transition::from_value) {
            Some(transition) => transition,
            None => Transition::fade(),
        };
        let reduce_motion = match value.get("reduceMotion").and_then(Value::as_bool) {
            Some(flag) => flag,
            None => false,
        };
        Some(DeckState { reduce_motion, slides, default_transition })
    }
}
