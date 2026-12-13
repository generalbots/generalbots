"use strict";

/*
 * #3376 — the standalone Message Templates launcher entry is retired.
 * `/templates` links forward to Campaigns' existing Templates tab, carrying
 * the template id so a saved link opens the right record. The editor itself
 * is the shared module in templates-core.js (mounted by Campaigns).
 */
(function (window, document) {
    var params = new URLSearchParams(window.location.search || "");
    var templateId = params.get("template") || params.get("template_id") || params.get("id") || "";
    var mode = params.get("mode") === "preview" ? "preview" : "";

    function campaignsUrl() {
        var query = "?tab=templates";
        if (templateId) query += "&template=" + encodeURIComponent(templateId);
        if (mode) query += "&mode=" + mode;
        return "/campaigns" + query;
    }

    var path = String(window.location.pathname || "");
    if (path !== "/campaigns" && path !== "/campaigns/") {
        window.location.replace(campaignsUrl());
        return;
    }

    // Defensive fallback: if a shell ever mounts this fragment in place, render
    // the shared editor instead of leaving an empty panel.
    var host = document.getElementById("templates-host");
    var redirect = document.getElementById("templates-redirect");
    if (!host || !window.GBTemplates) return;
    if (redirect) redirect.hidden = true;
    host.hidden = false;
    var instance = window.GBTemplates.mount({ root: host, context: "templates" });
    if (instance && templateId) {
        instance.ready.then(function () {
            instance.openTemplate(templateId, mode || "edit");
        });
    }
})(window, document);
