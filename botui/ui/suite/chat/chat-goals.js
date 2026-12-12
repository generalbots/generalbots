"use strict";

/*
 * #3218 — "Link to goal" on a chat message.
 *
 * A chat message is an activity of kind `message`; only a message the server
 * has persisted has an addressable id, so the action is added to bubbles whose
 * `data-message-id` is a UUID. The picker itself is `window.GBGoalPicker`
 * (shared with XRM, tickets, tasks, calendar and mail) and writes the same
 * `entity_links` row, so the chip survives a reload and the Related panel sees
 * it too.
 *
 * #3228 — Conversational AutoTask authoring. When the assistant drafts an
 * AutoTask it appends `GB-AUTOTASK-DRAFT:<base64url json>` to its answer. This
 * module decodes the marker, keeps it out of the visible text and renders the
 * consent card: the BASIC program it would write (read-only, escaped), the
 * objective/key result it binds to, Approve / Edit / Discard. Nothing is
 * written before Approve; the card only posts to existing routes:
 *   POST /api/goals/automation/approve — commit the program and bind the run
 *   POST /api/goals/automation/draft   — Edit is a new consent, not a write
 * The Runs-tab link is a deep link (`/goals?…&tab=runs`), never a second
 * wizard. The marker payload is documented in /tmp/opencode/code3228b.md.
 */
(function () {
    if (window.GBChatGoals) return;
    var UUID_RE = /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;
    var DRAFT_MARKER = "GB-AUTOTASK-DRAFT:";
    var DRAFT_RE = /GB-AUTOTASK-DRAFT:[A-Za-z0-9+/=_-]+/g;
    var HEADER_START = "' AUTOTASK PROGRAM (generated)";
    var TERMINAL = {
        approved: true, discarded: true, expired: true, bound: true,
        refused: true, forbidden: true, repo: true, failed: true, saved: true
    };
    var STATES = {
        approved: ["chat-autotask-draft-approved", "Program approved and bound. The first checkpoint is scheduled."],
        saved: ["chat-autotask-draft-saved", "Program approved and saved."],
        discarded: ["chat-autotask-draft-discarded", "Draft discarded. Nothing was saved."],
        expired: ["chat-autotask-draft-expired", "This draft expired. Request a new draft before approving."],
        bound: ["chat-autotask-draft-bound", "This key result already has a running AutoTask."],
        refused: ["chat-autotask-draft-refused", "The program was refused: it does not parse."],
        forbidden: ["chat-autotask-draft-forbidden", "You are not allowed to bind a program to this key result."],
        repo: ["chat-autotask-draft-repo-required", "This bot has no repository, so the program cannot be committed."],
        failed: ["chat-autotask-draft-failed", "The approval could not be sent. Try again."],
        revised: ["chat-autotask-draft-edit-hint", "New draft. Approve again to bind it."]
    };
    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }
    function label() {
        return t("chat-link-goal", "Link to goal");
    }
    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }
    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined && text !== null) node.textContent = String(text);
        return node;
    }
    function append(parent) {
        for (var i = 1; i < arguments.length; i += 1) {
            if (arguments[i]) parent.appendChild(arguments[i]);
        }
        return parent;
    }
    function enhance(bubble) {
        if (!bubble || !bubble.dataset) return;
        var id = bubble.dataset.messageId || "";
        if (!UUID_RE.test(id)) return;
        var bar = bubble.querySelector(".message-actions");
        if (!bar || bar.querySelector(".message-action-goal")) return;
        var button = document.createElement("button");
        button.type = "button";
        button.className = "message-action-btn message-action-goal";
        button.setAttribute("data-i18n", "chat-link-goal");
        button.textContent = label();
        button.title = label();
        button.setAttribute("aria-label", label());
        button.setAttribute("data-gb-goal-message", id);
        button.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            if (!window.GBGoalPicker) return;
            var mounted = bubble.querySelector("[data-gb-goal-picker]");
            if (mounted) {
                window.GBGoalPicker.unmount(bubble);
                return;
            }
            window.GBGoalPicker.mount(bubble, "message:" + id);
        });
        bar.appendChild(button);
    }
    function scan(root) {
        var scope = root || document;
        if (!scope.querySelectorAll) return;
        Array.prototype.forEach.call(scope.querySelectorAll(".message[data-message-id]"), enhance);
    }

    // ── #3228 — draft marker + consent card ────────────────────────────────
    function authHeaders(extra) {
        var headers = extra || {};
        // The Goals API needs the tenant JWT. The shell's suite token
        // (`gb_…`) is rejected with "missing tenant claims", so prefer the
        // readable management cookie and only then fall back to the helpers.
        try {
            var match = String(document.cookie || "").match(/(?:^|;\s*)management_token=([^;]+)/);
            if (match && match[1]) {
                headers.Authorization = "Bearer " + decodeURIComponent(match[1]);
                return headers;
            }
        } catch (error) {   }
        try {
            var token = (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
                (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
                sessionStorage.getItem("gb-access-token") || "";
            if (token) headers.Authorization = "Bearer " + token;
        } catch (error) {   }
        return headers;
    }
    function decodeBase64Utf8(raw) {
        var std = String(raw).replace(/-/g, "+").replace(/_/g, "/");
        while (std.length % 4 !== 0) std += "=";
        var bin = atob(std);
        return decodeURIComponent(Array.prototype.map.call(bin, function (c) {
            return "%" + ("00" + c.charCodeAt(0).toString(16)).slice(-2);
        }).join(""));
    }
    function decodeDraft(content) {
        if (typeof content !== "string") return null;
        var idx = content.indexOf(DRAFT_MARKER);
        if (idx === -1) return null;
        try {
            var b64 = (content.slice(idx + DRAFT_MARKER.length).match(/^[A-Za-z0-9+/=_-]+/) || [""])[0];
            var draft = JSON.parse(decodeBase64Utf8(b64));
            if (!draft || typeof draft !== "object") return null;
            if (!draft.objective_id || typeof draft.code !== "string" || typeof draft.hash !== "string") {
                return null;
            }
            return draft;
        } catch (error) {
            return null;
        }
    }
    function stripDraft(content) {
        if (typeof content !== "string") return content;
        return content.replace(DRAFT_RE, "").replace(/[ \t]+$/gm, "").replace(/\n{3,}/g, "\n\n").trim();
    }

    /* The server re-renders the generated header from the current titles, so
       an edited program must travel without it (mirrors `header::strip`). */
    function stripGeneratedHeader(code) {
        var lines = String(code == null ? "" : code).split("\n");
        if (lines.length === 0 || lines[0].indexOf(HEADER_START) !== 0) return String(code || "");
        var kept = [];
        var inside = true;
        for (var i = 1; i < lines.length; i += 1) {
            if (inside) {
                if (/^' (objective|key-result): /.test(lines[i]) || lines[i].trim() === "'") continue;
                inside = false;
            }
            kept.push(lines[i]);
        }
        return kept.join("\n");
    }
    function goalText(draft) {
        var parts = [];
        if (draft.objective) parts.push(String(draft.objective));
        if (draft.key_result) parts.push(String(draft.key_result));
        return parts.join(" \u203a ");
    }
    function runsHref(draft) {
        var parts = [];
        if (draft.objective_id) parts.push("okr_id=" + encodeURIComponent(String(draft.objective_id)));
        if (draft.key_result_id) parts.push("kr_id=" + encodeURIComponent(String(draft.key_result_id)));
        parts.push("tab=runs");
        return "/goals?" + parts.join("&");
    }
    function makeButton(key, fallback, className) {
        var button = el("button", className, t(key, fallback));
        button.type = "button";
        button.setAttribute("data-i18n", key);
        return button;
    }
    function buildDraftCard(draft) {
        var card = el("div", "gb-consent-card gb-autotask-draft");
        card.setAttribute("data-state", "draft");
        card.setAttribute("data-draft-hash", String(draft.hash || ""));
        card.setAttribute("aria-label", t("chat-autotask-draft-title", "AutoTask draft"));

        var glyph = el("span", "gb-consent-glyph", "\u26A1");
        glyph.setAttribute("aria-hidden", "true");
        var title = el("div", "gb-consent-title", t("chat-autotask-draft-title", "AutoTask draft"));
        title.setAttribute("data-i18n", "chat-autotask-draft-title");
        /* The label is static and translatable; the objective/key-result titles
           are server data. They live in separate nodes because the i18n pass
           overwrites the text of any node carrying `data-i18n`, which used to
           replace the binding with the bare "Binds to" label. */
        var goal = el("div", "gb-consent-app");
        var goalLabel = el("span", "gb-consent-app-label",
            t("chat-autotask-draft-goal", "Binds to"));
        goalLabel.setAttribute("data-i18n", "chat-autotask-draft-goal");
        append(goal, goalLabel);
        var boundTo = goalText(draft);
        if (boundTo) {
            append(goal, el("span", "gb-consent-app-sep", ": "),
                el("span", "gb-consent-app-value", boundTo));
        }
        var head = append(el("div", "gb-consent-head"), glyph,
            append(el("div", "gb-consent-headings"), title, goal));

        var detail = el("p", "gb-consent-detail", draft.description || "");
        var path = el("div", "gb-autotask-program-path", String(draft.relative_path || ""));
        path.setAttribute("data-i18n", "chat-autotask-draft-program");
        var codeEl = el("code", "gb-autotask-code");
        // Program text is assigned as text, never parsed as HTML.
        codeEl.textContent = String(draft.code || "");
        var program = append(el("pre", "gb-autotask-program"), codeEl);

        var actions = el("div", "gb-consent-actions");
        actions.setAttribute("role", "group");
        actions.setAttribute("data-i18n-aria-label", "chat-autotask-draft-actions");
        var approveBtn = makeButton("chat-autotask-draft-approve", "Approve", "gb-consent-btn primary");
        var editBtn = makeButton("chat-autotask-draft-edit", "Edit", "gb-consent-btn");
        var discardBtn = makeButton("chat-autotask-draft-discard", "Discard", "gb-consent-btn danger");
        append(actions, approveBtn, editBtn, discardBtn);

        var stateEl = el("div", "gb-autotask-state");
        stateEl.setAttribute("role", "status");
        stateEl.setAttribute("aria-live", "polite");
        stateEl.setAttribute("aria-atomic", "true");

        var area = el("textarea", "gb-autotask-editor-input");
        area.value = String(draft.code || "");
        area.setAttribute("data-i18n-placeholder", "chat-autotask-draft-edit-hint");
        area.setAttribute("aria-label", t("chat-autotask-draft-program", "Program source"));
        var saveBtn = makeButton("chat-autotask-draft-save", "Update draft", "gb-consent-btn primary");
        var cancelBtn = makeButton("chat-autotask-draft-cancel-edit", "Cancel edit", "gb-consent-btn");
        var editor = append(el("div", "gb-autotask-editor"), area,
            append(el("div", "gb-consent-actions"), saveBtn, cancelBtn));
        editor.hidden = true;

        var link = el("a", "gb-autotask-runs-link", t("chat-autotask-draft-open-runs", "Open the Runs tab"));
        link.setAttribute("data-i18n", "chat-autotask-draft-open-runs");
        link.setAttribute("href", runsHref(draft));
        link.hidden = true;
        link.addEventListener("click", function (event) {
            if (typeof window.openDeepLink !== "function") return;
            event.preventDefault();
            window.openDeepLink("goals", {
                okr_id: draft.objective_id || "",
                kr_id: draft.key_result_id || "",
                tab: "runs"
            });
        });

        card._gbDraft = {
            card: card, draft: draft, codeEl: codeEl, stateEl: stateEl, actions: actions,
            editor: editor, area: area, link: link
        };
        append(card, head, detail.textContent ? detail : null, path, program, actions, editor, stateEl, link);

        approveBtn.addEventListener("click", function () { approve(card); });
        editBtn.addEventListener("click", function () { card._gbDraft.editor.hidden = !card._gbDraft.editor.hidden; });
        discardBtn.addEventListener("click", function () { discard(card); });
        saveBtn.addEventListener("click", function () { saveEditedDraft(card); });
        cancelBtn.addEventListener("click", function () {
            var current = card._gbDraft;
            current.area.value = String(current.draft.code || "");
            current.editor.hidden = true;
        });
        return card;
    }
    function setState(card, state) {
        var current = card && card._gbDraft;
        if (!current) return;
        var entry = STATES[state] || STATES.failed;
        current.stateEl.textContent = t(entry[0], entry[1]);
        current.stateEl.setAttribute("data-state", state);
        card.setAttribute("data-state", state);
        card.className = "gb-consent-card gb-autotask-draft gb-autotask-" + state;
        var terminal = !!TERMINAL[state];
        card.setAttribute("aria-disabled", terminal ? "true" : "false");
        setDisabled(card, terminal);
        if (terminal) current.editor.hidden = true;
        current.link.hidden = !terminal;
        if (state === "discarded") current.draft = null;
    }
    function stateForResult(result) {
        var body = result && result.body;
        var code = body ? String(body.code || body.error_code || body.error || "") : "";
        if (code === "draft_not_approved" || code === "kr_not_found" ||
            code === "error-goals-automation-kr-not-found") return "expired";
        if (code === "error-goal-run-already-active") return "bound";
        if (code === "error-goals-automation-forbidden") return "forbidden";
        if (code === "program_repo_required") return "repo";
        if (code === "error-goals-automation-invalid" || code === "program_write_failed" ||
            code === "kr_lookup_failed") return "refused";
        return "failed";
    }
    function postJson(url, payload) {
        return fetch(url, {
            method: "POST",
            headers: authHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify(payload)
        }).then(function (response) {
            return response.json().catch(function () { return null; }).then(function (body) {
                return { ok: response.ok, status: response.status, body: body };
            });
        });
    }
    function setDisabled(card, locked) {
        Array.prototype.forEach.call(card.querySelectorAll("button"), function (button) {
            button.disabled = locked;
        });
    }
    function setBusy(current, busy) {
        if (!current) return;
        var locked = busy || !!TERMINAL[current.stateEl.getAttribute("data-state")];
        setDisabled(current.card || current.stateEl.parentNode, locked);
    }
    function approve(card) {
        var current = card && card._gbDraft;
        if (!current || !current.draft) return;
        var draft = current.draft;
        var payload = {
            objective_id: draft.objective_id,
            description: draft.description || "",
            code: draft.code,
            approved_hash: draft.hash
        };
        if (draft.key_result_id) payload.key_result_id = draft.key_result_id;
        if (typeof draft.interval_seconds === "number") payload.interval_seconds = draft.interval_seconds;
        if (typeof draft.auto_check_in === "boolean") payload.auto_check_in = draft.auto_check_in;
        setBusy(current, true);
        postJson("/api/goals/automation/approve", payload).then(function (result) {
            if (!result.ok) {
                setState(card, stateForResult(result));
                return;
            }
            if (result.body && result.body.run_id) card.setAttribute("data-run-id", String(result.body.run_id));
            if (result.body && result.body.program_ref) card.setAttribute("data-program-ref", String(result.body.program_ref));
            setState(card, draft.key_result_id ? "approved" : "saved");
        }).catch(function () {
            setBusy(current, false);
            setState(card, "failed");
        });
    }
    function saveEditedDraft(card) {
        var current = card && card._gbDraft;
        if (!current || !current.draft) return;
        var draft = current.draft;
        var payload = {
            objective_id: draft.objective_id,
            description: draft.description || "",
            program: stripGeneratedHeader(current.area.value)
        };
        if (draft.key_result_id) payload.key_result_id = draft.key_result_id;
        setBusy(current, true);
        postJson("/api/goals/automation/draft", payload).then(function (result) {
            if (!result.ok) {
                setState(card, stateForResult(result));
                return;
            }
            var fresh = result.body && result.body.draft;
            if (!fresh || !fresh.hash || typeof fresh.code !== "string") {
                setState(card, "failed");
                return;
            }
            var merged = {};
            ["objective_id", "key_result_id", "description", "objective", "key_result",
                "interval_seconds", "auto_check_in"].forEach(function (key) {
                if (draft[key] !== undefined) merged[key] = draft[key];
            });
            Object.keys(fresh).forEach(function (key) { merged[key] = fresh[key]; });
            merged.objective_id = draft.objective_id;
            merged.description = draft.description || "";
            current.draft = merged;
            current.codeEl.textContent = String(merged.code || "");
            current.area.value = String(merged.code || "");
            current.editor.hidden = true;
            card.setAttribute("data-draft-hash", String(merged.hash || ""));
            setState(card, "revised");
        }).catch(function () {
            setBusy(current, false);
            setState(card, "failed");
        });
    }
    function discard(card) {
        var current = card && card._gbDraft;
        if (!current) return;
        current.area.value = "";
        setState(card, "discarded");
    }
    function renderMessageMarker(msgEl) {
        if (!msgEl || !msgEl.querySelector || msgEl.dataset.gbAutotaskDraftDone === "1") return;
        if (msgEl.dataset.role && msgEl.dataset.role !== "bot") return;
        var body = msgEl.querySelector(".message-content");
        if (!body) return;
        var text = body.textContent || "";
        if (text.indexOf(DRAFT_MARKER) === -1) return;
        msgEl.dataset.gbAutotaskDraftDone = "1";
        var draft = decodeDraft(text);
        var lead = stripDraft(text);
        body.innerHTML = lead ? '<div class="gb-message-text">' + esc(lead) + "</div>" : "";
        if (draft) body.appendChild(buildDraftCard(draft));
    }
    function sweepDrafts() {
        var nodes = document.querySelectorAll("#messages .message, .chat-messages .message");
        for (var i = 0; i < nodes.length; i += 1) renderMessageMarker(nodes[i]);
    }
    function observeDrafts() {
        sweepDrafts();
        if (typeof window.MutationObserver !== "function") return;
        var scheduled = null;
        new window.MutationObserver(function () {
            if (scheduled) return;
            scheduled = setTimeout(function () {
                scheduled = null;
                sweepDrafts();
            }, 120);
        }).observe(document.body, { childList: true, subtree: true });
    }
    function boot() {
        scan(document);
        observeDrafts();
        var pane = document.getElementById("messages") || document.getElementById("chat-messages");
        if (!pane || typeof window.MutationObserver !== "function") return;
        var pending = null;
        new window.MutationObserver(function (mutations) {
            var added = mutations.some(function (mutation) {
                return mutation.addedNodes && mutation.addedNodes.length;
            });
            if (!added || pending) return;
            pending = window.requestAnimationFrame(function () {
                pending = null;
                scan(pane);
                sweepDrafts();
            });
        }).observe(pane, { childList: true, subtree: true });
    }

    document.addEventListener("htmx:afterSwap", function (event) {
        var target = event && event.detail ? event.detail.target : null;
        if (target) scan(target);
        sweepDrafts();
    });

    window.GBChatGoals = {
        scan: scan,
        label: label,
        decodeDraft: decodeDraft,
        stripDraft: stripDraft,
        stripGeneratedHeader: stripGeneratedHeader,
        buildDraftCard: buildDraftCard,
        renderMessageMarker: renderMessageMarker,
        draftMarker: DRAFT_MARKER,
        stateForResult: stateForResult
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
