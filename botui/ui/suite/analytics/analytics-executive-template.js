"use strict";

(function () {
    var slot = document.getElementById("analyticsExecutiveSlot");
    if (!slot) return;

    var TRANSLATABLE =
        "[data-i18n],[data-i18n-placeholder],[data-i18n-title],[data-i18n-aria-label]";

    var periodOptions = [
        ["1h", "analytics-last-hour"],
        ["6h", "analytics-last-6h"],
        ["24h", "analytics-last-24h"],
        ["7d", "analytics-last-7d"],
        ["30d", "analytics-last-30d"],
        ["90d", "analytics-last-90d"],
    ];

    function periodSelect(id, name, firstOption, selectedValue) {
        var options = (firstOption ? [firstOption] : []).concat(periodOptions);
        return (
            '<select id="' + id + '"' + (name ? ' name="' + name + '"' : "") + ">" +
            options
                .map(function (entry) {
                    return (
                        '<option value="' + entry[0] + '"' +
                        (entry[0] === selectedValue ? " selected" : "") +
                        ' data-i18n="' + entry[1] + '"></option>'
                    );
                })
                .join("") +
            "</select>"
        );
    }

    var markup =
        '<section class="analytics-executive" id="analytics-executive" aria-labelledby="analyticsExecutiveTitle">' +
        '<div class="exec-header">' +
        '<div>' +
        '<h3 id="analyticsExecutiveTitle" data-i18n="analytics-executive-title"></h3>' +
        '<p class="exec-subtitle" data-i18n="analytics-executive-subtitle"></p>' +
        "</div>" +
        '<div class="exec-toolbar">' +
        '<label for="execPeriod" data-i18n="analytics-executive-period"></label>' +
        periodSelect("execPeriod", "", ["", "analytics-executive-period-default"], "") +
        '<button type="button" class="chart-btn" data-exec-refresh data-i18n="analytics-refresh"></button>' +
        '<button type="button" class="chart-btn exec-primary" data-exec-add-widget data-i18n="analytics-executive-add-widget"></button>' +
        "</div></div>" +
        '<p class="exec-status" id="execStatus" role="status" aria-live="polite" aria-atomic="true"></p>' +
        '<div class="exec-widgets" id="execWidgets" role="list" data-exec-widgets></div>' +
        '<form class="exec-widget-form" id="execWidgetForm" data-exec-form hidden aria-labelledby="execFormTitle">' +
        '<h4 id="execFormTitle" data-i18n="analytics-executive-widget"></h4>' +
        '<input type="hidden" name="widget_id" />' +
        '<div class="exec-field">' +
        '<label for="execWidgetName" data-i18n="analytics-executive-widget-title"></label>' +
        '<input id="execWidgetName" name="title" type="text" required maxlength="255" autocomplete="off" ' +
        'data-i18n-placeholder="analytics-executive-widget-title-placeholder" />' +
        "</div>" +
        '<div class="exec-field">' +
        '<label for="execWidgetType" data-i18n="analytics-executive-widget-type"></label>' +
        '<select id="execWidgetType" name="widget_type">' +
        '<option value="kpi" data-i18n="analytics-executive-type-kpi"></option>' +
        '<option value="line_chart" data-i18n="analytics-executive-type-line"></option>' +
        '<option value="bar_chart" data-i18n="analytics-executive-type-bar"></option>' +
        '<option value="area_chart" data-i18n="analytics-executive-type-area"></option>' +
        '<option value="table" data-i18n="analytics-executive-type-table"></option>' +
        "</select></div>" +
        '<div class="exec-field">' +
        '<label for="execWidgetMetric" data-i18n="analytics-executive-widget-metric"></label>' +
        '<select id="execWidgetMetric" name="metric">' +
        '<option value="messages" data-i18n="analytics-executive-metric-messages"></option>' +
        '<option value="active_sessions" data-i18n="analytics-executive-metric-active-sessions"></option>' +
        '<option value="response_time" data-i18n="analytics-executive-metric-response-time"></option>' +
        '<option value="conversations" data-i18n="analytics-executive-metric-conversations"></option>' +
        '<option value="llm_tokens" data-i18n="analytics-executive-metric-llm-tokens"></option>' +
        '<option value="ops_requests" data-i18n="analytics-executive-metric-ops-requests"></option>' +
        '<option value="ops_error_rate" data-i18n="analytics-executive-metric-ops-error-rate"></option>' +
        "</select></div>" +
        '<div class="exec-field">' +
        '<label for="execWidgetPeriod" data-i18n="analytics-executive-widget-period"></label>' +
        periodSelect("execWidgetPeriod", "period", null, "24h") +
        "</div>" +
        '<div class="exec-form-actions">' +
        '<button type="submit" class="chart-btn exec-primary" data-exec-save data-i18n="analytics-executive-save"></button>' +
        '<button type="button" class="chart-btn" data-exec-cancel data-i18n="analytics-executive-cancel"></button>' +
        "</div></form></section>";

    slot.outerHTML = markup;

    var root = document.getElementById("analytics-executive");
    if (root && window.i18n && typeof window.i18n.translateElement === "function") {
        if (root.matches(TRANSLATABLE)) window.i18n.translateElement(root);
        Array.prototype.forEach.call(root.querySelectorAll(TRANSLATABLE), function (element) {
            window.i18n.translateElement(element);
        });
    }
})();
