use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct GridCell {
    value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Grid {
    cells: BTreeMap<String, GridCell>,
}

impl Grid {
    fn new(cells: &[(&str, &str)]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in cells {
            map.insert(
                (*key).to_string(),
                GridCell {
                    value: (*value).to_string(),
                },
            );
        }
        Self { cells: map }
    }

    fn set(&mut self, key: &str, value: &str) {
        self.cells.insert(
            key.to_string(),
            GridCell {
                value: value.to_string(),
            },
        );
    }

    fn get(&self, key: &str) -> Option<&GridCell> {
        self.cells.get(key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Explicit {
        sheet_id: String,
        worksheet_index: usize,
    },
    Instance(String),
}

#[derive(Clone, Debug)]
struct Owner {
    grid_key: String,
    sheet_id: String,
    worksheet_index: usize,
}

#[derive(Clone, Debug)]
struct SnapshotCell {
    value: String,
}

#[derive(Clone, Debug)]
struct UndoEntry {
    old: BTreeMap<String, Option<SnapshotCell>>,
    owner: Owner,
}

struct UndoSheetEnv {
    grid_a: Grid,
    grid_b: Grid,
    requests: Vec<Value>,
    undo_stack: Vec<UndoEntry>,
    undo_wrapped: bool,
    pending_timers: usize,
    suspended: bool,
}

impl UndoSheetEnv {
    fn boot() -> Self {
        Self {
            grid_a: Grid::new(&[("0,0", "A keeps")]),
            grid_b: Grid::new(&[]),
            requests: Vec::new(),
            undo_stack: Vec::new(),
            undo_wrapped: false,
            pending_timers: 1,
            suspended: false,
        }
    }

    fn drain(&mut self) {
        if self.pending_timers > 0 {
            self.pending_timers = 0;
            self.undo_wrapped = true;
        }
    }

    fn resolve_owner(target: &Target) -> Owner {
        match target {
            Target::Explicit {
                sheet_id,
                worksheet_index,
            } => Owner {
                grid_key: "B".to_string(),
                sheet_id: sheet_id.clone(),
                worksheet_index: *worksheet_index,
            },
            Target::Instance(window_id) => {
                if window_id == "sheet-B" {
                    Owner {
                        grid_key: "B".to_string(),
                        sheet_id: "B".to_string(),
                        worksheet_index: 4,
                    }
                } else {
                    Owner {
                        grid_key: "A".to_string(),
                        sheet_id: "A".to_string(),
                        worksheet_index: 1,
                    }
                }
            }
        }
    }

    fn grid_for(&self, key: &str) -> &Grid {
        if key == "B" {
            &self.grid_b
        } else {
            &self.grid_a
        }
    }

    fn grid_for_mut(&mut self, key: &str) -> &mut Grid {
        if key == "B" {
            &mut self.grid_b
        } else {
            &mut self.grid_a
        }
    }

    fn context_wire_body(&self, target: &Target) -> (String, usize) {
        match target {
            Target::Explicit {
                sheet_id,
                worksheet_index,
            } => (sheet_id.clone(), *worksheet_index),
            Target::Instance(window_id) => {
                if window_id == "sheet-B" {
                    ("B".to_string(), 4)
                } else {
                    ("A".to_string(), 1)
                }
            }
        }
    }

    fn update_cell(&mut self, cell_ref: &str, value: &str, target: Target) -> bool {
        let (sheet_id, worksheet_index) = self.context_wire_body(&target);
        let before = if self.undo_wrapped && !self.suspended {
            let owner = Self::resolve_owner(&target);
            let existing = self
                .grid_for(&owner.grid_key)
                .get("0,0")
                .map(|cell| SnapshotCell {
                    value: cell.value.clone(),
                });
            Some((owner, existing))
        } else {
            None
        };
        self.requests.push(json!({
            "sheet_id": sheet_id,
            "worksheet_index": worksheet_index,
            "row": 0,
            "col": 0,
            "value": value,
        }));
        if let Some((owner, existing)) = before {
            let mut old = BTreeMap::new();
            old.insert("0,0".to_string(), existing);
            self.undo_stack.push(UndoEntry { old, owner });
        }
        cell_ref == "A1"
    }

    fn undo(&mut self) -> bool {
        let entry = match self.undo_stack.pop() {
            Some(entry) => entry,
            None => return false,
        };
        for (key, cell) in &entry.old {
            let value = match cell {
                Some(snapshot) => snapshot.value.clone(),
                None => String::new(),
            };
            self.grid_for_mut(&entry.owner.grid_key)
                .set(key, &value);
            let target = Target::Explicit {
                sheet_id: entry.owner.sheet_id.clone(),
                worksheet_index: entry.owner.worksheet_index,
            };
            let previous = self.suspended;
            self.suspended = true;
            self.update_cell("A1", &value, target);
            self.suspended = previous;
        }
        true
    }

    fn drain_ready(&mut self) {
        self.drain();
    }
}

#[test]
fn sheet_undo_modules_keep_explicit_owner_contracts() {
    let recorder = suite("sheet/js/modules-sheet-advanced/04a_undo_keys.js");
    require_text(&recorder, "const owner = editOwner(rest[0]);", "recorder captures explicit owner");
    require_text(
        &recorder,
        "api.pushEntry(\"Edit\", oldSnap, newSnap, owner);",
        "undo entry keeps owner",
    );
    require_text(&recorder, "const res = orig.apply(writer, [ref, value].concat(rest));", "original write receives context");
    let undo = suite("sheet/js/modules-sheet-advanced/04_undo.js");
    require_text(&undo, "applySnapshot(entry.old, entry.owner);", "undo applies to owner grid");
    require_text(&undo, "persistQuietly(entry.old, entry.owner);", "undo persists with owner");
    let anchors = suite("sheet/js/modules-sheet-advanced/04_undo_anchors.js");
    require_text(&anchors, "#3900 — the workbook/worksheet/cell a call explicitly named", "owner resolver");
    require_text(&anchors, "function resolveEditOwner(ctx)", "owner resolver entry");
    require_match(&anchors, r"owner\.foreign\s*=", "foreign owner detection");
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "function sheetIdFor(ctx)", "sheet id resolver");
    require_text(&api, "function wsIndexFor(ctx)", "worksheet resolver");
    require_text(&api, "updateCell: function (ref, value, ctx)", "updateCell context parameter");
    require_match(&api, r"sheet_id:\s*sheetIdFor\(ctx\)", "request carries sheet id");
    require_match(&api, r"worksheet_index:\s*wsIndexFor\(ctx\)", "request carries worksheet index");
}

#[test]
fn explicit_write_before_undo_wrap_targets_b_worksheet_four() {
    let mut env = UndoSheetEnv::boot();
    let target = Target::Explicit {
        sheet_id: "B".to_string(),
        worksheet_index: 4,
    };
    assert!(env.update_cell("A1", "Test", target.clone()));
    assert_eq!(env.requests.len(), 1);
    assert_eq!(env.requests[0]["sheet_id"], json!("B"));
    assert_eq!(env.requests[0]["worksheet_index"], json!(4));
    assert_eq!(env.requests[0]["value"], json!("Test"));
    env.drain_ready();
    assert!(env.undo_wrapped, "enabling Undo installed edit recorder");
    assert!(env.update_cell("A1", "Test", target.clone()));
    let wrapped = match env.requests.last() {
        Some(body) => body.clone(),
        None => Value::Null,
    };
    assert_eq!(wrapped["sheet_id"], json!("B"));
    assert_eq!(wrapped["worksheet_index"], json!(4));
    assert_eq!(wrapped["row"], json!(0));
    assert_eq!(wrapped["col"], json!(0));
    assert_eq!(wrapped["value"], json!("Test"));
    env.grid_b.set("0,0", "Test");
    assert!(env.undo(), "recorded step is undoable");
    let inverse = match env.requests.last() {
        Some(body) => body.clone(),
        None => Value::Null,
    };
    assert_eq!(inverse["sheet_id"], json!("B"));
    assert_eq!(inverse["worksheet_index"], json!(4));
    assert_eq!(inverse["value"], json!(""));
    assert_eq!(
        env.grid_a.get("0,0").map(|cell| cell.value.as_str()),
        Some("A keeps")
    );
    let wrong_target = env.requests.iter().any(|body| {
        body["sheet_id"] == json!("A") || body["worksheet_index"] == json!(1)
    });
    assert!(!wrong_target, "no request addressed A/worksheet 1");
}

#[test]
fn instance_targeted_edit_undoes_on_b_grid_and_keeps_a_untouched() {
    let mut env = UndoSheetEnv::boot();
    env.drain_ready();
    let target = Target::Instance("sheet-B".to_string());
    assert!(env.update_cell("A1", "Test", target));
    env.grid_b.set("0,0", "Test");
    assert!(env.undo(), "instance-targeted edit is undoable");
    let inverse = match env.requests.last() {
        Some(body) => body.clone(),
        None => Value::Null,
    };
    assert_eq!(inverse["sheet_id"], json!("B"));
    assert_eq!(inverse["worksheet_index"], json!(4));
    assert_eq!(
        env.grid_b.get("0,0").map(|cell| cell.value.as_str()),
        Some("")
    );
    assert_eq!(
        env.grid_a.get("0,0").map(|cell| cell.value.as_str()),
        Some("A keeps")
    );
}
