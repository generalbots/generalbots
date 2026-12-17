use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub dependencies: Vec<String>,
}

pub type Index = BTreeMap<String, Task>;

#[derive(Clone, Debug, PartialEq)]
pub struct Validation {
    pub ok: bool,
    pub code: &'static str,
    pub cycle: Vec<String>,
}

pub fn tasks_fixture() -> Index {
    let rows = vec![
        ("design", "Design", "in_progress", Vec::new()),
        ("build", "Build", "todo", vec!["design"]),
        ("review", "Review", "todo", vec!["build"]),
        ("docs", "Docs", "todo", Vec::new()),
        ("legacy", "Legacy", "todo", vec!["design"]),
        ("orphan", "Orphan", "todo", vec!["ghost"]),
    ];
    let mut index = Index::new();
    for (id, title, status, deps) in rows {
        let dependencies = deps.into_iter().map(|dep| dep.to_string()).collect();
        index.insert(
            id.to_string(),
            Task {
                id: id.to_string(),
                title: title.to_string(),
                status: status.to_string(),
                dependencies,
            },
        );
    }
    index
}

pub fn path_following_prerequisites(index: &Index, candidate_id: &str, task_id: &str) -> Option<Vec<String>> {
    if candidate_id.is_empty() || task_id.is_empty() {
        return None;
    }
    let mut previous: HashMap<String, Option<String>> = HashMap::new();
    previous.insert(candidate_id.to_string(), None);
    let mut queue = VecDeque::new();
    queue.push_back(candidate_id.to_string());
    while let Some(id) = queue.pop_front() {
        let deps = index
            .get(&id)
            .map(|task| task.dependencies.clone())
            .unwrap_or_default();
        for dep in deps {
            if previous.contains_key(&dep) {
                continue;
            }
            previous.insert(dep.clone(), Some(id.clone()));
            if dep.as_str() == task_id {
                let mut chain = Vec::new();
                let mut cursor = Some(task_id.to_string());
                while let Some(current) = cursor {
                    chain.push(current.clone());
                    cursor = match previous.get(&current) {
                        Some(value) => value.clone(),
                        None => None,
                    };
                }
                chain.reverse();
                return Some(chain);
            }
            queue.push_back(dep);
        }
    }
    None
}

pub fn cycle_for_set(index: &Index, task_id: &str, links: &[String]) -> Option<Vec<String>> {
    let mut adjacency: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, task) in index {
        adjacency.insert(id.clone(), task.dependencies.clone());
    }
    adjacency.insert(task_id.to_string(), links.to_vec());
    let mut stack: Vec<String> = Vec::new();
    let mut on_stack: HashSet<String> = HashSet::new();
    let mut visited: HashSet<String> = HashSet::new();

    fn walk(
        id: &str,
        adjacency: &BTreeMap<String, Vec<String>>,
        stack: &mut Vec<String>,
        on_stack: &mut HashSet<String>,
        visited: &mut HashSet<String>,
    ) -> Option<Vec<String>> {
        if on_stack.contains(id) {
            let position = stack.iter().position(|item| item.as_str() == id).unwrap_or(0);
            let mut cycle = stack[position..].to_vec();
            cycle.push(id.to_string());
            return Some(cycle);
        }
        if visited.contains(id) {
            return None;
        }
        visited.insert(id.to_string());
        on_stack.insert(id.to_string());
        stack.push(id.to_string());
        let deps = adjacency.get(id).cloned().unwrap_or_default();
        for dep in deps {
            if let Some(found) = walk(&dep, adjacency, stack, on_stack, visited) {
                return Some(found);
            }
        }
        stack.pop();
        on_stack.remove(id);
        None
    }

    walk(task_id, &adjacency, &mut stack, &mut on_stack, &mut visited)
}

pub fn validate_set(index: &Index, task_id: &str, links: &[String]) -> Validation {
    let mut seen: HashSet<String> = HashSet::new();
    for candidate in links {
        if candidate.as_str() == task_id {
            return Validation {
                ok: false,
                code: "self",
                cycle: vec![task_id.to_string(), task_id.to_string()],
            };
        }
        if !seen.insert(candidate.clone()) {
            return Validation {
                ok: false,
                code: "duplicate",
                cycle: vec![candidate.clone(), candidate.clone()],
            };
        }
    }
    if let Some(cycle) = cycle_for_set(index, task_id, links) {
        return Validation {
            ok: false,
            code: "cycle",
            cycle,
        };
    }
    Validation {
        ok: true,
        code: "",
        cycle: Vec::new(),
    }
}

pub fn validate_add(index: &Index, task_id: &str, links: &[String], candidate_id: &str) -> Validation {
    if candidate_id.is_empty() {
        return Validation {
            ok: false,
            code: "unavailable",
            cycle: vec![String::new()],
        };
    }
    if candidate_id == task_id {
        return Validation {
            ok: false,
            code: "self",
            cycle: vec![task_id.to_string(), task_id.to_string()],
        };
    }
    if links.iter().any(|link| link.as_str() == candidate_id) {
        return Validation {
            ok: false,
            code: "duplicate",
            cycle: vec![candidate_id.to_string(), candidate_id.to_string()],
        };
    }
    if !index.contains_key(candidate_id) {
        return Validation {
            ok: false,
            code: "unavailable",
            cycle: vec![candidate_id.to_string()],
        };
    }
    if let Some(chain) = path_following_prerequisites(index, candidate_id, task_id) {
        let mut cycle = vec![task_id.to_string()];
        cycle.extend(chain);
        return Validation {
            ok: false,
            code: "cycle",
            cycle,
        };
    }
    let mut proposed = links.to_vec();
    proposed.push(candidate_id.to_string());
    validate_set(index, task_id, &proposed)
}

pub fn cycle_text(index: &Index, cycle: &[String]) -> String {
    cycle
        .iter()
        .map(|id| match index.get(id) {
            Some(task) if !task.title.is_empty() => task.title.clone(),
            _ => "Unavailable task".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" \u{2192} ")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub id: String,
    pub title: String,
    pub status: String,
    pub available: bool,
}

pub fn link_for(index: &Index, id: &str) -> Link {
    match index.get(id) {
        Some(task) => Link {
            id: id.to_string(),
            title: task.title.clone(),
            status: task.status.clone(),
            available: true,
        },
        None => Link {
            id: id.to_string(),
            title: String::new(),
            status: String::new(),
            available: false,
        },
    }
}

pub fn link_model(index: &Index, task_id: &str) -> (Vec<Link>, Vec<Link>) {
    let deps = index
        .get(task_id)
        .map(|task| task.dependencies.clone())
        .unwrap_or_default();
    let upstream = deps.iter().map(|dep| link_for(index, dep)).collect();
    let downstream = index
        .values()
        .filter(|candidate| {
            candidate.id.as_str() != task_id && candidate.dependencies.iter().any(|dep| dep.as_str() == task_id)
        })
        .map(|candidate| link_for(index, &candidate.id))
        .collect();
    (upstream, downstream)
}

pub fn search_tasks(index: &Index, task_id: &str, links: &[String], query: &str) -> Vec<String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut excluded: HashSet<String> = HashSet::new();
    excluded.insert(task_id.to_string());
    for link in links {
        excluded.insert(link.clone());
    }
    let mut results: Vec<&Task> = index
        .values()
        .filter(|task| {
            !excluded.contains(&task.id)
                && (task.title.to_lowercase().contains(&needle)
                    || task.id.to_lowercase().contains(&needle))
        })
        .collect();
    results.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    results.into_iter().take(8).map(|task| task.id.clone()).collect()
}

pub fn same_set(left: &[&str], right: &[&str]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for &id in left {
        *counts.entry(id).or_insert(0) += 1;
    }
    for &id in right {
        match counts.get_mut(id) {
            Some(value) if *value > 0 => *value -= 1,
            _ => return false,
        }
    }
    true
}

pub fn draft_count(baseline: &[&str], links: &[&str]) -> i32 {
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for &id in baseline {
        *counts.entry(id).or_insert(0) += 1;
    }
    let mut count = 0;
    for &id in links {
        match counts.get_mut(id) {
            Some(value) if *value > 0 => *value -= 1,
            _ => count += 1,
        }
    }
    for value in counts.values() {
        count += *value;
    }
    count
}

