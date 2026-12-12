"use strict";
(function () {
    var ENDPOINT = "/api/xrm/stats";
    var CARDS = [
        { field: "pipeline_value", kind: "money" },
        { field: "conversion_rate", kind: "percent" },
        { field: "avg_deal_value", kind: "money" },
        { field: "won_this_month_value", kind: "money" }
    ];

    function headers() {
        return typeof window.authHeaders === "function" ? window.authHeaders() : {};
    }

    function locale() {
        try {
            return document.documentElement.lang || undefined;
        } catch (error) {
            return undefined;
        }
    }

    function money(value, currency) {
        var code = currency || "USD";
        if (window.i18n && typeof window.i18n.formatCurrency === "function") {
            return window.i18n.formatCurrency(value, code);
        }
        if (typeof Intl !== "undefined" && Intl.NumberFormat) {
            return new Intl.NumberFormat(locale(), {
                style: "currency",
                currency: code
            }).format(value);
        }
        return String(value);
    }

    function percent(value) {
        if (typeof Intl !== "undefined" && Intl.NumberFormat) {
            return new Intl.NumberFormat(locale(), {
                maximumFractionDigits: 1
            }).format(value) + "%";
        }
        return String(value) + "%";
    }

    function render(stats) {
        if (!stats || typeof stats !== "object") return;
        var currency = typeof stats.currency === "string" && stats.currency ? stats.currency : "USD";
        CARDS.forEach(function (card) {
            var value = stats[card.field];
            if (typeof value !== "number" || !isFinite(value)) return;
            var text = card.kind === "money" ? money(value, currency) : percent(value);
            document.querySelectorAll('[data-summary="' + card.field + '"]').forEach(function (node) {
                node.textContent = text;
                node.setAttribute("data-summary-source", ENDPOINT);
            });
        });
    }

    function hydrate() {
        return fetch(ENDPOINT, { headers: headers(), credentials: "same-origin" })
            .then(function (response) {
                if (!response.ok) throw new Error("crm stats " + response.status);
                return response.json();
            })
            .then(render)
            .catch(function (error) {
                if (window.gbLogError) window.gbLogError(error, "crm summary hydrate");
            });
    }

    window.hydrateXrmSummary = hydrate;

    function boot() {
        if (!document.querySelector(".pipeline-summary")) return;
        hydrate();
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }

    window.addEventListener("gb:auth:login", hydrate);
    document.addEventListener("htmx:afterSwap", function (event) {
        var target = event.detail && event.detail.target;
        if (target && target.querySelector && target.querySelector(".pipeline-summary")) hydrate();
    });
})();
