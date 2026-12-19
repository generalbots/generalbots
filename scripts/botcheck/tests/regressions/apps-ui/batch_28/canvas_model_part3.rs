use super::*;
use std::collections::{BTreeMap, HashSet};

impl Canvas {
    pub(crate) fn apply_selection_move(&mut self, dx: f64, dy: f64) {
        let snaps = self.drag_snapshot.clone().unwrap_or_default();
        for snap in snaps {
            let locked = self
                .elem(&snap.el_id)
                .map(|el| self.is_locked(el))
                .unwrap_or(true);
            if locked {
                continue;
            }
            if let Some(el) = self.elements.iter_mut().find(|el| el.id == snap.el_id) {
                el.x = snap.x + dx;
                el.y = snap.y + dy;
                if let (Some(base), true) = (snap.points.clone(), el.points.is_some()) {
                    el.points = Some(
                        base.into_iter()
                            .map(|p| Point {
                                x: p.x + dx,
                                y: p.y + dy,
                            })
                            .collect(),
                    );
                }
            }
        }
    }

    fn set_selection_note(&mut self, text: &str) {
        self.note_text = text.to_string();
        self.note_hidden = text.is_empty();
    }

    fn locked_note(&mut self) {
        self.set_selection_note("The layer or element is locked. Unlock it to move or delete.");
    }

    pub(crate) fn cancel_selection_move(&mut self) {
        let snaps = self.drag_snapshot.clone().unwrap_or_default();
        for snap in snaps {
            if let Some(el) = self.elements.iter_mut().find(|el| el.id == snap.el_id) {
                el.x = snap.x;
                el.y = snap.y;
                if let Some(points) = snap.points.clone() {
                    el.points = Some(points);
                }
            }
        }
        self.drag_snapshot = None;
        self.drag_cancelled = true;
        self.snap_guides.clear();
        self.gap_hints.clear();
        self.set_selection_note("Move cancelled");
    }

    pub(crate) fn delete_selected(&mut self) {
        let editable: Vec<String> = self
            .selected_ids
            .iter()
            .filter(|id| {
                self.elem(id)
                    .map(|el| !self.is_locked(el))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if editable.is_empty() {
            if !self.selected_ids.is_empty() {
                self.locked_note();
            }
            return;
        }
        self.elements.retain(|el| !editable.contains(&el.id));
        self.selected_ids.clear();
        self.primary_id = None;
        self.set_selection_note("");
        self.save_history();
    }

    pub(crate) fn selected_list(&self) -> Vec<&Element> {
        self.selected_ids
            .iter()
            .filter_map(|id| self.elem(id))
            .collect()
    }

    pub(crate) fn save_history(&mut self) {
        let keep = if self.history_index < 0 {
            0
        } else {
            (self.history_index + 1) as usize
        };
        let keep = keep.min(self.history.len());
        self.history.truncate(keep);
        self.history.push(self.elements.clone());
        self.history_index = self.history.len() as i64 - 1;
    }

    fn restore_history(&mut self, index: i64) {
        if index < 0 || index as usize >= self.history.len() {
            return;
        }
        let selected_ids = self.selected_ids.clone();
        let primary = self.primary_id.clone();
        self.history_index = index;
        self.elements = self.history[index as usize].clone();
        self.ensure_element_layers();
        self.selected_ids = selected_ids
            .into_iter()
            .filter(|id| self.elem(id).is_some())
            .collect();
        let next_primary = primary
            .filter(|id| self.elem(id).is_some())
            .or_else(|| self.selected_ids.first().cloned());
        self.primary_id = next_primary;
        self.drag_snapshot = None;
        self.drag_cancelled = false;
        self.snap_guides.clear();
        self.gap_hints.clear();
    }

    pub(crate) fn undo(&mut self) {
        if self.history_index > 0 {
            self.restore_history(self.history_index - 1);
        }
    }

    pub(crate) fn redo(&mut self) {
        if self.history_index < self.history.len() as i64 - 1 {
            self.restore_history(self.history_index + 1);
        }
    }

    pub(crate) fn set_document_layers(&mut self, layers: &[Layer], active_layer_id: Option<&str>) {
        let normalized = Self::normalize_layers(layers);
        self.layers = normalized;
        let wanted = active_layer_id.unwrap_or("");
        let active = self
            .layers
            .iter()
            .find(|layer| layer.id == wanted)
            .map(|layer| layer.id.clone());
        self.active_layer_id = active.unwrap_or_else(|| self.layers[0].id.clone());
        self.ensure_element_layers();
    }

    fn normalize_layers(layers: &[Layer]) -> Vec<Layer> {
        let mut seen = HashSet::new();
        let mut next = Vec::new();
        for (index, layer) in layers.iter().enumerate() {
            let id = if layer.id.is_empty() {
                format!("layer_{}", index + 1)
            } else {
                layer.id.clone()
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            next.push(Layer {
                id: id.clone(),
                name: if layer.name.is_empty() { id } else { layer.name.clone() },
                hidden: layer.hidden,
                locked: layer.locked,
            });
        }
        if next.is_empty() {
            next.push(Layer::new("layer_1", "Layer 1", false, false));
        }
        next
    }

    pub(crate) fn ensure_element_layers(&mut self) {
        self.layers = Self::normalize_layers(&self.layers);
        let mut seen: HashSet<String> = self.layers.iter().map(|l| l.id.clone()).collect();
        for el in &self.elements {
            if let Some(layer) = &el.layer {
                if !seen.insert(layer.clone()) {
                    continue;
                }
                self.layers.push(Layer::new(layer, layer, false, false));
            }
        }
    }

    pub(crate) fn set_canvas_elements(&mut self, elements: Vec<Element>) {
        self.elements = elements;
        self.ensure_element_layers();
        self.save_history();
    }

    fn focus_state(&self) -> Option<FocusState> {
        let attrs = self.document_active.as_ref()?;
        let element_id = attrs.get("data-element-id").cloned();
        let layer = attrs.get("data-layer-id").cloned();
        let act = attrs.get("data-act").cloned();
        if element_id.is_none() && layer.is_none() {
            return None;
        }
        Some(FocusState {
            element_id,
            layer,
            act,
        })
    }

    fn restore_focus(&mut self, state: Option<FocusState>) {
        let Some(state) = state else {
            return;
        };
        let matching = self.layer_rows.iter().find(|row| {
            if row.tag != "button" {
                return false;
            }
            match &state.element_id {
                Some(id) => {
                    row.attrs.get("data-element-id") == Some(id)
                        && row.attrs.get("data-act") == state.act.as_ref()
                }
                None => {
                    row.attrs.get("data-layer-id") == state.layer.as_ref()
                        && row.attrs.get("data-act") == state.act.as_ref()
                }
            }
        });
        if let Some(row) = matching {
            self.document_active = Some(row.attrs.clone());
        }
    }

    pub(crate) fn render_layers(&mut self) {
        let focus = self.focus_state();
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for layer in &self.layers {
            groups.insert(layer.id.clone(), Vec::new());
        }
        let first_id = self
            .layers
            .first()
            .map(|layer| layer.id.clone())
            .unwrap_or_default();
        for el in &self.elements {
            let layer_id = self
                .layer_for(el)
                .map(|layer| layer.id.clone())
                .unwrap_or_else(|| first_id.clone());
            groups.entry(layer_id).or_default().push(el.id.clone());
        }
        let layers = self.layers.clone();
        let elements = self.elements.clone();
        let selected = self.selected_ids.clone();
        let active_layer = self.active_layer_id.clone();
        let mut rows = Vec::new();
        for layer in layers.iter().rev() {
            let mut attrs = BTreeMap::new();
            attrs.insert("data-layer-id".to_string(), layer.id.clone());
            let mut classes = vec!["layer-item".to_string()];
            if layer.id == active_layer {
                classes.push("active".to_string());
            }
            rows.push(LayerRow {
                tag: "div".to_string(),
                classes,
                attrs,
                text: layer.name.clone(),
            });
            for (class, act, text) in [
                ("layer-visibility", "vis", if layer.hidden { "◌" } else { "◉" }),
                ("layer-lock", "lock", if layer.locked { "🔒" } else { "🔓" }),
            ] {
                let mut attrs = BTreeMap::new();
                attrs.insert("data-act".to_string(), act.to_string());
                attrs.insert("data-layer-id".to_string(), layer.id.clone());
                rows.push(LayerRow {
                    tag: "button".to_string(),
                    classes: vec![class.to_string()],
                    attrs,
                    text: text.to_string(),
                });
            }
            if let Some(ids) = groups.get(&layer.id) {
                for id in ids.iter().rev() {
                    if let Some(el) = elements.iter().find(|el| &el.id == id) {
                        let index = elements
                            .iter()
                            .position(|entry| entry.id == el.id)
                            .unwrap_or(0);
                        let mut attrs = BTreeMap::new();
                        attrs.insert("data-element-index".to_string(), index.to_string());
                        attrs.insert("data-element-id".to_string(), el.id.clone());
                        attrs.insert("data-layer-id".to_string(), layer.id.clone());
                        let mut classes = vec!["layer-element".to_string()];
                        if selected.contains(&el.id) {
                            classes.push("active".to_string());
                        }
                        rows.push(LayerRow {
                            tag: "button".to_string(),
                            classes,
                            attrs,
                            text: format!("{}", el.kind),
                        });
                    }
                }
            }
        }
        self.layer_rows = rows;
        self.restore_focus(focus);
    }

    pub(crate) fn click_layer_element(&mut self, element_id: &str, additive: bool) {
        let Some(el) = self.elem(element_id).cloned() else {
            return;
        };
        if let Some(layer_id) = self.layer_for(&el).map(|layer| layer.id.clone()) {
            if let Some(layer) = self.layers.iter_mut().find(|layer| layer.id == layer_id) {
                if layer.hidden {
                    layer.hidden = false;
                }
            }
        }
        self.select_element(&el.id, additive);
    }

    pub(crate) fn select_element(&mut self, element_id: &str, additive: bool) {
        self.set_selection_note("");
        let Some(el) = self.elem(element_id).cloned() else {
            return;
        };
        let group = el.group.clone();
        if additive {
            let candidates: Vec<String> = match &group {
                Some(group_id) => self
                    .elements
                    .iter()
                    .filter(|item| item.group.as_deref() == Some(group_id.as_str()))
                    .map(|item| item.id.clone())
                    .collect(),
                None => vec![el.id.clone()],
            };
            let all_in = candidates
                .iter()
                .all(|id| self.selected_ids.contains(id));
            for id in candidates {
                if all_in {
                    self.selected_ids.retain(|entry| entry != &id);
                } else if !self.selected_ids.contains(&id) {
                    self.selected_ids.push(id);
                }
            }
        } else {
            self.selected_ids.clear();
            match &group {
                Some(group_id) => {
                    for item in &self.elements {
                        if item.group.as_deref() == Some(group_id.as_str()) {
                            self.selected_ids.push(item.id.clone());
                        }
                    }
                }
                None => self.selected_ids.push(el.id.clone()),
            }
        }
        self.primary_id = if self.selected_ids.contains(&el.id) {
            Some(el.id.clone())
        } else {
            self.selected_ids.first().cloned()
        };
        if let Some(primary) = self.primary_id.clone() {
            if let Some(current) = self.elem(&primary).cloned() {
                if self.is_locked(&current) {
                    self.locked_note();
                }
            }
        }
        self.render_layers();
    }
}
