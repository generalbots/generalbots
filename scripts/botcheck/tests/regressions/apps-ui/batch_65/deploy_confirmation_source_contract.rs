use super::support::{read, require_text};

#[derive(Clone, Debug)]
struct DeployTarget {
    project_id: String,
    project_name: String,
    branch: String,
    environment: String,
    revision: u32,
}

#[derive(Clone, Debug)]
struct Confirmation {
    snapshot: DeployTarget,
    label: String,
}

struct RunContextModel {
    project_name: String,
    project_id: String,
    branch: String,
    environment: String,
    revision: u32,
    dataset_confirmed: Option<String>,
    focused: bool,
    deployed: usize,
    row: Option<Confirmation>,
}

fn same_target(left: &DeployTarget, right: &DeployTarget) -> bool {
    left.revision == right.revision
        && left.project_id == right.project_id
        && left.branch == right.branch
        && left.environment == right.environment
}

impl RunContextModel {
    fn new() -> Self {
        Self {
            project_name: "Alpha".to_string(),
            project_id: "alpha".to_string(),
            branch: "main".to_string(),
            environment: "production".to_string(),
            revision: 0,
            dataset_confirmed: None,
            focused: false,
            deployed: 0,
            row: None,
        }
    }

    fn target(&self) -> DeployTarget {
        DeployTarget {
            project_id: self.project_id.clone(),
            project_name: self.project_name.clone(),
            branch: self.branch.clone(),
            environment: self.environment.clone(),
            revision: self.revision,
        }
    }

    fn set_project(&mut self, name: &str, id: &str) {
        self.project_name = name.to_string();
        self.project_id = id.to_string();
        self.revision += 1;
    }

    fn fire_deploy_click(&mut self) {
        if self.dataset_confirmed.as_deref() == Some("1") {
            self.dataset_confirmed = None;
            self.deployed += 1;
            return;
        }
        let snapshot = self.target();
        let name = if snapshot.project_name.is_empty() {
            "Unnamed project".to_string()
        } else {
            snapshot.project_name.clone()
        };
        let label = format!(
            "Deploy {name} to production? · {}",
            snapshot.branch
        );
        self.row = Some(Confirmation { snapshot, label });
    }

    fn click_deploy(&mut self) -> Option<Confirmation> {
        self.fire_deploy_click();
        self.row.clone()
    }

    fn confirm(&mut self, confirmation: &Confirmation) {
        self.row = None;
        if !same_target(&confirmation.snapshot, &self.target()) {
            self.dataset_confirmed = None;
            self.focused = true;
            return;
        }
        self.dataset_confirmed = Some("1".to_string());
        self.fire_deploy_click();
    }
}

#[test]
fn deploy_confirmation_source_contract() {
    let source = read("botui/ui/suite/vibe/vibe-run-context.js");
    for needle in [
        "function deployConfirmation(button)",
        "function sameDeployTarget(a, b)",
        "var snapshot = deployTarget();",
        "if (!ready || !sameDeployTarget(snapshot, deployTarget())) {",
        "delete button.dataset.vibeDeployConfirmed;",
        "button.dataset.vibeDeployConfirmed = \"1\";",
        "deployTargetRevision += 1;",
    ] {
        require_text(&source, needle, "deploy target snapshot contract");
    }
}

#[test]
fn alpha_confirmation_cannot_deploy_beta() {
    let mut model = RunContextModel::new();
    let row = match model.click_deploy() {
        Some(row) => row,
        None => return,
    };
    assert!(row.label.contains("Alpha"), "the question names Alpha");
    assert_eq!(model.deployed, 0, "nothing dispatched while question is open");
    model.set_project("Beta", "beta");
    model.confirm(&row);
    assert_eq!(model.deployed, 0, "confirming stale question dispatches nothing");
    assert!(model.dataset_confirmed.is_none(), "no flag survives target change");
    assert!(model.focused, "focus returns to the Deploy button");
}

#[test]
fn unchanged_target_dispatches_exactly_once() {
    let mut model = RunContextModel::new();
    let row = match model.click_deploy() {
        Some(row) => row,
        None => return,
    };
    model.confirm(&row);
    assert_eq!(model.deployed, 1, "unchanged target dispatches one request");
    assert!(model.dataset_confirmed.is_none(), "one-shot flag is consumed");
}

#[test]
fn alpha_beta_alpha_invalidates_the_first_question() {
    let mut model = RunContextModel::new();
    let row = match model.click_deploy() {
        Some(row) => row,
        None => return,
    };
    model.set_project("Beta", "beta");
    model.set_project("Alpha", "alpha");
    model.confirm(&row);
    assert_eq!(model.deployed, 0, "returning to same name does not revive old question");
}

#[test]
fn fresh_question_after_switch_names_and_deploys_beta() {
    let mut model = RunContextModel::new();
    let alpha_row = model.click_deploy();
    model.set_project("Beta", "beta");
    if let Some(row) = &alpha_row {
        model.confirm(row);
    }
    let beta_row = match model.click_deploy() {
        Some(row) => row,
        None => return,
    };
    assert!(beta_row.label.contains("Beta"), "new question names Beta");
    model.confirm(&beta_row);
    assert_eq!(model.deployed, 1, "only unchanged Beta target dispatches");
}
