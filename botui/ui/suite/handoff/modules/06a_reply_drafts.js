"use strict";

(function (app) {
    const drafts = new Map();
    const pending = new Map();
    let binding = null;
    let scope = workspace();

    function workspace() {
        const identity = window.__GB_SESSION__ || {};
        return JSON.stringify([identity.user_id, identity.session_id, identity.organization_id, identity.bot_id]);
    }

    function syncScope() {
        const next = workspace();
        if (next === scope) return;
        scope = next;
        drafts.clear();
        pending.clear();
        if (binding) {
            binding.input.value = "";
            delete binding.input.dataset.handoffConversation;
        }
        binding = null;
        if (app.state.conversationSelection) app.closeConversation();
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
        const selection = app.state.conversationSelection;
        const form = document.getElementById("conversation-reply-form");
        const input = document.getElementById("conversation-reply");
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
    app.renderConversationContext = function (item) {
        syncScope();
        if (binding) capture(binding.input);
        context.call(this, item);
        restore();
    };

    app.sendReply = async function () {
        syncScope();
        const composer = binding;
        if (!composer || composer.form.hidden || !app._isCurrentConversation(composer.selection)) return;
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
                app._isCurrentConversation(binding.selection) ? binding : null;
            if (visible) capture(visible.input);
            if (drafts.get(id) === draft) {
                drafts.delete(id);
                if (visible) visible.input.value = "";
            }
            if (!visible) return;
            const status = document.getElementById("conversation-status");
            if (status) status.textContent = app.t("handoff-reply-sent", "Reply stored in the conversation");
            await app._loadConversationThread(visible.selection);
        } catch (error) {
            if (sent.scope === workspace() && binding === composer && app._isCurrentConversation(selection)) {
                app.showFeedback(app.t("handoff-reply-failed", "Reply failed: {error}", { error: error.message }), "error");
            }
        } finally {
            if (pending.get(id) === sent) pending.delete(id);
        }
    };

    window.addEventListener?.("gb:session:ready", syncScope);
    window.addEventListener?.("gb:session:cleared", syncScope);
})(window.HandoffApp);
