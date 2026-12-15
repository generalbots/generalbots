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
        const text = window.gbT?.(key, fallback, params) || fallback;
        return Object.keys(params || {}).reduce(
            (out, name) => out.split("{" + name + "}").join(String(params[name])), text);
    };
    let pending;

    function reset() {
        if (pending) clearTimeout(pending.timer);
        pending = null;
    }

    function unavailable() {
        reset();
        window.GBToasts?.show(t("chat-title", "Chat"), t("app-service-unavailable", "Service unavailable"), "error");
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
        return {
            kind: type, id, name: label, marker, prompt, noMention: record.noMention === true,
            docsImproveAnchor: /^docs-improve-\d+$/.test(anchorId) ? anchorId : ""
        };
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
        const payload = {
            source: contextLine(source).slice(0, 120),
            context: contextLine(context),
            question: questionLine(question),
            createdAt: Date.now()
        };
        const notes = notesLine(opts.notes);
        if (notes.text) {
            payload.notes = notes.text;
            payload.notesKey = contextLine(opts.notesKey).slice(0, 120);
            if (notes.truncated) payload.notesTruncated = true;
        }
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

        const deliver = function () {
            const input = chatInput();
            if (!input) return false;
            if (window.GBChatAskAbout && typeof window.CustomEvent === "function") {
                try {
                    window.dispatchEvent(new window.CustomEvent("gb:entity-chat-handoff", { detail: payload }));
                    focusChat();
                    return true;
                } catch (error) {
                    if (window.gbLogError) window.gbLogError(error, "GBEntityChat.handoff");
                }
            }
            // No Chat chip module listening yet: seed the same reviewed draft.
            const line = payload.context
                ? t("entity-chat-context", "Context: {context}", { context: payload.context })
                : "";
            let text = [line, payload.question].filter(Boolean).join("\n");
            if (payload.notes) {
                const label = t("entity-chat-notes-included", "Speaker notes (private draft):");
                text += (text ? "\n\n" : "") + label + "\n" + payload.notes;
            }
            if (text) {
                const previous = String(input.value || "");
                if (previous.indexOf(text) === -1) {
                    input.value = previous.trim() ? text + "\n" + previous : text;
                    input.dispatchEvent(new Event("input", { bubbles: true }));
                }
            }
            input.focus({ preventScroll: true });
            input.scrollTop = input.scrollHeight;
            focusChat();
            return true;
        };

        if (deliver()) return { ok: true, payload };
        const wm = window.WindowManager;
        if (!wm && !document.getElementById("chat-app")) {
            return { ok: false, reason: t("app-service-unavailable", "Service unavailable") };
        }
        focusChat();
        let tries = 0;
        const wait = function () {
            if (deliver() || ++tries > 60) return;
            setTimeout(wait, 250);
        };
        setTimeout(wait, 250);
        return { ok: true, payload };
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
            const started = open({
                type: entity.type || "app", id: entity.id, name: entity.name,
                question: draft, context: config.context || "",
                noMention: config.noMention === true,
                docsImproveAnchor: question.dataset && question.dataset.docsImproveAnchor
            });
            status.textContent = started === false
                ? (config.unavailable || t("entity-chat-context-unavailable",
                    "This selection is no longer available. Choose it again to ask about it."))
                : t("entity-chat-handed-off",
                    "Added to Chat as a draft. Nothing is sent from here.");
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
        const handle = attach(body, config);
        const previousFocus = document.activeElement;

        function close() {
            popover.remove();
            if (previousFocus && typeof previousFocus.focus === "function") {
                try { previousFocus.focus(); } catch (error) { void error; }
            }
        }
        closeButton.addEventListener("click", close);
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
            "Explain the impact of this delay",
            "List dependencies for this task",
            "Summarize the selected milestone",
            "Draft a status update",
            "Suggest a test for this change",
            "Show what is still unknown"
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
        } catch (error) { void error; }
        return contextLine(context || "Visible context from " + appId + ".");
    }

    function activate(appId, options) {
        const id = String(appId || "").toLowerCase();
        if (!id || new Set(["vault", "login", "auth", "terminal", "browser"]).has(id)) return false;
        if (contextualActive && contextualActive.appId === id &&
            contextualActive.handle && contextualActive.handle.element &&
            contextualActive.handle.element.isConnected) return contextualActive.handle;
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
        const handle = mount({
            title: t("entity-chat-contextual-title", "Ask about {app}", { app: title }),
            entity: { type: "app", id, name: title },
            context,
            question: "",
            noMention: true,
            actionLabel: t("entity-chat-open-conversation", "Open Chat"),
            label: t("entity-chat-context-label", "Context used for this question"),
        });
        if (!handle || !handle.element) return false;
        const seq = ++contextualSequence;
        contextualActive = { appId: id, handle, seq };
        const body = handle.element.querySelector(".gb-entity-chat-panel")?.parentNode;
        const panel = handle.element.querySelector(".gb-entity-chat-panel");
        if (!body || !panel) return handle;
        const menu = document.createElement("div");
        menu.className = "gb-contextual-suggestions";
        menu.setAttribute("role", "group");
        menu.setAttribute("aria-label", t("entity-chat-suggestions", "Suggestions"));
        const status = document.createElement("p");
        status.className = "gb-contextual-suggestions-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.textContent = t("entity-chat-suggestions-loading", "Preparing suggestions…");
        menu.appendChild(status);
        body.insertBefore(menu, panel);
        const render = values => {
            if (!contextualActive || contextualActive.seq !== seq || !menu.isConnected) return;
            const suggestions = validContextSuggestions(values);
            menu.textContent = "";
            if (!suggestions.length) {
                status.textContent = t("entity-chat-suggestions-unavailable", "Suggestions unavailable — use Open Chat or write your own question.");
                menu.appendChild(status);
                return;
            }
            const label = document.createElement("p");
            label.className = "gb-contextual-suggestions-status";
            label.textContent = t("entity-chat-suggestions-ready", "Suggestions");
            menu.appendChild(label);
            const question = panel.querySelector(".gb-entity-question");
            suggestions.forEach(value => {
                const button = document.createElement("button");
                button.type = "button";
                button.className = "gb-contextual-suggestion";
                button.textContent = value;
                button.addEventListener("click", () => {
                    if (!question) return;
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
                    question.focus({ preventScroll: true });
                });
                menu.appendChild(button);
            });
        };
        let provided;
        try {
            provided = typeof opts.provider === "function"
                ? opts.provider({ appId: id, context, locale: document.documentElement.lang || "en" })
                : (typeof window.GBContextualSuggestionProvider === "function"
                    ? window.GBContextualSuggestionProvider({ appId: id, context, locale: document.documentElement.lang || "en" })
                    : null);
        } catch (error) { provided = Promise.reject(error); }
        Promise.resolve(provided || contextualCatalog[id] || contextualCatalog.default)
            .then(values => render(values))
            .catch(() => render([]));
        return handle;
    }

    window.GBEntityChat = {
        open, header, ready, attach, mount, closeMount, handoff, chatAvailable,
        activate, validContextSuggestions
    };
})();
