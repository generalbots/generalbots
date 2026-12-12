"use strict";

/*
 * #3218 — goal picker, part 3 of 3: the surfaces.
 *
 * One set of listeners, owned here so every app mounts the same component:
 * XRM record detail, ticket detail, task detail, calendar event popup, mail
 * message view and (through `chat-goals.js`) a chat message. HTMX swaps
 * replace a detail body, so the subject is remembered on the container and
 * re-mounted after the swap.
 */
(function () {
    var api = window.GBGoalPicker;
    if (!api || typeof api.mount !== "function") return;
    if (api.surfaceWired) return;
    api.surfaceWired = true;

    function subjectOfEvent(detail, key) {
        var id = detail && detail.id ? String(detail.id) : "";
        return id ? key + ":" + id : "";
    }

    function init() {
        document.addEventListener("crm:record-opened", function (event) {
            var detail = (event && event.detail) || {};
            var entity = String(detail.entity || "").toLowerCase();
            var kind = {
                lead: "lead",
                deal: "deal",
                opportunity: "deal",
                account: "account",
                contact: "contact"
            }[entity];
            if (kind && detail.id) {
                api.mount("#record-detail-panel", kind + ":" + detail.id);
            }
        });
        document.addEventListener("ticket:opened", function (event) {
            var subject = subjectOfEvent(event && event.detail, "ticket");
            var detail = document.getElementById("ticket-detail");
            if (!subject || !detail) return;
            detail.setAttribute("data-gb-goal-subject", subject);
            api.mount(detail, subject);
        });
        document.addEventListener("task:opened", function (event) {
            var subject = subjectOfEvent(event && event.detail, "task");
            if (subject && document.getElementById("task-detail-content")) {
                api.mount("#task-detail-content", subject);
            }
        });
        document.addEventListener("calendar:event-opened", function (event) {
            var subject = subjectOfEvent(event && event.detail, "event");
            if (subject) api.mount(".event-popup-body", subject);
        });
        document.addEventListener("htmx:afterSwap", function (event) {
            var target = event && event.detail ? event.detail.target : null;
            if (!target || !target.id) return;
            if (target.id === "ticket-detail") {
                var subject = target.getAttribute("data-gb-goal-subject");
                if (subject) api.mount(target, subject);
            } else if (target.id === "task-detail-content") {
                var taskId = window.TasksState && window.TasksState.selectedTaskId;
                if (taskId) api.mount(target, "task:" + taskId);
            } else if (target.id === "mail-content") {
                var message = target.querySelector("[data-email-id]");
                if (message) api.mount(target, "message:" + message.getAttribute("data-email-id"));
            }
        });
    }

    api.init = init;

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})();
