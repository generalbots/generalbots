"use strict";

/* #3828 — a draft needs its own editable recipient state.
 *
 * `GBRecipientChips.valueFor` deliberately projects only valid committed chips,
 * because that is what Send may deliver. Autosave used the same projection and
 * therefore dropped the address still being typed; committing first then
 * projecting again dropped invalid chips. This module keeps a second, editable
 * projection for drafts: the committed chips exactly as shown (valid and
 * invalid) plus the raw text in each To/Cc/Bcc input.
 *
 * The persisted record stays compatible: `to`/`cc`/`bcc` remain the strict
 * delivery projection, `recipients` carries the editable state. Restore
 * revalidates every token through the chips module, so a partial address is
 * only text waiting to become a chip — never a sendable recipient. Snapshots
 * written before this fix have no `recipients` and are read through the chips
 * module unchanged.
 *
 * 02b_drafts.js owns status, storage and server transport; this file only
 * captures/restores the recipient model. */
(function () {
    var FIELDS = ["to", "cc", "bcc"];

    function field(id) {
        return document.getElementById(id);
    }

    function chipTokens(name) {
        var host = field("compose-" + name + "-chips");
        var nodes = host && host.children ? host.children : [];
        var tokens = [];
        for (var i = 0; i < nodes.length; i += 1) {
            var node = nodes[i];
            if (!node || !node.getAttribute || !node.classList) continue;
            if (!node.classList.contains("recipient-chip")) continue;
            var email = node.getAttribute("data-email");
            if (!email) continue;
            var label = node.querySelector ? node.querySelector(".recipient-chip-label") : null;
            var text = label ? String(label.textContent || "") : "";
            var open = text.indexOf("<");
            var close = text.lastIndexOf(">");
            tokens.push({
                name: open > 0 && close > open ? text.slice(0, open).trim() : "",
                email: String(email),
                valid: !node.classList.contains("is-invalid")
            });
        }
        return tokens;
    }

    function apiTokens(name) {
        var chips = window.GBRecipientChips;
        if (!chips || typeof chips.valueFor !== "function") return [];
        var text = String(chips.valueFor(name) || "").trim();
        if (!text) return [];
        var parts = typeof chips.splitTokens === "function" ? chips.splitTokens(text) : text.split(/[,;]+/);
        return parts.map(function (part) {
            var parsed = typeof chips.splitAddress === "function"
                ? chips.splitAddress(part)
                : { name: "", email: String(part || "").trim() };
            if (!parsed.email) return null;
            return {
                name: parsed.name || "",
                email: parsed.email,
                valid: typeof chips.isValid === "function" ? !!chips.isValid(parsed.email) : true
            };
        }).filter(Boolean);
    }

    function capture() {
        var state = {};
        FIELDS.forEach(function (name) {
            var input = field("compose-" + name);
            var tokens = chipTokens(name);
            // Test doubles and an unrendered chip host expose the committed
            // list through the chips API; the browser DOM path above is exact.
            if (!tokens.length) tokens = apiTokens(name);
            state[name] = {
                tokens: tokens,
                pending: input ? String(input.value || "") : ""
            };
        });
        return state;
    }

    function addressText(token) {
        if (typeof token === "string") return token;
        if (!token || !token.email) return "";
        return token.name ? token.name + " <" + token.email + ">" : String(token.email);
    }

    function project(state) {
        var heading = {};
        FIELDS.forEach(function (name) {
            var tokens = state && state[name] && Array.isArray(state[name].tokens) ? state[name].tokens : [];
            heading[name] = tokens
                .filter(function (token) { return token && token.valid !== false && token.email; })
                .map(addressText)
                .join(", ");
        });
        return heading;
    }

    function revealRow(name) {
        var node = field("compose-" + name + "-chips");
        while (node && (" " + String(node.className || "") + " ").indexOf(" cc-bcc ") < 0) node = node.parentNode;
        if (node && node.style && node.style.display === "none") node.style.display = "flex";
    }

    function hasPending(data) {
        var state = data && data.recipients;
        if (!state) return false;
        return FIELDS.some(function (name) {
            var entry = state[name] || {};
            return String(entry.pending || "").trim().length > 0;
        });
    }

    function canRestore(data) {
        if (!data) return false;
        var state = data.recipients;
        if (!state) return !!(data.to || data.cc || data.bcc);
        return FIELDS.some(function (name) {
            var entry = state[name] || {};
            return String(entry.pending || "").trim().length > 0 ||
                (Array.isArray(entry.tokens) && entry.tokens.length > 0);
        });
    }

    function restore(data) {
        if (!data) return;
        var chips = window.GBRecipientChips;
        var state = data.recipients;
        if (!state) {
            if (chips && typeof chips.setValues === "function") {
                chips.setValues({ to: data.to, cc: data.cc, bcc: data.bcc });
            }
            return;
        }
        var values = {};
        FIELDS.forEach(function (name) {
            var entry = state[name] || {};
            values[name] = (Array.isArray(entry.tokens) ? entry.tokens : [])
                .map(addressText)
                .filter(Boolean)
                .join(", ");
        });
        // Revalidation happens here: the chips module decides validity again.
        if (chips && typeof chips.setValues === "function") chips.setValues(values);
        FIELDS.forEach(function (name) {
            var entry = state[name] || {};
            var input = field("compose-" + name);
            if (!input || typeof entry.pending !== "string") return;
            input.value = entry.pending;
            if (entry.pending.trim()) revealRow(name);
        });
    }

    window.GBMailDraftRecipients = {
        capture: capture,
        project: project,
        restore: restore,
        canRestore: canRestore,
        hasPending: hasPending
    };
})();
