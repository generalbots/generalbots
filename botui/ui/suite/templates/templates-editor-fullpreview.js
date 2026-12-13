"use strict";

/*
 * #3480 — full-size preview for a saved message template.
 *
 * Kept apart from the editor so the modal/form half stays readable: this module
 * owns the read-only card opened by a template card and by the Preview button.
 * It renders the subject and body with the same synthetic values as the live
 * sidebar, highlights unresolved `{{tokens}}` and never sends a message.
 */
(function (window) {
    if (window.GBTemplatesFullPreview) return;

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text != null) node.textContent = text;
        return node;
    }

    function create(deps) {
        var t = deps.t;
        var esc = deps.esc;
        var root = deps.root;
        var variables = deps.variables;
        var modal = null;

        function build() {
            modal = el("div", "xrm-modal tpl-preview-modal");
            modal.style.display = "none";
            modal.innerHTML =
                '<div class="xrm-modal-overlay"></div>' +
                '<div class="xrm-modal-content" style="max-width:600px">' +
                '<div class="xrm-modal-header"><h2>' + esc(t("templates-preview-title", "Template Preview")) + "</h2>" +
                '<button type="button" class="xrm-modal-close" aria-label="' + esc(t("action-close", "Close")) + '">' +
                '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
                '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button></div>' +
                '<div class="tpl-full-preview-wrap">' +
                '<p class="tpl-preview-subject" data-role="full-subject"></p>' +
                '<div class="tpl-full-preview"></div>' +
                '<p class="tpl-unresolved" data-role="full-unresolved" role="status"></p></div></div>';
            root.appendChild(modal);
            modal.querySelector(".xrm-modal-overlay").addEventListener("click", close);
            modal.querySelector(".xrm-modal-close").addEventListener("click", close);
            modal.addEventListener("keydown", function (event) {
                if (event.key === "Escape") {
                    event.stopPropagation();
                    close();
                }
            });
        }

        function unresolvedText(missing) {
            return missing.length
                ? t("templates-unresolved", "Unresolved fields: {fields}", { fields: missing.join(", ") })
                : "";
        }

        function open(row) {
            if (!modal) build();
            var api = window.GBTemplatesPreview;
            var subjectNode = modal.querySelector('[data-role="full-subject"]');
            var bodyNode = modal.querySelector(".tpl-full-preview");
            var status = modal.querySelector('[data-role="full-unresolved"]');
            var email = String(row.channel || "email") === "email";
            if (api) {
                var subject = api.render(row.subject || "", variables);
                var body = api.render(row.body || "", variables);
                var missing = body.missing.concat(email ? subject.missing : []).filter(function (name, index, all) {
                    return all.indexOf(name) === index;
                });
                if (subjectNode) {
                    subjectNode.hidden = !email;
                    subjectNode.innerHTML = subject.html;
                }
                if (bodyNode) {
                    bodyNode.innerHTML = body.html || esc(t("templates-preview-empty", "Nothing to preview yet."));
                }
                if (status) {
                    status.textContent = unresolvedText(missing);
                    status.classList.toggle("is-error", missing.length > 0);
                }
            } else {
                if (subjectNode) {
                    subjectNode.hidden = !email;
                    subjectNode.textContent = row.subject || "";
                }
                if (bodyNode) bodyNode.textContent = deps.renderBody(row.body, true);
                if (status) status.textContent = "";
            }
            modal.style.display = "flex";
        }

        function close() {
            if (modal) modal.style.display = "none";
        }

        return { open: open, close: close };
    }

    window.GBTemplatesFullPreview = { create: create };
})(window);
