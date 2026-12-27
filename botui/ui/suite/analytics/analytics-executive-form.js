"use strict";

(function (window, document) {
    if (window.GBAnalyticsExecutiveForm) return;

    function csrfToken() {
        var raw = "";
        try {
            raw = String(document.cookie || "");
        } catch (error) {
            return "";
        }
        var parts = raw.split(";");
        for (var index = 0; index < parts.length; index += 1) {
            var part = parts[index].trim();
            if (part.indexOf("csrf_token=") === 0) {
                try {
                    return decodeURIComponent(part.slice("csrf_token=".length));
                } catch (error) {
                    return part.slice("csrf_token=".length);
                }
            }
        }
        return "";
    }

    function requestHeaders() {
        var headers = { "Content-Type": "application/json", Accept: "application/json" };
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
        return headers;
    }

    function dataQuery(metric, period) {
        return {
            source_id: null,
            query_type: "table",
            sql: null,
            table: metric,
            fields: null,
            filters: [{ field: "period", operator: "equals", value: period }],
            group_by: null,
            order_by: null,
            limit: 1,
            aggregations: null,
        };
    }

    function widgetConfig() {
        return {
            chart_config: null,
            table_config: null,
            kpi_config: null,
            map_config: null,
            text_content: null,
            image_url: null,
            iframe_url: null,
        };
    }

    function nextPosition(state, widgetType) {
        var widgets = state && state.dashboard && Array.isArray(state.dashboard.widgets)
            ? state.dashboard.widgets
            : [];
        var maxY = 0;
        widgets.forEach(function (widget) {
            var position = widget && widget.position ? widget.position : {};
            var bottom = Number(position.y || 0) + Number(position.height || 2);
            if (Number.isFinite(bottom) && bottom > maxY) maxY = bottom;
        });
        var width = widgetType === "kpi" ? 3 : 6;
        var height = widgetType === "kpi" ? 2 : 3;
        return { x: 0, y: maxY, width: width, height: height };
    }

    function init(root, api) {
        var form = root && root.querySelector ? root.querySelector("[data-exec-form]") : null;
        if (!form || form.getAttribute("data-gb-exec-form") === "1") return null;
        form.setAttribute("data-gb-exec-form", "1");

        var titleInput = form.querySelector('[name="title"]');
        var typeSelect = form.querySelector('[name="widget_type"]');
        var metricSelect = form.querySelector('[name="metric"]');
        var periodSelect = form.querySelector('[name="period"]');
        var submitButton = form.querySelector("[data-exec-save]");
        var cancelButton = form.querySelector("[data-exec-cancel]");

        function close() {
            form.hidden = true;
            form.setAttribute("data-widget-id", "");
            if (titleInput) titleInput.value = "";
        }

        function open(widget) {
            if (!form || !api) return;
            var editing = Boolean(widget && widget.id);
            form.hidden = false;
            form.setAttribute("data-widget-id", editing ? String(widget.id) : "");
            if (titleInput) titleInput.value = editing ? api.widgetTitle(widget) : "";
            if (typeSelect) {
                var widgetType = editing && widget.widget_type ? widget.widget_type : "kpi";
                if (widgetType !== "kpi" && widgetType !== "line_chart" && widgetType !== "bar_chart"
                    && widgetType !== "area_chart" && widgetType !== "table") {
                    widgetType = "kpi";
                }
                typeSelect.value = widgetType;
                typeSelect.disabled = editing;
            }
            if (metricSelect) metricSelect.value = editing && widget.metric ? widget.metric : "messages";
            if (periodSelect) periodSelect.value = editing && widget.period ? widget.period : "24h";
            if (submitButton) {
                submitButton.setAttribute("data-i18n", "analytics-executive-save");
                submitButton.textContent = api.t("analytics-executive-save", "Save widget");
            }
            if (titleInput && typeof titleInput.focus === "function") titleInput.focus();
        }

        function save(event) {
            if (event && typeof event.preventDefault === "function") event.preventDefault();
            if (!api) return;
            var state = api.stateOf(root);
            var dashboard = state && state.dashboard ? state.dashboard : null;
            var dashboardId = dashboard && dashboard.id ? String(dashboard.id) : "";
            if (!dashboardId) {
                api.setStatus(root, "analytics-executive-error", "The executive dashboard could not be loaded.");
                return;
            }
            var title = titleInput ? titleInput.value.trim() : "";
            var metric = metricSelect ? metricSelect.value : "";
            var period = periodSelect ? periodSelect.value : "";
            if (!title || !metric || !period) {
                api.setStatus(root, "analytics-executive-invalid", "Enter a title, metric and period.");
                if (titleInput && typeof titleInput.focus === "function") titleInput.focus();
                return;
            }
            var widgetId = form.getAttribute("data-widget-id") || "";
            var url = "/api/dashboards/" + encodeURIComponent(dashboardId) + "/widgets";
            var method = "POST";
            var body;
            if (widgetId) {
                url += "/" + encodeURIComponent(widgetId);
                method = "PUT";
                body = { title: title, data_query: dataQuery(metric, period) };
            } else {
                var widgetType = typeSelect ? typeSelect.value : "kpi";
                body = {
                    widget_type: widgetType,
                    title: title,
                    position: nextPosition(state, widgetType),
                    config: widgetConfig(),
                    data_query: dataQuery(metric, period),
                };
            }
            if (submitButton) submitButton.disabled = true;
            api.setStatus(root, "analytics-executive-saving", "Saving widget…");
            fetch(url, {
                method: method,
                headers: requestHeaders(),
                credentials: "same-origin",
                body: JSON.stringify(body),
            })
                .then(function (response) {
                    if (!response.ok) throw new Error("widget save failed");
                    return response.json();
                })
                .then(function () {
                    close();
                    api.setStatus(root, "analytics-executive-saved", "Widget saved.");
                    return api.reload(root, { keepStatus: true });
                })
                .catch(function () {
                    api.setStatus(
                        root,
                        "analytics-executive-save-failed",
                        "The widget could not be saved."
                    );
                })
                .then(function () {
                    if (submitButton) submitButton.disabled = false;
                });
        }

        form.addEventListener("submit", save);
        if (cancelButton) {
            cancelButton.addEventListener("click", function (event) {
                if (event && typeof event.preventDefault === "function") event.preventDefault();
                close();
            });
        }
        return { open: open, close: close };
    }

    window.GBAnalyticsExecutiveForm = { init: init };
})(window, document);
