"use strict";

/*
 * #3614 — confirmation card for a template edit that still reaches scheduled
 * messages. The editor fetches the impact list first; this module renders it
 * and resolves only when the person explicitly confirms the change.
 */
(function (window) {
    if (window.GBTemplatesImpact) return;

    var modal = null;
    var resolver = null;

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text != null) node.textContent = text;
        return node;
    }

    function close(result) {
        if (modal) modal.style.display = "none";
        var resolve = resolver;
        resolver = null;
        if (typeof resolve === "function") resolve(result);
    }

    function build(root, t, esc) {
        modal = el("div", "xrm-modal tpl-impact-modal");
        modal.style.display = "none";
        modal.innerHTML =
            '<div class="xrm-modal-overlay"></div>' +
            '<div class="xrm-modal-content">' +
            '<div class="xrm-modal-header">' +
            '<h2>' + esc(t("templates-impact-title", "Scheduled messages affected")) + "</h2>" +
            '<button type="button" class="xrm-modal-close" aria-label="' + esc(t("action-close", "Close")) + '">' +
            '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
            '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button>' +
            "</div>" +
            '<div class="tpl-impact-body">' +
            '<p class="tpl-impact-summary" role="status" aria-live="polite" aria-atomic="true"></p>' +
            '<ul class="tpl-impact-list"></ul>' +
            "</div>" +
            '<div class="xrm-form-actions">' +
            '<button type="button" class="btn-secondary" data-role="cancel">' + esc(t("templates-impact-cancel", "Keep editing")) + "</button>" +
            '<button type="button" class="btn-primary" data-role="confirm"></button>' +
            "</div></div>";
        root.appendChild(modal);

        modal.querySelector(".xrm-modal-overlay").addEventListener("click", function () { close(false); });
        modal.querySelector(".xrm-modal-close").addEventListener("click", function () { close(false); });
        modal.querySelector('[data-role="cancel"]').addEventListener("click", function () { close(false); });
        modal.querySelector('[data-role="confirm"]').addEventListener("click", function () { close(true); });
        modal.addEventListener("keydown", function (event) {
            if (event.key === "Escape") {
                event.stopPropagation();
                close(false);
            }
        });
    }

    function formatDate(value, t) {
        if (!value) return t("templates-impact-unscheduled", "No send date set");
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return String(value);
        return date.toLocaleString();
    }

    function rowNode(row, t, esc) {
        var channel = String(row.channel || "email");
        var item = el("li", "tpl-impact-row");
        item.appendChild(el("strong", "tpl-impact-name", row.name || t("templates-unnamed", "Unnamed")));
        var meta = el("span", "tpl-impact-meta");
        meta.appendChild(el("span", "tpl-impact-tag", t("templates-channel-" + channel, channel)));
        meta.appendChild(el("span", "tpl-impact-tag", String(row.status || "scheduled")));
        meta.appendChild(el("span", "tpl-impact-date", formatDate(row.scheduled_at, t)));
        item.appendChild(meta);
        return item;
    }

    function open(options) {
        var opts = options || {};
        var root = opts.root;
        if (!root) return Promise.resolve(false);
        var t = opts.t;
        var esc = opts.esc;
        var affected = Array.isArray(opts.affected) ? opts.affected : [];
        if (!modal) build(root, t, esc);

        var summary = modal.querySelector(".tpl-impact-summary");
        summary.textContent = t(
            "templates-impact-summary",
            "{count} scheduled message(s) still use this template. Saving the change updates what they will send.",
            { count: affected.length }
        );
        var list = modal.querySelector(".tpl-impact-list");
        list.textContent = "";
        affected.forEach(function (row) { list.appendChild(rowNode(row, t, esc)); });

        modal.querySelector('[data-role="confirm"]').textContent = t(
            "templates-impact-confirm",
            "Save and update {count} message(s)",
            { count: affected.length }
        );
        modal.style.display = "flex";
        modal.querySelector('[data-role="cancel"]').focus();
        return new Promise(function (resolve) { resolver = resolve; });
    }

    window.GBTemplatesImpact = { open: open };
})(window);
