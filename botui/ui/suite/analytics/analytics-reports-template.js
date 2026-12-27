"use strict";

(function () {
    var slot = document.getElementById("analyticsReportsSlot");
    if (!slot) return;

    var TRANSLATABLE =
        "[data-i18n],[data-i18n-placeholder],[data-i18n-title],[data-i18n-aria-label]";

    slot.outerHTML =
        '<section class="analytics-reports" id="analytics-reports" aria-labelledby="analyticsReportsTitle">' +
        '<div class="exec-header"><div>' +
        '<h3 id="analyticsReportsTitle" data-i18n="analytics-reports-title"></h3>' +
        '<p class="exec-subtitle" data-i18n="analytics-reports-subtitle"></p>' +
        "</div></div>" +
        '<div id="analyticsReportsBody" class="analytics-reports-body" ' +
        'hx-get="/suite/analytics/partials/business-reports.html" hx-trigger="load" hx-swap="innerHTML" ' +
        'role="region" data-i18n-aria-label="analytics-reports-title">' +
        '<div class="chart-loading" role="status">' +
        '<div class="spinner" aria-hidden="true"></div>' +
        '<span data-i18n="analytics-reports-loading"></span></div></div></section>';

    var root = document.getElementById("analytics-reports");
    if (!root) return;
    if (window.i18n && typeof window.i18n.translateElement === "function") {
        if (root.matches(TRANSLATABLE)) window.i18n.translateElement(root);
        Array.prototype.forEach.call(root.querySelectorAll(TRANSLATABLE), function (element) {
            window.i18n.translateElement(element);
        });
    }
    if (window.htmx && typeof window.htmx.process === "function") {
        window.htmx.process(root);
    }
})();
