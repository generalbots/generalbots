/* #4102 — an unsent customer reply belongs to the conversation that showed it.
 * The composer element is shared by every queue row, so the text must be saved
 * under the conversation key before the selection changes and restored to the
 * next key synchronously, even while its history is still loading. */
"use strict";

(function (app) {
    const drafts = new Map();
    const pending = new Map();
    let binding = null;
    let fallbackSelection = null;
    let scope = workspace();

    function workspace() {
        const identity = window.__GB_SESSION__ || {};
        return JSON.stringify([identity.user_id || '', identity.session_id || '', identity.organization_id || identity.org_id || '', identity.organization || '', identity.workspace_id || identity.workspace || '', identity.branch_id || '', identity.bot_id || '', identity.bot_name || '']);
    }

    function syncScope() {
        const next = workspace();
        if (next === scope) return;
        scope = next;
        drafts.clear();
        pending.clear();
        const input = document.getElementById("conversation-reply");
        if (input) {
            input.value = "";
            delete input.dataset.handoffConversation;
        }
        binding = null;
        fallbackSelection = null;
        if (app.state.conversationSelection || app.state.current) app.closeConversation();
    }

    // #4103 introduced a selection generation; older queue modules only expose
    // `state.current`. Prefer the generation when it exists so a delayed read
    // can never be mistaken for the visible conversation.
    function activeSelection() {
        if (app.state.conversationSelection) {
            fallbackSelection = null;
            return app.state.conversationSelection;
        }
        const current = app.state.current;
        if (!current) {
            fallbackSelection = null;
            return null;
        }
        if (!fallbackSelection || fallbackSelection.id !== current.id) {
            fallbackSelection = { id: current.id };
        }
        return fallbackSelection;
    }

    function isCurrent(selection) {
        if (!selection) return false;
        if (typeof app._isCurrentConversation === "function") return app._isCurrentConversation(selection);
        const panel = document.getElementById("handoffConversation");
        return !!panel && !panel.classList.contains("hidden") &&
            !!app.state.current && String(app.state.current.id) === String(selection.id);
    }

    function capture(input, changed) {
        if (!binding || input !== binding.input || binding.form.hidden) return null;
        const key = binding.selection.id;
        const previous = drafts.get(key);
        if (!changed && previous?.text === input.value) return previous;
        const draft = { text: input.value || "" };
        drafts.set(key, draft);
        return draft;
    }

    function restore() {
        const selection = activeSelection();
        const form = document.getElementById("conversation-reply-form");
        const input = document.getElementById("conversation-reply");
        // A hidden form means this agent may not reply here; keep the text in
        // the draft map, never in the shared field another owner would read.
        if (!input || !form || !selection || form.hidden) {
            if (input) {
                input.value = "";
                delete input.dataset.handoffConversation;
            }
            binding = null;
            return;
        }
        if (binding?.selection === selection && binding.input === input) return;
        binding = { selection, input, form };
        input.dataset.handoffConversation = String(selection.id);
        input.value = drafts.get(selection.id)?.text || "";
        if (!input.dataset.handoffDraftBound) {
            input.dataset.handoffDraftBound = "true";
            input.addEventListener("input", () => capture(input, true));
        }
    }

    const open = app.openConversation;
    app.openConversation = function (id) {
        syncScope();
        if (binding) capture(binding.input);
        binding = null;
        const result = open.call(this, id);
        restore();
        return result;
    };

    const close = app.closeConversation;
    app.closeConversation = function () {
        syncScope();
        if (binding) capture(binding.input);
        close.call(this);
        restore();
    };

    const context = app.renderConversationContext;
    if (typeof context === "function") {
        app.renderConversationContext = function (item) {
            syncScope();
            if (binding) capture(binding.input);
            context.call(this, item);
            restore();
        };
    }

    async function refreshThread(selection) {
        if (typeof app._loadConversationThread === "function") return app._loadConversationThread(selection);
        if (!isCurrent(selection)) return false;
        const data = await app.api("/api/handoff/queue/" + encodeURIComponent(selection.id) + "/messages");
        if (!isCurrent(selection)) return false;
        if (typeof app._renderThread === "function") app._renderThread(data);
        app.state.currentEvents = Array.isArray(data && data.events) ? data.events : [];
        if (typeof app.appendConversationEvents === "function") app.appendConversationEvents(app.state.currentEvents);
        return true;
    }

    app.sendReply = async function () {
        syncScope();
        const composer = binding;
        if (!composer || composer.form.hidden || !isCurrent(composer.selection)) return;
        const { selection, input } = composer;
        const id = selection.id;
        if (input.dataset.handoffConversation !== String(id) || pending.has(id)) return;
        const draft = capture(input);
        const text = draft?.text.trim();
        if (!text) return;
        const sent = { draft, scope };
        pending.set(id, sent);
        try {
            await app.api("/api/handoff/queue/" + encodeURIComponent(id) + "/messages", {
                method: "POST", body: JSON.stringify({ text })
            });
            if (sent.scope !== workspace()) return;
            const visible = binding && binding.selection.id === id && !binding.form.hidden &&
                isCurrent(binding.selection) ? binding : null;
            // A newer draft typed while the reply was in flight replaces the
            // snapshot; the acknowledgement must not clear it.
            if (visible) capture(visible.input);
            if (drafts.get(id) === draft) {
                drafts.delete(id);
                if (visible) visible.input.value = "";
            }
            if (!visible) return;
            const status = document.getElementById("conversation-status");
            if (status) status.textContent = app.t("handoff-reply-sent", "Reply stored in the conversation");
            await refreshThread(visible.selection);
        } catch (error) {
            if (sent.scope === workspace() && binding === composer && isCurrent(selection)) {
                app.showFeedback(app.t("handoff-reply-failed", "Reply failed: {error}", { error: error.message }), "error");
            }
        } finally {
            if (pending.get(id) === sent) pending.delete(id);
        }
    };

    window.addEventListener?.("gb:session:ready", syncScope);
    window.addEventListener?.("gb:session:cleared", syncScope);
})(window.HandoffApp);
