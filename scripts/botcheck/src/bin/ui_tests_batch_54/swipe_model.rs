pub const THRESHOLD: f64 = 60.0;
pub const VERTICAL_LIMIT: f64 = 40.0;

#[derive(Clone, Debug)]
pub struct RowNode {
    pub thread_id: String,
    pub armed: bool,
    in_list: bool,
    list_gen: u32,
}

#[derive(Clone, Debug)]
struct Gesture {
    id: u32,
    x: f64,
    y: f64,
    node: usize,
    list_gen: u32,
    thread_id: String,
    armed: bool,
    cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ArchiveCall {
    pub ids: Vec<String>,
    pub scope: String,
}

pub struct SwipeApp {
    pub nodes: Vec<RowNode>,
    pub list: Vec<usize>,
    list_gen: u32,
    pointers: Vec<u32>,
    suppressed: bool,
    gesture: Option<Gesture>,
    pub archives: Vec<ArchiveCall>,
    bound: Vec<String>,
    default_target: usize,
}

impl SwipeApp {
    pub fn boot(ids: &[&str]) -> Self {
        let mut app = Self {
            nodes: Vec::new(),
            list: Vec::new(),
            list_gen: 1,
            pointers: Vec::new(),
            suppressed: false,
            gesture: None,
            archives: Vec::new(),
            bound: Vec::new(),
            default_target: 0,
        };
        for id in ids {
            let node = app.add_node(id, 1);
            app.list.push(node);
        }
        app.default_target = app.list[0];
        app.bind();
        app
    }

    fn add_node(&mut self, id: &str, gen: u32) -> usize {
        let index = self.nodes.len();
        self.nodes.push(RowNode {
            thread_id: id.to_string(),
            armed: false,
            in_list: true,
            list_gen: gen,
        });
        index
    }

    fn bind(&mut self) {
        if !self.bound.iter().any(|key| key == "mailSwipeBound") {
            self.bound.push("mailSwipeBound".to_string());
        }
    }

    fn row(&self, index: usize) -> &RowNode {
        &self.nodes[self.list[index]]
    }

    pub fn armed(&self, index: usize) -> bool {
        self.row(index).armed
    }

    fn clear_reveal(&mut self, node: usize) {
        if let Some(entry) = self.nodes.get_mut(node) {
            entry.armed = false;
        }
    }

    fn cancel(&mut self) {
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.cancelled = true;
            gesture.armed = false;
            let node = gesture.node;
            if let Some(entry) = self.nodes.get_mut(node) {
                entry.armed = false;
            }
        }
    }

    fn reset(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            self.clear_reveal(gesture.node);
        }
    }

    fn release(&mut self, id: u32) {
        self.pointers.retain(|pointer| *pointer != id);
        if self.pointers.is_empty() {
            self.suppressed = false;
        }
    }

    fn alive(&self, gesture: &Gesture) -> bool {
        if gesture.cancelled || gesture.list_gen != self.list_gen {
            return false;
        }
        let node = match self.nodes.get(gesture.node) {
            Some(node) => node,
            None => return false,
        };
        node.in_list
            && node.list_gen == self.list_gen
            && node.thread_id == gesture.thread_id
    }

    pub fn pointer_down(&mut self, id: u32, x: f64, y: f64, target: Option<usize>) {
        if self.pointers.contains(&id) {
            return;
        }
        self.pointers.push(id);
        if self.pointers.len() > 1 {
            self.suppressed = true;
            self.cancel();
            return;
        }
        if self.suppressed {
            return;
        }
        if self.gesture.is_some() {
            self.cancel();
            self.reset();
            return;
        }
        let node = target.unwrap_or(self.default_target);
        if node >= self.nodes.len() || !self.nodes[node].in_list {
            return;
        }
        let thread_id = self.nodes[node].thread_id.clone();
        self.gesture = Some(Gesture {
            id,
            x,
            y,
            node,
            list_gen: self.list_gen,
            thread_id,
            armed: false,
            cancelled: false,
        });
    }

    pub fn pointer_move(&mut self, id: u32, x: f64, y: f64) {
        let (node, start_x, start_y, armed) = match self.gesture.as_ref() {
            Some(gesture) if gesture.id == id && !gesture.cancelled => {
                (gesture.node, gesture.x, gesture.y, gesture.armed)
            }
            _ => return,
        };
        let alive = self
            .gesture
            .as_ref()
            .map(|gesture| self.alive(gesture))
            .unwrap_or(false);
        if !alive {
            self.cancel();
            return;
        }
        let dx = x - start_x;
        let dy = (y - start_y).abs();
        if dy > VERTICAL_LIMIT {
            self.cancel();
            return;
        }
        if dx >= -THRESHOLD {
            if armed {
                self.cancel();
            } else {
                self.clear_reveal(node);
            }
            return;
        }
        if -dx <= 1.5 * dy {
            self.cancel();
            return;
        }
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.armed = true;
        }
        if let Some(entry) = self.nodes.get_mut(node) {
            entry.armed = true;
        }
    }

    pub fn pointer_up(&mut self, id: u32, x: f64, y: f64, target: Option<usize>) {
        let matches = matches!(self.gesture.as_ref(), Some(gesture) if gesture.id == id);
        if !matches {
            self.release(id);
            return;
        }
        if self.pointers.len() > 1 {
            self.cancel();
            self.reset();
            self.release(id);
            return;
        }
        let target_node = target.unwrap_or(self.default_target);
        let (node, start_x, start_y, armed, cancelled, thread_id) = {
            let gesture = match self.gesture.as_ref() {
                Some(gesture) => gesture,
                None => return,
            };
            (
                gesture.node,
                gesture.x,
                gesture.y,
                gesture.armed,
                gesture.cancelled,
                gesture.thread_id.clone(),
            )
        };
        let dx = x - start_x;
        let dy = (y - start_y).abs();
        let alive = self
            .gesture
            .as_ref()
            .map(|gesture| self.alive(gesture))
            .unwrap_or(false);
        let completed = alive
            && armed
            && !cancelled
            && self.nodes.get(node).map(|entry| entry.armed).unwrap_or(false)
            && dx <= -THRESHOLD
            && dy <= VERTICAL_LIMIT
            && -dx > 1.5 * dy
            && target_node == node;
        let scope = if completed { "thread" } else { "" };
        let archive_id = if completed { thread_id } else { String::new() };
        self.reset();
        self.release(id);
        if completed && !archive_id.is_empty() {
            self.archives.push(ArchiveCall {
                ids: vec![archive_id],
                scope: scope.to_string(),
            });
        }
    }

    pub fn pointer_cancel(&mut self, id: u32) {
        if let Some(gesture) = self.gesture.as_ref() {
            if gesture.id == id {
                self.cancel();
                self.reset();
            }
        }
        self.release(id);
    }

    pub fn lost_capture(&mut self, id: u32) {
        self.pointer_cancel(id);
    }

    pub fn swap(&mut self, index: usize, thread_id: &str) -> usize {
        let old = self.list[index];
        self.nodes[old].in_list = false;
        let next = self.add_node(thread_id, self.list_gen);
        self.list[index] = next;
        next
    }

    pub fn replace_list(&mut self, thread_id: &str) -> usize {
        for node in &self.list {
            self.nodes[*node].in_list = false;
        }
        self.list_gen += 1;
        let next = self.add_node(thread_id, self.list_gen);
        self.list = vec![next];
        self.default_target = next;
        next
    }

    pub fn htmx_after_swap_all(&mut self) {
        self.reset();
        self.pointers.clear();
        self.suppressed = false;
        self.bind();
    }

    pub fn rewrite_thread(&mut self, index: usize, thread_id: &str) {
        let node = self.list[index];
        self.nodes[node].thread_id = thread_id.to_string();
    }

    pub fn snapshot(&self) -> String {
        let order: Vec<&str> = self
            .list
            .iter()
            .map(|node| self.nodes[*node].thread_id.as_str())
            .collect();
        let rows: Vec<String> = self
            .list
            .iter()
            .map(|node| {
                let entry = &self.nodes[*node];
                let classes = if entry.armed {
                    "mail-item mail-item-thread mail-swipe-armed"
                } else {
                    "mail-item mail-item-thread"
                };
                format!("{}:{}", entry.thread_id, classes)
            })
            .collect();
        let mut bound = self.bound.clone();
        bound.sort();
        format!(
            "order={}|rows={}|bound={}",
            order.join(","),
            rows.join(","),
            bound.join(",")
        )
    }
}
