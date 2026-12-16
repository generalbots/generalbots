use std::collections::BTreeMap;

pub const MENU_WIDTH: f64 = 190.0;
pub const ROW_HEIGHT: f64 = 30.0;
pub const MENU_PADDING: f64 = 4.0;
pub const MENU_HEIGHT: f64 = 7.0 * ROW_HEIGHT + 2.0 * MENU_PADDING;

pub const COMMANDS: [&str; 7] = [
    "GBSlidesOutlineView",
    "GBSlidesFindReplace",
    "GBSlidesSections",
    "GBSlidesBulk",
    "GBSlidesNotes",
    "GBSlidesAccessibility",
    "GBSlidesProperties",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
}

#[derive(Clone, Debug)]
struct Node {
    parent: Option<usize>,
    children: Vec<usize>,
    rect: Option<Rect>,
    clips: bool,
    hidden: bool,
    z: i32,
    left: f64,
    top: f64,
    offset_width: f64,
    offset_height: f64,
}

pub struct ReviewWorld {
    nodes: Vec<Node>,
    width: f64,
    height: f64,
    pub shell: usize,
    pub trigger: usize,
    pub menu: usize,
    pub canvas: usize,
    pub active_element: Option<usize>,
    pub panels_closed: usize,
    pub open_calls: Vec<String>,
    command_counts: BTreeMap<String, usize>,
    trigger_expanded: bool,
    app: usize,
    row: usize,
    right: usize,
    thumbs: usize,
}

impl ReviewWorld {
    fn add_node(&mut self, parent: Option<usize>) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Node {
            parent,
            children: Vec::new(),
            rect: None,
            clips: false,
            hidden: false,
            z: 0,
            left: 0.0,
            top: 0.0,
            offset_width: 0.0,
            offset_height: 0.0,
        });
        if let Some(parent_index) = parent {
            self.nodes[parent_index].children.push(index);
        }
        index
    }

    pub fn new(width: f64, height: f64) -> Self {
        let mut world = Self {
            nodes: Vec::new(),
            width,
            height,
            shell: 0,
            trigger: 0,
            menu: 0,
            canvas: 0,
            active_element: None,
            panels_closed: 0,
            open_calls: Vec::new(),
            command_counts: BTreeMap::new(),
            trigger_expanded: false,
            app: 0,
            row: 0,
            right: 0,
            thumbs: 0,
        };
        let shell = world.add_node(None);
        let app = world.add_node(Some(shell));
        let toolbar = world.add_node(Some(app));
        let row = world.add_node(Some(toolbar));
        let right = world.add_node(Some(row));
        let wrap = world.add_node(Some(right));
        let trigger = world.add_node(Some(wrap));
        let main = world.add_node(Some(app));
        let thumbs = world.add_node(Some(main));
        let canvas = world.add_node(Some(main));
        let menu = world.add_node(Some(shell));
        world.shell = shell;
        world.app = app;
        world.row = row;
        world.right = right;
        world.thumbs = thumbs;
        world.trigger = trigger;
        world.menu = menu;
        world.canvas = canvas;

        world.set_rect(app, 0.0, 0.0, width, height);
        world.set_rect(toolbar, 0.0, 0.0, width, 36.0);
        world.set_rect(row, 0.0, 0.0, width, 36.0);
        world.nodes[row].clips = true;
        world.set_rect(right, (width - 340.0).max(0.0), 5.0, width - 14.0, 31.0);
        world.nodes[right].clips = true;
        world.set_rect(thumbs, 0.0, 36.0, 120.0, height - 36.0);
        world.set_rect(canvas, 120.0, 36.0, width, height - 36.0);
        world.set_rect(trigger, width - 104.0, 7.0, width - 24.0, 29.0);
        world.nodes[menu].hidden = true;
        world.nodes[menu].offset_width = MENU_WIDTH;
        world.nodes[menu].offset_height = MENU_HEIGHT;
        for _index in 0..7 {
            let item = world.add_node(Some(menu));
            world.nodes[item].z = 1100;
        }
        world
    }

    fn set_rect(&mut self, index: usize, left: f64, top: f64, right: f64, bottom: f64) {
        self.nodes[index].rect = Some(Rect {
            left,
            top,
            right,
            bottom,
        });
    }

    pub fn parent_of(&self, index: usize) -> Option<usize> {
        self.nodes[index].parent
    }

    pub fn node_rect(&self, index: usize) -> Option<Rect> {
        self.nodes[index].rect
    }

    pub fn node_z(&self, index: usize) -> i32 {
        self.z_of(index)
    }

    pub fn is_descendant_of(&self, mut index: usize, ancestor: usize) -> bool {
        while let Some(parent) = self.nodes[index].parent {
            if parent == ancestor {
                return true;
            }
            index = parent;
        }
        false
    }

    pub fn trigger_rect(&self) -> Rect {
        match self.nodes[self.trigger].rect {
            Some(rect) => rect,
            None => Rect {
                left: 0.0,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
            },
        }
    }

    pub fn canvas_rect(&self) -> Rect {
        match self.nodes[self.canvas].rect {
            Some(rect) => rect,
            None => Rect {
                left: 0.0,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
            },
        }
    }

    pub fn menu_rect(&self) -> Option<Rect> {
        self.nodes[self.menu].rect
    }

    pub fn menu_hidden(&self) -> bool {
        self.nodes[self.menu].hidden
    }

    pub fn aria_expanded(&self) -> bool {
        self.trigger_expanded
    }

    fn visible(&self, index: usize) -> bool {
        let mut current = Some(index);
        while let Some(node_index) = current {
            if self.nodes[node_index].hidden {
                return false;
            }
            current = self.nodes[node_index].parent;
        }
        true
    }

    fn clip_for(&self, index: usize) -> Rect {
        let mut clip = Rect {
            left: 0.0,
            top: 0.0,
            right: self.width,
            bottom: self.height,
        };
        let mut current = self.nodes[index].parent;
        while let Some(parent) = current {
            let node = &self.nodes[parent];
            if node.clips {
                if let Some(rect) = node.rect {
                    clip.left = clip.left.max(rect.left);
                    clip.top = clip.top.max(rect.top);
                    clip.right = clip.right.min(rect.right);
                    clip.bottom = clip.bottom.min(rect.bottom);
                }
            }
            current = node.parent;
        }
        clip
    }

    pub fn clip_bottom(&self, index: usize) -> f64 {
        self.clip_for(index).bottom
    }

    fn depth_of(&self, index: usize) -> usize {
        let mut depth = 0;
        let mut current = Some(index);
        while let Some(node_index) = current {
            depth += 1;
            current = self.nodes[node_index].parent;
        }
        depth
    }

    fn z_of(&self, index: usize) -> i32 {
        let mut z = 0;
        let mut current = Some(index);
        while let Some(node_index) = current {
            z = z.max(self.nodes[node_index].z);
            current = self.nodes[node_index].parent;
        }
        z
    }

    pub fn hit_test(&self, x: f64, y: f64) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_z = i32::MIN;
        let mut best_depth = 0usize;
        for (index, node) in self.nodes.iter().enumerate() {
            let Some(box_rect) = node.rect else {
                continue;
            };
            if !self.visible(index) {
                continue;
            }
            if x < box_rect.left
                || x > box_rect.right
                || y < box_rect.top
                || y > box_rect.bottom
            {
                continue;
            }
            let clip = self.clip_for(index);
            if x < clip.left || x > clip.right || y < clip.top || y > clip.bottom {
                continue;
            }
            let z = self.z_of(index);
            let depth = self.depth_of(index);
            if z > best_z || (z == best_z && depth > best_depth) {
                best = Some(index);
                best_z = z;
                best_depth = depth;
            }
        }
        best
    }

    fn place_menu(&mut self) {
        let anchor = match self.nodes[self.trigger].rect {
            Some(rect) => rect,
            None => return,
        };
        let menu = &self.nodes[self.menu];
        let width = if menu.offset_width > 0.0 {
            menu.offset_width
        } else {
            MENU_WIDTH
        };
        let height = menu.offset_height;
        let mut left = anchor.right - width;
        if self.width > 0.0 {
            left = left
                .max(8.0)
                .min((self.width - width - 8.0).max(8.0));
        }
        let mut top = anchor.bottom + 4.0;
        if self.height > 0.0 && height > 0.0 && top + height > self.height - 8.0 {
            top = (anchor.top - height - 4.0).max(8.0);
        }
        self.nodes[self.menu].left = left.max(0.0).round();
        self.nodes[self.menu].top = top.max(0.0).round();
    }

    pub fn layout_menu(&mut self) -> Vec<usize> {
        self.layout_menu_for(self.menu)
    }

    fn layout_menu_for(&mut self, menu_index: usize) -> Vec<usize> {
        let left = self.nodes[menu_index].left;
        let top = self.nodes[menu_index].top;
        let width = if self.nodes[menu_index].offset_width > 0.0 {
            self.nodes[menu_index].offset_width
        } else {
            MENU_WIDTH
        };
        let height = if self.nodes[menu_index].offset_height > 0.0 {
            self.nodes[menu_index].offset_height
        } else {
            MENU_HEIGHT
        };
        self.set_rect(menu_index, left, top, left + width, top + height);
        self.nodes[menu_index].z = 1100;
        let items = self.nodes[menu_index].children.clone();
        for (index, item) in items.iter().enumerate() {
            let item_top = top + MENU_PADDING + index as f64 * ROW_HEIGHT;
            self.set_rect(
                *item,
                left + MENU_PADDING,
                item_top,
                left + width - MENU_PADDING,
                item_top + ROW_HEIGHT,
            );
            self.nodes[*item].z = 1100;
        }
        items
    }

    pub fn trigger_click(&mut self) {
        if self.nodes[self.menu].hidden {
            self.open_menu();
        } else {
            self.close_menu();
        }
    }

    fn open_menu(&mut self) {
        self.nodes[self.menu].hidden = false;
        self.trigger_expanded = true;
        self.place_menu();
        if let Some(first) = self.nodes[self.menu].children.first().copied() {
            self.active_element = Some(first);
        }
    }

    fn close_menu(&mut self) {
        self.nodes[self.menu].hidden = true;
        self.trigger_expanded = false;
    }

    pub fn menu_items(&self) -> Vec<usize> {
        self.nodes[self.menu].children.clone()
    }

    pub fn focus_item(&mut self, index: usize) {
        if let Some(item) = self.nodes[self.menu].children.get(index).copied() {
            self.active_element = Some(item);
        }
    }

    pub fn menu_keydown(&mut self, key: &str) {
        let items = self.nodes[self.menu].children.clone();
        if items.is_empty() {
            return;
        }
        let index = match self.active_element {
            Some(active) => items
                .iter()
                .position(|item| *item == active)
                .map(|pos| pos as isize)
                .unwrap_or(-1),
            None => -1,
        };
        if key == "Escape" {
            self.close_menu();
            self.active_element = Some(self.trigger);
        } else if key == "ArrowDown" {
            let len = items.len() as isize;
            let next = ((index + 1) % len + len) % len;
            self.active_element = items.get(next as usize).copied();
        } else if key == "ArrowUp" {
            let len = items.len() as isize;
            let next = ((index - 1) % len + len) % len;
            self.active_element = items.get(next as usize).copied();
        }
    }

    pub fn document_escape(&mut self) {
        if !self.nodes[self.menu].hidden {
            self.close_menu();
            self.active_element = Some(self.trigger);
        }
    }

    pub fn canvas_click(&mut self) {
        if !self.nodes[self.menu].hidden {
            self.close_menu();
        }
    }

    pub fn click_item(&mut self, index: usize) {
        if !self.nodes[self.menu].hidden {
            self.close_menu();
            self.panels_closed += 1;
            if let Some(name) = COMMANDS.get(index) {
                self.open_calls.push((*name).to_string());
                *self.command_counts.entry((*name).to_string()).or_insert(0) += 1;
            }
        }
    }

    pub fn command_count(&self, name: &str) -> usize {
        self.command_counts.get(name).copied().unwrap_or(0)
    }

    pub fn resize_to(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
        self.set_rect(self.app, 0.0, 0.0, width, height);
        self.set_rect(self.row, 0.0, 0.0, width, 36.0);
        self.set_rect(
            self.right,
            (width - 340.0).max(0.0),
            5.0,
            width - 14.0,
            31.0,
        );
        self.set_rect(self.thumbs, 0.0, 36.0, 120.0, height - 36.0);
        self.set_rect(self.canvas, 120.0, 36.0, width, height - 36.0);
        self.set_rect(self.trigger, width - 104.0, 7.0, width - 24.0, 29.0);
        if !self.nodes[self.menu].hidden {
            self.place_menu();
        }
    }

    pub fn add_old_menu(&mut self) -> (usize, usize) {
        let wrap = self.add_node(Some(self.right));
        let old_menu = self.add_node(Some(wrap));
        self.nodes[old_menu].offset_width = MENU_WIDTH;
        self.nodes[old_menu].offset_height = MENU_HEIGHT;
        let trigger = self.trigger_rect();
        self.nodes[old_menu].left = trigger.right - MENU_WIDTH;
        self.nodes[old_menu].top = trigger.bottom + 4.0;
        for _index in 0..7 {
            let item = self.add_node(Some(old_menu));
            self.nodes[item].z = 1100;
        }
        (wrap, old_menu)
    }

    pub fn layout_old_menu(&mut self, old_menu: usize) -> Vec<usize> {
        self.layout_menu_for(old_menu)
    }
}
