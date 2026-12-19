use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet};

use super::dep_model::{
    cell_id, formula, owner_of, Graph, Outcome, Worksheet,
};

pub fn collect_dependents(
    roots: &[String],
    dependents: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut reachable: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = Vec::new();
    let mut head = 0usize;
    for root in roots {
        if reachable.insert(root.clone()) {
            queue.push(root.clone());
        }
    }
    while head < queue.len() {
        let node = queue[head].clone();
        head += 1;
        if let Some(next) = dependents.get(&node) {
            for child in next {
                if reachable.insert(child.clone()) {
                    queue.push(child.clone());
                }
            }
        }
    }
    let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
    for node in &reachable {
        indegree.insert(node.clone(), 0);
    }
    for node in &reachable {
        if let Some(next) = dependents.get(node) {
            for child in next {
                if let Some(count) = indegree.get_mut(child) {
                    *count += 1;
                }
            }
        }
    }
    let mut ready: BinaryHeap<Reverse<String>> = BinaryHeap::new();
    for node in &reachable {
        if indegree.get(node).copied().unwrap_or(0) == 0 {
            ready.push(Reverse(node.clone()));
        }
    }
    let mut ordered: Vec<String> = Vec::new();
    while let Some(Reverse(node)) = ready.pop() {
        ordered.push(node.clone());
        if let Some(next) = dependents.get(&node) {
            for child in next {
                if let Some(count) = indegree.get_mut(child) {
                    *count = (*count).saturating_sub(1);
                    if *count == 0 {
                        ready.push(Reverse(child.clone()));
                    }
                }
            }
        }
    }
    if ordered.len() < reachable.len() {
        let emitted: HashSet<String> = ordered.iter().cloned().collect();
        let cyclic: Vec<String> = reachable
            .iter()
            .filter(|node| !emitted.contains(*node))
            .cloned()
            .collect();
        ordered.extend(cyclic);
    }
    ordered
}

pub fn formula_count(graph: &Graph) -> usize {
    graph.refs.len()
}

pub fn covers(graph: &Graph, sheets: &[Worksheet]) -> bool {
    let keys: Vec<String> = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| owner_of(sheet, index))
        .collect();
    graph.sheet_keys.len() == keys.len()
        && graph
            .sheet_keys
            .iter()
            .zip(keys.iter())
            .all(|(left, right)| left == right)
}

pub fn with_sheet_keys(mut graph: Graph, sheets: &[Worksheet]) -> Graph {
    graph.sheet_keys = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| owner_of(sheet, index))
        .collect();
    graph
}

pub fn recalc(
    graph: &Graph,
    sheets: &[Worksheet],
    index: usize,
    roots: &[(usize, usize)],
    cap: usize,
) -> Outcome {
    let sheet = match sheets.get(index) {
        Some(sheet) => sheet,
        None => return Outcome::default(),
    };
    let owner = owner_of(sheet, index);
    let scoped: Vec<String> = roots
        .iter()
        .map(|&(row, col)| cell_id(&owner, row, col))
        .collect();
    let order = collect_dependents(&scoped, &graph.dependents);
    let cyclic: HashSet<String> = graph.cycles.iter().cloned().collect();
    let mut outcome = Outcome {
        order: order.clone(),
        ..Outcome::default()
    };
    for id in order {
        if cyclic.contains(&id) {
            outcome.skipped_cycles.push(id);
            continue;
        }
        let (sheet_part, coords) = match id.split_once('!') {
            Some(value) => value,
            None => continue,
        };
        let (row, col) = match coords.split_once(',') {
            Some(value) => value,
            None => continue,
        };
        let row: usize = match row.parse() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let col: usize = match col.parse() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let target = sheets
            .iter()
            .enumerate()
            .find(|(sheet_index, worksheet)| {
                owner_of(worksheet, *sheet_index).as_str() == sheet_part
            })
            .map(|(_, worksheet)| worksheet);
        let has_formula = target
            .and_then(|worksheet| worksheet.data.get(&format!("{row},{col}")))
            .map_or(false, |cell| cell.formula.is_some());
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

pub fn fan_out(sheets: &mut Vec<Worksheet>, rows: usize) {
    let mut data = BTreeMap::new();
    data.insert("0,0".to_string(), formula("=1"));
    for row in 1..=rows {
        data.insert(format!("{row},0"), formula("=A1+1"));
    }
    sheets.push(Worksheet {
        name: "Sheet1".to_string(),
        data,
    });
}

pub fn chain(rows: usize) -> Vec<Worksheet> {
    let mut data = BTreeMap::new();
    data.insert("0,0".to_string(), formula("=1"));
    for row in 1..rows {
        data.insert(format!("{row},0"), formula(&format!("=A{row}+1")));
    }
    vec![Worksheet {
        name: "Chain".to_string(),
        data,
    }]
}
