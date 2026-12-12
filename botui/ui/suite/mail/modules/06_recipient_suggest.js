
"use strict";

(function () {
    var debounceTimer = null;
    var activeInput = null;
    var panel = null;
    var requestId = 0;

    function mailT(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function token() {
        return typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
    }

    function escapeText(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    function ensurePanel() {
        if (panel) return panel;
        panel = document.createElement("div");
        panel.id = "compose-recipient-suggestions";
        panel.setAttribute("role", "listbox");
        panel.setAttribute("data-i18n-aria-label", "mail-recipient-suggestions");
        panel.setAttribute("aria-label", mailT("mail-recipient-suggestions", "Recipient suggestions"));
        panel.style.display = "none";
        panel.style.position = "absolute";
        panel.style.zIndex = "var(--id-z-dropdown, 1000)";
        panel.style.background = "var(--id-surface)";
        panel.style.border = "1px solid var(--id-border)";
        panel.style.borderRadius = "var(--id-radius-sm)";
        panel.style.maxHeight = "240px";
        panel.style.overflow = "auto";
        panel.style.minWidth = "200px";
        document.body.appendChild(panel);
        return panel;
    }

    function hidePanel() {
        if (panel) panel.style.display = "none";
    }

    function positionPanel(input) {
        var rect = input.getBoundingClientRect();
        panel.style.left = (window.scrollX + rect.left) + "px";
        panel.style.top = (window.scrollY + rect.bottom + 2) + "px";
        panel.style.width = rect.width + "px";
    }

    function lastToken(value) {
        var parts = String(value || "").split(",");
        return (parts[parts.length - 1] || "").trim();
    }

    function replaceLastToken(value, email) {
        var parts = String(value || "").split(",");
        if (parts.length === 0) return email;
        parts[parts.length - 1] = " " + email;
        var result = parts.join(",").trim();
        if (result.indexOf(email) === result.length - email.length) {
            result = result.replace(/,\s*$/, "");
        }
        return result + (result.length && !result.endsWith(",") ? ", " : "");
    }

    function fetchSuggestions(input) {
        var query = lastToken(input.value);
        if (query.length < 2) {
            hidePanel();
            return;
        }
        var currentRequest = ++requestId;
        var accessToken = token();
        var headers = accessToken ? { Authorization: "Bearer " + accessToken } : {};
        var options = { headers: headers, credentials: "same-origin" };
        var request = (window.GBSession && typeof window.GBSession.fetch === "function")
            ? window.GBSession.fetch("/api/xrm/contacts/suggestions?q=" + encodeURIComponent(query), options)
            : fetch("/api/xrm/contacts/suggestions?q=" + encodeURIComponent(query), options);
        request
            .then(function (r) { return r.ok ? r.json() : []; })
            .then(function (data) {
                if (currentRequest !== requestId) return;
                if (!Array.isArray(data) || data.length === 0) {
                    hidePanel();
                    return;
                }
                panel.innerHTML = data.map(function (item) {
                    var label = escapeText(item.name || item.email);
                    var email = escapeText(item.email || "");
                    var company = item.company ? " · " + escapeText(item.company) : "";
                    return '<div role="option" class="recipient-suggestion" data-email="' + email + '" ' +
                        'style="padding:6px 8px;cursor:pointer;">' +
                        '<strong>' + label + '</strong>' +
                        '<div style="font-size:0.85em;opacity:0.8;">' + email + company + '</div>' +
                        '</div>';
                }).join("");
                positionPanel(input);
                panel.style.display = "block";
                Array.prototype.forEach.call(panel.querySelectorAll(".recipient-suggestion"), function (row) {
                    row.addEventListener("click", function () {
                        var email = row.getAttribute("data-email") || "";
                        input.value = replaceLastToken(input.value, email);
                        input.focus();
                        hidePanel();
                    });
                });
            })
            .catch(function () { hidePanel(); });
    }

    function attach(input) {
        if (!input || input.dataset.recipientSuggestAttached === "1") return;
        input.dataset.recipientSuggestAttached = "1";
        input.addEventListener("input", function () {
            activeInput = input;
            if (debounceTimer) clearTimeout(debounceTimer);
            debounceTimer = setTimeout(function () { fetchSuggestions(input); }, 200);
        });
        input.addEventListener("blur", function () {
            setTimeout(hidePanel, 150);
        });
        input.addEventListener("keydown", function (event) {
            if (event.key === "Escape") hidePanel();
        });
    }

    function init() {
        ensurePanel();
        ["compose-to", "compose-cc", "compose-bcc"].forEach(function (id) {
            var input = document.getElementById(id);
            if (input) attach(input);
        });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
    document.body.addEventListener("htmx:afterSwap", function () { init(); });
})();
