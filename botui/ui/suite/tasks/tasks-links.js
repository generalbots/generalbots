(function () {
    "use strict";

    // #3219 — `app://tasks?task_id=<id>` (and gb://task/<id>) selects the task,
    // so its detail panel can show the Related chips.
    var tries = 0;

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function deepLinkId() {
        var params = window.__gbAppParams__ || {};
        if (params.task_id) return String(params.task_id);
        try {
            return new URLSearchParams(window.location.search).get("task_id") || "";
        } catch (_) {
            return "";
        }
    }

    function fail() {
        if (window.GBToasts && window.GBToasts.show) {
            window.GBToasts.show(
                t("nav-tasks", "Tasks"),
                t("links-open-failed", "Could not open that link."),
                "warning"
            );
        }
    }

    function openTask(id) {
        if (!id) return;
        if (typeof window.selectTask === "function") {
            var cards = document.querySelectorAll(".task-card");
            var exists = Array.prototype.some.call(cards, function (card) {
                return String(card.dataset.taskId) === String(id);
            });
            if (exists || cards.length === 0) {
                tries = 0;
                window.selectTask(id);
                return;
            }
        }
        if (tries++ < 20) {
            window.setTimeout(function () { openTask(id); }, 300);
            return;
        }
        tries = 0;
        fail();
    }

    function boot() {
        var id = deepLinkId();
        if (id) openTask(id);
    }

    document.addEventListener("gb:deep-link", function (event) {
        var params = event && event.detail ? event.detail.params : null;
        if (params && params.task_id) openTask(String(params.task_id));
    });

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
