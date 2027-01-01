use super::support::{read, require_absent, require_text, suite};

#[test]
fn plan_metadata_saves_bypass_move_preview_and_keep_civil_dates() {
    let selection = suite("plan/modules/05_selection_move.js");
    require_text(
        &selection,
        "function scheduleChanged(task, patch)",
        "selection distinguishes schedule changes from metadata edits",
    );
    require_text(
        &selection,
        "if (!scheduleChanged(task, patch)) return;",
        "metadata-only save keeps the normal complete editor save",
    );
    require_text(
        &selection,
        "app.parseDateInput(text, current)",
        "date-only input uses the canonical UTC civil-date parser",
    );
    require_text(
        &selection,
        "app.dateInputValue(ts)",
        "date inputs read the canonical UTC civil day",
    );
    require_text(
        &selection,
        "Date.UTC(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0)",
        "fallback date parsing anchors a civil day at noon UTC",
    );
    require_text(
        &selection,
        "var merged = Object.assign({}, task, pending.patch)",
        "real moves retain unrelated edits in the approved payload",
    );
    require_text(
        &selection,
        "app.Store.updateTask(pending.id, pending.before)",
        "rejected moves restore the complete prior task",
    );

    let editor = suite("plan/modules/03_editor_actions.js");
    require_text(
        &editor,
        "if (current != null && toDateInput(current) === value) return current;",
        "unchanged local dates are preserved byte-for-byte",
    );
    require_text(
        &editor,
        "app.parseDateInput(value, null)",
        "editor changes parse to a canonical UTC civil date",
    );
    let helpers = suite("plan/modules/01_state_helpers.js");
    require_text(
        &helpers,
        "Date.UTC(parts.year, parts.month, parts.day, 12, 0, 0, 0)",
        "Plan civil dates are stored at 12:00 UTC",
    );
    require_text(
        &editor,
        "title: task.title",
        "ordinary update payload includes title",
    );
    require_text(
        &editor,
        "priority: task.priority",
        "ordinary update payload includes priority",
    );
    require_text(
        &editor,
        "assignee: task.assignee || null",
        "ordinary update payload includes assignee",
    );
    require_text(
        &editor,
        "tags: task.tags || []",
        "ordinary update payload includes tags",
    );
    require_absent(
        &selection,
        r"preview\(task\.id, \{ title:",
        "metadata-only edits do not manufacture a move preview",
    );
    let move_css = suite("plan/plan-move.css");
    require_text(
        &move_css,
        "z-index: calc(var(--z-sticky) + 2)",
        "move preview controls stay above the editor backdrop",
    );

    let plan = read("botui/ui/suite/plan/plan.html");
    require_text(
        &plan,
        "plan/modules/05_selection_move.js",
        "selection/move guard is loaded by Plan",
    );
}
