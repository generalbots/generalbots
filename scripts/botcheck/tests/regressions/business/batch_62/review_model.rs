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
    pub(super) right: usize,
    thumbs: usize,
}


#[path = "review_model_part2.rs"]
mod review_model_part2;
