use super::support::{read, require_match, suite};

#[test]
fn issue_3289_automation_status_pause_and_delete_contract() {
    let backend = read("botserver/crates/botintegrations/src/handlers_automations.rs");
    require_match(&backend, r"last_run_status", "automation status field");
    require_match(&backend, r"LIKE 'error:%'", "error outcome mapped to failure");
    let view = suite("integrations/modules/06_automations.js");
    require_match(
        &view,
        r"item\.last_run_status \|\| item\.last_status",
        "view falls back to legacy last_status",
    );
    require_match(&view, r#"data-action="pause-automation""#, "pause action");
    require_match(&view, r#"data-action="delete-automation""#, "delete action");
}
