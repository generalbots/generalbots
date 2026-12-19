use super::support::{require_absent, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cell {
    value: String,
    formula: Option<String>,
}

#[derive(Clone, Debug)]
struct Hit {
    key: (usize, usize),
    start: usize,
    end: usize,
    value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Write {
    reference: String,
    value: String,
}

fn col_name(index: usize) -> String {
    let mut n = index + 1;
    let mut name = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        name.insert(0, char::from_u32(65 + rem as u32).unwrap_or('A'));
        n = (n - 1) / 26;
    }
    name
}

fn cell_ref(row: usize, col: usize) -> String {
    format!("{}{}", col_name(col), row + 1)
}

struct SheetFind {
    cells: BTreeMap<(usize, usize), Cell>,
    query: String,
    replacement: String,
    matches: Vec<Hit>,
    index: isize,
    selected: Option<(usize, usize)>,
    writes: Vec<Write>,
    confirms: Vec<String>,
    confirm_answer: bool,
}

impl SheetFind {
    fn new() -> Self {
        let mut cells = BTreeMap::new();
        cells.insert(
            (0, 0),
            Cell {
                value: "PENDING PENDING".to_string(),
                formula: None,
            },
        );
        cells.insert(
            (6, 1),
            Cell {
                value: "PENDING".to_string(),
                formula: None,
            },
        );
        cells.insert(
            (7, 2),
            Cell {
                value: "PENDING".to_string(),
                formula: None,
            },
        );
        cells.insert(
            (8, 3),
            Cell {
                value: "PENDING".to_string(),
                formula: Some("=A1".to_string()),
            },
        );
        Self {
            cells,
            query: String::new(),
            replacement: String::new(),
            matches: Vec::new(),
            index: -1,
            selected: None,
            writes: Vec::new(),
            confirms: Vec::new(),
            confirm_answer: false,
        }
    }

    fn bytes(&self) -> String {
        let snapshot: BTreeMap<String, (String, Option<String>)> = self
            .cells
            .iter()
            .map(|((row, col), cell)| {
                (
                    format!("{row},{col}"),
                    (cell.value.clone(), cell.formula.clone()),
                )
            })
            .collect();
        serde_json::to_string(&snapshot).unwrap_or_default()
    }

    fn collect(&self) -> Vec<Hit> {
        let mut out = Vec::new();
        if self.query.is_empty() {
            return out;
        }
        let needle = self.query.to_ascii_lowercase();
        for ((row, col), cell) in &self.cells {
            if cell.formula.is_some() {
                continue;
            }
            let haystack = cell.value.to_ascii_lowercase();
            let mut from = 0usize;
            while from < haystack.len() {
                let Some(offset) = haystack[from..].find(&needle) else {
                    break;
                };
                let start = from + offset;
                let end = start + needle.len();
                out.push(Hit {
                    key: (*row, *col),
                    start,
                    end,
                    value: cell.value.clone(),
                });
                from = end.max(from + 1);
            }
        }
        out
    }

    fn scan(&mut self) {
        self.matches = self.collect();
        self.index = -1;
    }

    fn select(&mut self, hit: &Hit) {
        self.selected = Some(hit.key);
    }

    fn go(&mut self, delta: isize) -> bool {
        if self.matches.is_empty() && !self.query.is_empty() {
            self.scan();
        }
        if self.matches.is_empty() {
            return false;
        }
        let len = self.matches.len() as isize;
        if self.index < 0 && delta < 0 {
            self.index = 0;
        }
        self.index = (self.index + delta + len) % len;
        let hit = self.matches[self.index as usize].clone();
        self.select(&hit);
        true
    }

    fn type_query(&mut self, value: &str) {
        self.query = value.to_string();
        self.scan();
    }

    fn enter(&mut self, shift: bool) -> bool {
        self.go(if shift { -1 } else { 1 })
    }

    fn arrow(&mut self, key: &str) -> bool {
        self.go(if key == "ArrowUp" { -1 } else { 1 })
    }

    fn submit(&mut self) -> bool {
        self.go(1)
    }

    fn replace_current(&mut self) -> bool {
        if self.index < 0 {
            return false;
        }
        let Some(hit) = self.matches.get(self.index as usize).cloned() else {
            return false;
        };
        let fresh = self.collect();
        let Some(target) = fresh
            .into_iter()
            .find(|item| item.key == hit.key && item.start == hit.start && item.end == hit.end)
        else {
            return false;
        };
        let after = format!(
            "{}{}{}",
            &target.value[..target.start],
            self.replacement,
            &target.value[target.end..]
        );
        let reference = cell_ref(target.key.0, target.key.1);
        self.writes.push(Write {
            reference,
            value: after.clone(),
        });
        if let Some(cell) = self.cells.get_mut(&target.key) {
            cell.value = after;
        }
        self.scan();
        true
    }

    fn replace_all(&mut self) -> bool {
        let matches = self.collect();
        if matches.is_empty() {
            return false;
        }
        let mut grouped: BTreeMap<(usize, usize), Vec<Hit>> = BTreeMap::new();
        for hit in matches {
            grouped.entry(hit.key).or_default().push(hit);
        }
        if grouped.len() > 1 {
            let message = format!(
                "Replace all · {} matches · {} cells",
                grouped.values().map(Vec::len).sum::<usize>(),
                grouped.len()
            );
            self.confirms.push(message);
            if !self.confirm_answer {
                return false;
            }
        }
        for (key, hits) in grouped {
            let value = hits
                .first()
                .map(|hit| hit.value.clone())
                .unwrap_or_default();
            let mut after = value;
            let mut spans: Vec<(usize, usize)> =
                hits.iter().map(|hit| (hit.start, hit.end)).collect();
            spans.sort_by(|left, right| right.0.cmp(&left.0));
            for (start, end) in spans {
                after.replace_range(start..end, &self.replacement);
            }
            self.writes.push(Write {
                reference: cell_ref(key.0, key.1),
                value: after.clone(),
            });
            if let Some(cell) = self.cells.get_mut(&key) {
                cell.value = after;
            }
        }
        self.scan();
        true
    }
}

#[test]
fn find_and_enter_selects_matches_without_writing() {
    let mut app = SheetFind::new();
    let before = app.bytes();
    app.type_query("PENDING");
    assert!(app.writes.is_empty(), "typing must not write");
    assert_eq!(app.bytes(), before, "typing must not change any cell byte");

    assert!(app.enter(false));
    assert_eq!(app.selected, Some((0, 0)), "first Enter selects A1");
    assert!(app.writes.is_empty());
    assert_eq!(app.bytes(), before);

    assert!(app.enter(false));
    assert_eq!(app.selected, Some((0, 0)), "second occurrence in A1 is still a selection");
    assert!(app.enter(false));
    assert_eq!(app.selected, Some((6, 1)), "third Enter selects B7");
    assert!(app.arrow("ArrowUp"));
    assert_eq!(app.selected, Some((0, 0)), "ArrowUp returns to A1 without writing");
    assert!(app.submit());
    assert_eq!(app.selected, Some((6, 1)), "default submit only advances the match");
    assert!(app.writes.is_empty(), "navigation writes nothing");
    assert_eq!(app.bytes(), before, "navigation preserves every cell byte");
}

#[test]
fn single_apply_submit_is_replaced_by_separate_replace_controls() {
    let core = suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js");
    let panel = suite("sheet/js/modules-sheet-advanced/20c_find_replace_panel.js");
    assert!(
        panel.contains(r#"var one = button("sheet-find-replace-one", "docs-replace", "Replace", true);"#),
        "Replace control missing"
    );
    assert!(
        panel.contains(r#"var all = button("sheet-find-replace-all", "docs-find-replace-all", "Replace all", false);"#),
        "Replace all control missing"
    );
    assert!(
        panel.contains(r#"one.addEventListener("click", C.replace);"#),
        "Replace must call the explicit replace action"
    );
    assert!(
        panel.contains(r#"all.addEventListener("click", C.replaceAll);"#),
        "Replace all must call the explicit replace-all action"
    );
    require_absent(&panel, r#"id\s*=\s*"apply""#, "no Apply control remains");
    require_text(&panel, "var FORM_ID = \"find-replace-form\";", "form id");
    require_text(
        &panel,
        "[\"hx-post\", \"hx-vals\", \"hx-target\", \"hx-swap\", \"hx-trigger\", \"action\"].forEach(function (name) {",
        "legacy mutation attributes are removed",
    );
    require_text(&panel, "if (form.removeAttribute) form.removeAttribute(name);", "removes hx-post");
    assert_eq!(
        panel.matches("form.addEventListener(\"submit\", onSubmit);").count(),
        1,
        "the form has one explicit submit handler"
    );
    require_text(&panel, "C.go(1);", "submit only navigates");
    require_text(&core, "if (cell.formula || cell.f) return false;", "formula results are not replaceable");
    require_text(&core, "function replaceCurrent() {", "explicit replace action");
    require_text(&core, "after: current.value.slice(0, current.start) + replacement + current.value.slice(current.end),", "single span replacement");
    assert!(panel.contains("sheet-find-query") && panel.contains("sheet-find-replacement"));
}

#[test]
fn replace_applies_only_the_highlighted_occurrence() {
    let mut app = SheetFind::new();
    let before = app.bytes();
    app.type_query("PENDING");
    app.enter(false);
    app.replacement = "PAID".to_string();
    assert!(app.replace_current());
    assert_eq!(app.writes.len(), 1, "exactly one cell write");
    assert_eq!(app.writes[0].reference, "A1", "write targets the selected match A1");
    assert_eq!(app.writes[0].value, "PAID PENDING", "only the first occurrence changes");
    assert_eq!(app.cells.get(&(0, 0)).map(|cell| cell.value.as_str()), Some("PAID PENDING"));
    assert_eq!(app.cells.get(&(6, 1)).map(|cell| cell.value.as_str()), Some("PENDING"));
    assert_eq!(app.cells.get(&(7, 2)).map(|cell| cell.value.as_str()), Some("PENDING"));
    assert_ne!(app.bytes(), before, "the explicitly selected cell changed");
}

#[test]
fn replace_all_confirms_multi_cell_changes_and_cancel_writes_nothing() {
    let mut app = SheetFind::new();
    let before = app.bytes();
    app.type_query("PENDING");
    app.replacement = "PAID".to_string();
    app.confirm_answer = false;
    assert!(!app.replace_all());
    assert_eq!(app.confirms.len(), 1, "multi-cell Replace all asks once");
    assert!(app.confirms[0].contains('3'), "confirmation names the affected count");
    assert!(app.writes.is_empty(), "Cancel writes nothing");
    assert_eq!(app.bytes(), before, "Cancel leaves every cell byte intact");

    app.confirm_answer = true;
    assert!(app.replace_all());
    assert_eq!(app.confirms.len(), 2, "the confirmed action asks before writing");
    assert_eq!(app.writes.len(), 3, "confirmed Replace all writes the three text cells");
    assert_eq!(app.cells.get(&(0, 0)).map(|cell| cell.value.as_str()), Some("PAID PAID"));
    assert_eq!(app.cells.get(&(6, 1)).map(|cell| cell.value.as_str()), Some("PAID"));
    assert_eq!(app.cells.get(&(7, 2)).map(|cell| cell.value.as_str()), Some("PAID"));
    assert_eq!(app.cells.get(&(8, 3)).map(|cell| cell.value.as_str()), Some("PENDING"));
    assert_eq!(
        app.cells.get(&(8, 3)).and_then(|cell| cell.formula.as_deref()),
        Some("=A1"),
        "the formula result is never written"
    );
    require_text(
        &suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js"),
        "if (answer === true) return performReplaceAll(owner, matches, replacement);",
        "Replace all only writes after confirmation",
    );
}
