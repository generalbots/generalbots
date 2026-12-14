/* #3548 — contextual Chat for the selected forecast indicator.
 * Only the metric label and the active unit reach the panel: no place, no
 * coordinates, no search history. Nothing is sent automatically. */
(function () {
    "use strict";

    function t(key, fallback) {
        try {
            return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback;
        } catch (error) {
            return fallback;
        }
    }

    function context() {
        var data = window.GBWeather && typeof window.GBWeather.last === "function"
            ? window.GBWeather.last()
            : null;
        var metric = data && data.desc ? String(data.desc) : "";
        var unit = window.GBWeather && typeof window.GBWeather.unitLabel === "function"
            ? window.GBWeather.unitLabel()
            : "";
        return [metric, unit].filter(Boolean).join(" \u00b7 ");
    }

    window.GBWeatherChat = {
        open: function () {
            var host = document.getElementById("weatherChat");
            if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") return;
            window.GBEntityChat.attach(host, {
                id: "weather",
                entity: { type: "app", id: "weather", name: t("weather-chat-title", "Weather assistant") },
                context: context(),
                question: t("weather-chat-question", "Explain this forecast indicator"),
                recheck: function () {
                    // Only the access check is repeated; no place or measurement
                    // is attached to the Chat context.
                    return fetch("/api/weather", { credentials: "same-origin" })
                        .then(function (response) { return response.status !== 401; })
                        .catch(function () { return false; });
                }
            });
            var field = host.querySelector(".gb-entity-question");
            if (field) field.focus();
        }
    };
})();
