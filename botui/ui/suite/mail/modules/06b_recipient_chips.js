"use strict";

/* #3483 — recipient chips for To, Cc and Bcc. The input holds only the address
 * being typed; committed addresses become editable, removable chips. Invalid
 * addresses stay visible with a message, and Bcc never reaches the picker. */
(function () {
    var FIELDS = [
        { field: "to", inputId: "compose-to", hostId: "compose-to-chips", label: "mail-to", fallback: "To" },
        { field: "cc", inputId: "compose-cc", hostId: "compose-cc-chips", label: "mail-cc", fallback: "Cc" },
        { field: "bcc", inputId: "compose-bcc", hostId: "compose-bcc-chips", label: "mail-bcc", fallback: "Bcc" }
    ];
    var state = { to: [], cc: [], bcc: [] };
    // #3828 — per-field IME state: a composition in progress is never committed.
    var composing = { to: false, cc: false, bcc: false };

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function config(field) {
        for (var i = 0; i < FIELDS.length; i += 1) if (FIELDS[i].field === field) return FIELDS[i];
        return FIELDS[0];
    }

    function inputFor(field) {
        return document.getElementById(config(field).inputId);
    }

    function status(target, message) {
        var region = document.getElementById("compose-recipient-status") || target;
        if (region) region.textContent = message || "";
    }

    function splitAddress(raw) {
        var token = String(raw == null ? "" : raw).trim().replace(/^[,;]+|[,;]+$/g, "").trim();
        var open = token.indexOf("<");
        var close = token.lastIndexOf(">");
        if (open >= 0 && close > open) {
            return {
                name: token.slice(0, open).trim().replace(/^"|"$/g, ""),
                email: token.slice(open + 1, close).trim()
            };
        }
        return { name: "", email: token };
    }

    function isValid(email) {
        var value = String(email == null ? "" : email).trim();
        if (!value || value.length > 254) return false;
        if (/\s/.test(value)) return false;
        return /^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$/.test(value);
    }

    function splitTokens(text) {
        return String(text == null ? "" : text)
            .split(/[,;\n\r]+/)
            .map(function (part) { return part.trim(); })
            .filter(function (part) { return part.length > 0; });
    }

    function ensureHost(field) {
        var cfg = config(field);
        var host = document.getElementById(cfg.hostId);
        if (host) return host;
        var input = inputFor(field);
        if (!input) return null;
        host = document.createElement("div");
        host.id = cfg.hostId;
        host.className = "recipient-chips";
        host.setAttribute("role", "list");
        host.setAttribute("aria-label", mailT(cfg.label, cfg.fallback));
        if (input.parentNode) input.parentNode.insertBefore(host, input);
        return host;
    }

    /* #3817 — a restored Cc/Bcc chip lives in the collapsed `.cc-bcc` row, so
     * the address stayed in the payload while nothing was visible. A field
     * holding chips always reveals its row; the payload then matches it. */
    function revealRow(field) {
        var node = document.getElementById(config(field).hostId);
        while (node && (" " + String(node.className || "") + " ").indexOf(" cc-bcc ") < 0) node = node.parentNode;
        if (node && node.style && node.style.display === "none") node.style.display = "flex";
    }

    function has(field, email) {
        var key = String(email || "").toLowerCase();
        return state[field].some(function (chip) {
            return String(chip.email || "").toLowerCase() === key;
        });
    }

    function chipNode(field, chip) {
        var node = document.createElement("span");
        node.className = "recipient-chip" + (chip.valid ? "" : " is-invalid");
        node.setAttribute("role", "listitem");
        node.setAttribute("tabindex", "0");
        node.setAttribute("data-field", field);
        node.setAttribute("data-email", chip.email);
        if (!chip.valid) node.setAttribute("aria-invalid", "true");
        var label = document.createElement("span");
        label.className = "recipient-chip-label";
        label.textContent = chip.name ? chip.name + " <" + chip.email + ">" : chip.email;
        label.title = chip.valid ? chip.email : mailT("mail-recipient-invalid", "{address} is not a valid email address.", { address: chip.email });
        var move = document.createElement("button");
        move.type = "button";
        move.className = "recipient-chip-move";
        move.textContent = "\u21c4";
        move.setAttribute("aria-haspopup", "menu");
        move.setAttribute("aria-expanded", "false");
        move.setAttribute("aria-label", mailT("mail-recipient-move", "Move recipient"));
        move.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            if (window.GBRecipientMove && typeof window.GBRecipientMove.open === "function") {
                window.GBRecipientMove.open(field, chip, move);
            }
        });
        var remove = document.createElement("button");
        remove.type = "button";
        remove.className = "recipient-chip-remove";
        remove.textContent = "\u00d7";
        remove.setAttribute("aria-label", mailT("mail-recipient-remove", "Remove {address}", { address: chip.email }));
        remove.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            removeChip(field, chip.email, true);
        });
        node.appendChild(label);
        node.appendChild(move);
        node.appendChild(remove);
        node.addEventListener("keydown", function (event) {
            if (event.key === "Delete" || event.key === "Backspace") {
                event.preventDefault();
                removeChip(field, chip.email, true);
            } else if (event.key === "ArrowLeft") {
                event.preventDefault();
                focusSibling(node, -1);
            } else if (event.key === "ArrowRight") {
                event.preventDefault();
                var next = node.nextElementSibling;
                if (next && next.classList.contains("recipient-chip")) next.focus();
                else if (inputFor(field)) inputFor(field).focus();
            }
        });
        return node;
    }

    function focusSibling(node, direction) {
        var sibling = direction < 0 ? node.previousElementSibling : node.nextElementSibling;
        if (sibling && sibling.classList.contains("recipient-chip")) sibling.focus();
    }

    function render(field) {
        var host = ensureHost(field);
        if (!host) return;
        host.replaceChildren();
        state[field].forEach(function (chip) {
            host.appendChild(chipNode(field, chip));
        });
        if (state[field].length) revealRow(field);
        var input = inputFor(field);
        if (input) {
            if (state[field].some(function (chip) { return !chip.valid; })) {
                input.setAttribute("aria-invalid", "true");
            } else {
                input.removeAttribute("aria-invalid");
            }
            try {
                input.dispatchEvent(new CustomEvent("gb-recipients-changed", { bubbles: true }));
            } catch (error) {
                console.debug("[gb-mail] recipient change event unavailable", error);
            }
        }
        refreshStatus(field);
    }

    function refreshStatus(field) {
        var total = 0;
        Object.keys(state).forEach(function (key) { total += state[key].length; });
        if (field) {
            var invalid = state[field].filter(function (chip) { return !chip.valid; });
            if (invalid.length) {
                var helper = window.GBPeopleAddress;
                var input = inputFor(field);
                var partial = helper && typeof helper.looksLikeLocalPart === "function" &&
                    helper.looksLikeLocalPart(invalid[0].email);
                var hasDomain = helper && typeof helper.domain === "function" && !!helper.domain(input);
                status(null, partial && !hasDomain
                    ? mailT("mail-recipient-domain-unknown",
                        "{address} is not a full email address and no organization domain is configured.",
                        { address: invalid[0].email })
                    : mailT("mail-recipient-invalid", "{address} is not a valid email address.",
                        { address: invalid[0].email }));
                return;
            }
        }
        if (total > 0) {
            status(null, mailT("mail-recipient-count", "{count} recipients selected", { count: total }));
        } else {
            status(null, "");
        }
    }

    function expandToken(raw, input) {
        var helper = window.GBPeopleAddress;
        return helper && typeof helper.expand === "function"
            ? helper.expand(raw, input)
            : String(raw == null ? "" : raw);
    }

    function addChip(field, raw) {
        var parsed = splitAddress(expandToken(raw, inputFor(field)));
        if (!parsed.email) return false;
        var valid = isValid(parsed.email);
        if (!valid) {
            parsed.email = String(parsed.email).trim();
        }
        if (has(field, parsed.email)) {
            status(null, mailT("mail-recipient-duplicate", "{address} is already a recipient.", { address: parsed.email }));
            return false;
        }
        state[field].push({
            email: parsed.email,
            name: valid ? parsed.name : "",
            valid: valid,
            source: "manual"
        });
        render(field);
        return valid;
    }

    function addToken(input, email, name, source) {
        if (!input) return false;
        var field = input.name === "cc" ? "cc" : input.name === "bcc" ? "bcc" : "to";
        var parsed = splitAddress(expandToken(email, input));
        var address = parsed.email || String(email || "");
        if (!address) return false;
        if (has(field, address)) {
            status(null, mailT("mail-recipient-duplicate", "{address} is already a recipient.", { address: address }));
            return false;
        }
        state[field].push({
            email: address,
            name: name || parsed.name || "",
            valid: isValid(address),
            source: source || "manual"
        });
        input.value = "";
        render(field);
        input.focus();
        return true;
    }

    function removeChip(field, email, announce) {
        var key = String(email || "").toLowerCase();
        state[field] = state[field].filter(function (chip) {
            return String(chip.email || "").toLowerCase() !== key;
        });
        render(field);
        if (announce && !state[field].some(function (chip) { return !chip.valid; })) {
            status(null, mailT("mail-recipient-removed", "Removed {address}", { address: email }));
        }
    }

    function commitInput(field) {
        var input = inputFor(field);
        if (!input) return;
        var tokens = splitTokens(input.value);
        if (!tokens.length) return;
        var added = 0;
        tokens.forEach(function (token) {
            if (addChip(field, token)) added += 1;
        });
        input.value = "";
        // An invalid address keeps the warning from refreshStatus; a count
        // message must never hide the address the user has to fix.
        if (added && !state[field].some(function (chip) { return !chip.valid; })) {
            status(null, mailT("mail-recipient-added", "{count} addresses added", { count: added }));
        }
    }

    /* #3819 — the move menu is its own module (06c), loaded after the chips.
     * It renders inside the compose dialog's top layer and calls back here so
     * the chip model and the outgoing payload stay the same list. */
    function moveChip(from, to, chip) {
        if (from === to || !chip) return;
        state[from] = state[from].filter(function (item) { return item.email !== chip.email; });
        if (!has(to, chip.email)) state[to].push(chip);
        render(from);
        render(to);
        if (!state[from].some(function (item) { return !item.valid; }) &&
            !state[to].some(function (item) { return !item.valid; })) {
            status(null, mailT("mail-recipient-moved", "Moved {address} to {field}.", {
                address: chip.email,
                field: mailT(config(to).label, config(to).fallback)
            }));
        }
        var input = inputFor(to);
        if (input) input.focus();
    }

    function bindInput(field) {
        var input = inputFor(field);
        if (!input || input.dataset.recipientChipsBound === "1") return;
        input.dataset.recipientChipsBound = "1";
        input.setAttribute("autocomplete", "off");
        input.setAttribute("aria-describedby", "compose-recipient-status");
        /* #3828 — IME text is not an address until the composition ends. A
         * blur while the candidate window is open used to commit the romaji
         * fragment as an invalid chip and then the final text arrived again,
         * so the draft held a bogus chip plus its own copy. Ignore commits
         * while composing; the exact text stays pending for the draft. */
        input.addEventListener("compositionstart", function () {
            composing[field] = true;
        });
        input.addEventListener("compositionend", function () {
            composing[field] = false;
            if (/[,;\n\r]/.test(input.value)) commitInput(field);
            else render(field);
        });
        input.addEventListener("input", function () {
            if (composing[field]) return;
            if (/[,;\n\r]/.test(input.value)) commitInput(field);
        });
        input.addEventListener("keydown", function (event) {
            // Enter/Tab select an IME candidate; they are not a commit here.
            if (composing[field]) return;
            if (event.key === "Enter" || event.key === "Tab") {
                if (!input.value.trim()) {
                    if (event.key === "Enter") event.preventDefault();
                    return;
                }
                if (event.key === "Tab") return;
                event.preventDefault();
                commitInput(field);
            } else if (event.key === "Backspace" && !input.value) {
                if (state[field].length) {
                    event.preventDefault();
                    var last = state[field][state[field].length - 1];
                    removeChip(field, last.email, true);
                }
            } else if (event.key === "ArrowLeft" && input.selectionStart === 0 && state[field].length) {
                var host = ensureHost(field);
                var chips = host ? host.querySelectorAll(".recipient-chip") : [];
                if (chips.length) {
                    event.preventDefault();
                    chips[chips.length - 1].focus();
                }
            }
        });
        input.addEventListener("paste", function (event) {
            var text = event.clipboardData ? event.clipboardData.getData("text") : "";
            if (!text) return;
            var tokens = splitTokens(text);
            if (!tokens.length) return;
            if (tokens.length === 1 && !/[,;\n\r]/.test(text) && !input.value.trim()) {
                return; // a single address can be typed normally
            }
            event.preventDefault();
            var before = input.value.trim();
            if (before) tokens.unshift(before);
            tokens.forEach(function (token) { addChip(field, token); });
            input.value = "";
            if (!state[field].some(function (chip) { return !chip.valid; })) {
                status(null, mailT("mail-recipient-pasted", "{count} addresses pasted", { count: tokens.length }));
            }
        });
        input.addEventListener("blur", function () {
            if (composing[field]) {
                // Keep the composition text exactly as typed; a commit here
                // would turn an unfinished IME string into a chip.
                composing[field] = false;
                return;
            }
            if (input.value.trim()) commitInput(field);
        });
    }

    function init() {
        FIELDS.forEach(function (cfg) { ensureHost(cfg.field); bindInput(cfg.field); render(cfg.field); });
    }

    function reset() {
        state = { to: [], cc: [], bcc: [] };
        composing = { to: false, cc: false, bcc: false };
        FIELDS.forEach(function (cfg) {
            var input = inputFor(cfg.field);
            if (input) { input.value = ""; input.removeAttribute("aria-invalid"); }
            render(cfg.field);
        });
        status(null, "");
    }

    function setValues(values) {
        reset();
        ["to", "cc", "bcc"].forEach(function (field) {
            splitTokens(values && values[field] || "").forEach(function (token) { addChip(field, token); });
            render(field);
        });
    }

    function valueFor(field) {
        return state[field]
            .filter(function (chip) { return chip.valid; })
            .map(function (chip) { return chip.name ? chip.name + " <" + chip.email + ">" : chip.email; })
            .join(", ");
    }

    function hasInvalid() {
        var invalid = [];
        Object.keys(state).forEach(function (field) {
            state[field].forEach(function (chip) {
                if (!chip.valid) invalid.push({ field: field, email: chip.email });
            });
        });
        return invalid;
    }

    function syncInput(input) {
        if (!input) return;
        var field = input.name === "cc" ? "cc" : input.name === "bcc" ? "bcc" : "to";
        commitInput(field);
    }

    function pendingToken(input) {
        if (!input) return "";
        return String(input.value || "").trim();
    }
    window.GBRecipientChips = {
        init: init,
        reset: reset,
        setValues: setValues,
        addToken: addToken,
        moveChip: moveChip,
        valueFor: valueFor,
        hasInvalid: hasInvalid,
        syncInput: syncInput,
        pendingToken: pendingToken,
        splitAddress: splitAddress,
        isValid: isValid,
        splitTokens: splitTokens
    };
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
    document.addEventListener("htmx:afterSwap", init);
})();
