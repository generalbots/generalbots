//! Animation/transition mapping and deck-data helpers for #3410.

use std::collections::{BTreeMap, HashMap};
use serde_json::{json, Value};
use super::common::translate;
use super::t3410_mapping::*;

#[derive(Clone, Default)]
pub(super) struct SlideData {
    pub(super) effects: Vec<AnimEffect>,
    pub(super) transition: Option<Transition>,
}

#[derive(Clone)]
pub(super) struct Snapshot {
    pub(super) slides: BTreeMap<String, SlideData>,
    pub(super) default_transition: Transition,
    pub(super) reduce_motion: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ApiRequest {
    pub(super) url: String,
    pub(super) body: Value,
}

pub(super) struct SlidesAnimation {
    pub(super) slides: BTreeMap<String, SlideData>,
    pub(super) default_transition: Transition,
    pub(super) reduce_motion: bool,
    pub(super) undo_history: Vec<Snapshot>,
    pub(super) redo_history: Vec<Snapshot>,
    pub(super) synced: bool,
    pub(super) status: String,
    pub(super) requests: Vec<ApiRequest>,
    pub(super) store: HashMap<String, String>,
    pub(super) dom_elements: Vec<String>,
    pub(super) deck_id: String,
    pub(super) slide_index: usize,
}

impl SlidesAnimation {
    pub(super) fn new() -> Self {
        Self {
            slides: BTreeMap::new(),
            default_transition: default_transition(),
            reduce_motion: false,
            undo_history: Vec::new(),
            redo_history: Vec::new(),
            synced: false,
            status: "local".to_string(),
            requests: Vec::new(),
            store: HashMap::new(),
            dom_elements: vec!["el1".to_string()],
            deck_id: "deck1".to_string(),
            slide_index: 0,
        }
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot {
            slides: self.slides.clone(),
            default_transition: self.default_transition.clone(),
            reduce_motion: self.reduce_motion,
        }
    }

    pub(super) fn remember(&mut self) {
        self.undo_history.push(self.snapshot());
        if self.undo_history.len() > 50 {
            self.undo_history.remove(0);
        }
        self.redo_history.clear();
    }

    pub(super) fn save_local(&mut self) {
        let slides: serde_json::Map<String, Value> = self
            .slides
            .iter()
            .map(|(key, data)| {
                let effects: Vec<Value> = data
                    .effects
                    .iter()
                    .map(|fx| json!({
                        "id": fx.id,
                        "elementId": fx.element_id,
                        "effect": fx.effect,
                        "category": fx.category,
                        "duration": fx.duration_ms,
                        "delay": fx.delay_ms,
                        "easing": fx.easing,
                        "start": fx.start,
                        "direction": fx.direction,
                        "levels": fx.levels,
                    }))
                    .collect();
                (key.clone(), json!({"effects": effects, "transition": Value::Null}))
            })
            .collect();
        let state = json!({
            "slides": Value::Object(slides),
            "defaultTransition": self.default_transition.kind,
            "reduceMotion": self.reduce_motion,
        });
        let key = format!("slides:anim:v1:{}", self.deck_id);
        self.store.insert(key, state.to_string());
    }

    pub(super) fn effects(&self) -> Vec<AnimEffect> {
        self.slides
            .get(&self.slide_index.to_string())
            .map(|slide| slide.effects.clone())
            .unwrap_or_default()
    }

    pub(super) fn hydrate(&mut self, presentation: &Value) {
        let mut from_server: BTreeMap<String, SlideData> = BTreeMap::new();
        let mut default_from_server = default_transition();
        if let Some(slides) = presentation.get("slides").and_then(Value::as_array) {
            for (index, slide) in slides.iter().enumerate() {
                let mut found = Vec::new();
                if let Some(elements) = slide.get("elements").and_then(Value::as_array) {
                    for element in elements {
                        let element_id = element.get("id").and_then(Value::as_str).unwrap_or("");
                        if let Some(animations) = element.get("animations").and_then(Value::as_array) {
                            for (order, animation) in animations.iter().enumerate() {
                                found.push(from_server_animation(animation, element_id, order));
                            }
                        }
                    }
                }
                let transition = match slide.get("transition_config") {
                    Some(config) if config.is_object() => Some(from_server_transition(config)),
                    _ => match slide.get("transition") {
                        Some(legacy) if legacy.is_object() => {
                            let adapted = json!({
                                "transition_type": legacy.get("transition_type").cloned().unwrap_or(Value::Null),
                                "duration": legacy.get("duration").cloned().unwrap_or(Value::Null),
                                "direction": legacy.get("direction").cloned().unwrap_or(Value::Null),
                                "advance_on_click": true,
                            });
                            Some(from_server_transition(&adapted))
                        }
                        _ => None,
                    },
                };
                if !found.is_empty() || transition.is_some() {
                    from_server.insert(
                        index.to_string(),
                        SlideData { effects: found, transition: transition.clone() },
                    );
                }
                if index == 0 {
                    if let Some(transition) = transition {
                        default_from_server = transition;
                    }
                }
            }
        }
        let draft = self.load_for(&self.deck_id);
        let unsaved_draft = local_has_data(draft.as_ref())
            && draft.as_ref().and_then(|d| d.get("updatedAt").and_then(Value::as_f64)).unwrap_or(0.0)
                > draft.as_ref().and_then(|d| d.get("lastSavedAt").and_then(Value::as_f64)).unwrap_or(0.0);
        if (!has_deck_animation_data(presentation) || unsaved_draft) && local_has_data(draft.as_ref()) {
            if let Some(draft) = draft {
                self.slides = draft_slides(&draft);
                self.synced = true;
                self.clear_history();
                self.save_local();
                self.status = "local".to_string();
                return;
            }
        }
        self.slides = from_server;
        self.default_transition = default_from_server;
        self.synced = true;
        self.clear_history();
        self.save_local();
        self.status = "saved".to_string();
    }

    pub(super) fn load_for(&self, id: &str) -> Option<Value> {
        let key = format!("slides:anim:v1:{}", if id.is_empty() { "current" } else { id });
        let raw = self.store.get(&key)?;
        serde_json::from_str(raw).ok()
    }

    pub(super) fn clear_history(&mut self) {
        self.undo_history.clear();
        self.redo_history.clear();
    }

    pub(super) fn fresh_effect(id: &str, element_id: Option<&str>) -> AnimEffect {
        let category = effect_category(id).unwrap_or("entrance");
        AnimEffect {
            id: format!("fx_{}_{}", if id.is_empty() { "fx" } else { id }, 0),
            element_id: element_id.map(str::to_string),
            effect: id.to_string(),
            category: category.to_string(),
            duration_ms: if category == "motion" { 800.0 } else { 500.0 },
            delay_ms: 0.0,
            easing: "ease".to_string(),
            start: "click".to_string(),
            direction: "left".to_string(),
            levels: Vec::new(),
        }
    }

    pub(super) fn add_effect(&mut self, id: &str, element_id: &str) {
        self.remember();
        let fx = Self::fresh_effect(id, Some(element_id));
        let key = self.slide_index.to_string();
        self.slides.entry(key).or_default().effects.push(fx);
        self.save_local();
    }

    pub(super) fn undo(&mut self) -> bool {
        let previous = match self.undo_history.pop() {
            Some(value) => value,
            None => return false,
        };
        self.redo_history.push(self.snapshot());
        self.slides = previous.slides;
        self.default_transition = previous.default_transition;
        self.reduce_motion = previous.reduce_motion;
        self.save_local();
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        let next = match self.redo_history.pop() {
            Some(value) => value,
            None => return false,
        };
        self.undo_history.push(self.snapshot());
        self.slides = next.slides;
        self.default_transition = next.default_transition;
        self.reduce_motion = next.reduce_motion;
        self.save_local();
        true
    }

    pub(super) fn persist_now(&mut self) {
        if !self.synced || self.deck_id.is_empty() || self.deck_id == "current" {
            return;
        }
        let list = self.effects();
        let mut by_element: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for element in &self.dom_elements {
            by_element.insert(element.clone(), Vec::new());
        }
        for fx in &list {
            if let Some(element_id) = &fx.element_id {
                if let Some(bucket) = by_element.get_mut(element_id) {
                    let server = to_server_animation(fx);
                    bucket.push(json!({
                        "animation_type": server.animation_type,
                        "trigger": server.trigger,
                        "duration": server.duration,
                        "delay": server.delay,
                        "direction": server.direction,
                    }));
                }
            }
        }
        let requests: Vec<ApiRequest> = by_element
            .iter()
            .map(|(element_id, animations)| ApiRequest {
                url: "/api/slides/element/update".to_string(),
                body: json!({
                    "presentation_id": self.deck_id,
                    "slide_index": self.slide_index,
                    "element_id": element_id,
                    "action": "set_animations",
                    "animations": animations,
                }),
            })
            .collect();
        if requests.is_empty() {
            self.status = "saved".to_string();
            return;
        }
        self.requests.extend(requests);
        self.save_local();
        self.status = "saved".to_string();
    }
}

pub(super) fn local_has_data(draft: Option<&Value>) -> bool {
    let slides = match draft.and_then(|value| value.get("slides")).and_then(Value::as_object) {
        Some(value) => value,
        None => return false,
    };
    slides.values().any(|slide| {
        let effects = slide
            .get("effects")
            .and_then(Value::as_array)
            .map(|items| !items.is_empty())
            .unwrap_or(false);
        effects || truthy(slide.get("transition"))
    })
}

pub(super) fn draft_slides(draft: &Value) -> BTreeMap<String, SlideData> {
    let mut slides = BTreeMap::new();
    if let Some(map) = draft.get("slides").and_then(Value::as_object) {
        for (key, slide) in map {
            let mut effects = Vec::new();
            if let Some(list) = slide.get("effects").and_then(Value::as_array) {
                for fx in list {
                    effects.push(AnimEffect {
                        id: fx.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                        element_id: fx.get("elementId").and_then(Value::as_str).map(str::to_string),
                        effect: fx.get("effect").and_then(Value::as_str).unwrap_or("fade").to_string(),
                        category: fx.get("category").and_then(Value::as_str).unwrap_or("entrance").to_string(),
                        duration_ms: fx.get("duration").and_then(Value::as_f64).unwrap_or(500.0),
                        delay_ms: fx.get("delay").and_then(Value::as_f64).unwrap_or(0.0),
                        easing: fx.get("easing").and_then(Value::as_str).unwrap_or("ease").to_string(),
                        start: fx.get("start").and_then(Value::as_str).unwrap_or("click").to_string(),
                        direction: fx.get("direction").and_then(Value::as_str).unwrap_or("left").to_string(),
                        levels: Vec::new(),
                    });
                }
            }
            slides.insert(key.clone(), SlideData { effects, transition: None });
        }
    }
    slides
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ExportEvent {
    pub(super) kind: String,
    pub(super) title: Option<String>,
    pub(super) message: Option<String>,
    pub(super) level: Option<String>,
}

pub(super) fn run_export(slides: &BTreeMap<String, SlideData>, format: &str) -> Vec<ExportEvent> {
    let mut events = Vec::new();
    let has_data = slides.values().any(|slide| !slide.effects.is_empty() || slide.transition.is_some());
    if format != "pptx" && has_data {
        let title = translate("action-export", Some("Export"), &[]);
        let message = translate(
            "slides-export-animations-omitted",
            Some("Animation timing and slide transitions are included in PPTX; this export format does not include them."),
            &[],
        );
        events.push(ExportEvent {
            kind: "toast".to_string(),
            title: Some(title),
            message: Some(message),
            level: Some("warn".to_string()),
        });
    }
    events.push(ExportEvent {
        kind: "fetch".to_string(),
        title: None,
        message: None,
        level: None,
    });
    events
}

