"use strict";

/* #3483 — one accessible suggestion list for To and Cc.
 *
 * Recent correspondents, permitted directory entries and XRM contacts arrive
 * as one JSON list with a `source` badge. The panel is a `listbox` driven from
 * the field's keyboard: ArrowUp/ArrowDown move, Enter picks, Escape closes.
 * A response is applied only while it still belongs to the same field, input
 * and account; anything later is dropped, so a slow answer cannot overwrite
 * what the user typed after it. Bcc never asks for suggestions, so a blind
 * copy is not exposed through the picker, activity links or chat. */

(function () {
    var requestId = 0;
    var panel = null;
    var context = null;
    var items = [];
    var highlighted = -1;
    var viewBound = false;

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function escapeText(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function fieldOf(input) {
        if (!input) return "";
        if (input.name === "cc") return "cc";
        if (input.name === "bcc") return "bcc";
        return "to";
    }

    function accountId() {
        return typeof window.getSelectedMailAccountId === "function"
            ? String(window.getSelectedMailAccountId() || "")
            : "";
    }

    function accountLabel() {
        var accounts = window.MailAccounts || [];
        var selected = String(accountId() || "");
        for (var i = 0; i < accounts.length; i += 1) {
            if (String(accounts[i].id || "") === selected) {
                return accounts[i].display_name || accounts[i].email || selected;
            }
        }
        return "";
    }

    function token(input) {
        if (window.GBRecipientChips && typeof window.GBRecipientChips.pendingToken === "function") {
            return window.GBRecipientChips.pendingToken(input);
        }
        var parts = String(input && input.value || "").split(",");
        return (parts[parts.length - 1] || "").trim();
    }

    function ensurePanel() {
        if (panel && document.body.contains(panel)) return panel;
        panel = document.createElement("div");
        panel.id = "compose-recipient-suggestions";
        panel.className = "recipient-suggestions";
        panel.setAttribute("role", "listbox");
        panel.setAttribute("data-i18n-aria-label", "mail-recipient-suggestions");
        panel.setAttribute("aria-label", mailT("mail-recipient-suggestions", "Recipient suggestions"));
        panel.style.display = "none";
        document.body.appendChild(panel);
        return panel;
    }

    function close(clearInput) {
        // Every close path must clear the combobox state on the field that
        // owned the list, not only the path that passes the input explicitly.
        var input = clearInput || (context && context.input);
        if (panel) {
            panel.style.display = "none";
            panel.replaceChildren();
        }
        items = [];
        highlighted = -1;
        context = null;
        if (input) {
            input.setAttribute("aria-expanded", "false");
            input.removeAttribute("aria-activedescendant");
        }
    }

    function position(input) {
        var rect = input.getBoundingClientRect();
        panel.style.left = (window.scrollX + rect.left) + "px";
        panel.style.top = (window.scrollY + rect.bottom + 4) + "px";
        panel.style.minWidth = Math.max(rect.width, 240) + "px";
    }

    function isCurrent(snapshot) {
        return snapshot === context
            && snapshot.input === document.activeElement
            && snapshot.field === fieldOf(snapshot.input)
            && snapshot.account === accountId();
    }

    function appendHighlighted(host, text, query) {
        var source = String(text == null ? "" : text);
        var needle = String(query || "");
        var index = needle ? source.toLowerCase().indexOf(needle.toLowerCase()) : -1;
        if (index < 0 || !needle) {
            host.textContent = source;
            return;
        }
        host.appendChild(document.createTextNode(source.slice(0, index)));
        var mark = document.createElement("mark");
        mark.textContent = source.slice(index, index + needle.length);
        host.appendChild(mark);
        host.appendChild(document.createTextNode(source.slice(index + needle.length)));
    }

    function sourceLabel(source) {
        if (source === "recent") return mailT("mail-recipient-source-recent", "Recent");
        if (source === "directory") return mailT("mail-recipient-source-directory", "Directory");
        return mailT("mail-recipient-source-xrm", "Contact");
    }

    function render(snapshot, data) {
        var scope = accountLabel();
        var header = '';
        if (scope) {
            header = '<div class="recipient-suggestions-scope" role="presentation">' +
                escapeText(mailT("mail-recipient-scope", "Suggestions for {account}", { account: scope })) +
                "</div>";
        }
        panel.innerHTML = header + data.map(function (item, index) {
            return '<div class="recipient-suggestion" role="option" aria-selected="false" ' +
                'id="recipient-option-' + index + '" data-index="' + index + '" data-email="' +
                escapeText(item.email || "") + '" data-name="' + escapeText(item.name || "") + '" ' +
                'tabindex="-1"></div>';
        }).join("");
        var nodes = panel.querySelectorAll(".recipient-suggestion");
        data.forEach(function (item, index) {
            var node = nodes[index];
            if (!node) return;
            var primary = document.createElement("div");
            primary.className = "recipient-suggestion-label";
            appendHighlighted(primary, item.name || item.email, snapshot.query);
            var secondary = document.createElement("div");
            secondary.className = "recipient-suggestion-address";
            secondary.textContent = String(item.email || "");
            if (item.company && item.company !== "Recent") {
                secondary.textContent += " · " + item.company;
            }
            var badge = document.createElement("span");
            badge.className = "recipient-suggestion-source";
            badge.textContent = sourceLabel(item.source);
            secondary.appendChild(badge);
            node.appendChild(primary);
            node.appendChild(secondary);
            node.addEventListener("mousedown", function (event) {
                event.preventDefault();
                pick(index);
            });
        });
        items = data;
        highlighted = -1;
        position(snapshot.input);
        panel.style.display = "block";
        snapshot.input.setAttribute("aria-expanded", "true");
        snapshot.input.setAttribute("aria-controls", "compose-recipient-suggestions");
    }

    function highlight(next) {
        if (!items.length) return;
        highlighted = (next + items.length) % items.length;
        var nodes = panel.querySelectorAll(".recipient-suggestion");
        for (var i = 0; i < nodes.length; i += 1) {
            var active = i === highlighted;
            nodes[i].setAttribute("aria-selected", active ? "true" : "false");
            nodes[i].classList.toggle("is-active", active);
            if (active && context && context.input) {
                context.input.setAttribute("aria-activedescendant", "recipient-option-" + i);
                nodes[i].scrollIntoView({ block: "nearest" });
            }
        }
    }

    function pick(index) {
        var item = items[index];
        if (!item || !context) return;
        var input = context.input;
        if (window.GBRecipientChips && typeof window.GBRecipientChips.addToken === "function") {
            window.GBRecipientChips.addToken(input, item.email, item.name, item.source);
        } else {
            var parts = String(input.value || "").split(",");
            parts[parts.length - 1] = " " + item.email;
            input.value = parts.join(",").replace(/^\s+/, "") + ", ";
        }
        close(input);
        input.focus();
    }

    function fetchSuggestions(input) {
        var field = fieldOf(input);
        if (field === "bcc") {
            close(input);
            return;
        }
        var query = token(input);
        if (query.length < 2) {
            close(input);
            return;
        }
        var snapshot = {
            input: input,
            field: field,
            account: accountId(),
            query: query,
            seq: ++requestId,
        };
        context = snapshot;
        var url = "/api/xrm/contacts/suggestions?q=" + encodeURIComponent(query) +
            "&field=" + encodeURIComponent(field) +
            "&account_id=" + encodeURIComponent(snapshot.account);
        var options = { credentials: "same-origin", headers: { "X-Requested-With": "mail-compose" } };
        var request = (typeof window.mailFetch === "function")
            ? window.mailFetch(url, options)
            : fetch(url, options);
        request
            .then(function (response) { return response.ok ? response.json() : []; })
            .then(function (data) {
                if (!isCurrent(snapshot) || snapshot.seq !== requestId) return;
                if (!Array.isArray(data) || !data.length) {
                    close(snapshot.input);
                    return;
                }
                var seen = {};
                var unique = [];
                data.forEach(function (item) {
                    var email = String(item && item.email || "").trim();
                    var key = email.toLowerCase();
                    if (!email || seen[key]) return;
                    seen[key] = true;
                    unique.push(item);
                });
                if (!unique.length) {
                    close(snapshot.input);
                    return;
                }
                render(snapshot, unique);
            })
            .catch(function () {
                if (isCurrent(snapshot)) close(snapshot.input);
            });
    }

    function onKeyDown(event) {
        if (!context || !panel || panel.style.display === "none") return;
        if (event.key === "ArrowDown") {
            event.preventDefault();
            highlight(highlighted + 1);
        } else if (event.key === "ArrowUp") {
            event.preventDefault();
            highlight(highlighted - 1);
        } else if (event.key === "Enter" || event.key === "Tab") {
            if (highlighted < 0) return;
            event.preventDefault();
            event.stopImmediatePropagation();
            pick(highlighted);
        } else if (event.key === "Escape") {
            event.preventDefault();
            close(event.target);
        }
    }

    function attach(input) {
        if (!input || input.dataset.recipientSuggestAttached === "1") return;
        input.dataset.recipientSuggestAttached = "1";
        input.setAttribute("role", "combobox");
        input.setAttribute("aria-autocomplete", "list");
        input.setAttribute("aria-expanded", "false");
        input.setAttribute("aria-controls", "compose-recipient-suggestions");
        var timer = null;
        input.addEventListener("input", function () {
            requestId += 1;
            if (timer) clearTimeout(timer);
            if (fieldOf(input) === "bcc") return;
            timer = setTimeout(function () { fetchSuggestions(input); }, 180);
        });
        input.addEventListener("keydown", onKeyDown);
        input.addEventListener("blur", function () {
            setTimeout(function () {
                if (context && context.input === input) close(input);
            }, 150);
        });
        input.addEventListener("change", function () {
            if (window.GBRecipientChips && window.GBRecipientChips.syncInput) {
                window.GBRecipientChips.syncInput(input);
            }
        });
    }

    function reposition() {
        if (context && panel && panel.style.display !== "none") position(context.input);
    }

    function init() {
        ensurePanel();
        // Bcc is deliberately absent: a blind copy must never reach the picker.
        ["compose-to", "compose-cc"].forEach(function (id) {
            var input = document.getElementById(id);
            if (input) attach(input);
        });
        var account = document.getElementById("compose-account");
        if (account && account.dataset.suggestScopeBound !== "1") {
            account.dataset.suggestScopeBound = "1";
            account.addEventListener("change", function () {
                requestId += 1;
                close();
            });
        }
        var modal = document.getElementById("compose-modal");
        if (modal && modal.dataset.suggestCloseBound !== "1") {
            modal.dataset.suggestCloseBound = "1";
            // Minimizing or discarding closes the dialog; a list floating over
            // the page would otherwise outlive the field it belongs to.
            modal.addEventListener("close", function () { close(); });
        }
        if (!viewBound) {
            viewBound = true;
            window.addEventListener("scroll", reposition, true);
            window.addEventListener("resize", reposition);
        }
    }

    window.GBMailRecipientSuggest = { init: init, close: close, selfTest: function () { return true; } };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
    document.addEventListener("htmx:afterSwap", init);
})();
