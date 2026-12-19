use super::sheet_dep_model::{cell_id, formula, parse_key, refs_of, sheet_key, Sheet};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

#[derive(Clone, Debug, Default)]
struct Graph {
    dependents: BTreeMap<String, BTreeSet<String>>,
    refs: BTreeMap<String, BTreeSet<String>>,
    cycles: Vec<String>,
    sheet_keys: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Outcome {
    evaluated: usize,
    order: Vec<String>,
    skipped_by_cap: Vec<String>,
    skipped_cycles: Vec<String>,
    hit_cap: bool,
}

fn apply(graph: &mut Graph, sheets: &[Sheet], index: usize, keys: &[(usize, usize)]) {
    let sheet = match sheets.get(index) {
        Some(value) => value,
        None => return,
    };
    let owner = sheet_key(sheets, index);
    for &(row, col) in keys {
        let id = cell_id(&owner, row, col);
        if let Some(old) = graph.refs.remove(&id) {
            for referenced in old {
                let empty = match graph.dependents.get_mut(&referenced) {
                    Some(set) => {
                        set.remove(&id);
                        set.is_empty()
                    }
                    None => false,
                };
                if empty {
                    graph.dependents.remove(&referenced);
                }
            }
        }
        let cell = match sheet.data.get(&format!("{row},{col}")) {
            Some(value) => value,
            None => continue,
        };
        let formula_text = match &cell.formula {
            Some(value) => value,
            None => continue,
        };
        let refs = refs_of(formula_text, &owner);
        for referenced in &refs {
            graph
                .dependents
                .entry(referenced.clone())
                .or_default()
                .insert(id.clone());
        }
        graph.refs.insert(id, refs);
    }
}

fn find_cycles(dependents: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut nodes = BTreeSet::new();
    for (node, set) in dependents {
        nodes.insert(node.clone());
        for next in set {
            nodes.insert(next.clone());
        }
    }
    let mut tarjan = Tarjan {
        dependents,
        index: BTreeMap::new(),
        low: BTreeMap::new(),
        on_stack: BTreeSet::new(),
        stack: Vec::new(),
        cyclic: Vec::new(),
        counter: 0,
    };
    for node in nodes {
        if !tarjan.index.contains_key(&node) {
            tarjan.visit(&node);
        }
    }
    tarjan.cyclic.sort();
    tarjan.cyclic
}

struct Tarjan<'a> {
    dependents: &'a BTreeMap<String, BTreeSet<String>>,
    index: BTreeMap<String, usize>,
    low: BTreeMap<String, usize>,
    on_stack: BTreeSet<String>,
    stack: Vec<String>,
    cyclic: Vec<String>,
    counter: usize,
}

impl Tarjan<'_> {
    fn visit(&mut self, node: &str) {
        let current = self.counter;
        self.index.insert(node.to_string(), current);
        self.low.insert(node.to_string(), current);
        self.counter += 1;
        self.stack.push(node.to_string());
        self.on_stack.insert(node.to_string());
        let next = match self.dependents.get(node) {
            Some(set) => set.clone(),
            None => BTreeSet::new(),
        };
        for child in &next {
            if !self.index.contains_key(child) {
                self.visit(child);
                let low_child = self.low.get(child).copied().map_or(current, |value| value);
                let low_node = self.low.get(node).copied().map_or(current, |value| value);
                self.low.insert(node.to_string(), low_node.min(low_child));
            } else if self.on_stack.contains(child) {
                let child_index = self.index.get(child).copied().map_or(current, |value| value);
                let low_node = self.low.get(node).copied().map_or(current, |value| value);
                self.low.insert(node.to_string(), low_node.min(child_index));
            }
        }
        let low_node = self.low.get(node).copied().map_or(current, |value| value);
        let node_index = self.index.get(node).copied().map_or(current, |value| value);
        if low_node != node_index {
            return;
        }
        let mut component = Vec::new();
        loop {
            let member = match self.stack.pop() {
                Some(value) => value,
                None => break,
            };
            self.on_stack.remove(&member);
            component.push(member.clone());
            if member == node {
                break;
            }
        }
        if component.len() > 1 {
            self.cyclic.extend(component);
        } else if next.contains(node) {
            self.cyclic.push(node.to_string());
        }
    }
}

fn build_graph(sheets: &[Sheet]) -> Graph {
    let mut graph = Graph::default();
    for index in 0..sheets.len() {
        let keys: Vec<(usize, usize)> = sheets[index]
            .data
            .keys()
            .filter_map(|key| parse_key(key))
            .collect();
        apply(&mut graph, sheets, index, &keys);
    }
    graph.cycles = find_cycles(&graph.dependents);
    graph.sheet_keys = (0..sheets.len()).map(|index| sheet_key(sheets, index)).collect();
    graph
}

fn collect_dependents(
    roots: &[String],
    dependents: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    for root in roots {
        if !reachable.contains(root) {
            reachable.insert(root.clone());
            queue.push_back(root.clone());
        }
    }
    while let Some(node) = queue.pop_front() {
        if let Some(next) = dependents.get(&node) {
            for child in next {
                if !reachable.contains(child) {
                    reachable.insert(child.clone());
                    queue.push_back(child.clone());
                }
            }
        }
    }
    let mut indegree: BTreeMap<String, usize> = reachable
        .iter()
        .map(|node| (node.clone(), 0usize))
        .collect();
    for node in &reachable {
        if let Some(next) = dependents.get(node) {
            for child in next {
                if let Some(value) = indegree.get_mut(child) {
                    *value += 1;
                }
            }
        }
    }
    let mut ready: BinaryHeap<Reverse<String>> = BinaryHeap::new();
    for node in &reachable {
        if indegree.get(node).copied().map_or(0, |value| value) == 0 {
            ready.push(Reverse(node.clone()));
        }
    }
    let mut ordered = Vec::new();
    while let Some(Reverse(node)) = ready.pop() {
        ordered.push(node.clone());
        if let Some(next) = dependents.get(&node) {
            for child in next {
                if let Some(value) = indegree.get_mut(child) {
                    *value = value.saturating_sub(1);
                    if *value == 0 {
                        ready.push(Reverse(child.clone()));
                    }
                }
            }
        }
    }
    if ordered.len() < reachable.len() {
        let emitted: BTreeSet<String> = ordered.iter().cloned().collect();
        for node in &reachable {
            if !emitted.contains(node) {
                ordered.push(node.clone());
            }
        }
    }
    ordered
}

fn recalc(
    graph: &Graph,
    sheets: &[Sheet],
    index: usize,
    roots: &[(usize, usize)],
    cap: usize,
) -> Outcome {
    let owner = sheet_key(sheets, index);
    let scoped: Vec<String> = roots
        .iter()
        .map(|&(row, col)| cell_id(&owner, row, col))
        .collect();
    let order = collect_dependents(&scoped, &graph.dependents);
    let cyclic: BTreeSet<String> = graph.cycles.iter().cloned().collect();
    let mut outcome = Outcome {
        evaluated: 0,
        order,
        skipped_by_cap: Vec::new(),
        skipped_cycles: Vec::new(),
        hit_cap: false,
    };
    for id in outcome.order.clone() {
        if cyclic.contains(&id) {
            outcome.skipped_cycles.push(id);
            continue;
        }
        let (sheet, row, col) = match super::sheet_dep_model::split_cell(&id) {
            Some(value) => value,
            None => continue,
        };
        let target = sheets
            .iter()
            .enumerate()
            .find(|entry| sheet_key(sheets, entry.0) == sheet);
        let has_formula = match target {
            Some((_, ws)) => match ws.data.get(&format!("{row},{col}")) {
                Some(cell) => cell.formula.is_some(),
                None => false,
            },
            None => false,
        };
        if !has_formula {
            continue;
        }
        if outcome.evaluated >= cap {
            outcome.hit_cap = true;
            outcome.skipped_by_cap.push(id);
            continue;
        }
        outcome.evaluated += 1;
    }
    outcome
}

#[test]
fn sheet_model_cycles_exclude_dependents_and_recalc_skips_only_members() {
    let sheets = vec![Sheet::new(
        "Sheet1",
        &[
            ("0,0", formula("=10")),
            ("0,1", formula("=A1+C1")),
            ("0,2", formula("=B1+1")),
            ("0,3", formula("=A1+2")),
        ],
    )];
    let graph = build_graph(&sheets);
    assert_eq!(graph.sheet_keys, vec!["sheet1".to_string()]);
    assert!(!graph.refs.is_empty());
    assert_eq!(graph.cycles.len(), 2, "two-cell cycle reports exactly two members");
    assert!(graph.cycles.contains(&"sheet1!0,1".to_string()));
    assert!(graph.cycles.contains(&"sheet1!0,2".to_string()));
    assert!(!graph.cycles.contains(&"sheet1!0,3".to_string()));
    let outcome = recalc(&graph, &sheets, 0, &[(0, 0)], 1000);
    assert_eq!(outcome.evaluated, 2, "root plus cycle dependent are evaluated");
    assert_eq!(outcome.skipped_cycles.len(), 2, "both cycle members are reported");
    assert!(!outcome.skipped_cycles.contains(&"sheet1!0,3".to_string()));
    assert_eq!(outcome.order.first().map(String::as_str), Some("sheet1!0,0"));
}

#[test]
fn sheet_model_cross_sheet_cycle_and_self_loop() {
    let sheets = vec![
        Sheet::new("CycleA", &[("0,0", formula("=Sheet2!A1"))]),
        Sheet::new("Sheet2", &[("0,0", formula("=CycleA!A1"))]),
        Sheet::new("Sheet3", &[("0,0", formula("=CycleA!A1+1"))]),
    ];
    let graph = build_graph(&sheets);
    assert_eq!(graph.cycles.len(), 2, "cross-sheet cycle has two members");
    let outcome = recalc(&graph, &sheets, 0, &[(0, 0)], 100);
    assert_eq!(outcome.evaluated, 1, "outside dependent is evaluated");
    assert_eq!(outcome.skipped_cycles.len(), 2, "only cycle members are skipped");

    let single = vec![Sheet::new("One", &[("0,0", formula("=A1"))])];
    let self_graph = build_graph(&single);
    assert_eq!(self_graph.cycles, vec!["one!0,0".to_string()]);
}

#[test]
fn sheet_model_topological_order_and_recalc_cap_are_deterministic() {
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (from, to) in [("A", "B"), ("A", "C"), ("B", "D"), ("C", "D")] {
        dependents
            .entry(from.to_string())
            .or_default()
            .insert(to.to_string());
    }
    let ordered = collect_dependents(&["A".to_string()], &dependents);
    assert_eq!(ordered, vec!["A", "B", "C", "D"]);

    let sheets = vec![Sheet::new(
        "Cap",
        &[
            ("0,0", formula("=1")),
            ("1,0", formula("=A1+1")),
            ("2,0", formula("=A2+1")),
            ("3,0", formula("=A3+1")),
        ],
    )];
    let graph = build_graph(&sheets);
    let outcome = recalc(&graph, &sheets, 0, &[(0, 0)], 2);
    assert_eq!(outcome.evaluated, 2);
    assert!(outcome.hit_cap);
    assert_eq!(outcome.skipped_by_cap.len(), 2);
    assert_eq!(outcome.skipped_by_cap[0], "cap!2,0");
}
