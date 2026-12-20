use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const A: &str = "Project A";
pub const B: &str = "Project B";
pub const NOTES_KEY: &str = "gb-sticky-notes";
pub const GROUPS_KEY: &str = "gb-sticky-notes-groups";
pub const SEED_TS: [i64; 6] = [
    1700000001000,
    1700000002000,
    1700000003000,
    1700000004000,
    1700000005000,
    1700000006000,
];

pub struct StorageData {
    pub map: BTreeMap<String, String>,
    pub fail: bool,
}

pub type Storage = Rc<RefCell<StorageData>>;

pub fn seed_values() -> Vec<Value> {
    vec![
        json!({"ts": SEED_TS[0], "text": "Shipping the release", "color": "#fef3c7", "x": 16, "y": 16}),
        json!({"ts": SEED_TS[1], "text": "Shipping the release", "color": "#bfdbfe", "x": 256, "y": 16}),
        json!({"ts": SEED_TS[2], "text": "Call the supplier", "color": "#d9f99d", "x": 16, "y": 176}),
        json!({"ts": SEED_TS[3], "text": "Invoice the client", "color": "#a7f3d0", "x": 496, "y": 16}),
        json!({"ts": SEED_TS[4], "text": "Book the venue", "color": "#fbcfe8", "x": 256, "y": 176}),
        json!({"ts": SEED_TS[5], "text": "Weekly review", "color": "#fde68a"}),
    ]
}

pub fn seed_store() -> Storage {
    let mut map = BTreeMap::new();
    if let Ok(text) = serde_json::to_string(&Value::Array(seed_values())) {
        map.insert(NOTES_KEY.to_string(), text);
    }
    Rc::new(RefCell::new(StorageData { map, fail: false }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupState {
    pub groups: Vec<Group>,
    pub members: BTreeMap<String, String>,
    pub selected: String,
}

#[derive(Clone, Debug)]
pub struct Counts {
    pub all: usize,
    pub ungrouped: usize,
    pub groups: BTreeMap<String, usize>,
}

#[derive(Clone, Debug)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub key: String,
    pub left: String,
    pub top: String,
    pub attrs: BTreeMap<String, String>,
    pub options: Vec<SelectOption>,
    pub select_value: String,
}

#[derive(Clone, Debug)]
pub struct BoardChild {
    pub text: String,
    action: BoardAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoardAction {
    None,
    ShowAllNotes,
}

#[derive(Clone, Debug)]
pub struct GroupRow {
    pub group_id: String,
    pub name: String,
    pub count_text: String,
    pub buttons: Vec<RowButton>,
}

#[derive(Clone, Debug)]
pub struct RowButton {
    pub label: String,
    pub aria_label: String,
}

pub struct Env {
    pub store: Storage,
    pub list_view: bool,
    pub cards: Vec<Card>,
    pub board_children: Vec<BoardChild>,
    pub notes_count: String,
    pub editing_id: String,
    pub panel_hidden: bool,
    pub retry_hidden: bool,
    pub cancel_hidden: bool,
    pub group_name_value: String,
    pub group_create_text: String,
    pub groups_status_text: String,
    pub switch_value: String,
    pub rows: Vec<GroupRow>,
    pub confirmations: Vec<String>,
    group_seq: u32,
    undo_stack: Vec<GroupState>,
    last_failed: Option<GroupState>,
}

pub fn build_env(store: Storage, list_view: bool) -> Env {
    let mut env = Env {
        store,
        list_view,
        cards: Vec::new(),
        board_children: Vec::new(),
        notes_count: String::new(),
        editing_id: String::new(),
        panel_hidden: true,
        retry_hidden: true,
        cancel_hidden: true,
        group_name_value: String::new(),
        group_create_text: "Create group".to_string(),
        groups_status_text: String::new(),
        switch_value: "all".to_string(),
        rows: Vec::new(),
        confirmations: Vec::new(),
        group_seq: 0,
        undo_stack: Vec::new(),
        last_failed: None,
    };
    env.editor_refresh();
    env.render();
    env
}


#[path = "notes_groups_stub/groups.rs"]
mod groups;
#[path = "notes_groups_stub/placement.rs"]
mod placement;
#[path = "notes_groups_stub/state.rs"]
mod state;
#[path = "notes_groups_stub/ui.rs"]
mod ui;
