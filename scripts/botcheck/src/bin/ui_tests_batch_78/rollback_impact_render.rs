use super::rollback_impact_model::{assess, AssessOptions, Impact};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(tag: &str, text: &str) -> Self {
        Self {
            tag: tag.to_string(),
            attrs: BTreeMap::new(),
            text: text.to_string(),
            children: Vec::new(),
        }
    }

    pub fn attr(mut self, name: &str, value: &str) -> Self {
        self.attrs.insert(name.to_string(), value.to_string());
        self
    }

    pub fn attr_value(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }

    pub fn collect<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for child in &self.children {
            child.collect(out);
        }
    }

    pub fn by_attr(&self, name: &str, value: Option<&str>) -> Option<&Node> {
        let mut nodes = Vec::new();
        self.collect(&mut nodes);
        nodes.into_iter().find(|node| match node.attrs.get(name) {
            Some(found) => match value {
                Some(wanted) => wanted == found,
                None => true,
            },
            None => false,
        })
    }

    pub fn all_by_attr(&self, name: &str) -> Vec<&Node> {
        let mut nodes = Vec::new();
        self.collect(&mut nodes);
        nodes
            .into_iter()
            .filter(|node| node.attrs.contains_key(name))
            .collect()
    }

    pub fn text_content(&self) -> String {
        let mut text = self.text.clone();
        for child in &self.children {
            text.push(' ');
            text.push_str(&child.text_content());
        }
        text
    }
}

fn review_label(name: &str) -> &'static str {
    match name {
        "resolved" => "Reviewed",
        "in_progress" => "In review",
        _ => "Open",
    }
}

fn note(class: &str, message: &str, attribute: Option<&str>) -> Node {
    let mut node = Node::new("p", message);
    node.attrs.insert("class".to_string(), class.to_string());
    if let Some(name) = attribute {
        node.attrs.insert(name.to_string(), "info".to_string());
    }
    node
}

fn group_row(
    id: &str,
    count: Option<i64>,
    unresolved: bool,
    value_text: &str,
    detail: String,
    owner: Option<&str>,
    review: &str,
) -> Node {
    let mut node = Node::new("div", "");
    node.attrs.insert(
        "class".to_string(),
        "gb-mig-cutover-check gb-mig-impact-group".to_string(),
    );
    node.attrs
        .insert("data-impact-group".to_string(), id.to_string());
    if let Some(value) = count {
        node.attrs
            .insert("data-impact-count".to_string(), value.to_string());
    }
    if unresolved {
        node.attrs
            .insert("data-impact-unresolved".to_string(), "true".to_string());
    }
    node.children.push(Node::new("span", value_text));
    let pill_text = match count {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    let mut pill = Node::new("span", &pill_text);
    pill.attrs.insert("class".to_string(), "gb-mig-pill".to_string());
    node.children.push(pill);
    if !detail.is_empty() {
        node.children.push(Node::new("p", &detail));
    }
    if unresolved {
        let owner_attr = match owner {
            Some(value) if !value.is_empty() => value,
            _ => "default",
        };
        let label = if owner_attr == "default" {
            "Migration administrator"
        } else {
            owner_attr
        };
        let line = Node::new(
            "p",
            &format!(
                "Owner: {label} · {}",
                review_label(if review.is_empty() { "open" } else { review })
            ),
        )
        .attr("data-impact-owner", owner_attr)
        .attr(
            "data-impact-review",
            if review.is_empty() { "open" } else { review },
        );
        node.children.push(line);
    }
    node
}

pub fn render(impact: &Impact, rollback_deadline_ms: Option<i64>, options: &AssessOptions) -> Node {
    let model = assess(impact, options);
    let state = if model.obsolete {
        "obsolete"
    } else {
        model.status.as_str()
    };
    let mut host = Node::new("div", "").attr("data-impact-state", state);
    host.attrs.insert(
        "data-impact-fresh".to_string(),
        if model.fresh { "true" } else { "false" }.to_string(),
    );
    host.children.push(note(
        "gb-mig-note",
        "Read-only assessment. Previewing, refreshing or closing this panel never changes routing or data.",
        Some("data-impact-readonly"),
    ));
    host.children.push(note(
        "gb-mig-note",
        "Cutover: then · Read-only report generated: now.",
        Some("data-impact-assessed"),
    ));
    let scope_text = if let Some(total) = model.total {
        format!(
            "Scope: {} surfaces · {total} records · coverage {}.",
            model.surfaces.len(),
            model.status
        )
    } else {
        format!(
            "Scope: {} surfaces · record count not reported · coverage {}.",
            model.surfaces.len(),
            model.status
        )
    };
    host.children.push(note(
        "gb-mig-note",
        &scope_text,
        Some("data-impact-scope"),
    ));
    if model.obsolete {
        host.children.push(note(
            "gb-mig-note",
            "This assessment is obsolete: the cutover revision changed. Refresh before using it.",
            Some("data-impact-obsolete"),
        ));
    } else if !model.fresh {
        host.children.push(note(
            "gb-mig-note",
            "This report is older than five minutes. Refresh before confirming a recovery plan.",
            Some("data-impact-stale"),
        ));
    }
    if let Some(deadline) = rollback_deadline_ms {
        if deadline <= options.now {
            host.children.push(note(
                "gb-mig-note",
                "The recorded recovery deadline has passed.",
                Some("data-impact-expired"),
            ));
        }
    }
    if !model.complete {
        host.children.push(note(
            "gb-mig-note",
            "Coverage is incomplete. Record changes cannot be verified, so zero risk is not implied: the migration administrator must review both systems before choosing a recovery plan.",
            Some("data-impact-partial"),
        ));
    }
    let routing_detail = if model.surfaces.is_empty() {
        "No switched surface is recorded for this job.".to_string()
    } else {
        format!(
            "{} routed surfaces: {}.",
            model.surfaces.len(),
            model.surfaces.join(", ")
        )
    };
    host.children.push(group_row(
        "routing",
        Some(model.surfaces.len() as i64),
        false,
        "Restored by rollback",
        routing_detail,
        None,
        "",
    ));
    if model.complete {
        for group in &model.groups {
            host.children.push(group_row(
                &group.id,
                Some(group.count),
                group.unresolved,
                &group.count.to_string(),
                String::new(),
                Some(group.owner.as_str()),
                &group.review,
            ));
        }
    } else {
        host.children.push(group_row(
            "unknown",
            None,
            true,
            "Not verified",
            "One or both ledgers are missing, incomplete or untrusted. Records may still have changed on either side.".to_string(),
            Some(model.unknown_owner.as_str()),
            &model.unknown_review,
        ));
    }
    host.children.push(note(
        "gb-mig-note",
        "Destination edits are never reversed automatically. A rollback restores routing and SSO only; the data review stays with its owner.",
        Some("data-impact-no-reversal"),
    ));
    host
}

#[derive(Clone, Debug)]
pub struct RollbackBody {
    pub reason: String,
    pub impact_revision: Option<String>,
    pub impact_observation: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ActionsModel {
    pub job_id: String,
    pub impact_job_id: String,
    pub impact_stale: bool,
    pub rollback_reason: String,
    pub confirm_value: String,
    pub status_text: String,
    pub rollback_calls: Vec<RollbackBody>,
    pub load_calls: usize,
}

impl ActionsModel {
    pub fn rollback(&mut self, impact: &Impact) -> bool {
        if self.rollback_reason.is_empty() {
            self.status_text = "A written reason is required to roll back.".to_string();
            return false;
        }
        if self.confirm_value.trim() != "ROLLBACK" {
            self.status_text = "Type ROLLBACK to confirm the rollback.".to_string();
            return false;
        }
        if self.impact_stale {
            self.status_text =
                "The impact assessment is obsolete. Refresh it before rolling back.".to_string();
            return false;
        }
        let attached = self.impact_job_id == self.job_id;
        self.rollback_calls.push(RollbackBody {
            reason: self.rollback_reason.clone(),
            impact_revision: if attached {
                impact.cutover_revision.clone()
            } else {
                None
            },
            impact_observation: if attached {
                impact.observation_id.clone()
            } else {
                None
            },
        });
        true
    }

    pub fn refresh_impact(&mut self) -> bool {
        self.load_calls += 1;
        self.impact_job_id = self.job_id.clone();
        self.impact_stale = false;
        true
    }
}
