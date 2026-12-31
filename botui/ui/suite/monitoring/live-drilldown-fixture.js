"use strict";

/* #4756 — render and act on scoped synthetic Monitoring activity only. */
(function () {
    function t(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }
    function node(tag, text, className) {
        var value = document.createElement(tag);
        if (className) value.className = className;
        if (text !== undefined) value.textContent = String(text);
        return value;
    }
    function date(value) {
        var parsed = new Date(value);
        return isNaN(parsed.getTime()) ? String(value || "—") : parsed.toLocaleString();
    }
    function section(parent, titleKey, fallback, rows) {
        var block = node("div", undefined, "monitoring-fixture-block");
        block.appendChild(node("h5", t(titleKey, fallback)));
        var list = node("ul", undefined, "monitoring-fixture-list");
        rows.forEach(function (row) { list.appendChild(row); });
        block.appendChild(list);
        parent.appendChild(block);
    }
    function alertRow(event) {
        var row = node("li", undefined, "monitoring-fixture-alert");
        row.appendChild(node("strong", t(event.title_key, event.title)));
        row.appendChild(node("span", t("monitoring-fixture-status-" + event.status, event.status)));
        row.appendChild(node("p", t(event.message_key, event.message)));
        row.appendChild(node("time", date(event.resolved_at || event.started_at)));
        if (event.status === "firing") {
            ["acknowledge", "silence"].forEach(function (action) {
                var button = node("button", t("monitoring-fixture-action-" + action,
                    action === "acknowledge" ? "Acknowledge sample alert" : "Silence sample alert"), "monitoring-fixture-action");
                button.type = "button";
                button.setAttribute("data-fixture-event-id", event.id);
                button.setAttribute("data-fixture-action", action);
                row.appendChild(button);
            });
        }
        return row;
    }
    function csrf() {
        try {
            var token = window.GBSecurity && window.GBSecurity.getCsrfToken();
            if (token) return token;
        } catch (ignore) { /* inspect cookie fallback */ }
        var match = /(?:^|;\s*)csrf_token=([^;]+)/.exec(String(document.cookie || ""));
        return match ? decodeURIComponent(match[1]) : "";
    }
    async function applyAction(host, activity, eventId, action, status) {
        var headers = { "Content-Type": "application/json" };
        var token = csrf();
        if (token) headers["X-CSRF-Token"] = token;
        var sender = window.GBSession && typeof window.GBSession.fetch === "function"
            ? window.GBSession.fetch.bind(window.GBSession) : window.fetch.bind(window);
        var response = await sender("/api/monitoring/live/fixture/alerts/" +
            encodeURIComponent(eventId) + "/action", {
            method: "POST", credentials: "same-origin", headers: headers,
            body: JSON.stringify({ action: action })
        });
        var result = await response.json().catch(function () { return {}; });
        if (!response.ok) throw new Error("HTTP " + response.status);
        if (host.__monitoringFixtureActivity !== activity) return;
        var index = activity.alert_events.findIndex(function (event) { return event.id === eventId; });
        if (index >= 0) activity.alert_events[index] = result;
        renderContent(host, activity);
        status = host.querySelector("[data-fixture-activity-status]");
        if (status) status.textContent = t("monitoring-fixture-action-saved", "Sample alert updated.");
    }
    function bind(host) {
        if (host.getAttribute("data-fixture-bound")) return;
        host.setAttribute("data-fixture-bound", "true");
        host.addEventListener("click", function (event) {
            var button = event.target.closest ? event.target.closest("[data-fixture-action]") : null;
            if (!button) return;
            button.disabled = true;
            var activity = host.__monitoringFixtureActivity;
            var status = host.querySelector("[data-fixture-activity-status]");
            if (status) status.textContent = "";
            applyAction(host, activity, button.getAttribute("data-fixture-event-id"),
                button.getAttribute("data-fixture-action"), status).catch(function () {
                if (host.__monitoringFixtureActivity !== activity) return;
                button.disabled = false;
                var current = host.querySelector("[data-fixture-activity-status]");
                if (current) current.textContent = t("monitoring-fixture-action-failed",
                    "Sample alert action was not saved.");
            });
        });
    }
    function renderContent(host, activity) {
        var content = host.querySelector("[data-fixture-activity-content]");
        if (!content) return;
        host.hidden = !activity;
        host.__monitoringFixtureActivity = activity;
        var status = host.querySelector("[data-fixture-activity-status]");
        if (status) status.textContent = "";
        if (!activity) { content.replaceChildren(); return; }
        bind(host);
        content.replaceChildren();
        section(content, "monitoring-fixture-section-rules", "Sample rules",
            (activity.alert_rules || []).map(function (rule) {
                return node("li", t(rule.name_key, rule.name) + " · " +
                    t(rule.enabled ? "monitoring-fixture-rule-enabled" : "monitoring-fixture-rule-disabled",
                        rule.enabled ? "Enabled in sample data" : "Disabled"));
            }));
        section(content, "monitoring-fixture-section-alerts", "Sample alert timeline",
            (activity.alert_events || []).map(alertRow));
        section(content, "monitoring-fixture-section-snapshots", "Sample snapshots",
            (activity.snapshots || []).map(function (snapshot) {
                return node("li", t(snapshot.label_key, snapshot.label) + " · " + date(snapshot.captured_at));
            }));
        section(content, "monitoring-fixture-section-baseline", "Sample baseline metrics",
            (activity.baseline_metrics || []).map(function (metric) {
                return node("li", t(metric.label_key, metric.label) + ": " + metric.value + metric.unit);
            }));
        section(content, "monitoring-fixture-section-logs", "Sample logs",
            (activity.logs || []).map(function (log) {
                return node("li", date(log.at) + " · " + log.level.toUpperCase() + " · " +
                    log.service + ": " + t(log.message_key, log.message));
            }));
    }
    function render(panel, activity) {
        var host = panel && panel.querySelector("[data-drilldown-fixture-activity]");
        if (host) renderContent(host, activity);
    }
    window.GBMonitoringFixtureActivity = { render: render };
})();
