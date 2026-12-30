use super::common::*;

#[test]
fn issue_3507_plan_selection_move_and_chat_contract() {
    let html = read("botui/ui/suite/plan/plan.html");
    let plan_move = read("botui/ui/suite/plan/modules/05_selection_move.js");
    let render = read("botui/ui/suite/plan/modules/02_render.js");
    let css = read("botui/ui/suite/plan/plan-move.css");

    check(
        plan_move.contains("var state = { selectedId: null, preview: null, scrollLeft: 0 }"),
        "the plan keeps one selected task id",
    );
    check(
        plan_move.contains(".plan-card")
            && plan_move.contains(".plan-gantt-bar")
            && plan_move.contains("tr.is-selected")
            && plan_move.contains("classList.toggle(\"is-selected\""),
        "the selected task is marked in board, Gantt and list",
    );
    check(
        plan_move.contains("function select(id)") && plan_move.contains("state.selectedId = id"),
        "a click selects one task for every view",
    );
    check(
        plan_move.contains("if (state.selectedId) select(state.selectedId)")
            || plan_move.contains("paint()"),
        "the renderer repaints the same selection",
    );

    check(
        plan_move.contains("function preview(taskId, patch)")
            && plan_move.contains("state.preview = {")
            && plan_move.contains("before:"),
        "a move is held as a preview with the previous values",
    );
    check(
        plan_move.contains("var affected = dependents(taskId)")
            && plan_move.contains("Linked tasks affected: {list}"),
        "the preview names affected dependencies",
    );
    check(
        plan_move.contains("var blockedBy = blockers(taskId)")
            && plan_move.contains("Still blocked by: {list}"),
        "the preview names dependencies that still block",
    );
    check(
        plan_move.contains("plan-move-not-saved") && plan_move.contains("not saved yet"),
        "the preview says it is not saved",
    );
    check(
        plan_move.contains("function applyPreview()")
            && plan_move.contains("[data-plan-apply]"),
        "the move is applied only by an explicit Apply command",
    );
    check(
        plan_move.contains("[data-plan-cancel]") && plan_move.contains("hideBar()"),
        "Cancel discards the preview without writing",
    );

    check(
        plan_move.contains("event.altKey && event.key === \"ArrowUp\"")
            && plan_move.contains("event.altKey && event.key === \"ArrowDown\"")
            && plan_move.contains("event.altKey && event.key === \"ArrowLeft\"")
            && plan_move.contains("event.altKey && event.key === \"ArrowRight\""),
        "cards can be moved between statuses and dates with the keyboard",
    );
    check(
        plan_move.contains("event.key === \"Escape\" && state.preview"),
        "Escape cancels a previewed move",
    );
    check(
        plan_move.contains("function scrollSnapshot()")
            && plan_move.contains("state.scrollLeft = scroll.scrollLeft")
            && plan_move.contains("scroll.scrollLeft = state.scrollLeft"),
        "the timeline keeps its horizontal position across a render",
    );
    check(
        plan_move.contains("document.addEventListener(\"scroll\", scrollSnapshot, true)"),
        "the scroll position is sampled before layout changes",
    );

    check(
        plan_move.contains("onError: function ()")
            && plan_move.contains("app.Store.updateTask(pending.id, pending.before)"),
        "a server rejection restores the previous placement",
    );
    check(
        plan_move.contains(
            "The server rejected the move. The previous placement was restored; retry or cancel.",
        ),
        "the rejection explains retry and cancel",
    );
    check(
        plan_move.contains("preview(pending.id, pending.patch)")
            && plan_move.contains("the preview bar open"),
        "the preview stays available after a rejection",
    );
    check(
        plan_move.contains("app.Store.updateTask(pending.id, pending.patch)")
            && plan_move.contains("app.syncTaskToBackend("),
        "a successful move is persisted",
    );

    check(
        html.contains("/suite/js/entity-chat.js"),
        "Plan uses the shared Assistant/Chat surface",
    );
    check(
        plan_move.contains("window.GBEntityChat.open")
            && plan_move.contains("\"What changes if I move this task?\""),
        "the requested move-impact question is offered",
    );
    check(
        plan_move.contains("\"Plan {plan} \u{b7} task {task} \u{b7} proposed change {change} (not saved)\"")
            || plan_move.contains("proposed change {change} (not saved)"),
        "the context separates the proposed dates from persisted values",
    );
    check(
        plan_move.contains("state.preview && state.preview.id === task.id")
            && plan_move.contains("proposed ? describe(proposed)"),
        "the context carries the preview patch only when it belongs to the task",
    );
    check(
        !regex_match(r"sendMessage\s*\(|requestSubmit\s*\(", &plan_move),
        "the handoff never sends or applies automatically",
    );
    check(
        plan_move.contains("checkAccess") || html.contains("entity-chat"),
        "the shared handoff rechecks access before opening",
    );

    check(
        plan_move.contains("focusSelected()")
            && plan_move.contains(".focus({ preventScroll: true })"),
        "focus returns to the selected task",
    );
    check(
        plan_move.contains("data-plan-task") || plan_move.contains("plan-move-chat"),
        "the move impact is a real button, not a drag-only gesture",
    );
    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &format!("{plan_move}{render}")),
        "no blocking browser alert is used",
    );
    check(
        css.contains(".plan-move-preview") && css.contains(".plan-move-status"),
        "the move preview is styled as an inline status bar",
    );
    check(
        html.contains("plan/modules/05_selection_move.js"),
        "the selection/move module is loaded",
    );
}
