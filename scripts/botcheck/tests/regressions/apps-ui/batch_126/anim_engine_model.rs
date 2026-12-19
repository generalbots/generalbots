//! Rust mirror of `slides/modules/15_anim_engine.js` runtime environment.

use super::anim_dom_model::Node;
use super::anim_engine_primitives::patch_for;
pub use super::anim_engine_primitives::{timeline, total_of};
use super::anim_state_model::{AnimationApi, Effect, Transition};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayOutcome {
    Immediate,
    Pending,
}

pub struct PlayTarget {
    pub animate_calls: usize,
    pub throws: bool,
}

impl PlayTarget {
    pub fn new() -> Self {
        PlayTarget { animate_calls: 0, throws: false }
    }

    pub fn throwing() -> Self {
        PlayTarget { animate_calls: 0, throws: true }
    }
}

impl Default for PlayTarget {
    fn default() -> Self {
        PlayTarget::new()
    }
}

pub struct AnimEnv {
    pub api: AnimationApi,
    pub nodes: BTreeMap<String, Node>,
    canvas_present: bool,
    base_styles: BTreeMap<String, String>,
    current_list: Vec<Effect>,
    current_total: f64,
    last_time: f64,
    playing: bool,
    failed_ids: Vec<String>,
    raf_requests: usize,
    raf_queue: VecDeque<()>,
    play_begin: Option<f64>,
}

impl AnimEnv {
    pub fn new(match_media_matches: bool, t_keys: bool) -> Self {
        AnimEnv {
            api: AnimationApi::new(match_media_matches, t_keys),
            nodes: BTreeMap::new(),
            canvas_present: false,
            base_styles: BTreeMap::new(),
            current_list: Vec::new(),
            current_total: 0.0,
            last_time: 0.0,
            playing: false,
            failed_ids: Vec::new(),
            raf_requests: 0,
            raf_queue: VecDeque::new(),
            play_begin: None,
        }
    }

    pub fn stage(&mut self, ids: &[&str]) {
        self.nodes.clear();
        self.base_styles.clear();
        for id in ids {
            self.nodes.insert((*id).to_string(), Node::new_div(id));
        }
        self.canvas_present = true;
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.get_mut(id)
    }

    pub fn paragraphs_on(&mut self, id: &str, count: usize) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.paragraphs = vec![None; count];
        }
    }

    pub fn time(&self) -> f64 {
        self.last_time
    }

    pub fn total(&self) -> f64 {
        self.current_total
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn failed(&self) -> Vec<String> {
        self.failed_ids.clone()
    }

    pub fn raf_requests(&self) -> usize {
        self.raf_requests
    }

    pub fn pending_frames(&self) -> usize {
        self.raf_queue.len()
    }

    fn element_for_id(&self, fx: &Effect) -> Option<String> {
        if !self.canvas_present {
            return None;
        }
        let id = match &fx.element_id {
            Some(id) if !id.is_empty() => id.clone(),
            _ => return None,
        };
        if self.nodes.contains_key(&id) {
            Some(id)
        } else {
            None
        }
    }

    fn remember_base(&mut self, id: &str) {
        if !self.base_styles.contains_key(id) {
            let base = match self.nodes.get(id).and_then(|node| node.get_attribute("style")) {
                Some(value) => value,
                None => String::new(),
            };
            self.base_styles.insert(id.to_string(), base);
        }
    }

    fn reset_node(&mut self, id: &str) {
        let base = match self.base_styles.get(id) {
            Some(value) => value.clone(),
            None => String::new(),
        };
        if let Some(node) = self.nodes.get_mut(id) {
            node.set_attribute("style", &base);
        }
    }

    fn apply_patch(&mut self, id: &str, patch: &BTreeMap<String, String>) -> bool {
        let node = match self.nodes.get_mut(id) {
            Some(node) => node,
            None => return true,
        };
        for (key, value) in patch {
            if !node.style_set(key, value) {
                return false;
            }
        }
        true
    }

    fn apply_paragraphs(&mut self, id: &str, fx: &Effect, p: f64) {
        if fx.category != "build" {
            return;
        }
        let node = match self.nodes.get_mut(id) {
            Some(node) => node,
            None => return,
        };
        let kids = node.paragraphs.len();
        if kids == 0 {
            return;
        }
        let reveal = ((p * (kids as f64 + 0.0001)).floor()).max(0.0) as usize;
        for (index, child) in node.paragraphs.iter_mut().enumerate() {
            *child = Some(if index < reveal { "1" } else { "0" }.to_string());
        }
    }

    pub fn apply_frame(&mut self, list: &[Effect], time: f64) -> Vec<String> {
        self.failed_ids.clear();
        let items = timeline(list);
        let mut touched: Vec<String> = Vec::new();
        for item in &items {
            if let Some(id) = self.element_for_id(&item.effect) {
                self.remember_base(&id);
                if !touched.iter().any(|entry| entry == &id) {
                    self.reset_node(&id);
                    touched.push(id);
                }
            }
        }
        for item in &items {
            let fx = &item.effect;
            let id = match self.element_for_id(fx) {
                Some(id) => id,
                None => continue,
            };
            let mode = if time < item.start {
                "initial"
            } else if time >= item.end {
                "final"
            } else {
                "progress"
            };
            let progress = if item.duration > 0.0 {
                (time - item.start) / item.duration
            } else {
                1.0
            };
            let p = progress.max(0.0).min(1.0);
            let patch = patch_for(fx, p, mode);
            if !self.apply_patch(&id, &patch) {
                self.failed_ids.push(fx.id.clone());
                self.reset_node(&id);
                continue;
            }
            let paragraph_p = if mode == "final" {
                1.0
            } else if mode == "initial" {
                0.0
            } else {
                progress
            };
            self.apply_paragraphs(&id, fx, paragraph_p);
        }
        self.failed_ids.clone()
    }

    pub fn reveal_all(&mut self, list: Option<Vec<Effect>>) {
        let chosen = match list {
            Some(rows) => rows,
            None => self.current_list.clone(),
        };
        let items = timeline(&chosen);
        let mut seen: Vec<String> = Vec::new();
        for item in &items {
            let fx = &item.effect;
            let id = match self.element_for_id(fx) {
                Some(id) => id,
                None => continue,
            };
            if seen.iter().any(|entry| entry == &id) {
                continue;
            }
            seen.push(id.clone());
            self.remember_base(&id);
            self.reset_node(&id);
            let patch = patch_for(fx, 1.0, "final");
            if !self.apply_patch(&id, &patch) {
                self.reset_node(&id);
            }
            if let Some(node) = self.nodes.get_mut(&id) {
                for child in node.paragraphs.iter_mut() {
                    *child = Some("1".to_string());
                }
            }
        }
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.raf_queue.clear();
    }

    fn request_frame(&mut self) {
        self.raf_requests += 1;
        self.raf_queue.push_back(());
    }

    pub fn seek(&mut self, time: f64, list: Option<Vec<Effect>>) -> f64 {
        if let Some(rows) = list {
            self.current_list = rows;
        }
        self.current_total = total_of(&self.current_list);
        let raw = if time.is_finite() { time } else { 0.0 };
        self.last_time = raw.max(0.0).min(self.current_total);
        let list = self.current_list.clone();
        self.apply_frame(&list, self.last_time);
        self.last_time
    }

    pub fn play(&mut self, list: Vec<Effect>, opts_reduced: bool) -> PlayOutcome {
        self.stop();
        self.current_list = list;
        self.current_total = total_of(&self.current_list);
        if opts_reduced || self.api.reduced() {
            self.reveal_all(None);
            return PlayOutcome::Immediate;
        }
        self.play_begin = None;
        self.playing = true;
        self.request_frame();
        PlayOutcome::Pending
    }

    pub fn run_frame(&mut self, now: f64) {
        if !self.playing {
            return;
        }
        if self.raf_queue.is_empty() {
            return;
        }
        self.raf_queue.pop_front();
        if self.play_begin.is_none() {
            self.play_begin = Some(now);
        }
        let begin = match self.play_begin {
            Some(value) => value,
            None => now,
        };
        let elapsed = now - begin;
        let list = self.current_list.clone();
        self.seek(elapsed, Some(list));
        if elapsed >= self.current_total || self.current_total == 0.0 {
            self.reveal_all(None);
            self.playing = false;
        } else {
            self.request_frame();
        }
    }

    pub fn play_transition(&mut self, target: Option<&mut PlayTarget>, cfg: Option<&Transition>) {
        let target = match target {
            Some(target) => target,
            None => return,
        };
        if self.api.reduced() {
            return;
        }
        let conf = match cfg {
            Some(value) => value.clone(),
            None => self.api.default_transition(),
        };
        if conf.kind.is_empty() || conf.kind == "none" {
            return;
        }
        if target.throws {
            return;
        }
        target.animate_calls += 1;
    }
}
