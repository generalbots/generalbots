"use strict";

(function (window, document) {
    if (window.GBAnalyticsExecutive) {
        window.GBAnalyticsExecutive.mount();
        return;
    }

    var ROOT = "[data-gb-app=analytics]";
    var ENDPOINT = "/api/analytics/executive";
    var STATE_KEY = "__gbAnalyticsExecutiveState";
    var BOUND_KEY = "__gbAnalyticsExecutiveBound";

    var FALLBACKS = {
        "analytics-executive-loading": "Loading executive dashboard…",
        "analytics-executive-empty": "No widgets yet. Add a widget to start your executive dashboard.",
        "analytics-executive-error": "The executive dashboard could not be loaded.",
        "analytics-executive-no-tenant": "Sign in to a workspace to open the analytics dashboard.",
        "analytics-executive-edit": "Edit",
        "analytics-executive-edit-widget": "Edit widget",
        "analytics-executive-type-kpi": "KPI",
        "analytics-executive-type-line": "Line chart",
        "analytics-executive-type-bar": "Bar chart",
        "analytics-executive-type-area": "Area chart",
        "analytics-executive-type-table": "Table",
        "analytics-executive-metric-messages": "Messages",
        "analytics-executive-metric-active-sessions": "Active sessions",
        "analytics-executive-metric-response-time": "Avg response time",
        "analytics-executive-metric-conversations": "Conversations",
        "analytics-executive-metric-llm-tokens": "LLM tokens",
        "analytics-executive-metric-ops-requests": "Operations requests",
        "analytics-executive-metric-ops-error-rate": "Operations error rate",
        "analytics-last-hour": "Last Hour",
        "analytics-last-6h": "Last 6 Hours",
        "analytics-last-24h": "Last 24 Hours",
        "analytics-last-7d": "Last 7 Days",
        "analytics-last-30d": "Last 30 Days",
        "analytics-last-90d": "Last 90 days",
    };

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
        var text = FALLBACKS[key] || fallback || key;
        if (params && typeof params === "object") {
            text = text.replace(/\{(\w+)\}/g, function (_, name) {
                return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : _;
            });
        }
        return text;
    }

    function rootOf(node) {
        if (!node) return null;
        if (typeof node.closest === "function") return node.closest(ROOT);
        return null;
    }

    function stateOf(root) {
        if (!root) return null;
        if (!root[STATE_KEY]) {
            root[STATE_KEY] = {
                dashboard: null,
                metrics: [],
                periods: [],
                loading: false,
                error: false,
                seq: 0,
                form: null,
            };
        }
        return root[STATE_KEY];
    }

    function setStatus(root, key, fallback) {
        var status = root && root.querySelector ? root.querySelector("#execStatus") : null;
        if (!status) return;
        status.textContent = key ? t(key, fallback) : "";
        if (key) status.setAttribute("data-status", key);
        else status.removeAttribute("data-status");
    }

    function clearStatus(root) {
        setStatus(root, "", "");
    }

    function metricFallback(metric) {
        var key = "analytics-executive-metric-" + String(metric || "messages").replace(/_/g, "-");
        return FALLBACKS[key] || String(metric || "");
    }

    function widgetTitle(widget) {
        var title = widget && typeof widget.title === "string" ? widget.title.trim() : "";
        if (/^analytics-[a-z0-9-]+$/.test(title)) {
            return t(title, metricFallback(widget.metric));
        }
        if (title) return title;
        var labelKey = widget && widget.metric_label_key
            ? widget.metric_label_key
            : "analytics-executive-metric-" + String((widget && widget.metric) || "messages").replace(/_/g, "-");
        return t(labelKey, metricFallback(widget && widget.metric));
    }

    function metricLabel(widget) {
        var key = widget && widget.metric_label_key
            ? widget.metric_label_key
            : "analytics-executive-metric-" + String((widget && widget.metric) || "messages").replace(/_/g, "-");
        return t(key, metricFallback(widget && widget.metric));
    }

    function periodLabel(widget) {
        var key = widget && widget.period_label_key ? widget.period_label_key : "analytics-last-24h";
        return t(key, FALLBACKS[key] || "Last 24 Hours");
    }

    var TYPE_KEYS = {
        kpi: "analytics-executive-type-kpi",
        line_chart: "analytics-executive-type-line",
        bar_chart: "analytics-executive-type-bar",
        area_chart: "analytics-executive-type-area",
        table: "analytics-executive-type-table",
    };

    function typeLabel(type) {
        var name = String(type || "kpi");
        var key = TYPE_KEYS[name] || TYPE_KEYS.kpi;
        return t(key, FALLBACKS[key] || name);
    }

    function formatValue(widget) {
        var value = Number(widget && widget.value);
        if (!Number.isFinite(value)) value = 0;
        var unit = widget && widget.unit ? widget.unit : "count";
        var maximumFractionDigits = unit === "count" ? 0 : 1;
        var text;
        try {
            var locale = document.documentElement && document.documentElement.lang
                ? document.documentElement.lang
                : undefined;
            text = new Intl.NumberFormat(locale, { maximumFractionDigits: maximumFractionDigits }).format(value);
        } catch (error) {
            text = String(Math.round(value * 10) / 10);
        }
        if (unit === "ms") return text + " ms";
        if (unit === "percent") return text + "%";
        return text;
    }

    function appendText(parent, tag, className, text) {
        var element = document.createElement(tag);
        if (className) element.className = className;
        element.textContent = text;
        parent.appendChild(element);
        return element;
    }

    function renderWidget(root, widget) {
        var article = document.createElement("article");
        article.className = "exec-widget";
        article.setAttribute("role", "listitem");
        article.setAttribute("data-widget-id", String(widget.id || ""));

        var header = document.createElement("div");
        header.className = "exec-widget-header";
        appendText(header, "h4", "exec-widget-title", widgetTitle(widget));
        appendText(header, "span", "exec-badge", typeLabel(widget.widget_type));

        var edit = document.createElement("button");
        edit.type = "button";
        edit.className = "chart-btn";
        edit.setAttribute("data-exec-edit", String(widget.id || ""));
        edit.setAttribute("data-i18n", "analytics-executive-edit");
        edit.setAttribute("aria-label", t("analytics-executive-edit-widget", "Edit widget"));
        edit.title = t("analytics-executive-edit-widget", "Edit widget");
        edit.textContent = t("analytics-executive-edit", "Edit");
        header.appendChild(edit);
        article.appendChild(header);

        appendText(article, "div", "exec-widget-value", formatValue(widget));

        var meta = document.createElement("div");
        meta.className = "exec-widget-meta";
        appendText(meta, "span", "", metricLabel(widget));
        appendText(meta, "span", "", periodLabel(widget));
        article.appendChild(meta);
        return article;
    }

    function render(root) {
        var state = stateOf(root);
        var container = root && root.querySelector ? root.querySelector("[data-exec-widgets]") : null;
        if (!state || !container) return;
        while (container.firstChild) container.removeChild(container.firstChild);
        var widgets = state.dashboard && Array.isArray(state.dashboard.widgets)
            ? state.dashboard.widgets
            : [];
        if (!widgets.length) {
            appendText(
                container,
                "div",
                "exec-empty",
                t("analytics-executive-empty", "No widgets yet. Add a widget to start your executive dashboard.")
            );
            return;
        }
        widgets.forEach(function (widget) {
            container.appendChild(renderWidget(root, widget));
        });
    }

    function currentPeriod(root) {
        var select = root && root.querySelector ? root.querySelector("[data-exec-period]") : null;
        return select ? select.value : "";
    }

    function load(root, periodOverride, options) {
        var state = stateOf(root);
        if (!state) return Promise.resolve();
        var keepStatus = Boolean(options && options.keepStatus);
        state.seq += 1;
        var seq = state.seq;
        state.loading = true;
        if (!keepStatus) {
            setStatus(root, "analytics-executive-loading", "Loading executive dashboard…");
        }
        var period = periodOverride === undefined || periodOverride === null ? "" : String(periodOverride);
        var url = ENDPOINT + (period ? "?period=" + encodeURIComponent(period) : "");
        return fetch(url, {
            method: "GET",
            headers: { Accept: "application/json" },
            credentials: "same-origin",
        })
            .then(function (response) {
                if (response.status === 401 || response.status === 403) {
                    var denied = new Error("tenant required");
                    denied.statusKey = "analytics-executive-no-tenant";
                    throw denied;
                }
                if (!response.ok) throw new Error("analytics executive request failed");
                return response.json();
            })
            .then(function (payload) {
                if (seq !== state.seq) return;
                state.loading = false;
                state.error = false;
                state.dashboard = payload && payload.dashboard ? payload.dashboard : null;
                state.metrics = payload && Array.isArray(payload.metrics) ? payload.metrics : [];
                state.periods = payload && Array.isArray(payload.periods) ? payload.periods : [];
                render(root);
                if (!keepStatus) clearStatus(root);
            })
            .catch(function (error) {
                if (seq !== state.seq) return;
                state.loading = false;
                state.error = true;
                if (!state.dashboard) render(root);
                if (error && error.statusKey === "analytics-executive-no-tenant") {
                    setStatus(
                        root,
                        "analytics-executive-no-tenant",
                        "Sign in to a workspace to open the analytics dashboard."
                    );
                } else {
                    setStatus(
                        root,
                        "analytics-executive-error",
                        "The executive dashboard could not be loaded."
                    );
                }
            });
    }

    function reload(root, options) {
        return load(root, currentPeriod(root), options);
    }

    function findWidget(state, id) {
        var widgets = state && state.dashboard && Array.isArray(state.dashboard.widgets)
            ? state.dashboard.widgets
            : [];
        for (var index = 0; index < widgets.length; index += 1) {
            if (String(widgets[index].id) === String(id)) return widgets[index];
        }
        return null;
    }

    function bindRoot(root) {
        if (!root || root[BOUND_KEY]) return;
        root[BOUND_KEY] = true;
        var state = stateOf(root);
        var api = window.GBAnalyticsExecutive;
        if (state && !state.form && window.GBAnalyticsExecutiveForm
            && typeof window.GBAnalyticsExecutiveForm.init === "function") {
            state.form = window.GBAnalyticsExecutiveForm.init(root, api);
        }
        root.addEventListener("click", function (event) {
            var target = event && event.target;
            if (target && target.nodeType !== 1) target = target.parentElement;
            if (!target || typeof target.closest !== "function") return;
            var refresh = target.closest("[data-exec-refresh]");
            if (refresh && root.contains(refresh)) {
                event.preventDefault();
                reload(root);
                return;
            }
            var add = target.closest("[data-exec-add-widget]");
            if (add && root.contains(add)) {
                event.preventDefault();
                if (state && state.form) state.form.open(null);
                return;
            }
            var edit = target.closest("[data-exec-edit]");
            if (edit && root.contains(edit)) {
                event.preventDefault();
                var widget = findWidget(state, edit.getAttribute("data-exec-edit"));
                if (widget && state && state.form) state.form.open(widget);
            }
        });
        root.addEventListener("change", function (event) {
            var target = event && event.target;
            if (!target || !target.matches || !target.matches("[data-exec-period]")) return;
            load(root, target.value);
        });
    }

    function roots() {
        return Array.prototype.slice.call(document.querySelectorAll(ROOT));
    }

    function mount() {
        roots().forEach(function (root) {
            bindRoot(root);
            var state = stateOf(root);
            if (state && !state.dashboard && !state.loading) load(root, "");
        });
    }

    window.GBAnalyticsExecutive = {
        t: t,
        stateOf: stateOf,
        widgetTitle: widgetTitle,
        metricLabel: metricLabel,
        periodLabel: periodLabel,
        typeLabel: typeLabel,
        setStatus: setStatus,
        clearStatus: clearStatus,
        reload: reload,
        mount: mount,
    };

    if (!window.__gbAnalyticsExecutiveLocaleBound) {
        window.__gbAnalyticsExecutiveLocaleBound = true;
        window.addEventListener("localeChanged", function () {
            roots().forEach(function (root) {
                var state = stateOf(root);
                if (state && state.dashboard) render(root);
            });
        });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", mount, { once: true });
    } else {
        mount();
    }
})(window, document);
