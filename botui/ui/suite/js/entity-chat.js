/* Issue #3464 — shared handoff between an app and Chat.
   A window-local handoff: never put names, ids, a draft or the question in the
   desktop deep-link query, URL history, storage or an app's global params. */
(function () {
    "use strict";
    if (window.GBEntityChat) return;
    const types = new Set(["app", "account", "contact", "lead", "deal", "opportunity",
        "person", "employee", "quote", "order", "campaign", "event", "approval",
        "invoice", "product", "price_list", "source", "metric", "list", "template"]);
    const excluded = new Set(["chat", "vault", "login", "auth", "terminal", "browser"]);
    const t = (key, fallback, params) => {
        let text = window.gbT?.(key, fallback, params);
        if (text == null) text = fallback == null ? key : fallback;
        return String(text).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, (token, name) =>
            params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    };
    let pending;
    let handoffSequence = 0;

    /* #3680 — one work item stays in focus across Mail, Calendar and Chat.
       The identity is validated, bounded and kept in sessionStorage with a
       TTL; it never carries message bodies, addresses or credentials. */
    const WORK_ITEM_KEY = "gb-work-item-source";
    const WORK_ITEM_RETURN_KEY = "gb-work-item-return";
    const WORK_ITEM_TTL = 30 * 60 * 1000;
    const sourceKinds = new Set(["mail", "calendar"]);

    function storageOf(kind) {
        try { return window[kind]; } catch (error) { return null; }
    }

    function normalizeSelection(kind, raw) {
        const out = {};
        if (!raw || typeof raw !== "object") return out;
        const field = (name, pattern, max) => {
            const value = raw[name];
            if (value == null) return;
            const text = String(value).trim();
            if (text && text.length <= max && pattern.test(text)) out[name] = text;
        };
        if (kind === "mail") {
            field("folder", /^[a-z0-9_-]{1,40}$/i, 40);
            field("threadId", /^[A-Za-z0-9_.:-]{1,120}$/, 120);
            field("messageId", /^[A-Za-z0-9_.:@<>-]{1,120}$/, 120);
            field("accountId", /^[A-Za-z0-9_.:-]{1,120}$/, 120);
        } else if (kind === "calendar") {
            field("eventId", /^[A-Za-z0-9_.:-]{1,120}$/, 120);
            field("calendarId", /^[A-Za-z0-9_.:-]{1,120}$/, 120);
            field("date", /^\d{4}-\d{2}-\d{2}$/, 10);
            field("view", /^(day|week|month)$/i, 10);
        }
        return out;
    }

    function normalizeWorkItem(record) {
        if (!record || typeof record !== "object") return null;
        const kind = String(record.kind || record.sourceKind || "").toLowerCase();
        if (!sourceKinds.has(kind)) return null;
        const id = String(record.id || record.sourceId || "").trim();
        if (!/^[A-Za-z0-9_.:-]{1,120}$/.test(id)) return null;
        const label = contextLine(record.label || record.title ||
            (kind === "mail" ? t("work-item-source-mail", "Mail")
                : t("work-item-source-calendar", "Calendar"))).slice(0, 120);
        const now = Date.now();
        const createdAt = Number(record.createdAt) > 0 ? Number(record.createdAt) : now;
        const ttl = Math.min(Math.max(Number(record.ttl) > 0 ? Number(record.ttl) : WORK_ITEM_TTL, 1000),
            24 * 60 * 60 * 1000);
        const expiresAt = Number(record.expiresAt) > 0 ? Number(record.expiresAt) : createdAt + ttl;
        if (expiresAt < now) return null;
        return {
            kind: kind,
            id: id,
            label: label || id,
            selection: normalizeSelection(kind, record.selection || record),
            createdAt: createdAt,
            ttl: ttl,
            expiresAt: expiresAt
        };
    }

    function rememberWorkItem(record) {
        const item = normalizeWorkItem(record);
        if (!item) return null;
        const store = storageOf("sessionStorage");
        if (store) {
            try { store.setItem(WORK_ITEM_KEY, JSON.stringify(item)); } catch (error) { /* quota */ }
        }
        try {
            window.dispatchEvent(new CustomEvent("gb:work-item-source", { detail: { item: item } }));
        } catch (error) { void error; }
        return item;
    }

    function readWorkItem() {
        const store = storageOf("sessionStorage");
        if (!store) return null;
        let parsed = null;
        try { parsed = JSON.parse(store.getItem(WORK_ITEM_KEY) || "null"); } catch (error) { parsed = null; }
        const item = normalizeWorkItem(parsed);
        if (!item) {
            try { store.removeItem(WORK_ITEM_KEY); } catch (error) { /* ignore */ }
            return null;
        }
        return item;
    }

    function clearWorkItem() {
        const store = storageOf("sessionStorage");
        if (store) {
            try { store.removeItem(WORK_ITEM_KEY); } catch (error) { /* ignore */ }
        }
        try {
            window.dispatchEvent(new CustomEvent("gb:work-item-source", { detail: { item: null } }));
        } catch (error) { void error; }
    }

    function focusApp(app) {
        const wm = window.WindowManager;
        const id = String(app || "").toLowerCase();
        if (!id) return false;
        const open = wm && Array.isArray(wm.openWindows)
            ? wm.openWindows.find(w => w && w.id === id) : null;
        if (open && open.isMinimized && typeof wm.toggleMinimize === "function") {
            wm.toggleMinimize(id);
            return true;
        }
        if (open && typeof wm.focus === "function") {
            wm.focus(id);
            return true;
        }
        if (wm && typeof wm.openDeepLink === "function") {
            wm.openDeepLink(id, {}, {});
            return true;
        }
        if (typeof window.openDeepLink === "function") {
            window.openDeepLink(id, {});
            return true;
        }
        return false;
    }

    function returnToWorkItem(record) {
        const item = normalizeWorkItem(record) || readWorkItem();
        if (!item) return false;
        const store = storageOf("sessionStorage");
        if (store) {
            try {
                store.setItem(WORK_ITEM_RETURN_KEY, JSON.stringify({
                    kind: item.kind, id: item.id, label: item.label,
                    selection: item.selection, at: Date.now(), expiresAt: Date.now() + item.ttl
                }));
            } catch (error) { /* ignore */ }
        }
        focusApp(item.kind);
        try {
            window.dispatchEvent(new CustomEvent("gb:work-item-return", { detail: { item: item } }));
        } catch (error) { void error; }
        return true;
    }

    function readWorkItemReturn(kind) {
        const store = storageOf("sessionStorage");
        if (!store) return null;
        let parsed = null;
        try { parsed = JSON.parse(store.getItem(WORK_ITEM_RETURN_KEY) || "null"); } catch (error) { parsed = null; }
        const item = normalizeWorkItem(parsed);
        if (!item) return null;
        if (parsed && parsed.at && Date.now() - Number(parsed.at) > item.ttl) {
            try { store.removeItem(WORK_ITEM_RETURN_KEY); } catch (error) { /* ignore */ }
            return null;
        }
        if (kind && item.kind !== String(kind).toLowerCase()) return null;
        return item;
    }

    function consumeWorkItemReturn(kind) {
        const item = readWorkItemReturn(kind);
        if (!item) return null;
        const store = storageOf("sessionStorage");
        if (store) {
            try { store.removeItem(WORK_ITEM_RETURN_KEY); } catch (error) { /* ignore */ }
        }
        return item;
    }

    function reset() {
        if (pending) clearTimeout(pending.timer);
        pending = null;
    }

    function unavailable(retry, message) {
        reset();
        const options = retry ? {
            retry: retry,
            retryLabel: t("action-retry", "Retry")
        } : undefined;
        window.GBToasts?.show(t("chat-title", "Chat"),
            message || t("app-service-unavailable", "Service unavailable"), "error", options);
    }

    // A context line is a short, sanitized summary the composer can read. It
    // never carries addresses, payloads, headers or document bodies.
    function contextLine(value) {
        return String(value || "")
            .replace(/[\u0000-\u001f\u007f@<>\u202a-\u202e\u2066-\u2069]/g, " ")
            .replace(/\s+/g, " ").trim().slice(0, 240);
    }

    // The question is the person's own sentence. Keep its punctuation, but
    // drop control and bidi characters so it cannot rewrite what is around it.
    function questionLine(value) {
        return String(value || "")
            .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
            .replace(/\s+/g, " ").trim().slice(0, 240);
    }

    // Speaker notes are private document text, not a question. Keep paragraphs
    // readable and keep them out of the 240-character question. A real limit is
    // marked instead of silently cutting a draft in half (#3834).
    function notesLine(value) {
        const text = String(value == null ? "" : value)
            .replace(/\r\n?/g, "\n")
            .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
            .replace(/[ \t]+\n/g, "\n")
            .replace(/\n{3,}/g, "\n\n")
            .trim();
        if (text.length <= 4000) return { text, truncated: false };
        return { text: text.slice(0, 3999) + "\u2026", truncated: true };
    }

    function makeReference(record) {
        const { type, name, intent } = record;
        const id = String(record.id ?? "");
        if (!types.has(type) || !/^[a-z0-9_.:-]{1,120}$/i.test(id)) return null;
        if (type === "app" && excluded.has(id)) return null;
        // Only a short display label is readable by the composer. Don't turn
        // embedded mentions or line breaks in a name into commands.
        const label = String(name || id).replace(/[\u0000-\u001f\u007f@<>\u202a-\u202e\u2066-\u2069]/g, " ")
            .replace(/\s+/g, " ").trim().slice(0, 100) || id;
        // A goal prompt is ordinary composer text: it is not a record mention,
        // so it must not create a fake @app reference the model would read.
        const marker = record.noMention ? "" : "@" + type + ":" + label;
        let prompt = "";
        if (intent === "followup") prompt = t("entity-chat-followup", "Draft a follow-up for my review. Do not send it.");
        if (intent === "update") prompt = t("entity-chat-update", "Help me update this record. Ask me which fields to change before saving.");
        if (record.question) prompt = String(record.question).slice(0, 240);
        const context = contextLine(record.context);
        if (context) prompt += (prompt ? "\n" : "") + t("entity-chat-context", "Context: {context}", { context });
        const anchorId = String(record.docsImproveAnchor || "");
        const reference = {
            kind: type, id, name: label, marker, prompt, noMention: record.noMention === true,
            docsImproveAnchor: /^docs-improve-\d+$/.test(anchorId) ? anchorId : ""
        };
        ["projectId", "projectName", "branch", "file"].forEach((key) => {
            const value = record[key] == null ? "" : String(record[key]).trim();
            if (value) reference[key] = value.slice(0, 120);
        });
        return reference;
    }

    // A scoped draft belongs to one selected record, not to the Chat window.
    // The handoff service owns the restore/merge rules; the app only supplies
    // a stable key and its own session store. Nothing here sends or stores a
    // payload outside that caller-provided store.
    const scopedDrafts = new WeakMap();

    function draftKeyOf(options) {
        const value = options && options.draftKey;
        return typeof value === "string" ? value.slice(0, 120) : "";
    }

    function draftStoreOf(options) {
        const store = options && options.draftStore;
        return store && typeof store.getItem === "function" &&
            typeof store.setItem === "function" ? store : null;
    }

    function readScopedDraft(store, key) {
        if (!store || !key) return "";
        try { return String(store.getItem(key) || ""); } catch (error) { return ""; }
    }

    function saveScopedDraft(store, key, value) {
        if (!store || !key) return;
        try {
            if (String(value || "").trim()) store.setItem(key, value);
            else if (typeof store.removeItem === "function") store.removeItem(key);
        } catch (error) { /* a full store must not break typing */ }
    }

    function bindScopedDraft(input, key, store) {
        if (!input || !key || !store) return;
        scopedDrafts.set(input, { key: key, store: store });
        if (input.dataset.gbScopedDraftBound === "1") return;
        input.dataset.gbScopedDraftBound = "1";
        input.addEventListener("input", function () {
            const current = scopedDrafts.get(input);
            if (current) saveScopedDraft(current.store, current.key, input.value);
        });
    }

    // Preserve whatever the person already wrote. A saved draft is restored
    // only into an empty composer; a non-empty one receives the new scoped
    // line once, above or below the existing text as the caller asks.
    function insertDraft(input, text, options) {
        const opts = options || {};
        const key = draftKeyOf(opts);
        const store = draftStoreOf(opts);
        const previous = String(input.value || "");
        bindScopedDraft(input, key, store);
        let insert = String(text || "");
        if (!previous.trim() && key && store) {
            const saved = readScopedDraft(store, key);
            if (saved) insert = saved;
        }
        if (!insert) {
            input.focus({ preventScroll: true });
            return false;
        }
        if (previous.indexOf(insert) !== -1) {
            input.focus({ preventScroll: true });
            return false;
        }
        if (!previous.trim()) input.value = insert;
        else if (opts.placement === "above") input.value = insert + "\n" + previous;
        else input.value = previous.replace(/\s+$/, "") + "\n" + insert;
        try { input.setSelectionRange(input.value.length, input.value.length); }
        catch (error) { /* some shells have no selection on a proxy */ }
        var EventCtor = (typeof window !== "undefined" && window.Event) ||
            (typeof Event !== "undefined" ? Event : null);
        input.dispatchEvent(EventCtor
            ? new EventCtor("input", { bubbles: true })
            : { type: "input", bubbles: true });
        saveScopedDraft(store, key, input.value);
        input.focus({ preventScroll: true });
        input.scrollTop = input.scrollHeight;
        return true;
    }

    function draftFromPayload(payload, options) {
        const opts = options || {};
        if (!opts.entity) return "";
        const reference = makeReference({
            type: opts.entity.type,
            id: opts.entity.id,
            name: opts.entity.name,
            projectId: opts.entity.projectId,
            projectName: opts.entity.projectName,
            branch: opts.entity.branch,
            file: opts.entity.file,
            question: payload.question,
            context: payload.context,
            noMention: opts.noMention,
            docsImproveAnchor: payload.docsImproveAnchor
        });
        if (!reference) return "";
        return (reference.marker ? reference.marker + " " : "") + reference.prompt;
    }

    function ready(input) {
        if (!pending || !input || !input.isConnected || !window.ChatState ||
            input !== document.querySelector("#window-body-chat #messageInput")) return;
        const ref = pending.ref;
        reset();
        if (ref.docsImproveAnchor && input.dataset) {
            input.dataset.docsImproveAnchor = ref.docsImproveAnchor;
        }
        const mentions = window.ChatState.selectedMentions || [];
        const previous = input.value;
        if (ref.noMention) {
            // Keep an existing draft and add the reviewed prompt once. Nothing
            // is sent: the person still edits and presses Send.
            if (ref.prompt && !previous.includes(ref.prompt)) {
                const separator = previous && !/\s$/.test(previous) ? "\n" : "";
                input.value = previous + separator + ref.prompt;
                input.setSelectionRange(input.value.length, input.value.length);
                input.dispatchEvent(new Event("input", { bubbles: true }));
            }
            input.focus({ preventScroll: true });
            input.scrollTop = input.scrollHeight;
            return;
        }
        const same = mentions.find(item => item.kind === ref.kind && item.id === ref.id &&
            item.marker && previous.includes(item.marker));
        if (!same) {
            // Two records with the same display name must stay distinguishable.
            if (previous.includes(ref.marker)) ref.marker += " [" + ref.id + "]";
            const separator = previous && !/\s$/.test(previous) ? "\n" : "";
            const draft = previous + separator + ref.marker + " " + ref.prompt;
            input.value = draft;
            window.ChatState.selectedMentions = mentions.concat({
                kind: ref.kind, id: ref.id, name: ref.name, marker: ref.marker
            });
            input.setSelectionRange(draft.length - ref.prompt.length, draft.length);
            input.dispatchEvent(new Event("input", { bubbles: true }));
        }
        input.focus({ preventScroll: true });
        input.scrollTop = input.scrollHeight;
    }

    function chatAvailable() {
        if (!window.WindowManager) return false;
        const apps = window.APPS_REGISTRY || [];
        return !apps.length || apps.some(app => app.id === "chat");
    }

    function open(record) {
        const ref = makeReference(record);
        const wm = window.WindowManager;
        if (!ref || !wm) {
            unavailable();
            return false;
        }
        handoffSequence += 1;
        reset();
        pending = { ref, timer: setTimeout(unavailable, 15000) };
        const chat = wm.openWindows?.find(w => w.id === "chat");
        if (chat?.isMinimized) wm.toggleMinimize("chat");
        else if (chat) wm.focus("chat");
        else wm.openDeepLink("chat", {});
        let tries = 0;
        const wait = function () {
            const input = document.querySelector("#window-body-chat #messageInput");
            if (input) {
                input.dataset.entityChatReady = "true";
                ready(input);
                return;
            }
            tries += 1;
            if (tries < 60) setTimeout(wait, 250);
            else unavailable();
        };
        wait();
        return true;
    }

    function chatInput() {
        return document.querySelector?.("#window-body-chat #messageInput") ||
            document.getElementById("messageInput");
    }

    function focusChat() {
        const wm = window.WindowManager;
        if (!wm) return false;
        const chat = wm.openWindows?.find(w => w.id === "chat");
        if (chat?.isMinimized && typeof wm.toggleMinimize === "function") wm.toggleMinimize("chat");
        else if (chat && typeof wm.focus === "function") wm.focus("chat");
        else if (typeof wm.openDeepLink === "function") wm.openDeepLink("chat", {});
        else return false;
        return true;
    }

    /* Hand a record context and a reviewed question to Chat. This is the
       window-local path: the payload stays in memory, the composer keeps the
       existing draft and nothing is sent until the person presses Send. */
    function handoff(source, context, question, options) {
        const opts = options || {};
        const entity = opts.entity || {};
        const meta = {};
        ["projectId", "projectName", "branch", "file"].forEach((key) => {
            const value = contextLine(entity[key]);
            if (value) meta[key] = value;
        });
        const payload = Object.assign({
            source: contextLine(source).slice(0, 120),
            context: contextLine(context),
            question: questionLine(question),
            createdAt: Date.now()
        }, meta);
        if (meta.projectId || meta.branch || meta.file) {
            payload.entity = {
                type: String(entity.type || "app"),
                id: String(entity.id || ""),
                name: contextLine(entity.name) || "",
                projectId: meta.projectId || "",
                projectName: meta.projectName || "",
                branch: meta.branch || "",
                file: meta.file || ""
            };
        }
        if (typeof opts.recheck === "function") payload.recheck = opts.recheck;
        const workItem = rememberWorkItem(opts.source || opts.workItem);
        if (workItem) payload.workItem = workItem;
        const notes = notesLine(opts.notes);
        if (notes.text) {
            payload.notes = notes.text;
            payload.notesKey = contextLine(opts.notesKey).slice(0, 120);
            if (notes.truncated) payload.notesTruncated = true;
        }
        const anchorId = String(opts.docsImproveAnchor || "");
        if (/^docs-improve-\d+$/.test(anchorId)) payload.docsImproveAnchor = anchorId;
        if (!payload.context && !payload.question) {
            return { ok: false, reason: t("entity-chat-question-required", "Write a question first.") };
        }
        if (typeof opts.checkAccess === "function") {
            let verdict = null;
            try { verdict = opts.checkAccess(payload); }
            catch (error) { verdict = false; }
            if (verdict === false || (verdict && verdict.allowed === false)) {
                return { ok: false, reason: (verdict && verdict.message) ||
                    t("entity-chat-context-unavailable",
                        "This selection is no longer available. Choose it again to ask about it.") };
            }
        }
        if (opts.noNavigate) return { ok: true, payload };
        // A reviewed draft supersedes a record mention that is still loading,
        // just as a later mention supersedes this draft.
        reset();
        const sequence = ++handoffSequence;
        const retry = function () {
            // Retry is a new handoff, so an async scope check must run again
            // before the kept draft can reach Chat.
            if (typeof opts.recheck !== "function") return handoff(source, context, question, options);
            let verdict;
            try { verdict = opts.recheck(); }
            catch (error) { verdict = false; }
            return Promise.resolve(verdict).then(function (allowed) {
                if (allowed === false || (allowed && allowed.allowed === false)) return false;
                return handoff(source, context, question, options);
            });
        };

        const deliver = function () {
            // A later selection owns the composer. The earlier one must not
            // land after it just because Chat took longer to open.
            if (sequence !== handoffSequence) return true;
            const input = chatInput();
            if (!input || (payload.entity && !window.GBChatAskAbout)) return false;
            if (payload.docsImproveAnchor && input.dataset) {
                input.dataset.docsImproveAnchor = payload.docsImproveAnchor;
            }
            if (window.GBChatAskAbout) {
                var about = window.GBChatAskAbout;
                // #4343 — when Chat was closed its new composer/session are
                // created asynchronously. Wait for both readiness markers
                // instead of dispatching into a stale/removed composer that
                // the session-change watcher would immediately clear.
                if (typeof about.isReady === "function" && !about.isReady()) return false;
                try {
                    if (typeof about.acceptHandoff === "function") {
                        if (!about.acceptHandoff(payload)) return false;
                    } else if (typeof window.CustomEvent === "function") {
                        window.dispatchEvent(new window.CustomEvent("gb:entity-chat-handoff", { detail: payload }));
                    } else {
                        return false;
                    }
                    focusChat();
                    if (typeof opts.onDelivered === "function") opts.onDelivered(payload);
                    return true;
                } catch (error) {
                    if (window.gbLogError) window.gbLogError(error, "GBEntityChat.handoff");
                }
            }
            // No Chat chip module listening yet: seed the same reviewed draft
            // through the one scoped-draft path. A referenced record keeps its
            // mention; a plain context keeps the reviewable context line.
            const text = draftFromPayload(payload, opts) || (function () {
                const line = payload.context
                    ? t("entity-chat-context", "Context: {context}", { context: payload.context })
                    : "";
                let value = [line, payload.question].filter(Boolean).join("\n");
                if (payload.notes) {
                    const label = t("entity-chat-notes-included", "Speaker notes (private draft):");
                    value += (value ? "\n\n" : "") + label + "\n" + payload.notes;
                }
                return value;
            })();
            if (text) {
                insertDraft(input, text, {
                    draftKey: draftKeyOf(opts),
                    draftStore: draftStoreOf(opts),
                    placement: opts.placement || (opts.entity ? "below" : "above")
                });
            } else {
                input.focus({ preventScroll: true });
                input.scrollTop = input.scrollHeight;
            }
            focusChat();
            if (typeof opts.onDelivered === "function") opts.onDelivered(payload);
            return true;
        };

        const unreachable = function (reason) {
            unavailable(retry, t("entity-chat-chat-unavailable",
                "Chat is not available here. Your question was kept."));
            if (typeof opts.onUnavailable === "function") {
                try { opts.onUnavailable(payload, retry); } catch (error) { void error; }
            }
            return { ok: false, reason: reason || t("entity-chat-chat-unavailable",
                "Chat is not available here. Your question was kept."), payload: payload, retry: retry };
        };

        if (deliver()) return { ok: true, payload: payload, retry: retry };
        const wm = window.WindowManager;
        if (!wm && !document.getElementById("chat-app")) {
            return unreachable(t("app-service-unavailable", "Service unavailable"));
        }
        focusChat();
        let tries = 0;
        const wait = function () {
            if (deliver()) return;
            if (++tries > 60) {
                unreachable();
                return;
            }
            setTimeout(wait, 250);
        };
        setTimeout(wait, 250);
        return { ok: true, payload: payload, retry: retry };
    }

    // A removable context chip plus an editable question. Nothing is sent and
    // no decision is taken here: the button only hands the draft to Chat.
    function attach(host, config) {
        if (!host || !config) return null;
        const entity = config.entity || {};
        const state = { context: !!config.context, question: config.question || "" };
        host.textContent = "";
        host.classList.add("gb-entity-chat-panel");

        const chip = document.createElement("span");
        chip.className = "gb-entity-chip";
        const chipText = document.createElement("span");
        chipText.className = "gb-entity-chip-text";
        chipText.textContent = "";
        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "gb-entity-chip-remove";
        remove.setAttribute("aria-label", t("entity-chat-remove-context", "Remove context"));
        remove.title = t("entity-chat-remove-context", "Remove context");
        remove.textContent = "×";
        chip.append(chipText, remove);

        const label = document.createElement("label");
        label.className = "gb-entity-question-label";
        const inputId = "gb-entity-question-" + (config.id || entity.id || "app") + "-" +
            Math.random().toString(36).slice(2, 8);
        label.setAttribute("for", inputId);
        label.textContent = config.label || t("entity-chat-question-label", "Ask about this record");

        const question = document.createElement("textarea");
        question.id = inputId;
        question.className = "gb-entity-question";
        question.rows = 2;
        question.value = state.question;

        const ask = document.createElement("button");
        ask.type = "button";
        ask.className = "gb-entity-ask";
        ask.setAttribute("aria-keyshortcuts", "Alt+C");
        ask.textContent = config.actionLabel || t("entity-chat-ask", "Ask in Chat");

        const status = document.createElement("p");
        status.className = "gb-entity-chat-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        if (config.note) status.textContent = config.note;

        function renderChip() {
            chip.hidden = !state.context;
            chipText.textContent = state.context
                ? t("entity-chat-context-chip", "{type}: {name}", {
                    type: t("entity-chat-type-" + (entity.type || "app"), entity.type || "app"),
                    name: entity.name || entity.id || ""
                })
                : "";
            ask.disabled = !state.context;
        }

        remove.addEventListener("click", function () {
            state.context = false;
            renderChip();
            status.textContent = t("entity-chat-context-removed",
                "Context removed — this message will not reference the record.");
            question.focus();
        });
        question.addEventListener("input", function () { state.question = question.value; });
        ask.addEventListener("click", async function () {
            if (!state.context) return;
            const draft = question.value.trim();
            if (!draft) {
                status.textContent = t("entity-chat-question-required", "Write a question first.");
                question.focus();
                return;
            }
            if (typeof config.recheck === "function") {
                let verdict = null;
                try { verdict = await config.recheck(); }
                catch (error) { verdict = false; }
                if (verdict === false || (verdict && verdict.allowed === false)) {
                    status.textContent = (verdict && verdict.message) ||
                        t("entity-chat-context-unavailable", "This selection is no longer available. Choose it again to ask about it.");
                    return;
                }
            }
            const started = handoff(
                String(entity.type || "app") + ":" + String(entity.id || ""),
                config.context || "",
                draft,
                {
                    entity: entity,
                    noMention: config.noMention === true,
                    docsImproveAnchor: question.dataset && question.dataset.docsImproveAnchor,
                    recheck: config.recheck,
                    draftKey: config.draftKey,
                    draftStore: config.draftStore,
                    placement: "below",
                    onUnavailable: function () {
                        status.dataset.state = "error";
                        status.textContent = config.unavailable ||
                            t("entity-chat-chat-unavailable",
                                "Chat is not available here. Your question was kept.");
                    }
                });
            status.dataset.state = started && started.ok === false ? "error" : "";
            status.textContent = !started || started.ok === false
                ? (config.unavailable || (started && started.reason) ||
                    t("entity-chat-context-unavailable",
                        "This selection is no longer available. Choose it again to ask about it."))
                : t("entity-chat-handed-off",
                    "Added to Chat as a draft. Nothing is sent from here.");
            if (started && started.ok !== false && typeof config.onDelivered === "function") {
                try { config.onDelivered(started.payload); } catch (error) { void error; }
            }
        });

        host.append(chip, label, question, ask, status);
        renderChip();
        return {
            update: function (next) {
                if (next.entity) {
                    entity.type = next.entity.type || entity.type;
                    entity.id = next.entity.id || entity.id;
                    entity.name = next.entity.name || entity.name;
                }
                if (typeof next.context === "string") config.context = next.context;
                state.context = !!next.context;
                if (typeof next.question === "string") {
                    state.question = next.question;
                    question.value = next.question;
                }
                renderChip();
            }
        };
    }

    // Only enabled app identifiers from the suite registry become mentions.
    function header(id) {
        if (excluded.has(id) || !/^[a-z0-9_-]+$/i.test(id)) return "";
        if (!window.APPS_REGISTRY?.some(app => app.id === id)) return "";
        return '<button type="button" class="gb-entity-chat" data-chat-app="' + id +
            '" data-i18n-title="entity-chat-open" data-i18n-aria-label="entity-chat-open" ' +
            'title="Open in Chat" aria-label="Open in Chat">' +
            '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
            'stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">' +
            '<path d="M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 4V6a2 2 0 0 1 2-2ZM8 9h8m-8 4h5"/></svg></button>';
    }

    /* Floating mount for apps whose contextual help is one button in a toolbar:
       the same removable chip + editable question, docked above the app. */
    function mount(config) {
        if (!config) return null;
        closeMount();
        const popover = document.createElement("div");
        popover.className = "gb-entity-chat-popover";
        popover.id = "gb-entity-chat-popover";
        popover.setAttribute("role", "dialog");
        popover.setAttribute("aria-modal", "false");

        const head = document.createElement("div");
        head.className = "gb-entity-chat-popover-head";
        const title = document.createElement("h3");
        title.className = "gb-entity-chat-popover-title";
        title.textContent = config.title || t("entity-chat-open", "Open in Chat");
        const closeButton = document.createElement("button");
        closeButton.type = "button";
        closeButton.className = "gb-entity-chat-popover-close";
        closeButton.textContent = "×";
        closeButton.setAttribute("aria-label", t("action-close", "Close"));
        head.append(title, closeButton);

        const body = document.createElement("div");
        popover.append(head, body);
        document.body.appendChild(popover);
        const previousFocus = document.activeElement;
        let closed = false;
        let outsideHandler = null;
        function close(options) {
            if (closed) return;
            closed = true;
            popover.remove();
            if (outsideHandler) {
                document.removeEventListener("pointerdown", outsideHandler, true);
                outsideHandler = null;
            }
            if (typeof config.onClose === "function") {
                try { config.onClose(); } catch (error) { void error; }
            }
            if (!(options && options.restoreFocus === false) &&
                previousFocus && typeof previousFocus.focus === "function") {
                try { previousFocus.focus(); } catch (error) { void error; }
            }
        }
        const handle = attach(body, Object.assign({}, config, {
            onDelivered: function () { close({ restoreFocus: false }); }
        }));
        closeButton.addEventListener("click", close);
        outsideHandler = function (event) {
            if (popover.contains(event.target)) return;
            const trigger = event.target && event.target.closest && event.target.closest("button[data-chat-app]");
            if (trigger) return;
            close();
        };
        document.addEventListener("pointerdown", outsideHandler, true);
        popover.addEventListener("keydown", function (event) {
            if (event.key === "Escape") {
                event.stopPropagation();
                close();
            }
        });
        const question = body.querySelector(".gb-entity-question");
        if (question) question.focus();
        return { close, update: handle && handle.update, element: popover };
    }

    function closeMount() {
        const existing = document.getElementById("gb-entity-chat-popover");
        if (existing) existing.remove();
    }
    let lastPanel = null; // Alt+C owns the focused panel (#3860); last-focused, then first visible.
    document.addEventListener("focus", event => { const panel = event.target?.closest?.(".gb-entity-chat-panel"); if (panel) lastPanel = panel; }, true);
    document.addEventListener("keydown", event => {
        if (!event.altKey || String(event.key).toLowerCase() !== "c") return;
        const active = document.activeElement, own = active?.closest?.(".gb-entity-chat-panel");
        if (!own && (/^(input|textarea|select)$/i.test(active?.tagName || "") || active?.isContentEditable)) return;
        const panel = [own, lastPanel, ...document.querySelectorAll(".gb-entity-chat-panel")]
            .find(node => node && node.offsetParent !== null);
        const ask = panel?.querySelector(".gb-entity-ask");
        if (!ask || ask.disabled || ask.offsetParent === null) return;
        event.preventDefault(); ask.click();
    });

    document.addEventListener("click", event => {
        const button = event.target.closest?.("button[data-chat-app]");
        if (!button) return;
        const app = window.APPS_REGISTRY?.find(a => a.id === button.dataset.chatApp);
        if (app) open({ type: "app", id: app.id, name: window.gbAppTitle?.(app) || app.title });
    });
    /* #3940/#3943 — contextual suggestions are an explicit, window-local
       affordance. The catalog is a deterministic offline fallback; an app may
       provide a bounded provider, but no provider is called until activate()
       is invoked by the title-bar Chat button. */
    const contextualCatalog = {
        docs: [
            "Expand this selected passage",
            "Explain this concept in simpler words",
            "Compare this passage with its surrounding section",
            "Give one practical example",
            "Summarize this in one sentence",
            "Adapt this for a beginner reader"
        ],
        sheet: [
            "Explain the selected range",
            "Summarize these visible rows",
            "Check the formula references",
            "Compare the selected columns",
            "Find an outlier in this range",
            "Suggest a safe next step"
        ],
        mail: [
            "Summarize this draft",
            "Make this clearer and more concise",
            "Check the tone without changing the facts",
            "List the action items in this draft",
            "Suggest a subject line",
            "Show what information is missing"
        ],
        calendar: [
            "Prepare a 30-minute agenda",
            "Summarize the selected time slot",
            "List the decisions this meeting needs",
            "Draft a follow-up without sending it",
            "Find the missing meeting details",
            "Suggest a safe next step"
        ],
        goals: [
            t("entity-chat-goals-breakdown", "Break down this goal into projects and tasks"),
            t("entity-chat-goals-initiatives", "Create initiatives for this goal"),
            t("entity-chat-goals-assign", "Assign the work for this goal"),
            t("entity-chat-goals-objective", "Create a simple objective"),
            t("entity-chat-goals-revenue", "How much did we bill?")
        ],
        meet: [
            "Summarize this selected excerpt",
            "List the decisions with timestamps",
            "Extract open questions",
            "Draft a follow-up for review",
            "Identify unassigned action items",
            "Explain the selected discussion"
        ],
        tasks: [
            "Break this task into steps",
            "List the dependencies to review",
            "Draft a clearer task description",
            "Suggest a safe next step",
            "Find missing acceptance details",
            "Summarize the selected task"
        ],
        project: [
            t("project-intake-suggest-schedule", "Build a schedule with AI"),
            t("project-intake-suggest-allocate", "Allocate a team"),
            t("project-intake-suggest-delay", "Explain a delay"),
            t("project-intake-suggest-deadline", "Compare a revised deadline"),
            t("project-intake-suggest-overloaded", "Who is overloaded?"),
            t("project-intake-suggest-missing", "Show what is missing before publishing")
        ],
        analytics: [
            "Explain this selected variation",
            "Compare the visible periods",
            "List the contributing dimensions",
            "Summarize this chart point",
            "Separate facts from hypotheses",
            "Suggest a safe next step"
        ],
        drive: [
            "Suggest a naming convention",
            "Summarize the selected file metadata",
            "Compare these file types",
            "Show a safe organization plan",
            "Explain this folder state",
            "List possible conflicts without changing files"
        ],
        vibe: [
            "Explain this reviewed change",
            "Suggest a test description",
            "Summarize the selected run",
            "List what remains unknown",
            "Draft a review note",
            "Suggest a safe next step"
        ],
        default: [
            "Explain what I am looking at",
            "Summarize the visible context",
            "Show the key details",
            "Compare the relevant options",
            "Give me a practical example",
            "Suggest a safe next step"
        ]
    };
    let contextualActive = null;
    let contextualSequence = 0;

    function validContextSuggestions(values) {
        // #3943 — one sanitizer for every app surface. Model output is plain
        // text; it can never become markup or an executable action.
        if (window.GBInlineSuggestions &&
            typeof window.GBInlineSuggestions.normalizeSuggestions === "function") {
            return window.GBInlineSuggestions.normalizeSuggestions(values, 6);
        }
        const seen = new Set();
        return (Array.isArray(values) ? values : []).map(value => String(value || "")
            .replace(/[\u0000-\u001f\u007f<>]/g, " ").replace(/\s+/g, " ").trim().slice(0, 160))
            .filter(value => value && !seen.has(value) && (seen.add(value), true)).slice(0, 6);
    }

    function appContext(appId, options) {
        const opts = options || {};
        let context = opts.context || "";
        try {
            if (!context && window.GBAppContext && typeof window.GBAppContext.forApp === "function") {
                context = window.GBAppContext.forApp(appId) || "";
            }
            if (!context && appId === "sheet" && window.SheetAdvanced &&
                typeof window.SheetAdvanced.getSelection === "function") {
                const selection = window.SheetAdvanced.getSelection() || {};
                context = "Selected sheet range: " + String(selection.range || selection.ref || "visible range").slice(0, 120);
            }
            if (!context && appId === "drive" && window.DriveModule && window.DriveModule.selectedFiles) {
                const selected = Array.from(window.DriveModule.selectedFiles || []).map(function (path) {
                    return String(path || "").split("/").filter(Boolean).pop();
                }).filter(Boolean);
                if (selected.length) {
                    const shown = selected.slice(0, 5).join(", ");
                    context = "Selected Drive item" + (selected.length === 1 ? "" : "s") +
                        " (" + selected.length + "): " + shown +
                        (selected.length > 5 ? " (+" + (selected.length - 5) + " more)" : "");
                }
            }
        } catch (error) { void error; }
        return contextLine(context || "Visible context from " + appId + ".");
    }

    function suggestionSurface(appId) {
        const shared = window.GBInlineSuggestions;
        if (!shared || typeof shared.createSurface !== "function") return null;
        const lang = (document.documentElement && document.documentElement.lang) || "en";
        const user = window.ChatState && window.ChatState.currentUserId
            ? String(window.ChatState.currentUserId) : "";
        return shared.createSurface({ id: "entity-chat:" + appId, kind: "chip", locale: lang, user: user });
    }

    // #3943 — the request is scoped to the window instance, app, locale, an
    // optional record/revision/caret scope from the app and the selection
    // size. The scope key carries no record name or document text.
    function requestScope(appId, context, options) {
        const instance = window.GBAppLifecycle &&
            typeof window.GBAppLifecycle.hostInstance === "function"
            ? window.GBAppLifecycle.hostInstance() : "";
        const lang = (document.documentElement && document.documentElement.lang) || "en";
        const shared = window.GBInlineSuggestions;
        const extra = shared && typeof shared.clean === "function"
            ? shared.clean(options && options.scope, 40)
            : String((options && options.scope) || "").slice(0, 40);
        return [appId, instance, lang, extra, String(context || "").length].join("|").slice(0, 160);
    }

    function suggestionsEnabled() {
        const shared = window.GBInlineSuggestions;
        return !shared || typeof shared.isEnabled !== "function" ? true : shared.isEnabled();
    }

    function setSuggestionsEnabled(value) {
        const shared = window.GBInlineSuggestions;
        if (shared && typeof shared.setEnabled === "function") shared.setEnabled(value, "entity-chat");
    }

    function activate(appId, options) {
        const id = String(appId || "").toLowerCase();
        if (!id || new Set(["vault", "login", "auth", "terminal", "browser"]).has(id)) return false;
        if (contextualActive && contextualActive.appId === id &&
            contextualActive.handle && contextualActive.handle.element &&
            contextualActive.handle.element.isConnected) return contextualActive.handle;
        // #3943 — at most one active suggestion request. Activating another
        // surface (or retrying this one) supersedes the previous work.
        if (contextualActive && contextualActive.surface) {
            contextualActive.surface.cancel("superseded");
        }
        contextualActive = null;
        const app = (window.APPS_REGISTRY || []).find(item => item && item.id === id) || { id, title: id };
        const opts = options || {};
        const title = window.gbAppTitle?.(app) || app.title || id;
        // #3941 — capture the document range before the title-bar button or the
        // suggestion menu takes focus, and keep it attached to the Chat draft.
        if (id === "docs" && window.GBDocsImproveReview &&
            typeof window.GBDocsImproveReview.capture === "function") {
            try { window.GBDocsImproveReview.capture({ operation: "improve" }); } catch (error) { void error; }
        }
        const context = appContext(id, opts);
        let surface = null;
        const handle = mount({
            title: t("entity-chat-contextual-title", "Ask about {app}", { app: title }),
            entity: { type: "app", id, name: title },
            context,
            question: "",
            noMention: true,
            actionLabel: t("entity-chat-open-conversation", "Open Chat"),
            label: t("entity-chat-context-label", "Context used for this question"),
            onClose: () => {
                if (surface) surface.cancel("closed");
                contextualActive = null;
            }
        });
        if (!handle || !handle.element) return false;
        const seq = ++contextualSequence;
        surface = suggestionSurface(id);
        contextualActive = { appId: id, handle, seq, surface };
        const body = handle.element.querySelector(".gb-entity-chat-panel")?.parentNode;
        const panel = handle.element.querySelector(".gb-entity-chat-panel");
        if (!body || !panel) return handle;
        const question = panel.querySelector(".gb-entity-question");
        const panelStatus = panel.querySelector(".gb-entity-chat-status");
        const menu = document.createElement("div");
        menu.className = "gb-contextual-suggestions";
        menu.setAttribute("role", "group");
        menu.setAttribute("aria-label", t("entity-chat-suggestions", "Suggestions"));
        menu.setAttribute("data-suggestion-kind", surface ? surface.kind : "chip");
        const status = document.createElement("p");
        status.className = "gb-contextual-suggestions-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.textContent = t("entity-chat-suggestions-loading", "Preparing suggestions…");
        menu.appendChild(status);

        // #3943 — dismiss is always available; retry appears only after a
        // failed/bounded request; turn off stores one preference shared by
        // every app surface; undo restores the exact previous question.
        const controls = document.createElement("div");
        controls.className = "gb-contextual-suggestions-controls";
        const dismissButton = document.createElement("button");
        dismissButton.type = "button";
        dismissButton.className = "gb-contextual-suggestion-control";
        dismissButton.textContent = t("inline-suggestions-dismiss", "Dismiss");
        const retryButton = document.createElement("button");
        retryButton.type = "button";
        retryButton.className = "gb-contextual-suggestion-control";
        retryButton.textContent = t("inline-suggestions-retry", "Retry");
        retryButton.hidden = true;
        const offButton = document.createElement("button");
        offButton.type = "button";
        offButton.className = "gb-contextual-suggestion-control";
        const undoButton = document.createElement("button");
        undoButton.type = "button";
        undoButton.className = "gb-contextual-suggestion-control";
        undoButton.textContent = t("inline-suggestions-undo", "Undo");
        controls.append(dismissButton, retryButton, undoButton, offButton);
        body.insertBefore(menu, panel);

        let lastFailure = false;
        function syncControls() {
            retryButton.hidden = !lastFailure;
            undoButton.disabled = !(surface && surface.canUndo());
            offButton.textContent = suggestionsEnabled()
                ? t("inline-suggestions-turn-off", "Turn off suggestions")
                : t("inline-suggestions-turn-on", "Turn on suggestions");
        }

        function showStatus(message) {
            status.textContent = message;
            menu.textContent = "";
            menu.append(status, controls);
            syncControls();
        }

        function renderOff() {
            lastFailure = false;
            showStatus(t("inline-suggestions-off",
                "Suggestions are off. Use Open Chat or write your own question."));
        }

        function render(values, failure) {
            if (!contextualActive || contextualActive.seq !== seq || !menu.isConnected) return;
            const suggestions = validContextSuggestions(values);
            lastFailure = !!failure || !suggestions.length;
            menu.textContent = "";
            if (!suggestions.length) {
                status.textContent = t("entity-chat-suggestions-unavailable",
                    "Suggestions unavailable — use Open Chat or write your own question.");
                menu.append(status, controls);
                syncControls();
                return;
            }
            const label = document.createElement("p");
            label.className = "gb-contextual-suggestions-status";
            label.textContent = t("entity-chat-suggestions-ready", "Suggestions");
            menu.appendChild(label);
            suggestions.forEach(value => {
                const button = document.createElement("button");
                button.type = "button";
                button.className = "gb-contextual-suggestion";
                button.textContent = value;
                button.addEventListener("click", () => {
                    if (!question) return;
                    const previous = question.value;
                    const previousAnchor = question.dataset ? question.dataset.docsImproveAnchor : "";
                    question.value = value;
                    question.dispatchEvent(new Event("input", { bubbles: true }));
                    // #3941 — the chosen phrase keeps the captured Docs range
                    // with the draft; the proposal may only replace that range.
                    if (id === "docs" && window.GBDocsImproveReview &&
                        typeof window.GBDocsImproveReview.chooseSuggestion === "function") {
                        try {
                            const anchorId = window.GBDocsImproveReview.chooseSuggestion(value);
                            if (anchorId && question.dataset) question.dataset.docsImproveAnchor = anchorId;
                        } catch (error) { void error; }
                    }
                    if (surface) {
                        surface.recordUndo(() => {
                            question.value = previous;
                            if (question.dataset) {
                                if (previousAnchor) question.dataset.docsImproveAnchor = previousAnchor;
                                else delete question.dataset.docsImproveAnchor;
                            }
                            question.dispatchEvent(new Event("input", { bubbles: true }));
                            if (panelStatus) {
                                panelStatus.textContent = t("inline-suggestions-undone",
                                    "Suggestion removed. Your previous question is back.");
                            }
                            syncControls();
                        }, value);
                    }
                    if (panelStatus) {
                        panelStatus.textContent = t("inline-suggestions-applied",
                            "Suggestion added to your question. Review it before opening Chat.");
                    }
                    syncControls();
                    question.focus({ preventScroll: true });
                });
                menu.appendChild(button);
            });
            menu.appendChild(controls);
            syncControls();
        }

        function handleResult(result) {
            if (!result || result.status === "stale") return;
            if (result.status === "ok") { render(result.values || []); return; }
            if (result.status === "local") { render(result.values || []); return; }
            if (result.status === "empty") { render([], true); return; }
            if (result.status === "disabled") { renderOff(); return; }
            lastFailure = true;
            const paused = ["backoff", "budget", "throttled", "hidden"].indexOf(result.status) !== -1;
            showStatus(paused
                ? t("inline-suggestions-wait", "Suggestions paused. Retry in a moment.")
                : t("entity-chat-suggestions-unavailable",
                    "Suggestions unavailable — use Open Chat or write your own question."));
        }

        function load() {
            lastFailure = false;
            if (!suggestionsEnabled()) { renderOff(); return; }
            showStatus(t("entity-chat-suggestions-loading", "Preparing suggestions…"));
            const resolver = typeof opts.provider === "function"
                ? opts.provider
                : (typeof window.GBContextualSuggestionProvider === "function"
                    ? window.GBContextualSuggestionProvider
                    : null);
            // Offline/local catalog: deliberately no request at all. A missing
            // provider is a valid expected result, not an error.
            if (!resolver) {
                render(contextualCatalog[id] || contextualCatalog.default);
                return;
            }
            if (!surface) {
                Promise.resolve()
                    .then(() => resolver({ appId: id, context,
                        locale: (document.documentElement && document.documentElement.lang) || "en" }))
                    .then(values => handleResult({ status: "ok", values }))
                    .catch(() => handleResult({ status: "error" }));
                return;
            }
            surface.request({
                prompt: context, key: requestScope(id, context, opts), format: "list",
                provider: input => resolver({
                    appId: id, context: input.text,
                    locale: input.locale || (document.documentElement && document.documentElement.lang) || "en"
                })
            }).then(handleResult);
        }

        dismissButton.addEventListener("click", () => {
            if (surface) surface.dismiss();
            if (contextualActive && contextualActive.seq === seq) contextualActive = null;
            menu.remove();
        });
        retryButton.addEventListener("click", () => {
            if (!surface || typeof surface.retry !== "function") return;
            retryButton.disabled = true;
            showStatus(t("entity-chat-suggestions-loading", "Preparing suggestions…"));
            surface.retry().then(result => {
                retryButton.disabled = false;
                handleResult(result);
            });
        });
        undoButton.addEventListener("click", () => {
            if (!surface || !surface.undo()) return;
            syncControls();
        });
        offButton.addEventListener("click", () => {
            const next = !suggestionsEnabled();
            setSuggestionsEnabled(next);
            if (surface && typeof surface.setEnabled === "function") surface.setEnabled(next);
            if (next) load(); else renderOff();
        });
        syncControls();
        load();
        return handle;
    }

    window.GBEntityChat = {
        open, header, ready, attach, mount, closeMount, handoff, chatAvailable,
        activate, validContextSuggestions,
        workItem: {
            remember: rememberWorkItem,
            read: readWorkItem,
            clear: clearWorkItem,
            returnTo: returnToWorkItem,
            readReturn: readWorkItemReturn,
            consumeReturn: consumeWorkItemReturn,
            normalize: normalizeWorkItem
        }
    };
})();
