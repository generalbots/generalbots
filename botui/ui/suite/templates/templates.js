"use strict";

/*
 * #3376 — the standalone Message Templates launcher entry is retired.
 * `/templates` links forward to Campaigns' existing Templates tab, carrying
 * the template id so a saved link opens the right record. The editor itself
 * is the shared module in templates-core.js (mounted by Campaigns).
 */
(function (window) {
    var params = new URLSearchParams(window.location.search || "");
    var templateId = params.get("template") || params.get("template_id") || params.get("id") || "";
    var mode = params.get("mode") === "preview" ? "preview" : "";

    var query = "?tab=templates";
    if (templateId) query += "&template=" + encodeURIComponent(templateId);
    if (mode) query += "&mode=" + mode;
    window.location.replace("/campaigns" + query);
})(window);
