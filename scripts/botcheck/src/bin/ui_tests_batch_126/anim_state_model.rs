//! Rust mirror of `slides/modules/14_anim_state.js` (catalog, deck state,
//! authoring API, transitions and reduce-motion storage).

use serde_json::Value;
use std::collections::BTreeMap;

pub struct EffectDef {
    pub id: &'static str,
    pub cat: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
}

pub const EFFECTS: [EffectDef; 13] = [
    EffectDef { id: "fade", cat: "entrance", key: "slides-anim-fx-fade", fallback: "Fade" },
    EffectDef { id: "fly", cat: "entrance", key: "slides-anim-fx-fly", fallback: "Fly in" },
    EffectDef { id: "wipe", cat: "entrance", key: "slides-anim-fx-wipe", fallback: "Wipe" },
    EffectDef { id: "zoom", cat: "entrance", key: "slides-anim-fx-zoom", fallback: "Zoom" },
    EffectDef { id: "pulse", cat: "emphasis", key: "slides-anim-fx-pulse", fallback: "Pulse" },
    EffectDef { id: "spin", cat: "emphasis", key: "slides-anim-fx-spin", fallback: "Spin" },
    EffectDef { id: "grow", cat: "emphasis", key: "slides-anim-fx-grow", fallback: "Grow and shrink" },
    EffectDef { id: "fade-out", cat: "exit", key: "slides-anim-fx-fade", fallback: "Fade" },
    EffectDef { id: "fly-out", cat: "exit", key: "slides-anim-fx-fly", fallback: "Fly in" },
    EffectDef { id: "line", cat: "motion", key: "slides-anim-fx-line", fallback: "Line path" },
    EffectDef { id: "curve", cat: "motion", key: "slides-anim-fx-curve", fallback: "Curve path" },
    EffectDef { id: "custom", cat: "motion", key: "slides-anim-fx-custom", fallback: "Custom path" },
    EffectDef { id: "paragraph", cat: "build", key: "slides-anim-fx-paragraph", fallback: "Build paragraphs" },
];

pub struct CategoryDef {
    pub id: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
}

pub const CATEGORIES: [CategoryDef; 5] = [
    CategoryDef { id: "entrance", key: "slides-anim-cat-entrance", fallback: "Entrance" },
    CategoryDef { id: "emphasis", key: "slides-anim-cat-emphasis", fallback: "Emphasis" },
    CategoryDef { id: "exit", key: "slides-anim-cat-exit", fallback: "Exit" },
    CategoryDef { id: "motion", key: "slides-anim-cat-motion", fallback: "Motion path" },
    CategoryDef { id: "build", key: "slides-anim-cat-build", fallback: "Paragraph build" },
];

pub struct TransitionDef {
    pub id: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
}

pub const TRANSITIONS: [TransitionDef; 6] = [
    TransitionDef { id: "none", key: "slides-trans-none", fallback: "None" },
    TransitionDef { id: "fade", key: "slides-trans-fade", fallback: "Fade" },
    TransitionDef { id: "wipe", key: "slides-trans-wipe", fallback: "Wipe" },
    TransitionDef { id: "push", key: "slides-trans-push", fallback: "Push" },
    TransitionDef { id: "cover", key: "slides-trans-cover", fallback: "Cover" },
    TransitionDef { id: "dissolve", key: "slides-trans-dissolve", fallback: "Dissolve" },
];

pub fn effect_def(id: &str) -> Option<&'static EffectDef> {
    EFFECTS.iter().find(|def| def.id == id)
}

pub fn transition_def(id: &str) -> Option<&'static TransitionDef> {
    TRANSITIONS.iter().find(|def| def.id == id)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MotionPath {
    pub x1: f64,
    pub y1: f64,
    pub cx: f64,
    pub cy: f64,
    pub x2: f64,
    pub y2: f64,
}

impl Default for MotionPath {
    fn default() -> Self {
        MotionPath { x1: 0.0, y1: 0.0, cx: 0.5, cy: 0.0, x2: 1.0, y2: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: String,
    pub element_id: Option<String>,
    pub effect: String,
    pub category: String,
    pub duration: f64,
    pub delay: f64,
    pub easing: String,
    pub start: String,
    pub direction: String,
    pub path: MotionPath,
    pub levels: Vec<i64>,
}

impl Effect {
    pub fn sample(id: &str, element_id: Option<&str>) -> Self {
        Effect {
            id: id.to_string(),
            element_id: element_id.map(|value| value.to_string()),
            effect: "fade".to_string(),
            category: "entrance".to_string(),
            duration: 500.0,
            delay: 0.0,
            easing: "ease".to_string(),
            start: "click".to_string(),
            direction: "left".to_string(),
            path: MotionPath::default(),
            levels: Vec::new(),
        }
    }

    pub fn malformed() -> Self {
        Effect {
            id: String::new(),
            element_id: None,
            effect: String::new(),
            category: String::new(),
            duration: 0.0,
            delay: 0.0,
            easing: "ease".to_string(),
            start: String::new(),
            direction: "left".to_string(),
            path: MotionPath::default(),
            levels: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub kind: String,
    pub duration: f64,
    pub direction: String,
    pub easing: String,
    pub advance: String,
    pub seconds: f64,
}

impl Transition {
    pub fn fade() -> Self {
        Transition {
            kind: "fade".to_string(),
            duration: 500.0,
            direction: "left".to_string(),
            easing: "ease".to_string(),
            advance: "click".to_string(),
            seconds: 5.0,
        }
    }

    pub fn config(kind: &str, duration: f64) -> Self {
        let mut value = Transition::fade();
        value.kind = kind.to_string();
        value.duration = duration;
        value
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlideData {
    pub effects: Vec<Effect>,
    pub transition: Option<Transition>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeckState {
    pub reduce_motion: bool,
    pub slides: BTreeMap<String, SlideData>,
    pub default_transition: Transition,
}

impl DeckState {
    pub fn fresh() -> Self {
        DeckState {
            reduce_motion: false,
            slides: BTreeMap::new(),
            default_transition: Transition::fade(),
        }
    }
}

pub struct AnimationApi {
    pub state: DeckState,
    storage: BTreeMap<String, String>,
    deck_id: String,
    next_id: u64,
    match_media_matches: bool,
    t_keys: bool,
}

impl AnimationApi {
    pub fn new(match_media_matches: bool, t_keys: bool) -> Self {
        AnimationApi {
            state: DeckState::fresh(),
            storage: BTreeMap::new(),
            deck_id: "harness-deck".to_string(),
            next_id: 0,
            match_media_matches,
            t_keys,
        }
    }

    fn store_key(&self) -> String {
        format!("slides:anim:v1:{}", self.deck_id)
    }

    pub fn save(&mut self) {
        let text = self.state.to_value().to_string();
        self.storage.insert(self.store_key(), text);
    }

    pub fn load(&self) -> DeckState {
        if let Some(raw) = self.storage.get(&self.store_key()) {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                if let Some(parsed) = DeckState::from_value(&value) {
                    return parsed;
                }
            }
        }
        DeckState::fresh()
    }

    pub fn default_transition(&self) -> Transition {
        self.state.default_transition.clone()
    }

    pub fn fresh_effect(&mut self, kind: &str, element_id: Option<&str>) -> Effect {
        let id = format!("fx_{}", self.next_id);
        self.next_id += 1;
        let def = effect_def(kind);
        let category = match def {
            Some(def) => def.cat,
            None => "entrance",
        };
        let duration = if category == "motion" { 800.0 } else { 500.0 };
        Effect {
            id,
            element_id: element_id.map(|value| value.to_string()),
            effect: kind.to_string(),
            category: category.to_string(),
            duration,
            delay: 0.0,
            easing: "ease".to_string(),
            start: "click".to_string(),
            direction: "left".to_string(),
            path: MotionPath::default(),
            levels: Vec::new(),
        }
    }

    pub fn effect_name(&self, effect: &str) -> String {
        match effect_def(effect) {
            Some(def) => {
                if self.t_keys {
                    def.key.to_string()
                } else {
                    def.fallback.to_string()
                }
            }
            None => effect.to_string(),
        }
    }

    pub fn transition_name(&self, id: &str) -> String {
        match transition_def(id) {
            Some(def) => {
                if self.t_keys {
                    def.key.to_string()
                } else {
                    def.fallback.to_string()
                }
            }
            None => id.to_string(),
        }
    }

    fn key(idx: usize) -> String {
        idx.to_string()
    }

    pub fn effects(&self, idx: usize) -> Vec<Effect> {
        match self.state.slides.get(&Self::key(idx)) {
            Some(slide) => slide.effects.clone(),
            None => Vec::new(),
        }
    }

    fn ensure_slide(&mut self, idx: usize) -> &mut SlideData {
        self.state
            .slides
            .entry(Self::key(idx))
            .or_insert_with(|| SlideData { effects: Vec::new(), transition: None })
    }

    pub fn set_effects(&mut self, list: Vec<Effect>, idx: usize) {
        let slide = self.ensure_slide(idx);
        slide.effects = list;
        self.save();
    }

    pub fn set_effects_value(&mut self, value: &Value, idx: usize) {
        let mut list: Vec<Effect> = Vec::new();
        if let Some(rows) = value.as_array() {
            for row in rows {
                if let Some(fx) = Effect::from_value(row) {
                    list.push(fx);
                }
            }
        }
        self.set_effects(list, idx);
    }

    pub fn add_effect(&mut self, kind: &str, element_id: Option<&str>, idx: usize) -> Effect {
        let fx = self.fresh_effect(kind, element_id);
        let slide = self.ensure_slide(idx);
        slide.effects.push(fx.clone());
        self.save();
        fx
    }

    pub fn update_effect(&mut self, id: &str, patch: &Value, idx: usize) -> Option<Effect> {
        let key = Self::key(idx);
        let list = match self.state.slides.get_mut(&key) {
            Some(slide) => &mut slide.effects,
            None => return None,
        };
        let position = list.iter().position(|fx| fx.id == id)?;
        let mut current = list[position].to_value();
        if let Some(obj) = current.as_object_mut() {
            if let Some(patch_obj) = patch.as_object() {
                for (name, value) in patch_obj {
                    obj.insert(name.clone(), value.clone());
                }
            }
        }
        let updated = Effect::from_value(&current)?;
        list[position] = updated.clone();
        self.save();
        Some(updated)
    }

    pub fn remove_effect(&mut self, id: &str, idx: usize) {
        let out: Vec<Effect> = self
            .effects(idx)
            .into_iter()
            .filter(|fx| fx.id != id)
            .collect();
        self.set_effects(out, idx);
    }

    pub fn move_effect(&mut self, id: &str, delta: i64, idx: usize) -> bool {
        let mut list = self.effects(idx);
        let from = match list.iter().position(|fx| fx.id == id) {
            Some(position) => position,
            None => return false,
        };
        let max_index = list.len().saturating_sub(1) as i64;
        let to = (from as i64 + delta).max(0).min(max_index) as usize;
        if to == from {
            return false;
        }
        let moved = list.remove(from);
        list.insert(to, moved);
        self.set_effects(list, idx);
        true
    }

    pub fn transition(&self, idx: usize, inherit: bool) -> Option<Transition> {
        if let Some(slide) = self.state.slides.get(&Self::key(idx)) {
            if let Some(own) = &slide.transition {
                return Some(own.clone());
            }
        }
        if inherit {
            Some(self.state.default_transition.clone())
        } else {
            None
        }
    }

    pub fn set_transition(&mut self, cfg: Transition, idx: usize, all: bool) {
        if all {
            self.state.default_transition = cfg;
            self.state.slides.retain(|_, slide| {
                slide.transition = None;
                !slide.effects.is_empty()
            });
        } else {
            self.ensure_slide(idx).transition = Some(cfg);
        }
        self.save();
    }

    pub fn set_reduce_motion(&mut self, value: bool) {
        self.state.reduce_motion = value;
        self.save();
    }

    pub fn reduced(&self) -> bool {
        self.state.reduce_motion || self.match_media_matches
    }

    pub fn state_json(&self) -> String {
        self.state.to_value().to_string()
    }
}
