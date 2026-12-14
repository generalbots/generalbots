/* #3534 — contextual Chat for the time clock.
 * The panel receives the selected workflow step only: no attendance records,
 * exact times, personal identifiers or location. Nothing is sent automatically. */
(function () {
    "use strict";

    function t(key, fallback) {
        try {
            return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback;
        } catch (error) {
            return fallback;
        }
    }

    function activeStep() {
        var tab = document.querySelector(".tc-tabs [data-tab-trigger].active");
        var text = tab && tab.textContent ? tab.textContent.trim() : "";
        return text;
    }

    window.GBTimeclockChat = {
        open: function () {
            var host = document.getElementById("tc-chat-host");
            if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") return false;
            window.GBEntityChat.attach(host, {
                id: "timeclock",
                entity: { type: "app", id: "timeclock", name: t("timeclock-chat-title", "Time clock assistant") },
                context: activeStep(),
                question: t("timeclock-chat-question", "How do I request a correction?"),
                recheck: function () {
                    // Re-check access to the panel the step lives in; no record
                    // of the day is read or attached.
                    return fetch("/suite/timeclock/fragments/dashboard", { credentials: "same-origin" })
                        .then(function (response) { return response.status !== 401; })
                        .catch(function () { return false; });
                }
            });
            var field = host.querySelector(".gb-entity-question");
            if (field) field.focus();
            return true;
        }
    };

    var trigger = document.getElementById("tc-chat-open");
    if (trigger) trigger.addEventListener("click", function () { window.GBTimeclockChat.open(); });
})();
