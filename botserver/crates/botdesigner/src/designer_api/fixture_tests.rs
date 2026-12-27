use super::*;
use std::collections::HashMap;

struct MemoryBackend {
    dialogs: HashMap<String, String>,
    changes: HashMap<String, String>,
    drive: HashMap<String, String>,
    fail_drive: bool,
}

impl MemoryBackend {
    fn new() -> Self {
        Self {
            dialogs: HashMap::new(),
            changes: HashMap::new(),
            drive: HashMap::new(),
            fail_drive: false,
        }
    }
}

impl FixtureBackend for MemoryBackend {
    fn insert_dialog(&mut self, row: &FixtureDialogRow) -> Result<bool, String> {
        if self.dialogs.contains_key(&row.id) {
            return Ok(false);
        }
        self.dialogs.insert(row.id.clone(), row.content.clone());
        Ok(true)
    }

    fn insert_change(&mut self, row: &FixtureChangeRow) -> Result<bool, String> {
        if self.changes.contains_key(&row.id) {
            return Ok(false);
        }
        self.changes.insert(row.id.clone(), row.new_content.clone());
        Ok(true)
    }

    fn drive_exists(&mut self, bucket: &str, key: &str) -> Result<bool, String> {
        Ok(self.drive.contains_key(&format!("{bucket}/{key}")))
    }

    fn drive_write(&mut self, bucket: &str, key: &str, content: &str) -> Result<(), String> {
        if self.fail_drive {
            return Err("drive unavailable".to_string());
        }
        self.drive
            .insert(format!("{bucket}/{key}"), content.to_string());
        Ok(())
    }
}

#[test]
fn fixture_document_is_complete_and_matches_validator() -> Result<(), String> {
    let fixture = load_fixture()?;
    if fixture.templates.len() < 2 {
        return Err("fixture must provide at least two templates".to_string());
    }
    for template in &fixture.templates {
        if template.content.trim().is_empty()
            || template.graph.nodes.is_empty()
            || template.history.len() < 2
        {
            return Err(format!("template {} is incomplete", template.key));
        }
        let validation = crate::designer_api::graph::validate_graph(&template.graph, &template.content);
        if !validation.valid {
            return Err(format!(
                "template {} must validate: {:?}",
                template.key, validation.errors
            ));
        }
        if !template.file_name.ends_with(".bas") {
            return Err(format!("template {} must name a .bas file", template.key));
        }
    }
    if fixture.invalid_sample.expected_errors.is_empty() {
        return Err("invalid sample must list expected errors".to_string());
    }
    Ok(())
}

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() -> Result<(), String> {
    let branch = SAMPLE_BRANCH_ID;
    let other = Uuid::from_u128(42);
    let first = fixture_dialog_id(branch, "welcome");
    if first != fixture_dialog_id(branch, "welcome") {
        return Err("dialog id must be deterministic".to_string());
    }
    if first == fixture_dialog_id(other, "welcome") {
        return Err("dialog id must be branch scoped".to_string());
    }
    if first == fixture_dialog_id(branch, "support") {
        return Err("dialog keys must not collide".to_string());
    }
    let change = fixture_change_id(branch, "welcome", "draft");
    if change != fixture_change_id(branch, "welcome", "draft")
        || change == fixture_change_id(other, "welcome", "draft")
        || change == fixture_change_id(branch, "welcome", "current")
    {
        return Err("change ids must be deterministic, branch and key scoped".to_string());
    }
    Ok(())
}

#[test]
fn fixture_seed_is_idempotent_preserves_edits_and_scopes_siblings() -> Result<(), String> {
    let fixture = load_fixture()?;
    let branch = SAMPLE_BRANCH_ID;
    let bot_id = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
    let mut backend = MemoryBackend::new();
    let first = run_fixture_seed(
        &fixture,
        branch,
        Some(bot_id),
        "sample.gborg",
        "sample.gbai/sample.gbdialog/",
        &mut backend,
    )?;
    if first.dialogs_inserted != fixture.templates.len()
        || first.changes_inserted != fixture.templates.len() * 2
        || first.drive_written != fixture.templates.len()
    {
        return Err(format!("unexpected first seed counts: {:?}", first));
    }
    let welcome_id = fixture_dialog_id(branch, "welcome").to_string();
    if let Some(edited) = backend.dialogs.get_mut(&welcome_id) {
        *edited = "TALK \"Edited\"\n".to_string();
    } else {
        return Err("seeded welcome dialog missing".to_string());
    }
    let second = run_fixture_seed(
        &fixture,
        branch,
        Some(bot_id),
        "sample.gborg",
        "sample.gbai/sample.gbdialog/",
        &mut backend,
    )?;
    if second.dialogs_inserted != 0
        || second.changes_inserted != 0
        || second.drive_written != 0
        || second.dialogs_skipped != fixture.templates.len()
    {
        return Err(format!("rerun must insert nothing: {:?}", second));
    }
    if backend.dialogs.get(&welcome_id).map(|value| value.as_str())
        != Some("TALK \"Edited\"\n")
    {
        return Err("rerun must preserve edited dialog".to_string());
    }
    if backend.drive.len() != fixture.templates.len() {
        return Err("rerun must not duplicate Drive scripts".to_string());
    }
    if !backend.drive.contains_key("sample.gborg/sample.gbai/sample.gbdialog/sample-welcome.bas") {
        return Err("fixture script must land in the bot .gbdialog folder".to_string());
    }
    let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    let other = run_fixture_seed(
        &fixture,
        other_branch,
        Some(bot_id),
        "sample.gborg",
        "sample.gbai/sample.gbdialog/",
        &mut backend,
    )?;
    if other.dialogs_inserted != fixture.templates.len() {
        return Err("another branch gets its own fixture rows".to_string());
    }
    if backend
        .dialogs
        .get(&fixture_dialog_id(other_branch, "welcome").to_string())
        .is_none()
    {
        return Err("other branch dialog id missing".to_string());
    }
    Ok(())
}

#[test]
fn fixture_tolerates_drive_failure_without_failing_dialog_rows() -> Result<(), String> {
    let fixture = load_fixture()?;
    let mut backend = MemoryBackend::new();
    backend.fail_drive = true;
    let report = run_fixture_seed(
        &fixture,
        SAMPLE_BRANCH_ID,
        None,
        "sample.gborg",
        "sample.gbai/sample.gbdialog/",
        &mut backend,
    )?;
    if report.dialogs_inserted != fixture.templates.len() || report.drive_failed != fixture.templates.len()
    {
        return Err(format!("unexpected offline Drive report: {:?}", report));
    }
    if report.changes_inserted != 0 {
        return Err("without a bot id no change rows are written".to_string());
    }
    Ok(())
}

#[test]
fn template_gallery_exposes_documents_for_every_template() -> Result<(), String> {
    let fixture = load_fixture()?;
    let summaries = template_summaries();
    if summaries.len() != fixture.templates.len() {
        return Err("template summaries must cover every template".to_string());
    }
    for template in &fixture.templates {
        let document = template_document(&template.key)?;
        if document.content.trim().is_empty() || document.graph.nodes.is_empty() {
            return Err(format!("template {} document is empty", template.key));
        }
        if template_document("missing-template").is_ok() {
            return Err("unknown template must be rejected".to_string());
        }
    }
    Ok(())
}
