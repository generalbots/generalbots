use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) kind: String,
    pub(crate) value: String,
    pub(crate) required: bool,
    pub(crate) hint: Option<String>,
    pub(crate) placeholder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskRequest {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) fields: Vec<Field>,
    pub(crate) confirm_label: String,
    pub(crate) cancel_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) src: String,
    pub(crate) alt: String,
    pub(crate) class_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FormatCall {
    pub(crate) command: String,
    pub(crate) html: String,
}

pub(crate) struct Authoring {
    pub(crate) doc_name: String,
    pub(crate) selected: String,
    pub(crate) prompts: usize,
    pub(crate) saves: usize,
    pub(crate) formats: Vec<FormatCall>,
    pub(crate) images: Vec<Image>,
    pub(crate) dialog: Option<TaskRequest>,
    pub(crate) active_focus: String,
    pub(crate) shell_available: bool,
    pub(crate) errors: BTreeMap<String, String>,
    pub(crate) status: String,
    pub(crate) status_hidden: bool,
}

impl Authoring {
    pub(crate) fn new() -> Self {
        Self {
            doc_name: "Q3 Report".to_string(),
            selected: "Quarterly results".to_string(),
            prompts: 0,
            saves: 0,
            formats: Vec::new(),
            images: Vec::new(),
            dialog: None,
            active_focus: "docs-insert-image".to_string(),
            shell_available: true,
            errors: BTreeMap::new(),
            status: String::new(),
            status_hidden: true,
        }
    }

    pub(crate) fn image_request(&self) -> TaskRequest {
        TaskRequest {
            id: "docs-image".to_string(),
            title: "Insert image".to_string(),
            description: format!(
                "The image is inserted at the cursor in “{}”.",
                self.doc_name
            ),
            fields: vec![
                Field {
                    name: "url".to_string(),
                    label: "Image address".to_string(),
                    kind: "url".to_string(),
                    value: String::new(),
                    required: true,
                    hint: None,
                    placeholder: Some("https://…".to_string()),
                },
                Field {
                    name: "alt".to_string(),
                    label: "Alt text".to_string(),
                    kind: "text".to_string(),
                    value: String::new(),
                    required: true,
                    hint: Some("Describe the image for people who cannot see it.".to_string()),
                    placeholder: None,
                },
            ],
            confirm_label: "Insert image".to_string(),
            cancel_label: "Cancel".to_string(),
        }
    }

    pub(crate) fn link_request(&self) -> TaskRequest {
        let description = if self.selected.trim().is_empty() {
            "The link is inserted at the cursor.".to_string()
        } else {
            format!("The link is applied to “{}”.", self.selected.trim())
        };
        TaskRequest {
            id: "docs-link".to_string(),
            title: "Insert link".to_string(),
            description,
            fields: vec![
                Field {
                    name: "url".to_string(),
                    label: "Link address".to_string(),
                    kind: "url".to_string(),
                    value: String::new(),
                    required: true,
                    hint: None,
                    placeholder: Some("https://…".to_string()),
                },
                Field {
                    name: "text".to_string(),
                    label: "Text to display".to_string(),
                    kind: "text".to_string(),
                    value: self.selected.clone(),
                    required: false,
                    hint: Some("Leave empty to show the address itself.".to_string()),
                    placeholder: None,
                },
            ],
            confirm_label: "Insert link".to_string(),
            cancel_label: "Cancel".to_string(),
        }
    }

    pub(crate) fn open_image(&mut self) -> bool {
        if !self.shell_available {
            return false;
        }
        self.dialog = Some(self.image_request());
        self.active_focus = "url".to_string();
        self.errors.clear();
        true
    }

    pub(crate) fn open_link(&mut self) -> bool {
        if !self.shell_available {
            return false;
        }
        self.dialog = Some(self.link_request());
        self.active_focus = "url".to_string();
        self.errors.clear();
        true
    }

    pub(crate) fn cancel_dialog(&mut self) {
        self.dialog = None;
        self.active_focus = "docs-insert-image".to_string();
    }

    pub(crate) fn escape_dialog(&mut self) {
        self.cancel_dialog();
    }

    pub(crate) fn valid_image_url(value: &str) -> bool {
        let regex = Regex::new(r"(?i)^https?://\S+$").unwrap_or_else(|_| unreachable!());
        regex.is_match(value.trim())
    }

    pub(crate) fn valid_link_url(value: &str) -> bool {
        let regex =
            Regex::new(r"(?i)^(https?://|mailto:|tel:)\S+$").unwrap_or_else(|_| unreachable!());
        regex.is_match(value.trim())
    }

    pub(crate) fn submit_image(&mut self, url: &str, alt: &str) -> bool {
        assert!(self.dialog.is_some(), "image dialog is open");
        self.errors.clear();
        self.status.clear();
        self.status_hidden = true;
        if !Self::valid_image_url(url) {
            self.errors.insert(
                "url".to_string(),
                "Enter an address starting with https:// or http://.".to_string(),
            );
        }
        if alt.trim().is_empty() {
            self.errors.insert(
                "alt".to_string(),
                "Describe the image in a few words.".to_string(),
            );
        }
        if !self.errors.is_empty() {
            self.status = self.errors.values().next().cloned().unwrap_or_default();
            self.status_hidden = false;
            return false;
        }
        self.dialog = None;
        self.images.push(Image {
            src: url.trim().to_string(),
            alt: alt.trim().to_string(),
            class_name: "docs-image".to_string(),
        });
        self.saves += 1;
        true
    }

    pub(crate) fn submit_link(&mut self, url: &str, label: &str) -> bool {
        assert!(self.dialog.is_some(), "link dialog is open");
        self.errors.clear();
        self.status.clear();
        self.status_hidden = true;
        if !Self::valid_link_url(url) {
            self.errors.insert(
                "url".to_string(),
                "Enter an address starting with https://, http://, mailto: or tel:.".to_string(),
            );
            self.status = self.errors["url"].clone();
            self.status_hidden = false;
            return false;
        }
        self.dialog = None;
        let url = url.trim();
        let label = if label.trim().is_empty() {
            if self.selected.trim().is_empty() {
                url.to_string()
            } else {
                self.selected.trim().to_string()
            }
        } else {
            label.trim().to_string()
        };
        self.formats.push(FormatCall {
            command: "insertHTML".to_string(),
            html: format!("<a href=\"{url}\">{label}</a>"),
        });
        self.saves += 1;
        true
    }

    pub(crate) fn fallback_image_apply(&mut self, url: &str, alt: &str) {
        self.images.push(Image {
            src: url.trim().to_string(),
            alt: alt.trim().to_string(),
            class_name: "docs-image".to_string(),
        });
    }

    pub(crate) fn fallback_link_prompt(&mut self) -> Option<bool> {
        self.prompts += 1;
        let url = "https://legacy.example/report".to_string();
        if !self.selected.trim().is_empty() {
            self.formats.push(FormatCall {
                command: "createLink".to_string(),
                html: url,
            });
        } else {
            self.formats.push(FormatCall {
                command: "insertHTML".to_string(),
                html: format!("<a href=\"{url}\">{url}</a>"),
            });
        }
        self.saves += 1;
        None
    }
}

pub(crate) fn field<'a>(request: &'a TaskRequest, name: &str) -> &'a Field {
    request
        .fields
        .iter()
        .find(|item| item.name == name)
        .unwrap_or_else(|| { assert!(false, "missing field {name}"); loop {} })
}
