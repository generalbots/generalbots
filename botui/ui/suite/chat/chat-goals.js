"use strict";

/*
 * #3218 — "Link to goal" on a chat message.
 *
 * A chat message is an activity of kind `message`; only a message the server
 * has persisted has an addressable id, so the action is added to bubbles whose
 * `data-message-id` is a UUID. The picker itself is `window.GBGoalPicker`
 * (shared with CRM, tickets, tasks, calendar and mail) and writes the same
 * `entity_links` row, so the chip survives a reload and the Related panel sees
 * it too.
 */
(function () {
    if (window.GBChatGoals) return;
    var UUID_RE = /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function label() {
        return t("chat-link-goal", "Link to goal");
    }

    function enhance(bubble) {
        if (!bubble || !bubble.dataset) return;
        var id = bubble.dataset.messageId || "";
        if (!UUID_RE.test(id)) return;
        var bar = bubble.querySelector(".message-actions");
        if (!bar || bar.querySelector(".message-action-goal")) return;
        var button = document.createElement("button");
        button.type = "button";
        button.className = "message-action-btn message-action-goal";
        button.setAttribute("data-i18n", "chat-link-goal");
        button.textContent = label();
        button.title = label();
        button.setAttribute("aria-label", label());
        button.setAttribute("data-gb-goal-message", id);
        button.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            if (!window.GBGoalPicker) return;
            var mounted = bubble.querySelector("[data-gb-goal-picker]");
            if (mounted) {
                window.GBGoalPicker.unmount(bubble);
                return;
            }
            window.GBGoalPicker.mount(bubble, "message:" + id);
        });
        bar.appendChild(button);
    }

    function scan(root) {
        var scope = root || document;
        if (!scope.querySelectorAll) return;
        Array.prototype.forEach.call(scope.querySelectorAll(".message[data-message-id]"), enhance);
    }

    function boot() {
        scan(document);
        var pane = document.getElementById("messages") || document.getElementById("chat-messages");
        if (!pane || typeof MutationObserver !== "function") return;
        var pending = null;
        new MutationObserver(function (mutations) {
            var added = mutations.some(function (mutation) {
                return mutation.addedNodes && mutation.addedNodes.length;
            });
            if (!added || pending) return;
            pending = window.requestAnimationFrame(function () {
                pending = null;
                scan(pane);
            });
        }).observe(pane, { childList: true, subtree: true });
    }

    document.addEventListener("htmx:afterSwap", function (event) {
        var target = event && event.detail ? event.detail.target : null;
        if (target) scan(target);
    });

    window.GBChatGoals = { scan: scan, label: label };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
