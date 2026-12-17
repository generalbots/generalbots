use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Cell {
    pub value: String,
    pub formula: Option<String>,
}

pub fn formula(text: &str) -> Cell {
    Cell {
        value: "stale".to_string(),
        formula: Some(text.to_string()),
    }
}

pub fn literal(text: &str) -> Cell {
    Cell {
        value: text.to_string(),
        formula: None,
    }
}

#[derive(Clone, Debug)]
pub struct Worksheet {
    pub name: String,
    pub data: BTreeMap<String, Cell>,
}

pub fn ws(name: &str, cells: Vec<(&str, Cell)>) -> Worksheet {
    let mut data = BTreeMap::new();
    for (key, cell) in cells {
        data.insert(key.to_string(), cell);
    }
    Worksheet {
        name: name.to_string(),
        data,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub dependents: BTreeMap<String, BTreeSet<String>>,
    pub refs: BTreeMap<String, BTreeSet<String>>,
    pub cycles: Vec<String>,
    pub sheet_keys: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub evaluated: usize,
    pub order: Vec<String>,
    pub skipped_by_cap: Vec<String>,
    pub skipped_cycles: Vec<String>,
    pub hit_cap: bool,
}

pub fn cell_id(sheet: &str, row: usize, col: usize) -> String {
    format!("{sheet}!{row},{col}")
}

pub fn column_index(letters: &str) -> usize {
    let mut value = 0usize;
    for ch in letters.to_uppercase().chars() {
        value = value * 26 + (ch as usize - 64);
    }
    value.saturating_sub(1)
}

pub fn parse_cell(token: &str) -> Option<(usize, usize)> {
    let bytes = token.as_bytes();
    let mut index = 0usize;
    if index < bytes.len() && bytes[index] == b'$' {
        index += 1;
    }
    let letter_start = index;
    while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
        index += 1;
    }
    let letter_count = index - letter_start;
    if letter_count == 0 || letter_count > 3 {
        return None;
    }
    let letters = &token[letter_start..index];
    if index < bytes.len() && bytes[index] == b'$' {
        index += 1;
    }
    let digit_start = index;
    if index >= bytes.len() || bytes[index] == b'0' || !bytes[index].is_ascii_digit() {
        return None;
    }
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index != bytes.len() {
        return None;
    }
    let digits = token[digit_start..index].parse::<usize>().ok()?;
    if digits == 0 {
        return None;
    }
    Some((digits - 1, column_index(letters)))
}

fn compiled_regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            loop {}
        }
    }
}

pub fn refs_of(formula_text: &str, owner: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if !formula_text.starts_with('=') {
        return out;
    }
    static QUOTED: OnceLock<Regex> = OnceLock::new();
    static TOKENS: OnceLock<Regex> = OnceLock::new();
    let quoted = QUOTED.get_or_init(|| compiled_regex(r#""[^"]*""#));
    let tokens = TOKENS.get_or_init(|| {
        compiled_regex(
            r"(?:[A-Za-z_][A-Za-z0-9_]*!)?\$?[A-Za-z]{1,3}\$?[1-9][0-9]*(?::\$?[A-Za-z]{1,3}\$?[1-9][0-9]*)?",
        )
    });
    let cleaned = quoted.replace_all(formula_text, "").into_owned();
    for found in tokens.find_iter(&cleaned) {
        let token = found.as_str();
        let (sheet, reference) = match token.find('!') {
            Some(bang) => (token[..bang].to_lowercase(), &token[bang + 1..]),
            None => (owner.to_string(), token),
        };
        let mut parts = reference.split(':');
        let first = parts.next().unwrap_or("");
        let second = parts.next();
        let start = match parse_cell(first) {
            Some(value) => value,
            None => continue,
        };
        let end = match second {
            Some(value) => match parse_cell(value) {
                Some(parsed) => parsed,
                None => continue,
            },
            None => start,
        };
        let row_start = std::cmp::min(start.0, end.0);
        let row_end = std::cmp::max(start.0, end.0);
        let col_start = std::cmp::min(start.1, end.1);
        let col_end = std::cmp::max(start.1, end.1);
        if row_end - row_start > 1024 || col_end - col_start > 256 {
            out.insert(cell_id(&sheet, start.0, start.1));
            out.insert(cell_id(&sheet, end.0, end.1));
            continue;
        }
        for row in row_start..=row_end {
            for col in col_start..=col_end {
                out.insert(cell_id(&sheet, row, col));
            }
        }
    }
    out
}

pub use super::dep_model_recalc::{
    chain, collect_dependents, covers, fan_out, formula_count, recalc, with_sheet_keys,
};

pub(super) fn owner_of(sheet: &Worksheet, index: usize) -> String {
    if sheet.name.is_empty() {
        format!("#{index}")
    } else {
        sheet.name.to_lowercase()
    }
}

fn parse_key(key: &str) -> Option<(usize, usize)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

pub fn apply(graph: &mut Graph, sheets: &[Worksheet], index: usize, keys: &[(usize, usize)]) {
    let sheet = match sheets.get(index) {
        Some(sheet) => sheet,
        None => return,
    };
    let owner = owner_of(sheet, index);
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
        let key = format!("{row},{col}");
        let cell = match sheet.data.get(&key) {
            Some(cell) => cell,
            None => continue,
        };
        let formula_text = match &cell.formula {
            Some(text) => text,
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

struct Tarjan<'a> {
    dependents: &'a BTreeMap<String, BTreeSet<String>>,
    index: HashMap<String, usize>,
    low: HashMap<String, usize>,
    on_stack: HashSet<String>,
    stack: Vec<String>,
    cyclic: Vec<String>,
    counter: usize,
}

impl<'a> Tarjan<'a> {
    fn visit(&mut self, node: &str) {
        let idx = self.counter;
        self.counter += 1;
        self.index.insert(node.to_string(), idx);
        self.low.insert(node.to_string(), idx);
        self.stack.push(node.to_string());
        self.on_stack.insert(node.to_string());

        let children: Vec<String> = self
            .dependents
            .get(node)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let self_loop = children.iter().any(|child| child == node);
        for child in &children {
            if !self.index.contains_key(child) {
                self.visit(child);
                let child_low = *self.low.get(child).unwrap_or(&0);
                let node_low = *self.low.get(node).unwrap_or(&0);
                if child_low < node_low {
                    self.low.insert(node.to_string(), child_low);
                }
            } else if self.on_stack.contains(child) {
                let child_index = *self.index.get(child).unwrap_or(&0);
                let node_low = *self.low.get(node).unwrap_or(&0);
                if child_index < node_low {
                    self.low.insert(node.to_string(), child_index);
                }
            }
        }
        let node_low = *self.low.get(node).unwrap_or(&0);
        let node_index = *self.index.get(node).unwrap_or(&0);
        if node_low != node_index {
            return;
        }
        let mut component = Vec::new();
        loop {
            let member = match self.stack.pop() {
                Some(member) => member,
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
        } else if self_loop {
            self.cyclic.push(node.to_string());
        }
    }
}

pub fn find_cycles(dependents: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    for (node, next) in dependents {
        nodes.insert(node.clone());
        for child in next {
            nodes.insert(child.clone());
        }
    }
    let mut tarjan = Tarjan {
        dependents,
        index: HashMap::new(),
        low: HashMap::new(),
        on_stack: HashSet::new(),
        stack: Vec::new(),
        cyclic: Vec::new(),
        counter: 0,
    };
    for node in &nodes {
        if !tarjan.index.contains_key(node) {
            tarjan.visit(node);
        }
    }
    let mut cyclic = tarjan.cyclic;
    cyclic.sort();
    cyclic
}

pub fn build_graph(sheets: &[Worksheet]) -> Graph {
    let mut graph = Graph::default();
    for (index, sheet) in sheets.iter().enumerate() {
        let keys: Vec<(usize, usize)> = sheet
            .data
            .keys()
            .filter_map(|key| parse_key(key.as_str()))
            .collect();
        apply(&mut graph, sheets, index, &keys);
    }
    graph.cycles = find_cycles(&graph.dependents);
    graph
}
