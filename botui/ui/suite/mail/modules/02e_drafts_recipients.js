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

    /* #3828 — a phone can blur, rotate or switch apps while an address is
     * still being typed. The persisted record must never hold the same token
     * twice: once as a committed chip (blur/late commit) and once as the text
     * still in the input. When both describe the same address the chip wins;
     * the pending copy would only render a second, editable duplicate. */
    function parsedEmail(raw) {
        var chips = window.GBRecipientChips;
        var text = String(raw == null ? "" : raw);
        if (!text.trim()) return "";
        var parsed = chips && typeof chips.splitAddress === "function"
            ? chips.splitAddress(text)
            : { email: text };
        return String(parsed && parsed.email || "").trim().toLowerCase();
    }

    function dedupeEntry(entry) {
        var pending = parsedEmail(entry.pending);
        if (!pending) return entry;
        var duplicated = (Array.isArray(entry.tokens) ? entry.tokens : []).some(function (token) {
            return String(token && token.email || "").trim().toLowerCase() === pending;
        });
        if (duplicated) entry.pending = "";
        return entry;
    }

    function dedupe(state) {
        FIELDS.forEach(function (name) {
            state[name] = dedupeEntry(state[name] || {});
        });
        return state;
    }

    function capture() {
        var state = {};
        FIELDS.forEach(function (name) {
            var input = field("compose-" + name);
            var tokens = chipTokens(name);
            var committed = tokens.length > 0;
            // Test doubles and an unrendered chip host expose the committed
            // list through the chips API; the browser DOM path above is exact.
            if (!committed) tokens = apiTokens(name);
            var entry = {
                tokens: tokens,
                pending: input ? String(input.value || "") : ""
            };
            // A DOM chip can duplicate the pending text. The API fallback *is*
            // that text, so deduping it would erase the only copy.
            state[name] = committed ? dedupeEntry(entry) : entry;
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

    /* Any committed chip counts as work, valid or not: an invalid address that
     * has to be corrected is still something a restored draft must keep. */
    function hasTokens(state) {
        state = state || {};
        return FIELDS.some(function (name) {
            var entry = state[name] || {};
            return Array.isArray(entry.tokens) && entry.tokens.some(function (token) {
                return !!(token && token.email);
            });
        });
    }

    function hasWork(state) {
        return hasPending({ recipients: state }) || hasTokens(state);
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
        // Never mutate the snapshot the caller still holds (an undecided offer
        // keeps its own copy), and drop a duplicate pending/chip pair.
        var clean = {};
        FIELDS.forEach(function (name) {
            var entry = state[name] || {};
            clean[name] = {
                tokens: Array.isArray(entry.tokens) ? entry.tokens.slice() : [],
                pending: typeof entry.pending === "string" ? entry.pending : ""
            };
        });
        state = dedupe(clean);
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
            if (entry.pending) {
                input.value = entry.pending;
                revealRow(name);
                return;
            }
            // No pending text: chips carry the addresses. Clear the input only
            // when they are really rendered — a tiny-DOM double keeps the
            // committed value in the input itself.
            if (Array.isArray(entry.tokens) && entry.tokens.length &&
                chipTokens(name).length === 0) return;
            input.value = "";
        });
    }

    window.GBMailDraftRecipients = {
        capture: capture,
        project: project,
        restore: restore,
        canRestore: canRestore,
        hasPending: hasPending,
        hasTokens: hasTokens,
        hasWork: hasWork
    };
})();
