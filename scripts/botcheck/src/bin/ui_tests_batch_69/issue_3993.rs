use super::new_task_model::{NewTaskHarness, SERVER_ID};
use super::support::{matches, require_match, require_text, suite};

fn error_message(view: &NewTaskHarness) -> String {
    match view.error.as_ref() {
        Some(error) => error.message.clone(),
        None => String::new(),
    }
}

fn error_visible(view: &NewTaskHarness, expected: &str) -> bool {
    match view.error.as_ref() {
        Some(error) => !error.hidden && error.message.contains(expected),
        None => false,
    }
}

#[test]
fn new_task_draft_matches_offline_regression() {
    let html = suite("plan/plan.html");
    let draft_pos = html.find("plan/modules/05a_new_task_draft.js");
    let boot_pos = html.find("plan/modules/04_boot.js");
    match (draft_pos, boot_pos) {
        (Some(draft), Some(boot)) => assert!(draft > boot),
        _ => assert!(false, "plan.html module order not found"),
    }
    let draft_source = suite("plan/modules/05a_new_task_draft.js");
    require_text(&draft_source, "id=\"plan-newtask-close\" style=\"min-width:44px;min-height:44px\"", "close touch target");
    require_match(
        &draft_source,
        r#"id="plan-newtask-cancel" style="min-(width|height):\s*44px""#,
        "cancel keeps a 44px touch target",
    );
    require_match(
        &draft_source,
        r#"id="plan-newtask-create" style="min-(width|height):\s*44px""#,
        "create keeps a 44px touch target",
    );
    require_text(&draft_source, "translated(\"tasks-new-task\"", "heading from helper");
    require_text(&draft_source, "translated(\"tasks-new-task-create\"", "create label from helper");
    require_text(
        &draft_source,
        "translated(\"tasks-new-task-title-required\"",
        "validation message from helper",
    );
    let render_source = suite("plan/modules/02_render.js");
    assert!(matches(
        &render_source,
        r#"class: "plan-kanban-add""#
    ));

    let mut view = NewTaskHarness::mount(false);
    assert_eq!(view.tasks.len(), 7);
    assert_eq!(view.rendered_cards(), 7);
    assert_eq!(view.writes, 0);

    view.toolbar_click();
    assert!(view.open);
    assert_eq!(view.field("f-title"), Some(String::new()));
    for id in [
        "plan-newtask-close",
        "plan-newtask-cancel",
        "plan-newtask-create",
    ] {
        assert!(view.open, "{id} belongs to the open draft");
    }
    assert_eq!(view.tasks.len(), 7);
    assert_eq!(view.rendered_cards(), 7);
    assert_eq!(view.stored_task_count(), 7);
    assert_eq!(view.task_calls.len(), 0);
    assert_eq!(view.sends, 0);
    assert_eq!(view.writes, 0);

    view.click("plan-newtask-cancel");
    assert!(!view.open);
    assert_eq!(view.field("f-title"), None);
    assert_eq!(view.tasks.len(), 7);
    assert_eq!(view.stored_task_count(), 7);
    assert_eq!(view.task_calls.len(), 0);
    assert_eq!(view.sends, 0);
    assert_eq!(view.writes, 0);
    assert_eq!(view.active_element, "newTaskBtn");

    for dismiss in ["plan-newtask-close", "plan-newtask-backdrop"] {
        view.toolbar_click();
        view.click(dismiss);
        assert!(!view.open, "{dismiss} closes editor");
        assert_eq!(view.tasks.len(), 7, "{dismiss} leaves board unchanged");
        assert_eq!(view.task_calls.len(), 0, "{dismiss} issues no create request");
    }
    view.toolbar_click();
    view.keydown("Escape");
    assert!(!view.open, "Escape closes editor");
    assert_eq!(view.tasks.len(), 7);
    assert_eq!(view.writes, 0);

    view.column_add_click();
    assert_eq!(view.tasks.len(), 7);
    assert_eq!(view.task_calls.len(), 0);
    let draft = view.make_task_draft("inprogress");
    assert_eq!(draft.status, "inprogress");
    view.click("plan-newtask-cancel");
    assert_eq!(view.tasks.len(), 7);

    view.toolbar_click();
    view.toolbar_click();
    assert!(view.open);
    assert_eq!(view.tasks.len(), 7);
    view.click("plan-newtask-cancel");

    view.toolbar_click();
    view.set_field("f-title", "Release checklist");
    view.set_field("f-status", "review");
    view.set_field("f-assignee", "Ana");
    view.click("plan-newtask-create");
    view.settle_submit();
    assert_eq!(view.task_calls.len(), 1);
    let payload = view.task_calls[0].clone();
    assert_eq!(payload.get("plan_id").and_then(|v| v.as_str()), Some(SERVER_ID));
    assert_eq!(
        payload.get("title").and_then(|v| v.as_str()),
        Some("Release checklist")
    );
    assert_eq!(
        payload.get("status").and_then(|v| v.as_str()),
        Some("review")
    );
    assert_eq!(
        payload.get("assignee").and_then(|v| v.as_str()),
        Some("Ana")
    );
    assert_eq!(view.tasks.len(), 8);
    let created_id = match view.tasks.last() {
        Some(task) => task.id.clone(),
        None => {
            assert!(false, "created task missing");
            return;
        }
    };
    assert_eq!(
        view.tasks.last().map(|task| task.title.as_str()),
        Some("Release checklist")
    );
    assert_eq!(view.stored_task_count(), 8);
    assert_eq!(view.field("f-title"), None);
    assert!(view.card_exists(&created_id));
    assert_eq!(
        view.card_tabindex.get(&created_id).map(|value| value.as_str()),
        Some("-1")
    );
    assert_eq!(view.active_element, format!("card_{created_id}"));

    view.reject_task = true;
    let before_reject = view.tasks.len();
    view.toolbar_click();
    view.set_field("f-title", "Keep my draft");
    view.click("plan-newtask-create");
    view.settle_submit();
    assert_eq!(view.tasks.len(), before_reject);
    assert!(view.open);
    assert_eq!(view.field("f-title"), Some("Keep my draft".to_string()));
    assert!(error_visible(&view, "Could not create the task"));
    assert!(!view.create_disabled);

    view.reject_task = false;
    let rejected_calls = view.task_calls.len();
    view.click("plan-newtask-create");
    view.settle_submit();
    assert_eq!(view.task_calls.len(), rejected_calls + 1);
    assert_eq!(view.tasks.len(), before_reject + 1);
    assert_eq!(
        view.last_task().map(|task| task.title.as_str()),
        Some("Keep my draft")
    );

    let before_double = view.tasks.len();
    view.toolbar_click();
    view.set_field("f-title", "Only once");
    view.click("plan-newtask-create");
    view.click("plan-newtask-create");
    view.settle_submit();
    assert_eq!(view.tasks.len(), before_double + 1);
    assert_eq!(view.task_call_count_for_title("Only once"), 1);

    let before_blank = view.tasks.len();
    let blank_calls = view.task_calls.len();
    view.toolbar_click();
    view.click("plan-newtask-create");
    view.settle_submit();
    assert_eq!(view.task_calls.len(), blank_calls);
    assert_eq!(view.tasks.len(), before_blank);
    assert!(error_visible(&view, "Give the task a title"));
    view.click("plan-newtask-cancel");

    let mut localized = NewTaskHarness::mount(true);
    localized.toolbar_click();
    assert_eq!(localized.heading, "Nova tarefa");
    assert_eq!(localized.create_label, "Criar tarefa");
    localized.click("plan-newtask-create");
    localized.settle_submit();
    assert_eq!(error_message(&localized), "Dê um título à tarefa.");
    assert_eq!(localized.task_calls.len(), 0);
    localized.click("plan-newtask-cancel");
}
