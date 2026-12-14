"use strict";

/* #3484 — accessible signature designer.
 *
 * Guided layout (optional SVG logo, name/role/contact lines, links, per-account
 * use for new mail and replies) with desktop, narrow and plain-text previews.
 * Placeholders exist only in the preview; the saved design keeps empty fields
 * empty. The vector is sanitised before rasterising (08a), and only the bounded
 * JPEG is uploaded, as an inline part. The editable source stays in the account
 * and is never published as a public asset. */

(function () {
    var DIALOG_ID = "signature-editor-modal";
    var state = { id: "", logo: "", preview: "desktop", dark: false, accounts: [] };

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text != null) node.textContent = text;
        return node;
    }

    function field(id) {
        return document.getElementById(id);
    }

    function value(id) {
        var node = field(id);
        return node ? String(node.value || "").trim() : "";
    }

    function vector() {
        return window.GBSignatureVector || {};
    }

    function status(message, kind) {
        var region = field("signature-editor-status");
        if (!region) return;
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    function createDialog() {
        var dialog = document.getElementById(DIALOG_ID);
        if (dialog) return dialog;
        dialog = document.createElement("dialog");
        dialog.id = DIALOG_ID;
        dialog.className = "modal";
        dialog.innerHTML = [
            '<div class="modal-content modal-large signature-editor">',
            '  <div class="modal-header">',
            '    <h2 data-i18n="mail-signature-editor-title">Signature designer</h2>',
            '    <button type="button" class="icon-btn" data-i18n-title="action-close" data-i18n-aria-label="action-close" data-signature-close>&times;</button>',
            '  </div>',
            '  <form id="signature-editor-form" novalidate>',
            '    <div class="signature-editor-grid">',
            '      <fieldset class="signature-fields">',
            '        <legend data-i18n="mail-signature-content">Content</legend>',
            '        <label for="sig-name" data-i18n="mail-signature-name">Signature name</label>',
            '        <input id="sig-name" type="text" maxlength="100" required />',
            '        <label for="sig-layout" data-i18n="mail-signature-layout">Layout</label>',
            '        <select id="sig-layout">',
            '          <option value="stacked" data-i18n="mail-signature-layout-stacked">Stacked</option>',
            '          <option value="inline" data-i18n="mail-signature-layout-inline">Side by side</option>',
            '        </select>',
            '        <label for="sig-display" data-i18n="mail-signature-display-name">Display name</label>',
            '        <input id="sig-display" type="text" maxlength="160" />',
            '        <label for="sig-role" data-i18n="mail-signature-role">Role</label>',
            '        <input id="sig-role" type="text" maxlength="160" />',
            '        <label for="sig-email" data-i18n="mail-signature-email">Email</label>',
            '        <input id="sig-email" type="email" maxlength="160" />',
            '        <label for="sig-phone" data-i18n="mail-signature-phone">Phone</label>',
            '        <input id="sig-phone" type="text" maxlength="160" />',
            '        <div class="signature-links">',
            '          <span data-i18n="mail-signature-links">Links</span>',
            '          <div id="sig-links"></div>',
            '          <button type="button" class="btn-link" data-signature-add-link data-i18n="mail-signature-add-link">Add link</button>',
            '        </div>',
            '        <label for="sig-logo" data-i18n="mail-signature-logo">Logo (SVG)</label>',
            '        <input id="sig-logo" type="file" accept=".svg,image/svg+xml" />',
            '        <label for="sig-logo-alt" data-i18n="mail-signature-logo-alt">Logo description</label>',
            '        <input id="sig-logo-alt" type="text" maxlength="200" />',
            '        <button type="button" class="btn-link" data-signature-remove-logo data-i18n="mail-signature-remove-logo">Remove logo</button>',
            '      </fieldset>',
            '      <fieldset class="signature-fields">',
            '        <legend data-i18n="mail-signature-scope">Use and appearance</legend>',
            '        <label for="sig-accent" data-i18n="mail-signature-accent">Accent colour</label>',
            '        <input id="sig-accent" type="color" value="#1f2937" />',
            '        <label for="sig-background" data-i18n="mail-signature-background">Background colour</label>',
            '        <input id="sig-background" type="color" value="#ffffff" />',
            '        <label for="sig-accounts" data-i18n="mail-signature-accounts">Use with accounts</label>',
            '        <select id="sig-accounts" multiple size="4"></select>',
            '        <label class="checkbox-label"><input id="sig-use-new" type="checkbox" checked /> <span data-i18n="mail-signature-use-new">New messages</span></label>',
            '        <label class="checkbox-label"><input id="sig-use-replies" type="checkbox" checked /> <span data-i18n="mail-signature-use-replies">Replies</span></label>',
            '        <label class="checkbox-label"><input id="sig-default" type="checkbox" checked /> <span data-i18n="mail-signature-default">Default</span></label>',
            '      </fieldset>',
            '    </div>',
            '    <div class="signature-preview" role="region" data-i18n-aria-label="mail-signature-preview">',
            '      <div class="signature-preview-tabs" role="tablist">',
            '        <button type="button" role="tab" aria-selected="true" data-preview="desktop" data-i18n="mail-signature-preview-desktop">Desktop</button>',
            '        <button type="button" role="tab" aria-selected="false" data-preview="narrow" data-i18n="mail-signature-preview-narrow">Narrow</button>',
            '        <button type="button" role="tab" aria-selected="false" data-preview="plain" data-i18n="mail-signature-preview-plain">Plain text</button>',
            '        <button type="button" class="btn-link" data-preview-dark aria-pressed="false" data-i18n="mail-signature-preview-dark">Dark mode</button>',
            '      </div>',
            '      <p class="signature-preview-note" data-i18n="mail-signature-preview-placeholder">Preview uses sample values; placeholders are never saved.</p>',
            '      <div id="sig-preview" class="signature-preview-pane is-desktop" role="tabpanel" aria-live="polite"></div>',
            '    </div>',
            '    <div id="signature-editor-status" class="compose-status" role="status" aria-live="polite"></div>',
            '    <div class="modal-footer">',
            '      <button type="button" class="btn-secondary" data-signature-close data-i18n="action-cancel">Cancel</button>',
            '      <button type="submit" class="btn-primary" data-i18n="action-save">Save</button>',
            '    </div>',
            '  </form>',
            '</div>'
        ].join("\n");
        document.body.appendChild(dialog);
        bindDialog(dialog);
        return dialog;
    }

    function addLinkRow(label, href) {
        var host = field("sig-links");
        if (!host) return;
        var row = el("div", "signature-link-row");
        var labelInput = el("input");
        labelInput.type = "text";
        labelInput.className = "sig-link-label";
        labelInput.maxLength = 160;
        labelInput.value = label || "";
        labelInput.setAttribute("aria-label", mailT("mail-signature-link-label", "Link label"));
        var urlInput = el("input");
        urlInput.type = "url";
        urlInput.className = "sig-link-url";
        urlInput.value = href || "";
        urlInput.placeholder = mailT("mail-signature-link-placeholder", "https://");
        urlInput.setAttribute("aria-label", mailT("mail-signature-link-url", "Link address"));
        var remove = el("button", "btn-link", "\u00d7");
        remove.type = "button";
        remove.setAttribute("aria-label", mailT("mail-signature-remove-link", "Remove link"));
        remove.addEventListener("click", function () { row.remove(); updatePreview(); });
        row.appendChild(labelInput);
        row.appendChild(urlInput);
        row.appendChild(remove);
        host.appendChild(row);
    }

    function readLinks(strict) {
        var links = [];
        document.querySelectorAll("#sig-links .signature-link-row").forEach(function (row) {
            var href = String((row.querySelector(".sig-link-url") || {}).value || "").trim();
            var label = String((row.querySelector(".sig-link-label") || {}).value || "").trim();
            if (!href) return;
            if (!/^(https?:|mailto:|tel:)/i.test(href)) {
                if (strict) throw new Error("signature-design-invalid-link");
                return;
            }
            links.push({ label: label, href: href });
        });
        return links.slice(0, 8);
    }

    function selectedAccounts() {
        var select = field("sig-accounts");
        if (!select) return [];
        return Array.prototype.filter.call(select.options, function (option) { return option.selected; })
            .map(function (option) { return option.value; });
    }

    function buildDesign(placeholders, strict) {
        var sample = function (candidate, fallback) {
            if (candidate) return candidate;
            return placeholders ? fallback : "";
        };
        return {
            layout: value("sig-layout") || "stacked",
            accent: value("sig-accent") || "#1f2937",
            background: value("sig-background") || "#ffffff",
            logo_alt: sample(value("sig-logo-alt"), "Company logo"),
            name: sample(value("sig-display"), "Your Name"),
            role: sample(value("sig-role"), "Your Role"),
            email: sample(value("sig-email"), "you@example.com"),
            phone: sample(value("sig-phone"), "+00 000 000 000"),
            links: readLinks(strict).map(function (link) {
                return { label: sample(link.label, "Website"), href: link.href };
            }),
            accounts: selectedAccounts(),
            use_new: !!field("sig-use-new") && field("sig-use-new").checked,
            use_reply: !!field("sig-use-replies") && field("sig-use-replies").checked
        };
    }

    function updatePreview() {
        var pane = field("sig-preview");
        if (!pane) return;
        var design;
        try {
            design = buildDesign(true, false);
        } catch (error) {
            status(mailT("signature-design-invalid-link", "A link must start with https://, mailto: or tel:"), "error");
            return;
        }
        pane.classList.remove("is-desktop", "is-narrow", "is-plain", "is-dark");
        pane.classList.add("is-" + state.preview);
        if (state.dark) pane.classList.add("is-dark");
        var preview = window.GBSignaturePreview || {};
        pane.innerHTML = state.preview === "plain" && preview.plain
            ? preview.plain(design)
            : (preview.card ? preview.card(design, state.logo) : "");
    }
    function fillAccounts(accounts) {
        var select = field("sig-accounts");
        if (!select) return;
        select.replaceChildren();
        (accounts || []).forEach(function (account) {
            var option = document.createElement("option");
            option.value = String(account.id || "");
            option.textContent = account.email || String(account.id || "");
            select.appendChild(option);
        });
        Array.prototype.forEach.call(select.options, function (option) {
            option.selected = state.accounts.indexOf(option.value) >= 0;
        });
    }
    function populate(item) {
        var design = item && item.design ? item.design : {};
        if (field("sig-name")) field("sig-name").value = (item && item.name) || "";
        if (field("sig-layout")) field("sig-layout").value = design.layout === "inline" ? "inline" : "stacked";
        if (field("sig-display")) field("sig-display").value = design.name || "";
        if (field("sig-role")) field("sig-role").value = design.role || "";
        if (field("sig-email")) field("sig-email").value = design.email || "";
        if (field("sig-phone")) field("sig-phone").value = design.phone || "";
        if (field("sig-accent")) field("sig-accent").value = design.accent || "#1f2937";
        if (field("sig-background")) field("sig-background").value = design.background || "#ffffff";
        if (field("sig-logo-alt")) field("sig-logo-alt").value = design.logo_alt || "";
        if (field("sig-use-new")) field("sig-use-new").checked = design.use_new !== false;
        if (field("sig-use-replies")) field("sig-use-replies").checked = design.use_reply !== false;
        if (field("sig-default")) field("sig-default").checked = !!(item && item.is_default);
        var links = field("sig-links");
        if (links) links.replaceChildren();
        (design.links || []).forEach(function (link) { addLinkRow(link.label, link.href); });
        state.accounts = (design.accounts || []).map(String);
        fillAccounts(window.MailAccounts || []);
        state.logo = item && item.source_svg && vector().dataUrl ? vector().dataUrl(item.source_svg) : "";
        updatePreview();
    }
    function loadAccounts() {
        var accounts = window.MailAccounts || [];
        fillAccounts(accounts);
        if (typeof window.loadMailAccounts === "function") {
            window.loadMailAccounts().then(function (list) {
                fillAccounts(list && list.length ? list : accounts);
            });
        }
    }
    function open(id) {
        var dialog = createDialog();
        state.id = id || "";
        state.preview = "desktop";
        state.dark = false;
        state.logo = "";
        state.accounts = [];
        status("");
        if (field("sig-name")) field("sig-name").value = "";
        var links = field("sig-links");
        if (links) links.replaceChildren();
        loadAccounts();
        if (id) {
            fetch("/api/email/signatures/" + encodeURIComponent(id))
                .then(function (response) { return response.ok ? response.json() : null; })
                .then(function (item) { if (item) populate(item); })
                .catch(function () {
                    status(mailT("mail-signature-load-failed", "The signature could not be loaded."), "error");
                });
        } else {
            populate({ name: "", design: { layout: "stacked" }, source_svg: "", is_default: true });
        }
        updatePreview();
        if (dialog.showModal) dialog.showModal();
        if (field("sig-name")) field("sig-name").focus();
    }
    function save(event) {
        if (event) event.preventDefault();
        var name = value("sig-name");
        if (!name) {
            status(mailT("mail-signature-name-required", "Give the signature a name."), "error");
            return;
        }
        var design;
        try {
            design = buildDesign(false, true);
        } catch (error) {
            status(mailT(error.message, "A link must start with https://, mailto: or tel:"), "error");
            return;
        }
        var sourceSvg = "";
        if (state.logo) {
            var encoded = state.logo.split(",")[1] || "";
            try {
                sourceSvg = vector().sanitize(decodeURIComponent(encoded));
            } catch (error) {
                status(mailT(error.message, "The logo was rejected: remove scripts, external links and oversized dimensions."), "error");
                return;
            }
        }
        status(mailT("mail-signature-rendering", "Rendering the image…"), "working");
        if (!vector().renderJpeg || !vector().sanitize) {
            status(mailT("signature-image-encode-failed", "The signature image could not be encoded."), "error");
            return;
        }
        vector().renderJpeg(design, sourceSvg).then(function (dataUrl) {
            var payload = {
                name: name,
                design: design,
                source_svg: sourceSvg,
                account_scope: {
                    accounts: design.accounts,
                    use_new: design.use_new,
                    use_reply: design.use_reply
                },
                image_jpeg_base64: String(dataUrl).split(",")[1] || "",
                image_background: design.background,
                image_alt: design.logo_alt || name
            };
            payload.is_default = !!field("sig-default") && field("sig-default").checked;
            var url = state.id ? "/api/email/signatures/" + encodeURIComponent(state.id) : "/api/email/signatures";
            var headers = { "Content-Type": "application/json" };
            if (typeof window.mailAuthHeaders === "function" && typeof window.mailSuiteToken === "function") {
                Object.assign(headers, window.mailAuthHeaders(window.mailSuiteToken()));
            }
            return fetch(url, {
                method: state.id ? "PUT" : "POST",
                headers: headers,
                credentials: "same-origin",
                body: JSON.stringify(payload)
            }).then(function (response) {
                return response.json().catch(function () { return {}; }).then(function (body) {
                    if (!response.ok || body.success === false) {
                        throw new Error(body.error_code || "mail-signature-save-failed");
                    }
                    return body;
                });
            }).then(function (body) {
                state.id = String(body.id || state.id || "");
                status(mailT("mail-signature-saved", "Signature saved"), "success");
                if (window.htmx) {
                    window.htmx.ajax("GET", "/api/ui/email/signatures", {
                        target: "#signatures-list",
                        swap: "innerHTML"
                    });
                }
                var dialog = document.getElementById(DIALOG_ID);
                if (dialog && dialog.close) dialog.close();
            });
        }).catch(function (error) {
            status(mailT(
                error && error.message,
                "The signature was not saved ({error}).",
                { error: error && error.message ? error.message : "" }
            ), "error");
        });
    }

    function bindDialog(dialog) {
        dialog.querySelectorAll("[data-signature-close]").forEach(function (button) {
            button.addEventListener("click", function () { if (dialog.close) dialog.close(); });
        });
        dialog.querySelector("[data-signature-add-link]").addEventListener("click", function () {
            addLinkRow("", "");
            updatePreview();
        });
        dialog.querySelector("[data-signature-remove-logo]").addEventListener("click", function () {
            state.logo = "";
            if (field("sig-logo")) field("sig-logo").value = "";
            updatePreview();
        });
        dialog.querySelector("#sig-logo").addEventListener("change", function (event) {
            var file = event.target.files && event.target.files[0];
            if (!file) return;
            if (!/svg/i.test(file.type) && !/\.svg$/i.test(file.name)) {
                status(mailT("signature-source-not-svg", "Choose an SVG logo."), "error");
                return;
            }
            var reader = new FileReader();
            reader.onload = function () {
                try {
                    state.logo = vector().dataUrl(vector().sanitize(String(reader.result || "")));
                    status(mailT("mail-signature-logo-ready", "Logo checked and ready."), "success");
                } catch (error) {
                    state.logo = "";
                    status(mailT(error.message, "The logo was rejected: remove scripts, external links and oversized dimensions."), "error");
                }
                updatePreview();
            };
            reader.readAsText(file);
        });
        dialog.querySelectorAll("[data-preview]").forEach(function (tab) {
            tab.addEventListener("click", function () {
                state.preview = tab.getAttribute("data-preview");
                dialog.querySelectorAll("[data-preview]").forEach(function (other) {
                    other.setAttribute("aria-selected", other === tab ? "true" : "false");
                });
                updatePreview();
            });
        });
        dialog.querySelector("[data-preview-dark]").addEventListener("click", function (event) {
            state.dark = !state.dark;
            event.currentTarget.setAttribute("aria-pressed", state.dark ? "true" : "false");
            updatePreview();
        });
        dialog.querySelectorAll("#signature-editor-form input, #signature-editor-form select").forEach(function (input) {
            input.addEventListener("input", updatePreview);
            input.addEventListener("change", updatePreview);
        });
        dialog.querySelector("#signature-editor-form").addEventListener("submit", save);
    }

    function use(id) {
        fetch("/api/email/signatures/" + encodeURIComponent(id))
            .then(function (response) { return response.ok ? response.json() : null; })
            .then(function (item) {
                if (!item || !item.content_html) return;
                if (typeof window.openCompose === "function") window.openCompose();
                var body = document.getElementById("compose-body");
                if (!body) return;
                var existing = body.querySelector("[data-gb-signature]");
                if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
                var holder = document.createElement("div");
                holder.setAttribute("data-gb-signature", "1");
                holder.innerHTML = window.GBMailSanitize
                    ? window.GBMailSanitize.html(item.content_html)
                    : "";
                body.appendChild(holder);
            })
            .catch(function () {
                if (typeof window.showNotification === "function") {
                    window.showNotification(mailT("mail-signature-load-failed", "The signature could not be loaded."), "error");
                }
            });
    }

    window.GBSignatureEditor = { open: open, save: save };
    window.useSignature = use;
    window.editSignature = open;
})();
