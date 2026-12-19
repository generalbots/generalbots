use crate::apps_ui::batch_55::folder_root::insert_world::{NodeId, World};

impl World {
    fn visible(&self, node: NodeId) -> bool {
        if self.nodes[node].hidden {
            return false;
        }
        let mut current = self.nodes[node].parent;
        while let Some(id) = current {
            if self.nodes[id].hidden {
                return false;
            }
            current = self.nodes[id].parent;
        }
        true
    }

    fn depth_of(&self, node: NodeId) -> usize {
        let mut depth = 0;
        let mut current = Some(node);
        while let Some(id) = current {
            depth += 1;
            current = self.nodes[id].parent;
        }
        depth
    }

    fn effective_z(&self, node: NodeId) -> f64 {
        let mut value = 0.0_f64;
        let mut current = Some(node);
        while let Some(id) = current {
            if self.nodes[id].z > value {
                value = self.nodes[id].z;
            }
            current = self.nodes[id].parent;
        }
        value
    }

    pub fn hit_test(&self, x: f64, y: f64) -> Option<NodeId> {
        let mut nodes = Vec::new();
        let mut stack = vec![self.body];
        while let Some(id) = stack.pop() {
            nodes.push(id);
            for child in self.nodes[id].children.iter().rev() {
                stack.push(*child);
            }
        }
        let mut best = None;
        let mut best_z = f64::NEG_INFINITY;
        let mut best_depth: isize = -1;
        for id in nodes {
            let Some(rect) = self.nodes[id].rect else {
                continue;
            };
            if !self.visible(id) || !self.contains(self.modal, id) {
                continue;
            }
            if !rect.contains(x, y) {
                continue;
            }
            let z = self.effective_z(id);
            let depth = self.depth_of(id) as isize;
            if z > best_z || (z == best_z && depth > best_depth) {
                best = Some(id);
                best_z = z;
                best_depth = depth;
            }
        }
        best
    }

    pub fn centre(&self, node: NodeId) -> (f64, f64) {
        self.nodes[node].rect.unwrap_or_default().center()
    }

    pub fn tap(&mut self, x: f64, y: f64) -> Vec<(String, NodeId)> {
        let mut seen = Vec::new();
        for kind in ["pointerdown", "mousedown", "pointerup", "mouseup", "click"] {
            let target = self.hit_test(x, y).unwrap_or(self.body);
            seen.push((kind.to_string(), target));
            if (kind == "mousedown" || kind == "click") && target == self.compose_body {
                self.focus(self.compose_body);
            }
            if kind == "click" {
                if Some(target) == self.cancel {
                    self.click_cancel();
                } else if Some(target) == self.layer {
                    self.close(true);
                }
            }
        }
        seen
    }

    pub fn move_to_body(&mut self, node: NodeId) {
        self.remove_from_parent(node);
        self.append_child(self.body, node);
    }
}

pub fn assert_hit(world: &World, node: NodeId, label: &str) -> (f64, f64) {
    let rect = world.nodes[node].rect.unwrap_or_default();
    let body = world.nodes[world.compose_body].rect.unwrap_or_default();
    assert!(rect.overlaps(&body), "{label} overlaps the message editor");
    let point = world.centre(node);
    let hit = world.hit_test(point.0, point.1);
    assert_eq!(hit, Some(node), "the centre hit resolves to the {label}");
    assert_ne!(
        hit,
        Some(world.compose_body),
        "the {label} hit is not #compose-body"
    );
    point
}
