//! A04 (#4667) — independent standalone Project XML comparison oracle.
//!
//! This is the fourth control pair beside the DOCX/XLSX/PPTX packages in
//! `scripts/botcheck/src/bin/office_fidelity/`: a standalone MS Project XML
//! document is parsed directly (skipping the ZIP step) into semantic facts,
//! compared by task/resource/assignment UID, and checked against hand-authored
//! expected deltas independent of the revision/apply planner.
//!
//! Failure cases keep the element counts identical, so an oracle that only
//! counts nodes cannot pass: redirecting an assignment UID or its task/resource
//! edge is reported with the exact assignment path.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub(super) struct Node {
    pub(super) name: String,
    pub(super) text: String,
    pub(super) children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> Vec<&'a Node> {
        self.children
            .iter()
            .filter(|child| child.name == name)
            .collect()
    }
}

pub(super) fn parse_tree(xml: &str) -> Result<Node, String> {
    let mut rest = xml.trim_start_matches('\u{feff}');
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        let lt = match rest.find('<') {
            Some(index) => index,
            None => {
                let trailing = rest.trim();
                if !trailing.is_empty() {
                    if let Some(top) = stack.last_mut() {
                        top.text.push_str(trailing);
                    }
                }
                break;
            }
        };
        let before = rest[..lt].trim();
        if !before.is_empty() {
            if let Some(top) = stack.last_mut() {
                if !top.text.is_empty() {
                    top.text.push(' ');
                }
                top.text.push_str(before);
            }
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            let end = rest
                .find("-->")
                .ok_or_else(|| "unterminated XML comment".to_string())?;
            rest = &rest[end + 3..];
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let end = rest
                .find("]]>")
                .ok_or_else(|| "unterminated CDATA".to_string())?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&rest[9..end]);
            }
            rest = &rest[end + 3..];
            continue;
        }
        let gt = rest
            .find('>')
            .ok_or_else(|| "unterminated XML tag".to_string())?;
        let tag = rest[1..gt].trim().to_string();
        rest = &rest[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let name = closing.trim();
            let node = stack
                .pop()
                .ok_or_else(|| format!("unmatched closing tag </{name}>"))?;
            if node.name != name {
                return Err(format!(
                    "mismatched closing tag </{name}> for <{}>",
                    node.name
                ));
            }
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else if root.is_none() {
                root = Some(node);
            } else {
                return Err("multiple root elements".to_string());
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let tag_body = if self_closing {
            tag[..tag.len() - 1].trim()
        } else {
            tag.as_str()
        };
        let name = tag_body
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            return Err("empty XML element name".to_string());
        }
        let node = Node {
            name,
            text: String::new(),
            children: Vec::new(),
        };
        if self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else if root.is_none() {
                root = Some(node);
            } else {
                return Err("multiple root elements".to_string());
            }
        } else {
            stack.push(node);
        }
    }
    if !stack.is_empty() {
        return Err("unclosed XML element".to_string());
    }
    root.ok_or_else(|| "missing root element".to_string())
}

fn child_text(node: &Node, name: &str) -> Option<String> {
    let child = node.child(name)?;
    let text = child.text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn collect_fields(node: &Node, fields: &[&str], out: &mut BTreeMap<String, String>) {
    for field in fields {
        if let Some(value) = child_text(node, field) {
            out.insert((*field).to_string(), value);
        }
    }
}

fn predecessor_summary(task: &Node) -> String {
    let mut rows: Vec<String> = task
        .children_named("PredecessorLink")
        .into_iter()
        .map(|link| {
            format!(
                "{}:{}:{}",
                child_text(link, "PredecessorUID").unwrap_or_default(),
                child_text(link, "Type").unwrap_or_default(),
                child_text(link, "LinkLag").unwrap_or_default()
            )
        })
        .collect();
    rows.sort();
    rows.join(";")
}

fn count_nodes(root: &Node, name: &str) -> usize {
    let own = usize::from(root.name == name);
    own + root
        .children
        .iter()
        .map(|child| count_nodes(child, name))
        .sum::<usize>()
}

#[derive(Debug, Clone, Default)]
pub(super) struct Snapshot {
    project: BTreeMap<String, String>,
    tasks: BTreeMap<String, BTreeMap<String, String>>,
    resources: BTreeMap<String, BTreeMap<String, String>>,
    assignments: BTreeMap<String, BTreeMap<String, String>>,
    counts: BTreeMap<String, usize>,
}

fn snapshot_from_xml(xml: &str) -> Result<Snapshot, String> {
    let root = parse_tree(xml)?;
    if root.name != "Project" {
        return Err(format!("expected <Project> root, got <{}>", root.name));
    }
    let mut snapshot = Snapshot::default();
    collect_fields(
        &root,
        &[
            "Name",
            "StartDate",
            "FinishDate",
            "MinutesPerDay",
            "CalendarUID",
        ],
        &mut snapshot.project,
    );
    if let Some(tasks) = root.child("Tasks") {
        for task in tasks.children_named("Task") {
            let uid = child_text(task, "UID")
                .unwrap_or_else(|| format!("<missing-{}>", snapshot.tasks.len()));
            let mut fields = BTreeMap::new();
            collect_fields(
                task,
                &[
                    "Name",
                    "WBS",
                    "OutlineLevel",
                    "Start",
                    "Finish",
                    "Duration",
                    "Work",
                    "Milestone",
                ],
                &mut fields,
            );
            fields.insert("PredecessorLink".to_string(), predecessor_summary(task));
            snapshot.tasks.insert(uid, fields);
        }
    }
    if let Some(resources) = root.child("Resources") {
        for resource in resources.children_named("Resource") {
            let uid = child_text(resource, "UID")
                .unwrap_or_else(|| format!("<missing-{}>", snapshot.resources.len()));
            let mut fields = BTreeMap::new();
            collect_fields(resource, &["Name", "Type", "CalendarUID"], &mut fields);
            snapshot.resources.insert(uid, fields);
        }
    }
    if let Some(assignments) = root.child("Assignments") {
        for assignment in assignments.children_named("Assignment") {
            let uid = child_text(assignment, "UID")
                .unwrap_or_else(|| format!("<missing-{}>", snapshot.assignments.len()));
            let mut fields = BTreeMap::new();
            collect_fields(
                assignment,
                &[
                    "TaskUID",
                    "ResourceUID",
                    "Units",
                    "Work",
                    "Start",
                    "Finish",
                ],
                &mut fields,
            );
            snapshot.assignments.insert(uid, fields);
        }
    }
    for tag in [
        "Task",
        "Resource",
        "Assignment",
        "PredecessorLink",
        "Calendar",
        "WeekDay",
        "UID",
    ] {
        snapshot.counts.insert(tag.to_string(), count_nodes(&root, tag));
    }
    Ok(snapshot)
}

fn flatten(snapshot: &Snapshot) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (key, value) in &snapshot.project {
        out.insert(format!("project.{key}"), value.clone());
    }
    for (uid, fields) in &snapshot.tasks {
        for (field, value) in fields {
            out.insert(format!("task[{uid}].{field}"), value.clone());
        }
    }
    for (uid, fields) in &snapshot.resources {
        for (field, value) in fields {
            out.insert(format!("resource[{uid}].{field}"), value.clone());
        }
    }
    for (uid, fields) in &snapshot.assignments {
        for (field, value) in fields {
            out.insert(format!("assignment[{uid}].{field}"), value.clone());
        }
    }
    for (tag, count) in &snapshot.counts {
        out.insert(format!("count.{tag}"), count.to_string());
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Delta {
    pub(super) path: String,
    pub(super) before: Option<String>,
    pub(super) after: Option<String>,
}

fn compare_snapshots(expected: &Snapshot, candidate: &Snapshot) -> Vec<Delta> {
    let left = flatten(expected);
    let right = flatten(candidate);
    let mut keys: std::collections::BTreeSet<String> = left.keys().cloned().collect();
    keys.extend(right.keys().cloned());
    let mut deltas = Vec::new();
    for key in keys {
        let before = left.get(&key).cloned();
        let after = right.get(&key).cloned();
        if before != after {
            deltas.push(Delta {
                path: key,
                before,
                after,
            });
        }
    }
    for (uid, fields) in &candidate.assignments {
        for (field, reference, collection) in [
            ("TaskUID", "task", &candidate.tasks),
            ("ResourceUID", "resource", &candidate.resources),
        ] {
            if let Some(value) = fields.get(field) {
                if !collection.contains_key(value) {
                    deltas.push(Delta {
                        path: format!("integrity.assignment[{uid}].{field}"),
                        before: None,
                        after: Some(format!("missing {reference} UID {value}")),
                    });
                }
            }
        }
    }
    deltas.sort_by(|a, b| a.path.cmp(&b.path));
    deltas
}

pub(super) fn compare_project_xml(expected_xml: &str, candidate_xml: &str) -> Result<Vec<Delta>, String> {
    let expected = snapshot_from_xml(expected_xml)?;
    let candidate = snapshot_from_xml(candidate_xml)?;
    Ok(compare_snapshots(&expected, &candidate))
}

pub(super) fn assert_only_allowed_change(
    expected_xml: &str,
    candidate_xml: &str,
    path: &str,
    expected_before: &str,
    expected_after: &str,
) -> Result<(), String> {
    let deltas = compare_project_xml(expected_xml, candidate_xml)?;
    if deltas.len() != 1 {
        return Err(format!(
            "expected exactly one allowed delta at {path}, got {}: {:?}",
            deltas.len(),
            deltas
        ));
    }
    let delta = &deltas[0];
    if delta.path != path {
        return Err(format!(
            "allowed delta targeted {} instead of {path}",
            delta.path
        ));
    }
    if delta.before.as_deref() != Some(expected_before)
        || delta.after.as_deref() != Some(expected_after)
    {
        return Err(format!(
            "allowed delta values mismatch: before={:?} after={:?}",
            delta.before, delta.after
        ));
    }
    Ok(())
}

pub(super) fn tag_count(xml: &str, tag: &str) -> usize {
    xml.matches(&format!("<{tag}>")).count() + xml.matches(&format!("<{tag} ")).count()
}
