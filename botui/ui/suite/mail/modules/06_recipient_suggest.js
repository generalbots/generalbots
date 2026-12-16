"use strict";

/* #3483 — one accessible suggestion list for To and Cc (recent, directory,
 * XRM) with Arrow/Enter/Escape keyboard control; a stale response is dropped
 * by its snapshot and Bcc never asks, so a blind copy stays private.
 * #3818 — the panel lives in the composer <dialog> (top layer), with 44px
 * rows and a swallowed dismissing tap; on <body> it sat under the modal. */

(function () {
    var requestId = 0;
    var panel = null;
    var context = null;
    var items = [];
    var highlighted = -1;
    var viewBound = false;
    var dismissBound = false;
    var closeTimer = null;
    var clickGuard = null, clickGuardTimer = null;
    var lastPointerPick = 0, TAP_GUARD_MS = 700;

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function escapeText(value) {
        return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function fieldOf(input) {
        var name = input && input.name;
        if (name === "cc" || name === "bcc") return name;
        return input ? "to" : "";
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
        var chips = window.GBRecipientChips;
        if (chips && typeof chips.pendingToken === "function") return chips.pendingToken(input);
        var parts = String(input && input.value || "").split(",");
        return (parts[parts.length - 1] || "").trim();
    }

    function ownerDialog(input) {
        for (var node = input; node && node.nodeType === 1; node = node.parentNode) {
            if (String(node.tagName || "").toLowerCase() === "dialog") return node;
        }
        return document.getElementById("compose-modal") || null;
    }

    function ensurePanel(input) {
        // #3818 — the list belongs to the field's dialog; on <body> it can never
        // paint above a modal dialog in the top layer.
        var host = ownerDialog(input) || document.body;
        if (!panel) {
            panel = document.createElement("div");
            panel.id = "compose-recipient-suggestions";
            panel.className = "recipient-suggestions";
            panel.setAttribute("role", "listbox");
            panel.setAttribute("data-i18n-aria-label", "mail-recipient-suggestions");
            panel.setAttribute("aria-label", mailT("mail-recipient-suggestions", "Recipient suggestions"));
            panel.style.display = "none";
        }
        if (panel.parentNode !== host) host.appendChild(panel);
        panel.style.position = "fixed";
        panel.style.boxSizing = "border-box";
        panel.style.zIndex = "2147483000"; panel.style.isolation = "isolate";
        panel.style.pointerEvents = "auto"; panel.style.touchAction = "manipulation";
        panel.style.overscrollBehavior = "contain"; panel.style.webkitOverflowScrolling = "touch";
        return panel;
    }

    function close(clearInput) {
        // Every close path clears the combobox state on the field that owned it.
        var input = clearInput || (context && context.input);
        if (closeTimer) { clearTimeout(closeTimer); closeTimer = null; }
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

    function deferClose(input) {
        // Keep the row under the finger through pointerup/click.
        if (closeTimer) clearTimeout(closeTimer);
        closeTimer = setTimeout(function () {
            closeTimer = null;
            if (!context || context.input === input) close(input);
        }, 0);
    }

    function releaseClickGuard() {
        if (clickGuardTimer) { clearTimeout(clickGuardTimer); clickGuardTimer = null; }
        if (clickGuard) { document.removeEventListener("click", clickGuard, true); clickGuard = null; }
    }

    function guardClick(event) {
        event.preventDefault();
        if (event.stopImmediatePropagation) event.stopImmediatePropagation();
        event.stopPropagation();
        releaseClickGuard();
    }

    function swallowNextClick() {
        releaseClickGuard();
        clickGuard = guardClick;
        document.addEventListener("click", clickGuard, true);
        clickGuardTimer = setTimeout(releaseClickGuard, TAP_GUARD_MS);
    }

    function position(input) {
        var rect = input.getBoundingClientRect();
        var vw = window.innerWidth || (document.documentElement && document.documentElement.clientWidth) || 320;
        var vh = window.innerHeight || (document.documentElement && document.documentElement.clientHeight) || 640;
        var vv = window.visualViewport;
        // An on-screen keyboard shrinks only the visual viewport on iOS; a row
        // below that line cannot be tapped (#3818).
        if (vv && vv.height > 0) vh = Math.min(vh, (vv.offsetTop || 0) + vv.height);
        // Clamp to the composer frame, not only the viewport: at 320px the
        // inset dialog edge would otherwise be overhung.
        var dialog = ownerDialog(input);
        var frame = dialog && dialog.getBoundingClientRect ? dialog.getBoundingClientRect() : null;
        var leftEdge = Math.max(8, frame && frame.left ? frame.left + 8 : 8);
        var rightEdge = Math.min(vw - 8, frame && frame.right ? frame.right - 8 : vw - 8);
        var width = Math.min(Math.max(rect.width || 0, 240), Math.max(200, rightEdge - leftEdge));
        var top = rect.bottom + 4;
        var bottomEdge = frame && frame.bottom ? Math.min(vh - 8, frame.bottom - 8) : vh - 8;
        var spaceBelow = bottomEdge - top;
        var maxHeight = Math.min(280, Math.max(88, spaceBelow));
        if (spaceBelow < 88 && rect.top > vh / 2) {
            maxHeight = Math.min(280, Math.max(88, rect.top - 12));
            top = Math.max(8, rect.top - maxHeight - 4);
        }
        panel.style.left = Math.min(Math.max(leftEdge, rect.left), Math.max(leftEdge, rightEdge - width)) + "px";
        panel.style.top = top + "px";
        panel.style.minWidth = width + "px";
        panel.style.maxWidth = Math.max(200, rightEdge - leftEdge) + "px";
        panel.style.maxHeight = maxHeight + "px";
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
        // A swap can replace the form under a live panel; re-home it first.
        ensurePanel(snapshot.input);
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
            var primary = document.createElement("div"); primary.className = "recipient-suggestion-label";
            appendHighlighted(primary, item.name || item.email, snapshot.query);
            var secondary = document.createElement("div"); secondary.className = "recipient-suggestion-address";
            secondary.textContent = String(item.email || "");
            if (item.company && item.company !== "Recent") secondary.textContent += " · " + item.company;
            var badge = document.createElement("span");
            badge.className = "recipient-suggestion-source";
            badge.textContent = sourceLabel(item.source);
            secondary.appendChild(badge);
            node.appendChild(primary);
            node.appendChild(secondary);
            // #3818 — 44px row + pointer behaviour come from 09_recipients.css;
            // pointer events with a mousedown fallback, guarded against a double pick.
            ["pointerdown", "mousedown"].forEach(function (type) {
                node.addEventListener(type, function (event) { pressRow(event, index); });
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

    function pick(index, keepForTap) {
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
        if (keepForTap) deferClose(input);
        else close(input);
        input.focus();
    }

    function pressRow(event, index) {
        if (!context || !items[index]) return;
        if (event.type === "mousedown" && (Date.now() - lastPointerPick) < TAP_GUARD_MS) return;
        if (event.type === "pointerdown") lastPointerPick = Date.now();
        event.preventDefault();
        event.stopPropagation();
        // Swallow the compatibility click that follows this press.
        swallowNextClick();
        pick(index, true);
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
            if (highlighted < 0) highlighted = event.key === "Enter" && window.GBPeopleAddress ? window.GBPeopleAddress.strongMatch(token(context.input), items) : -1;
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

    function onOutsidePress(event) {
        if (!context || !panel || panel.style.display === "none") return;
        var target = event.target;
        if (panel.contains(target)) return;
        if (target === context.input) return;
        close(context.input);
    }

    function onEscape(event) {
        if (event.key !== "Escape") return;
        if (!context || !panel || panel.style.display === "none") return;
        event.preventDefault();
        event.stopPropagation();
        close(context.input);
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
            // Minimizing/discarding closes the dialog; the list must not outlive it.
            modal.addEventListener("close", function () { close(); });
        }
        if (!dismissBound) {
            dismissBound = true;
            // An outside tap dismisses; Escape closes even after focus moved.
            // A new press also releases the post-pick guard so the next tap
            // (Send) is never swallowed.
            document.addEventListener("pointerdown", releaseClickGuard, true);
            document.addEventListener("pointerdown", onOutsidePress, true);
            document.addEventListener("mousedown", onOutsidePress, true);
            document.addEventListener("keydown", onEscape, true);
        }
        if (!viewBound) {
            viewBound = true;
            window.addEventListener("scroll", reposition, true);
            window.addEventListener("resize", reposition);
            var visual = window.visualViewport;
            if (visual && visual.addEventListener) {
                // The keyboard resizes the visual viewport only (#3818).
                visual.addEventListener("resize", reposition);
                visual.addEventListener("scroll", reposition);
            }
        }
    }

    window.GBMailRecipientSuggest = { init: init, close: close, selfTest: function () { return true; } };
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else init();
    document.addEventListener("htmx:afterSwap", init);
})();
