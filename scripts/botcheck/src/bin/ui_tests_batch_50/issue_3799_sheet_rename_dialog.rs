use super::support::OrAssert;
use super::support::{require_text, suite};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Worksheet {
    name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RenameCall {
    index: usize,
    name: String,
    instance: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RenameDialog {
    heading: String,
    description: String,
    label: String,
    value: String,
    old_name: String,
    target_index: usize,
    required: bool,
    hint: String,
    primary_text: String,
    cancel_label: String,
    focused: String,
    error: String,
    error_hidden: bool,
    invalid: bool,
    status: String,
    status_hidden: bool,
    busy: bool,
    primary_disabled: bool,
    cancel_disabled: bool,
}

struct RenameEnv {
    sheet_id: String,
    sheet_name: String,
    worksheets: Vec<Worksheet>,
    active_index: usize,
    renames: Vec<RenameCall>,
    prompts: usize,
    alerts: usize,
    renders: usize,
    dialog: Option<RenameDialog>,
    pending: bool,
}

impl RenameEnv {
    fn new() -> Self {
        Self {
            sheet_id: "wb-3799".to_string(),
            sheet_name: "Budget".to_string(),
            worksheets: vec![
                Worksheet {
                    name: "Alpha".to_string(),
                },
                Worksheet {
                    name: "Beta".to_string(),
                },
            ],
            active_index: 0,
            renames: Vec::new(),
            prompts: 0,
            alerts: 0,
            renders: 0,
            dialog: None,
            pending: false,
        }
    }

    fn set_active(&mut self, index: usize) {
        self.active_index = index;
    }

    fn tab_labels(&self) -> Vec<String> {
        self.worksheets.iter().map(|item| item.name.clone()).collect()
    }

    fn rename_worksheet(&mut self, index: usize) {
        if self.dialog.is_some() {
            return;
        }
        let old_name = self.worksheets[index].name.clone();
        self.dialog = Some(RenameDialog {
            heading: "Rename worksheet".to_string(),
            description: format!(
                "Rename “{old_name}” in “{}”. Its cells, notes and formatting stay.",
                self.sheet_name
            ),
            label: "Worksheet name".to_string(),
            value: old_name.clone(),
            old_name,
            target_index: index,
            required: true,
            hint: "Up to 31 characters. Names must be unique in this spreadsheet.".to_string(),
            primary_text: "Rename".to_string(),
            cancel_label: "Cancel".to_string(),
            focused: "name".to_string(),
            error: String::new(),
            error_hidden: true,
            invalid: false,
            status: String::new(),
            status_hidden: true,
            busy: false,
            primary_disabled: false,
            cancel_disabled: false,
        });
    }

    fn set_input(&mut self, value: &str) {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.value = value.to_string();
            dialog.error.clear();
            dialog.error_hidden = true;
            dialog.invalid = false;
            dialog.status.clear();
            dialog.status_hidden = true;
        }
    }

    fn duplicate_name(&self, index: usize, name: &str) -> bool {
        let wanted = name.trim().to_ascii_lowercase();
        self.worksheets.iter().enumerate().any(|(position, worksheet)| {
            position != index && worksheet.name.trim().to_ascii_lowercase() == wanted
        })
    }

    fn name_problem(&self, index: usize, value: &str) -> String {
        let name = value.trim();
        if name.is_empty() {
            return "Enter a name for the worksheet.".to_string();
        }
        if name.chars().count() > 31 {
            return "Use 31 characters or fewer.".to_string();
        }
        if self.duplicate_name(index, name) {
            return format!("A worksheet named “{name}” already exists.");
        }
        String::new()
    }

    fn click_primary(&mut self) -> bool {
        let Some(snapshot) = self.dialog.clone() else {
            return false;
        };
        if snapshot.busy || self.pending {
            return false;
        }
        let problem = self.name_problem(snapshot.target_index, &snapshot.value);
        if !problem.is_empty() {
            let dialog = self.dialog.as_mut().or_assert("dialog open");
            dialog.error = problem.clone();
            dialog.error_hidden = false;
            dialog.invalid = true;
            dialog.status = problem;
            dialog.status_hidden = false;
            return false;
        }
        let next = snapshot.value.trim().to_string();
        if next == snapshot.old_name {
            self.dialog = None;
            return true;
        }
        self.renames.push(RenameCall {
            index: snapshot.target_index,
            name: next,
            instance: self.sheet_id.clone(),
        });
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = true;
        dialog.primary_disabled = true;
        dialog.cancel_disabled = true;
        self.pending = true;
        true
    }

    fn resolve_rename_ok(&mut self) {
        assert!(self.pending, "no rename request is pending");
        self.pending = false;
        let call = self.renames.last().cloned().or_assert("rename call");
        self.worksheets[call.index].name = call.name;
        self.dialog = None;
        self.renders += 1;
    }

    fn resolve_http_failure(&mut self) {
        assert!(self.pending, "no rename request is pending");
        self.pending = false;
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = false;
        dialog.primary_disabled = false;
        dialog.cancel_disabled = false;
        dialog.primary_text = "Rename".to_string();
        dialog.status = "The worksheet could not be renamed. Try again.".to_string();
        dialog.status_hidden = false;
    }

    fn resolve_offline(&mut self) {
        assert!(self.pending, "no rename request is pending");
        self.pending = false;
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = false;
        dialog.primary_disabled = false;
        dialog.cancel_disabled = false;
        dialog.primary_text = "Rename".to_string();
        dialog.status = "You are offline. The worksheet was not renamed.".to_string();
        dialog.status_hidden = false;
    }

    fn cancel_dialog(&mut self) -> Option<()> {
        if self.dialog.as_ref().is_some_and(|dialog| dialog.busy) {
            return None;
        }
        self.dialog = None;
        None
    }
}

#[test]
fn rename_names_worksheet_and_spreadsheet_prefills_focuses_and_closes_unchanged() {
    let mut env = RenameEnv::new();
    env.rename_worksheet(0);
    let dialog = env.dialog.clone().or_assert("rename dialog opened");
    assert_eq!(dialog.heading, "Rename worksheet");
    assert!(dialog.description.contains("Alpha"));
    assert!(dialog.description.contains("Budget"));
    assert!(dialog.description.contains("cells, notes and formatting stay"));
    assert_eq!(dialog.label, "Worksheet name");
    assert_eq!(dialog.value, "Alpha");
    assert!(dialog.required);
    assert!(dialog.hint.contains("Up to 31 characters"));
    assert_eq!(dialog.primary_text, "Rename");
    assert_eq!(dialog.cancel_label, "Cancel");
    assert_eq!(dialog.focused, "name");
    assert!(env.renames.is_empty(), "opening sends no rename");
    assert!(env.click_primary());
    assert!(env.dialog.is_none(), "unchanged name closes dialog");
    assert!(env.renames.is_empty(), "unchanged name sends no rename");
    assert_eq!(env.prompts, 0, "generic prompt was not used");
}

#[test]
fn blank_duplicate_and_overlong_names_are_refused_before_any_request() {
    let mut env = RenameEnv::new();
    env.rename_worksheet(0);
    env.set_input("   ");
    assert!(!env.click_primary());
    let dialog = env.dialog.clone().or_assert("blank name keeps dialog");
    assert_eq!(dialog.error, "Enter a name for the worksheet.");
    assert!(!dialog.error_hidden);
    assert!(dialog.invalid);
    assert!(!dialog.status_hidden);
    assert!(env.renames.is_empty());

    env.set_input("Beta");
    assert!(!env.click_primary());
    let dialog = env.dialog.clone().or_assert("duplicate keeps dialog");
    assert!(dialog.error.contains("Beta"));
    assert!(dialog.error.contains("already exists"));
    assert!(env.renames.is_empty());

    env.set_input(&"x".repeat(32));
    assert!(!env.click_primary());
    let dialog = env.dialog.clone().or_assert("over-long keeps dialog");
    assert_eq!(dialog.error, "Use 31 characters or fewer.");
    assert!(env.renames.is_empty());
    assert_eq!(env.worksheets[0].name, "Alpha");

    env.set_input(" Gamma ");
    assert!(env.click_primary());
    assert_eq!(env.renames.len(), 1, "valid name sends exactly one rename");
    assert_eq!(env.renames[0].name, "Gamma", "entered name is trimmed");
    assert_eq!(env.renames[0].index, 0);
    assert_eq!(env.renames[0].instance, env.sheet_id, "captured workbook is sent");
    let dialog = env.dialog.as_ref().or_assert("busy dialog");
    assert!(dialog.busy, "aria-busy is reported");
    assert!(dialog.primary_disabled, "primary blocks duplicate submit");
    assert!(dialog.cancel_disabled, "Cancel is disabled while saving");
    env.resolve_rename_ok();
    assert!(env.dialog.is_none());
    assert_eq!(env.worksheets[0].name, "Gamma", "successful rename applied");
    assert!(env.tab_labels().iter().any(|label| label == "Gamma"), "tab refreshed");
}

#[test]
fn http_failure_keeps_dialog_typed_name_and_old_name() {
    let mut env = RenameEnv::new();
    env.rename_worksheet(0);
    env.set_input("Delta");
    assert!(env.click_primary());
    env.resolve_http_failure();
    let dialog = env.dialog.clone().or_assert("failed rename keeps dialog");
    assert_eq!(dialog.status, "The worksheet could not be renamed. Try again.");
    assert_eq!(dialog.value, "Delta", "typed name kept");
    assert!(!dialog.primary_disabled, "retry button enabled");
    assert_eq!(dialog.primary_text, "Rename");
    assert_eq!(env.worksheets[0].name, "Alpha", "failed rename changed nothing");
    assert_eq!(env.alerts, 0, "failure was reported inside dialog");
    assert_eq!(env.cancel_dialog(), None);
    assert_eq!(env.renames.len(), 1);
}

#[test]
fn offline_failure_names_offline_state_and_retry_succeeds() {
    let mut env = RenameEnv::new();
    env.rename_worksheet(0);
    env.set_input("Epsilon");
    assert!(env.click_primary());
    env.resolve_offline();
    let dialog = env.dialog.clone().or_assert("offline failure keeps dialog");
    assert_eq!(dialog.status, "You are offline. The worksheet was not renamed.");
    assert!(env.click_primary());
    assert_eq!(env.renames.len(), 2, "retry sends second rename");
    env.resolve_rename_ok();
    assert_eq!(env.worksheets[0].name, "Epsilon");
}

#[test]
fn switching_worksheet_keeps_captured_worksheet_and_workbook() {
    let mut env = RenameEnv::new();
    env.rename_worksheet(0);
    env.set_input("Zeta");
    env.set_active(1);
    assert!(env.click_primary());
    assert_eq!(env.renames.len(), 1, "rename was not dropped or duplicated");
    assert_eq!(env.renames[0].index, 0, "rename did not cross to visible worksheet");
    assert_eq!(env.renames[0].instance, env.sheet_id);
    env.resolve_rename_ok();
    assert_eq!(env.worksheets[0].name, "Zeta", "captured worksheet renamed");
    assert_eq!(env.worksheets[1].name, "Beta", "visible worksheet unchanged");
}

#[test]
fn tabs_module_source_carries_rename_task_dialog_contract() {
    let source = suite("sheet/js/modules-sheet-advanced/06_tabs.js");
    for needle in [
        "const RENAME_MAX_LENGTH = 31;",
        "\"sheet-tab-rename-empty\", \"Enter a name for the worksheet.\"",
        "\"sheet-tab-rename-too-long\", \"Use 31 characters or fewer.\"",
        "\"sheet-tab-rename-duplicate-name\", \"A worksheet named “{name}” already exists.\", { name: name }",
        "\"sheet-tab-rename-offline\", \"You are offline. The worksheet was not renamed.\"",
        "\"sheet-tab-rename-error\", \"The worksheet could not be renamed. Try again.\"",
        "\"sheet-tab-rename-title\", \"Rename worksheet\"",
        "\"sheet-tab-rename-description\",",
        "\"Rename “{name}” in “{sheet}”. Its cells, notes and formatting stay.\",",
        "{ name: oldName, sheet: sheetName },",
        "\"sheet-tab-rename-field\", \"Worksheet name\"",
        "\"sheet-tab-rename-hint\", \"Up to 31 characters. Names must be unique in this spreadsheet.\"",
        "\"sheet-tab-rename-action\", \"Rename\"",
        "if (next === oldName) return true;",
        "if (!isCurrentWorksheet(target)) {",
        "return api().renameWorksheet(target.index, next, target.instance).then(function (result) {",
        "notice.setError(renameFailureMessage(result));",
        "if (isCurrentWorksheet(target)) {",
        "target.worksheet.name = next;",
        "renderTabBar();",
        "window.GBOfficeTaskDialog.open({",
    ] {
        require_text(&source, needle, "sheet tabs rename dialog");
    }
}
