use std::collections::{HashMap, HashSet};
use super::diagram_flow::reflow;
use super::diagram_model::{create, new_node, Diagram, Node, Uid};

#[derive(Clone, Debug)]
pub struct ParseRow {
    pub name: String,
    pub title: String,
    pub reports_to: String,
}

#[derive(Clone, Debug, Default)]
pub struct ParseResult {
    pub rows: Vec<ParseRow>,
    pub errors: Vec<usize>,
}

pub fn separator_of(line: &str) -> &'static str {
    if line.contains('\t') {
        return "\t";
    }
    if line.contains(';') {
        return ";";
    }
    if line.contains(',') {
        return ",";
    }
    "|"
}

pub fn csv_line(line: &str, separator: &str) -> Vec<String> {
    let sep = match separator.chars().next() {
        Some(ch) => ch,
        None => '|',
    };
    let chars: Vec<char> = line.chars().collect();
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' {
            if quoted && i + 1 < chars.len() && chars[i + 1] == '"' {
                current.push('"');
                i += 2;
                continue;
            }
            quoted = !quoted;
        } else if ch == sep && !quoted {
            cells.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
        i += 1;
    }
    cells.push(current.trim().to_string());
    cells
}

pub fn split_line(line: &str) -> Vec<String> {
    csv_line(line, separator_of(line))
}

fn is_header(cells: &[String], index: usize) -> bool {
    if index != 0 {
        return false;
    }
    let first = match cells.first() {
        Some(value) => value.to_lowercase(),
        None => String::new(),
    };
    let third = match cells.get(2) {
        Some(value) => value.to_lowercase(),
        None => String::new(),
    };
    let first_hit = ["name", "nome", "nombre", "nom", "姓名", "名前", "이름"]
        .iter()
        .any(|name| first == *name || first.starts_with(&format!("{name} ")));
    let third_hit = third.contains("report to")
        || third.contains("reports to")
        || third.contains("report para")
        || third.contains("reports para")
        || third.contains("report a")
        || third.contains("reports a")
        || third.contains("へ")
        || third.contains("에게");
    first_hit || third_hit
}

pub fn parse_rows(text: &str) -> ParseResult {
    let mut result = ParseResult::default();
    for (index, raw) in text.split('\n').enumerate() {
        let line = match raw.strip_suffix('\r') {
            Some(stripped) => stripped,
            None => raw,
        };
        if line.trim().is_empty() {
            continue;
        }
        let cells = split_line(line);
        if is_header(&cells, index) {
            continue;
        }
        let name = match cells.first() {
            Some(value) => value.clone(),
            None => String::new(),
        };
        if name.is_empty() {
            result.errors.push(index + 1);
            continue;
        }
        let title = match cells.get(1) {
            Some(value) => value.clone(),
            None => String::new(),
        };
        let reports_to = match cells.get(2) {
            Some(value) => value.clone(),
            None => String::new(),
        };
        result.rows.push(ParseRow { name, title, reports_to });
    }
    result
}

pub fn resolve_parents(nodes: &mut [Node]) {
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        let key = node.name.to_lowercase().trim().to_string();
        if !key.is_empty() && !by_name.contains_key(&key) {
            by_name.insert(key, i);
        }
    }
    let parents: Vec<Option<String>> = nodes
        .iter()
        .map(|node| {
            let boss = node.reports_to.to_lowercase().trim().to_string();
            if boss.is_empty() {
                return None;
            }
            match by_name.get(&boss) {
                Some(&at) if nodes[at].id != node.id => Some(nodes[at].id.clone()),
                _ => None,
            }
        })
        .collect();
    for (i, parent) in parents.into_iter().enumerate() {
        nodes[i].parent_id = parent;
    }
    for i in 0..nodes.len() {
        let owner_id = nodes[i].id.clone();
        let mut seen: HashSet<String> = HashSet::new();
        let mut cursor_id = owner_id.clone();
        loop {
            let cursor_index = match nodes.iter().position(|node| node.id == cursor_id) {
                Some(index) => index,
                None => break,
            };
            let parent_id = match &nodes[cursor_index].parent_id {
                Some(pid) => pid.clone(),
                None => break,
            };
            if seen.contains(&cursor_id) {
                nodes[i].parent_id = None;
                break;
            }
            seen.insert(cursor_id.clone());
            cursor_id = parent_id;
        }
    }
}

pub struct OrgBuild {
    pub diagram: Diagram,
    pub errors: Vec<usize>,
    pub count: usize,
}

pub fn build_org(text: &str, uid: &mut Uid) -> OrgBuild {
    let parsed = parse_rows(text);
    let count = parsed.rows.len();
    let mut diagram = create("org", Some(count.max(1)), uid);
    let mut nodes = Vec::new();
    for (index, row) in parsed.rows.iter().enumerate() {
        let mut node = new_node(uid, index, 0, None);
        node.text = row.name.clone();
        node.title = row.title.clone();
        node.name = row.name.clone();
        node.reports_to = row.reports_to.clone();
        nodes.push(node);
    }
    diagram.nodes = nodes;
    resolve_parents(&mut diagram.nodes);
    reflow(&mut diagram, uid);
    OrgBuild {
        diagram,
        errors: parsed.errors,
        count,
    }
}

