//! Port of the editor/tab model half of
//! `botui/ui/suite/tests/issue_3614_offline.js`.

#[derive(Clone)]
struct TemplateFields {
    id: String,
    name: String,
    channel: String,
    subject: String,
    body: String,
    ai_prompt: String,
    updated_at: Option<String>,
}

#[derive(Clone)]
struct CampaignRef {
    id: String,
    name: String,
    status: Option<String>,
    pinned_version: Option<String>,
}

#[derive(Clone)]
struct DraftSnapshot {
    template_id: String,
    template: TemplateFields,
    revision: Option<String>,
    loaded_hash: String,
    content_hash: String,
    dirty: bool,
    campaign: Option<CampaignRef>,
}

fn content_hash(template: &TemplateFields) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        template.name, template.channel, template.subject, template.body, template.ai_prompt
    )
}

struct EditorModel {
    open: bool,
    template: TemplateFields,
    loaded_hash: String,
    content_hash: String,
    campaign: Option<CampaignRef>,
    snapshots: Vec<DraftSnapshot>,
    backs: Vec<(String, DraftSnapshot)>,
    impact_open: bool,
    impact_display: String,
    back_button_hidden: bool,
    back_button_title: String,
}

impl EditorModel {
    fn boot() -> Self {
        let template = TemplateFields {
            id: "tpl-1".to_string(),
            name: "Welcome".to_string(),
            channel: "email".to_string(),
            subject: "Hi {{contact.name}}".to_string(),
            body: "Original {{contact.name}}".to_string(),
            ai_prompt: String::new(),
            updated_at: Some("2026-12-01T00:00:00Z".to_string()),
        };
        let hash = content_hash(&template);
        Self {
            open: false,
            template,
            loaded_hash: hash.clone(),
            content_hash: hash,
            campaign: None,
            snapshots: Vec::new(),
            backs: Vec::new(),
            impact_open: false,
            impact_display: "none".to_string(),
            back_button_hidden: true,
            back_button_title: String::new(),
        }
    }

    fn open_template(&mut self, template: &TemplateFields) {
        self.template = template.clone();
        self.loaded_hash = content_hash(template);
        self.content_hash = self.loaded_hash.clone();
        self.campaign = None;
        self.open = true;
        self.update_back_control();
    }

    fn edit(&mut self, name: Option<&str>, subject: Option<&str>, body: Option<&str>) {
        if let Some(value) = name {
            self.template.name = value.to_string();
        }
        if let Some(value) = subject {
            self.template.subject = value.to_string();
        }
        if let Some(value) = body {
            self.template.body = value.to_string();
        }
        self.content_hash = content_hash(&self.template);
    }

    fn snapshot(&self) -> DraftSnapshot {
        DraftSnapshot {
            template_id: self.template.id.clone(),
            template: self.template.clone(),
            revision: self.template.updated_at.clone(),
            loaded_hash: self.loaded_hash.clone(),
            content_hash: self.content_hash.clone(),
            dirty: self.content_hash != self.loaded_hash,
            campaign: self.campaign.clone(),
        }
    }

    fn close(&mut self) {
        if !self.open {
            return;
        }
        let snap = self.snapshot();
        self.snapshots.push(snap);
        self.open = false;
    }

    fn resume(&mut self, snapshot: &DraftSnapshot) -> bool {
        self.template = snapshot.template.clone();
        self.loaded_hash = snapshot.loaded_hash.clone();
        self.content_hash = snapshot.content_hash.clone();
        self.campaign = snapshot.campaign.clone();
        self.open = true;
        self.update_back_control();
        true
    }

    fn revision_label(&self) -> String {
        if self.content_hash != self.loaded_hash {
            "Unsaved changes".to_string()
        } else {
            "Saved".to_string()
        }
    }

    fn submit(&mut self) {
        self.impact_open = true;
        self.impact_display = "flex".to_string();
    }

    fn campaign_for(row: &BackRow) -> CampaignRef {
        CampaignRef {
            id: if row.campaign_id.is_empty() {
                row.id.clone()
            } else {
                row.campaign_id.clone()
            },
            name: row.name.clone(),
            status: Some(row.status.clone()),
            pinned_version: Some(row.pinned_version.clone()),
        }
    }

    fn click_impact_back(&mut self, row: &BackRow) {
        self.campaign = Some(Self::campaign_for(row));
        let snap = self.snapshot();
        let id = snap
            .campaign
            .as_ref()
            .map(|campaign| campaign.id.clone())
            .unwrap_or_else(|| row.campaign_id.clone());
        self.backs.push((id, snap));
        self.impact_open = false;
        self.impact_display = "none".to_string();
        self.open = false;
    }

    fn update_back_control(&mut self) {
        self.back_button_hidden = self.campaign.is_none();
        if let Some(campaign) = &self.campaign {
            let label = "Back to campaign";
            self.back_button_title = match &campaign.pinned_version {
                Some(version) => format!("{label} — Pinned content {version}"),
                None => label.to_string(),
            };
        }
    }

    fn click_editor_back(&mut self, row: &BackRow) {
        self.campaign = Some(Self::campaign_for(row));
        let snap = self.snapshot();
        let id = snap
            .campaign
            .as_ref()
            .map(|campaign| campaign.id.clone())
            .unwrap_or_else(|| row.campaign_id.clone());
        self.backs.push((id, snap));
    }
}

#[derive(Clone)]
struct BackRow {
    campaign_id: String,
    id: String,
    name: String,
    status: String,
    pinned_version: String,
}

#[derive(Clone)]
struct TabsDraft {
    template_id: String,
    template_name: String,
    template_body: String,
    revision: String,
    dirty: bool,
    campaign_id: Option<String>,
}

struct TabsModel {
    current: String,
    draft: Option<TabsDraft>,
    resumed: Vec<TabsDraft>,
    suspend_snapshot: Option<TabsDraft>,
    status: String,
    rows: Vec<(String, String)>,
    return_target: Option<String>,
    focused: Option<String>,
}

impl TabsModel {
    fn boot(rows: Vec<(String, String)>) -> Self {
        Self {
            current: "templates".to_string(),
            draft: None,
            resumed: Vec::new(),
            suspend_snapshot: None,
            status: String::new(),
            rows,
            return_target: None,
            focused: None,
        }
    }

    fn activate(&mut self, view: &str, focus: Option<(&str, &str, &str)>) {
        if self.current == "templates" && view != "templates" {
            if let Some(snapshot) = self.suspend_snapshot.take() {
                self.draft = Some(snapshot);
            }
        }
        self.current = view.to_string();
        if view == "templates" {
            if let Some(snapshot) = self.draft.clone() {
                self.resumed.push(snapshot.clone());
                self.status = format!(
                    "Restored your unsaved template draft for {}.",
                    snapshot.template_name
                );
            }
        }
        if let Some((id, revision, name)) = focus {
            if view == "all" {
                self.return_target = Some(id.to_string());
                self.focused = Some(id.to_string());
                let mut text = format!("Back to {name}. Your template draft is kept.");
                if !revision.is_empty() {
                    text.push_str(&format!(" · Revision {revision}"));
                }
                self.status = text;
            }
        }
    }

    fn on_back_to_campaign(&mut self, row: &BackRow, snapshot: TabsDraft) {
        self.draft = Some(snapshot);
        let focus_name = self
            .rows
            .iter()
            .find(|(id, _)| id == &row.campaign_id)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| row.name.clone());
        self.activate(
            "all",
            Some((&row.campaign_id, &row.pinned_version, &focus_name)),
        );
    }
}

#[cfg(test)]
#[path = "campaign_editor_flows/tests.rs"]
mod tests;
