use regex::Regex;
use std::sync::OnceLock;

use super::support::regex;

pub const PROJECT_IMPORT_DEFAULT_ACCEPT: &str = ".xml,.csv,.json";

pub const MPP_UNSUPPORTED_SERVER_ERROR: &str =
    "Native Microsoft Project (.mpp) files cannot be read here yet. No project was created.";
pub const LEGACY_SERVER_ERROR: &str = "MPP12 (Project 2007) cannot be read here. Supported: MPP14 (Microsoft Project 2010 and later). In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created.";
pub const PROTECTED_SERVER_ERROR: &str = "This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. No project was created.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    Idle,
    XmlOk,
    Unsupported,
    MppOk,
    Legacy,
    Protected,
}

#[derive(Clone, Debug)]
pub struct ImportFile {
    pub name: String,
    pub mime: String,
    pub size: u64,
}

impl ImportFile {
    pub fn mpp() -> Self {
        Self {
            name: "Plan.MPP".to_string(),
            mime: "application/vnd.ms-project".to_string(),
            size: 8,
        }
    }

    pub fn xml(size: u64) -> Self {
        Self {
            name: "plan.xml".to_string(),
            mime: "text/xml".to_string(),
            size,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportButton {
    pub label: String,
    pub action: String,
}

#[derive(Clone, Debug)]
pub struct ImportNotice {
    pub hidden: bool,
    pub text: String,
    pub role: Option<String>,
    pub tone: Option<String>,
    pub aria_live: Option<String>,
    pub buttons: Vec<ImportButton>,
}

impl ImportNotice {
    fn hidden() -> Self {
        Self {
            hidden: true,
            text: String::new(),
            role: Some("status".to_string()),
            tone: None,
            aria_live: Some("polite".to_string()),
            buttons: Vec::new(),
        }
    }

    pub fn visible(&self) -> bool {
        !self.hidden
    }
}

#[derive(Clone, Debug)]
pub struct ImportInput {
    pub accept: String,
    pub data_allow_mpp: Option<String>,
    pub value: String,
    pub files: Vec<ImportFile>,
}

#[derive(Clone, Debug)]
pub struct ImportTask {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct FetchCall {
    pub url: String,
    pub form_entry_name: Option<String>,
}

pub struct ProjectImportApp {
    pub mode: ImportMode,
    pub input: ImportInput,
    pub notice: ImportNotice,
    pub current_project_id: String,
    pub current_project_data_name: String,
    pub current_tasks: Vec<ImportTask>,
    pub current_tasks_loaded: bool,
    pub fetch_calls: Vec<FetchCall>,
    pub modal_alerts: Vec<String>,
    pub select_calls: Vec<String>,
    pub list_calls: usize,
    pub picker_clicks: usize,
}

impl ProjectImportApp {
    pub fn new() -> Self {
        Self {
            mode: ImportMode::Idle,
            input: ImportInput {
                accept: PROJECT_IMPORT_DEFAULT_ACCEPT.to_string(),
                data_allow_mpp: None,
                value: "C:\\fakepath\\Plan.MPP".to_string(),
                files: Vec::new(),
            },
            notice: ImportNotice::hidden(),
            current_project_id: "p-valid".to_string(),
            current_project_data_name: "Alpha".to_string(),
            current_tasks: vec![ImportTask {
                id: "task-1".to_string(),
                name: "Design".to_string(),
            }],
            current_tasks_loaded: true,
            fetch_calls: Vec::new(),
            modal_alerts: Vec::new(),
            select_calls: Vec::new(),
            list_calls: 0,
            picker_clicks: 0,
        }
    }

    pub fn project_t(key: &str, fallback: &str, params: &[(&str, String)]) -> String {
        if key == "action-cancel" && fallback.is_empty() {
            return "Cancel".to_string();
        }
        let mut text = if fallback.is_empty() {
            key.to_string()
        } else {
            fallback.to_string()
        };
        for (name, value) in params {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    pub fn trigger_import_picker(&mut self, accept: Option<&str>) {
        let target = accept.unwrap_or(PROJECT_IMPORT_DEFAULT_ACCEPT);
        self.input.accept = target.to_string();
        if target == ".mpp" {
            self.input.data_allow_mpp = Some("1".to_string());
        } else {
            self.input.data_allow_mpp = None;
        }
        self.picker_clicks += 1;
    }

    pub fn trigger_mpp_import_picker(&mut self) {
        self.trigger_import_picker(Some(".mpp"));
    }

    pub fn hide_notice(&mut self) {
        self.notice.text.clear();
        self.notice.tone = None;
        self.notice.role = None;
        self.notice.aria_live = None;
        self.notice.hidden = true;
        self.notice.buttons.clear();
    }

    fn show_notice(&mut self, message: String, buttons: Vec<ImportButton>, tone: Option<&str>) {
        self.notice.text = message;
        self.notice.role = Some("alert".to_string());
        self.notice.aria_live = Some("assertive".to_string());
        self.notice.tone = Some(tone.unwrap_or("error").to_string());
        self.notice.hidden = false;
        self.notice.buttons = buttons;
    }

    pub fn show_unsupported_mpp_notice(&mut self, detail: Option<&str>) {
        let detail = detail.unwrap_or("");
        let version = project_import_mpp_version(detail);
        let message = if !version.is_empty() {
            Self::project_t(
                "project-import-mpp-version-unsupported",
                "This file is {version}. Only Microsoft Project 2010 and later can be read directly. In Microsoft Project, choose File > Save As > XML. No project was created.",
                &[("version", version)],
            )
        } else if regex("(?i)password protected").is_match(detail) {
            Self::project_t(
                "project-import-mpp-password",
                "This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. Remove the password in Microsoft Project, then try again or save it as XML. No project was created.",
                &[],
            )
        } else {
            Self::project_t(
                "project-import-mpp-unsupported",
                "Native Microsoft Project (.mpp) files cannot be read here. In Microsoft Project, choose File > Save As > XML, then choose Open again. No project was created.",
                &[],
            )
        };
        let buttons = vec![
            ImportButton {
                label: Self::project_t("project-import-choose-xml", "Choose XML", &[]),
                action: "xml".to_string(),
            },
            ImportButton {
                label: Self::project_t("action-cancel", "Cancel", &[]),
                action: "cancel".to_string(),
            },
        ];
        self.show_notice(message, buttons, None);
    }

    pub fn button_label(&self, action: &str) -> Option<String> {
        self.notice
            .buttons
            .iter()
            .find(|button| button.action == action)
            .map(|button| button.label.clone())
    }

    pub fn click_notice_action(&mut self, action: &str) {
        let has_action = self.notice.buttons.iter().any(|button| button.action == action);
        if !has_action {
            return;
        }
        match action {
            "xml" => {
                self.hide_notice();
                self.trigger_import_picker(Some(".xml"));
            }
            "cancel" => self.hide_notice(),
            _ => {}
        }
    }

    pub fn handle_import_file(&mut self) {
        let file = match self.input.files.first() {
            Some(file) => file.clone(),
            None => return,
        };
        if project_import_is_native_mpp(&file) && self.input.data_allow_mpp.as_deref() != Some("1") {
            self.input.value.clear();
            self.show_unsupported_mpp_notice(None);
            return;
        }
        self.fetch_calls.push(FetchCall {
            url: "/api/projects/import".to_string(),
            form_entry_name: Some("file".to_string()),
        });
        match self.mode {
            ImportMode::XmlOk | ImportMode::MppOk => {
                let project_id = if self.mode == ImportMode::XmlOk {
                    "p-imported"
                } else {
                    "p-mpp"
                };
                self.input.value.clear();
                self.hide_notice();
                self.list_calls += 1;
                self.select_calls.push(project_id.to_string());
            }
            _ => {
                let (status, error) = match self.mode {
                    ImportMode::Unsupported => (400, MPP_UNSUPPORTED_SERVER_ERROR.to_string()),
                    ImportMode::Legacy => (400, LEGACY_SERVER_ERROR.to_string()),
                    ImportMode::Protected => (400, PROTECTED_SERVER_ERROR.to_string()),
                    _ => (400, "boom".to_string()),
                };
                self.input.value.clear();
                if project_import_looks_unsupported_mpp(&error) {
                    self.show_unsupported_mpp_notice(Some(&error));
                } else {
                    let detail = if error.is_empty() {
                        status.to_string()
                    } else {
                        error
                    };
                    let message = Self::project_t(
                        "project-import-failed",
                        "Import failed: {error}",
                        &[("error", detail)],
                    );
                    let buttons = vec![ImportButton {
                        label: Self::project_t("action-cancel", "Cancel", &[]),
                        action: "cancel".to_string(),
                    }];
                    self.show_notice(message, buttons, None);
                }
            }
        }
    }
}

pub fn project_import_mpp_version(detail: &str) -> String {
    static VERSION_RE: OnceLock<Regex> = OnceLock::new();
    let re = VERSION_RE.get_or_init(|| regex(r"\bMPP\d+\b(?:\s*\([^)]*\))?"));
    match re.find(detail) {
        Some(found) => found.as_str().to_string(),
        None => String::new(),
    }
}

pub fn project_import_is_native_mpp(file: &ImportFile) -> bool {
    let name = file.name.to_lowercase();
    let mime = file.mime.to_lowercase();
    name.ends_with(".mpp") || mime == "application/vnd.ms-project"
}

pub fn project_import_looks_unsupported_mpp(detail: &str) -> bool {
    static LOOKS_RE: OnceLock<Regex> = OnceLock::new();
    let re = LOOKS_RE.get_or_init(|| {
        regex(r"(?i)\.mpp|\bmpp\d|mpp_unsupported|microsoft project")
    });
    re.is_match(detail)
}
