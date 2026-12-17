"use strict";
(function () {
    var ENDPOINT = "/api/xrm/stats";
    var UNAVAILABLE = "\u2014";
    var CARDS = [
        { field: "pipeline_value", kind: "money" },
        { field: "conversion_rate", kind: "percent" },
        { field: "avg_deal_value", kind: "money" },
        { field: "won_this_month_value", kind: "money" }
    ];
    var requestSeq = 0;
    var scheduled = null;
    var lastStats = null;

    function headers() {
        return typeof window.authHeaders === "function" ? window.authHeaders() : {};
    }

    function locale() {
        try {
            if (window.i18n && typeof window.i18n.getLocale === "function") {
                var current = window.i18n.getLocale();
                if (current) return current;
            }
        } catch (error) {
            /* fall through to document language */
        }
        try {
            return document.documentElement.lang || undefined;
        } catch (error) {
            return undefined;
        }
    }

    function localized(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function money(value, currency, forceCode) {
        if (value === null || value === undefined || value === "") return null;
        if (typeof currency !== "string" || !currency.trim()) return null;
        var code = currency.trim().toUpperCase();
        if (window.GBMoney && typeof window.GBMoney.format === "function") {
            var options = { locale: locale() };
            if (forceCode) options.currencyDisplay = "code";
            return window.GBMoney.format({ amount: value, currency: code }, options);
        }
        if (window.i18n && typeof window.i18n.formatCurrency === "function") {
            var fallback = window.i18n.formatCurrency(value, code);
            return forceCode && fallback.indexOf(code) < 0 ? code + " " + fallback : fallback;
        }
        return code + " " + String(value);
    }

    function percent(value) {
        if (typeof Intl !== "undefined" && Intl.NumberFormat) {
            return new Intl.NumberFormat(locale(), {
                maximumFractionDigits: 1
            }).format(value) + "%";
        }
        return String(value) + "%";
    }

    function groupText(groups) {
        if (!Array.isArray(groups) || groups.length === 0) return null;
        var forceCode = groups.length > 1;
        var parts = [];
        groups.forEach(function (group) {
            if (!group || typeof group !== "object") return;
            if (typeof group.amount !== "number" || !isFinite(group.amount)) return;
            var text = money(group.amount, group.currency, forceCode);
            if (text) parts.push(text);
        });
        return parts.length ? parts.join(" \u00b7 ") : null;
    }

    function setValue(node, text) {
        node.textContent = text;
        node.setAttribute("data-summary-source", ENDPOINT);
        node.setAttribute("data-summary-state", "value");
        node.removeAttribute("title");
        node.removeAttribute("aria-label");
    }

    function setUnavailable(node) {
        var label = localized("xrm-stats-unavailable", "Unavailable");
        node.textContent = UNAVAILABLE;
        node.setAttribute("data-summary-source", ENDPOINT);
        node.setAttribute("data-summary-state", "unavailable");
        node.setAttribute("title", label);
        node.setAttribute("aria-label", label);
    }

    function render(stats) {
        if (!stats || typeof stats !== "object") return;
        lastStats = stats;
        CARDS.forEach(function (card) {
            var nodes = document.querySelectorAll('[data-summary="' + card.field + '"]');
            if (!nodes.length) return;
            if (card.kind === "percent") {
                var rate = stats[card.field];
                nodes.forEach(function (node) {
                    if (typeof rate === "number" && isFinite(rate)) setValue(node, percent(rate));
                    else setUnavailable(node);
                });
                return;
            }
            var text = groupText(stats[card.field + "_groups"]);
            if (text === null) {
                var value = stats[card.field];
                var currency = typeof stats.currency === "string" ? stats.currency : "";
                if (typeof value === "number" && isFinite(value) && currency.trim()) {
                    text = money(value, currency, false);
                }
            }
            nodes.forEach(function (node) {
                if (text === null) setUnavailable(node);
                else setValue(node, text);
            });
        });
    }

    function applyMoney(root) {
        var scope = root && typeof root.querySelectorAll === "function" ? root : document;
        if (!scope) return;
        var nodes = [];
        if (scope.matches && scope.matches("[data-xrm-money]")) nodes.push(scope);
        if (scope.querySelectorAll) {
            Array.prototype.forEach.call(scope.querySelectorAll("[data-xrm-money]"), function (node) {
                nodes.push(node);
            });
        }
        nodes.forEach(function (node) {
            var amount = node.getAttribute("data-money-amount");
            var currency = node.getAttribute("data-money-currency");
            var forceCode = node.getAttribute("data-money-display") === "code";
            var text = money(amount, currency, forceCode);
            node.textContent = text === null ? UNAVAILABLE : text;
        });
    }

    function hydrate() {
        if (scheduled !== null) {
            window.clearTimeout(scheduled);
            scheduled = null;
        }
        var seq = ++requestSeq;
        return fetch(ENDPOINT, { headers: headers(), credentials: "same-origin" })
            .then(function (response) {
                if (!response.ok) throw new Error("crm stats " + response.status);
                return response.json();
            })
            .then(function (stats) {
                if (seq !== requestSeq) return;
                render(stats);
            })
            .catch(function (error) {
                if (seq !== requestSeq) return;
                if (window.gbLogError) window.gbLogError(error, "crm summary hydrate");
            });
    }

    function invalidateAndSchedule() {
        requestSeq += 1;
        if (scheduled !== null) window.clearTimeout(scheduled);
        scheduled = window.setTimeout(function () {
            scheduled = null;
            hydrate();
        }, 60);
    }

    function refreshLocale() {
        applyMoney(document);
        if (lastStats) render(lastStats);
    }

    function isSummarySwap(target) {
        if (!target || !target.matches) return false;
        if (target.matches("[data-summary], #xrm-forecast-card, .pipeline-summary")) return true;
        return Boolean(target.querySelector && target.querySelector("[data-summary], #xrm-forecast-card"));
    }

    window.hydrateXrmSummary = hydrate;
    window.applyXrmSummaryMoney = applyMoney;

    function boot() {
        if (!document.querySelector(".pipeline-summary")) return;
        applyMoney(document);
        hydrate();
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }

    window.addEventListener("gb:auth:login", hydrate);
    window.addEventListener("xrm:stage-changed", invalidateAndSchedule);
    window.addEventListener("localeChanged", refreshLocale);
    window.addEventListener("i18n:localeChanged", refreshLocale);
    document.addEventListener("htmx:afterSwap", function (event) {
        var target = event.detail && event.detail.target;
        if (!target) return;
        applyMoney(target);
        if (isSummarySwap(target)) invalidateAndSchedule();
    });
})();
