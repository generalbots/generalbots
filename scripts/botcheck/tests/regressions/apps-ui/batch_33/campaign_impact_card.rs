//! Port of the impact-card half of `botui/ui/suite/tests/issue_3614_offline.js`.

use regex::Regex;

#[derive(Clone)]
struct Row {
    campaign_id: String,
    name: String,
    channel: String,
    status: String,
    pinned_subject: Option<String>,
    pinned_body: Option<String>,
    pinned_version: Option<String>,
    approval: Option<String>,
}

#[derive(Clone)]
struct TemplateDef {
    subject: String,
    body: String,
    approved: bool,
}

#[derive(Clone)]
struct Proposed {
    channel: String,
    subject: String,
    body: String,
}

#[derive(Clone)]
struct Content {
    subject: String,
    body: String,
    channel: String,
}

#[derive(Clone)]
struct VersionGroup {
    version: Option<String>,
    rows: Vec<Row>,
}

#[derive(Clone)]
struct StateGroup {
    state: String,
    count: usize,
    versions: Vec<VersionGroup>,
}

#[derive(Clone)]
struct Column {
    title: String,
    html: String,
}

#[derive(Clone)]
struct Flag {
    kind: String,
    text: String,
}

#[derive(Clone)]
struct BackButton {
    text: String,
    campaign_id: String,
    pinned_version: Option<String>,
}

struct ImpactCard {
    display: String,
    summary: String,
    note: String,
    confirm_text: String,
    groups: Vec<StateGroup>,
    columns: Vec<Column>,
    flags: Vec<Flag>,
    back_buttons: Vec<BackButton>,
    rows: Vec<Row>,
    resolution: Option<bool>,
    returned_campaign: Option<String>,
}

fn sample(name: &str) -> Option<&'static str> {
    match name {
        "contact.name" => Some("John Doe"),
        "contact.email" => Some("john@example.com"),
        "company" => Some("Acme Corp"),
        "bot.name" => Some("Support Bot"),
        "user.name" => Some("Admin User"),
        _ => None,
    }
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn tokens(text: &str) -> Vec<String> {
    let re = match Regex::new(r"\{\{\s*([\w.]+)\s*\}\}") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut names = Vec::new();
    for caps in re.captures_iter(text) {
        if let Some(name) = caps.get(1) {
            let value = name.as_str().to_string();
            if !names.contains(&value) {
                names.push(value);
            }
        }
    }
    names
}

fn render(text: &str, catalog: Option<&[String]>) -> (String, Vec<String>) {
    let escaped = esc(text);
    let re = match Regex::new(r"\{\{\s*([\w.]+)\s*\}\}") {
        Ok(re) => re,
        Err(_) => return (escaped.clone(), Vec::new()),
    };
    let mut missing: Vec<String> = Vec::new();
    let html = re.replace_all(&escaped, |caps: &regex::Captures<'_>| {
        let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let allowed = catalog.map_or(true, |list| list.iter().any(|item| item.as_str() == name));
        match (sample(name), allowed) {
            (Some(value), true) => esc(value),
            _ => {
                if !missing.iter().any(|item| item == name) {
                    missing.push(name.to_string());
                }
                format!(
                    "<mark class=\"tpl-missing\" data-token=\"{}\">{}</mark>",
                    esc(name),
                    esc(matched)
                )
            }
        }
    });
    (html.replace('\n', "<br>"), missing)
}

fn content_for(row: &Row, template: &TemplateDef) -> Content {
    let pinned = row.pinned_subject.is_some() || row.pinned_body.is_some();
    Content {
        subject: if pinned {
            row.pinned_subject.clone().unwrap_or_else(|| template.subject.clone())
        } else {
            template.subject.clone()
        },
        body: if pinned {
            row.pinned_body.clone().unwrap_or_else(|| template.body.clone())
        } else {
            template.body.clone()
        },
        channel: row.channel.clone(),
    }
}

fn state_label(state: &str) -> String {
    let text = if state.is_empty() { "scheduled" } else { state };
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "Scheduled".to_string(),
    }
}

fn group_rows(rows: &[Row]) -> Vec<StateGroup> {
    let mut states: Vec<StateGroup> = Vec::new();
    for row in rows {
        let state = if row.status.is_empty() {
            "scheduled".to_string()
        } else {
            row.status.to_lowercase()
        };
        let state_index = match states.iter().position(|group| group.state == state) {
            Some(index) => index,
            None => {
                states.push(StateGroup {
                    state: state.clone(),
                    count: 0,
                    versions: Vec::new(),
                });
                states.len() - 1
            }
        };
        let group = &mut states[state_index];
        group.count += 1;
        let version = row.pinned_version.clone();
        let version_index = match group
            .versions
            .iter()
            .position(|version_group| version_group.version == version)
        {
            Some(index) => index,
            None => {
                group.versions.push(VersionGroup {
                    version: version.clone(),
                    rows: Vec::new(),
                });
                group.versions.len() - 1
            }
        };
        group.versions[version_index].rows.push(row.clone());
    }
    states.sort_by(|left, right| {
        let order = |state: &str| match state {
            "scheduled" => 0,
            "running" => 1,
            "draft" => 2,
            _ => 3,
        };
        order(&left.state)
            .cmp(&order(&right.state))
            .then_with(|| left.state.cmp(&right.state))
    });
    states
}

fn changed_variables(old_text: &str, new_text: &str) -> Vec<String> {
    let before = tokens(old_text);
    let after = tokens(new_text);
    let mut changed = Vec::new();
    for name in &before {
        if !after.contains(name) {
            changed.push(name.clone());
        }
    }
    for name in &after {
        if !before.contains(name) && !changed.contains(name) {
            changed.push(name.clone());
        }
    }
    changed
}

fn unmapped_variables(text: &str, variables: &[String]) -> Vec<String> {
    let mut missing = Vec::new();
    for name in tokens(text) {
        if !variables.contains(&name) && !missing.contains(&name) {
            missing.push(name);
        }
    }
    missing
}

fn flags_for(
    group: &VersionGroup,
    old_content: &Content,
    proposed: &Proposed,
    variables: &[String],
    template: &TemplateDef,
) -> Vec<Flag> {
    let old_text = format!("{}\n{}", old_content.subject, old_content.body);
    let new_text = format!("{}\n{}", proposed.subject, proposed.body);
    let mut flags = Vec::new();
    let changed = changed_variables(&old_text, &new_text);
    if !changed.is_empty() {
        flags.push(Flag {
            kind: "changed".to_string(),
            text: format!("Changed variables: {}", changed.join(", ")),
        });
    }
    let unmapped = unmapped_variables(&new_text, variables);
    if !unmapped.is_empty() {
        flags.push(Flag {
            kind: "missing".to_string(),
            text: format!("Unmapped variables: {}", unmapped.join(", ")),
        });
    }
    let approved_campaign = group
        .rows
        .iter()
        .any(|row| row.approval.as_deref() == Some("approved"));
    if template.approved || approved_campaign {
        flags.push(Flag {
            kind: "approval".to_string(),
            text: "Approval is not renewed: the proposed content is not covered by the existing approval."
                .to_string(),
        });
    }
    flags
}

fn render_column(title: &str, content: &Content, variables: &[String]) -> Column {
    let mut html = String::new();
    let is_email = content.channel.is_empty() || content.channel == "email";
    let mut missing = Vec::new();
    if is_email && !content.subject.is_empty() {
        let (subject_html, subject_missing) = render(&content.subject, Some(variables));
        html.push_str(&format!(
            "<p class=\"tpl-impact-subject\">{subject_html}</p>"
        ));
        missing.extend(subject_missing);
    }
    let (body_html, body_missing) = render(&content.body, Some(variables));
    html.push_str(&format!(
        "<div class=\"tpl-impact-render\">{}</div>",
        if body_html.is_empty() {
            "Nothing to preview yet.".to_string()
        } else {
            body_html
        }
    ));
    missing.extend(body_missing);
    if !missing.is_empty() {
        html.push_str(&format!(
            "<p class=\"tpl-impact-unresolved\">Unresolved fields: {}</p>",
            missing.join(", ")
        ));
    }
    Column {
        title: title.to_string(),
        html,
    }
}

fn open_preview(
    rows: Vec<Row>,
    template: &TemplateDef,
    proposed: &Proposed,
    variables: &[String],
) -> ImpactCard {
    let groups = group_rows(&rows);
    let mut columns = Vec::new();
    let mut flags = Vec::new();
    for group in &groups {
        for version_group in &group.versions {
            let first = match version_group.rows.first() {
                Some(row) => row,
                None => continue,
            };
            let old_content = content_for(first, template);
            columns.push(render_column("Currently sends", &old_content, variables));
            let proposed_content = Content {
                subject: proposed.subject.clone(),
                body: proposed.body.clone(),
                channel: if proposed.channel.is_empty() {
                    first.channel.clone()
                } else {
                    proposed.channel.clone()
                },
            };
            columns.push(render_column("Proposed", &proposed_content, variables));
            flags.extend(flags_for(version_group, &old_content, proposed, variables, template));
        }
    }
    let back_buttons = rows
        .iter()
        .map(|row| BackButton {
            text: "Back to campaign".to_string(),
            campaign_id: row.campaign_id.clone(),
            pinned_version: row.pinned_version.clone(),
        })
        .collect::<Vec<_>>();
    ImpactCard {
        display: "flex".to_string(),
        summary: format!(
            "{} scheduled message(s) still reference this template. They keep their pinned content unless you re-pin them.",
            rows.len()
        ),
        note: "Preview only — nothing is sent or enqueued.".to_string(),
        confirm_text: format!("Save and re-pin {} message(s)", rows.len()),
        groups,
        columns,
        flags,
        back_buttons,
        rows,
        resolution: None,
        returned_campaign: None,
    }
}

impl ImpactCard {
    fn text(&self) -> String {
        let mut parts = Vec::new();
        parts.push(self.summary.clone());
        parts.push(self.note.clone());
        parts.push(self.confirm_text.clone());
        for group in &self.groups {
            parts.push(state_label(&group.state));
            parts.push(group.count.to_string());
            for version_group in &group.versions {
                parts.push(match &version_group.version {
                    Some(version) => format!("Pinned content {version}"),
                    None => "No pinned content".to_string(),
                });
                for row in &version_group.rows {
                    parts.push(row.name.clone());
                    if row.approval.as_deref() == Some("approved") {
                        parts.push("Approved".to_string());
                    }
                }
            }
        }
        for column in &self.columns {
            parts.push(column.title.clone());
            parts.push(column.html.clone());
        }
        for flag in &self.flags {
            parts.push(format!("{} {}", flag.kind, flag.text));
        }
        parts.join("\n")
    }

    fn confirm(&mut self) {
        self.display = "none".to_string();
        self.resolution = Some(true);
    }

    fn cancel(&mut self) {
        self.display = "none".to_string();
        self.resolution = Some(false);
    }

    fn click_back(&mut self, index: usize) {
        self.display = "none".to_string();
        self.resolution = Some(false);
        if let Some(row) = self.rows.get(index) {
            self.returned_campaign = Some(row.campaign_id.clone());
        }
    }

    fn versions(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.versions.len())
            .sum::<usize>()
    }
}

#[cfg(test)]
#[path = "campaign_impact_card/cases.rs"]
mod cases;
