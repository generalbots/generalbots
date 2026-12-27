
if (window.GBAppLifecycle) GBAppLifecycle.begin("paper");

(function (app) {
    // #4489 — scope every Paper lookup to the window that owns this script so
    // a second Paper window or Docs alongside cannot redirect the editor,
    // toolbar or slash menu of another app.
    function appScope(el) {
        return (el && el.closest &&
            (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
    }

    const moduleRoot = appScope(document.currentScript);

    function scopedById(id) {
        if (moduleRoot && moduleRoot !== document && moduleRoot.querySelector) {
            if (moduleRoot.id === id) return moduleRoot;
            return moduleRoot.querySelector("#" + id);
        }
        return document.getElementById ? document.getElementById(id) : null;
    }

    function scopedQuery(selector) {
        if (moduleRoot && moduleRoot.querySelector) return moduleRoot.querySelector(selector);
        return document.querySelector ? document.querySelector(selector) : null;
    }

    let editor = null;
    let title = null;
    let slashMenu = null;
    let aiPanel = null;
    let sidebar = null;
    let documentRevision = 0;

    function paperOwnerToken() {
        return JSON.stringify([window.GBSession?.credentialVersion?.(),
            window.__GB_SESSION__?.user_id, window.__GB_SESSION__?.bot_id,
            window.GBSessionIsolation?.currentScope?.()]);
    }

    let slashTrigger = null;

    function nodeText(node) {
        if (!node) return "";
        if (typeof node.nodeValue === "string") return node.nodeValue;
        return typeof node.textContent === "string" ? node.textContent : "";
    }

    function lastTextNode(node) {
        if (!node) return null;
        if (node.nodeType === 3) return node;
        const children = node.childNodes || [];
        for (let i = children.length - 1; i >= 0; i -= 1) {
            const found = lastTextNode(children[i]);
            if (found) return found;
        }
        return null;
    }

    function firstTextNode(node) {
        if (!node) return null;
        if (node.nodeType === 3) return node;
        const children = node.childNodes || [];
        for (let i = 0; i < children.length; i += 1) {
            const found = firstTextNode(children[i]);
            if (found) return found;
        }
        return null;
    }

    function locateTextOffset(root, charOffset) {
        let remaining = charOffset;
        let found = null;
        function walk(node) {
            if (found || !node) return;
            if (node.nodeType === 3) {
                const length = nodeText(node).length;
                if (remaining <= length) {
                    found = { node: node, offset: remaining };
                    return;
                }
                remaining -= length;
                return;
            }
            const children = node.childNodes || [];
            for (let i = 0; i < children.length; i += 1) {
                walk(children[i]);
                if (found) return;
            }
        }
        walk(root);
        return found;
    }

    function caretTextPosition(range, root) {
        if (!range || !range.startContainer) return null;
        const container = range.startContainer;
        const offset = typeof range.startOffset === "number" ? range.startOffset : 0;
        if (container.nodeType === 3) {
            const length = nodeText(container).length;
            if (offset < 0 || offset > length) return null;
            return { node: container, offset: offset };
        }
        const children = container.childNodes || [];
        if (offset > 0 && offset <= children.length) {
            const node = lastTextNode(children[offset - 1]);
            if (node) return { node: node, offset: nodeText(node).length };
        }
        if (offset === 0 && children.length) {
            const node = firstTextNode(children[0]);
            if (node) return { node: node, offset: 0 };
        }
        // Synthetic ranges use the editor element with a character offset.
        if (offset > children.length || !children.length) {
            return locateTextOffset(root || container, offset);
        }
        return null;
    }

    function makeTextRange(node, start, end) {
        if (typeof document.createRange !== "function") return null;
        try {
            const range = document.createRange();
            range.setStart(node, start);
            range.setEnd(node, end);
            return range;
        } catch (error) {
            return null;
        }
    }

    function setRangeBounds(range, node, start, end) {
        if (!range || typeof range.setStart !== "function" || typeof range.setEnd !== "function") return false;
        try {
            range.setStart(node, start);
            range.setEnd(node, end);
            return true;
        } catch (error) {
            return false;
        }
    }

    function selectionInsideEditor() {
        const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
        if (!selection || !selection.rangeCount) return null;
        const range = selection.getRangeAt(0);
        if (!range || !range.startContainer || !editor) return null;
        if (!editor.contains(range.startContainer)) return null;
        if (range.endContainer && !editor.contains(range.endContainer)) return null;
        return range;
    }

    function boot() {
        const editor = scopedById("editor-content");
        if (!editor) { setTimeout(boot, 100); return; }
        init(editor);
    }

    function init(editorArg) {
        editor = editorArg;
        title = scopedById("paper-title");
        slashMenu = scopedById("slash-menu");
        aiPanel = scopedById("ai-panel");
        sidebar = scopedById("paper-sidebar");

        editor.addEventListener("input", function (e) {
            documentRevision += 1;
            updateWordCount();

            const range = selectionInsideEditor();
            if (!range) {
                if (slashMenu && !slashMenu.classList.contains("hidden")) hideSlashMenu();
                return;
            }
            if (slashMenu && !slashMenu.classList.contains("hidden")) {
                if (slashTrigger) updateSlashFilter(range);
                else hideSlashMenu();
                return;
            }
            const caret = caretTextPosition(range, editor);
            if (!caret) return;
            const value = nodeText(caret.node);
            if (caret.offset > 0 && value.charAt(caret.offset - 1) === "/") {
                slashTrigger = {
                    editor: editor,
                    node: caret.node,
                    startOffset: caret.offset - 1,
                    endOffset: caret.offset,
                    prefix: value.slice(0, caret.offset - 1),
                    suffix: value.slice(caret.offset),
                    text: "/",
                    range: makeTextRange(caret.node, caret.offset - 1, caret.offset),
                };
                showSlashMenu(range);
            }
        });

        if (title) {
            title.addEventListener("input", function () {
                documentRevision += 1;
            });
        }

        editor.addEventListener("keydown", function (e) {
            if (slashMenu && !slashMenu.classList.contains("hidden")) {
                if (e.key === "Escape") {
                    hideSlashMenu();
                    e.preventDefault();
                } else if (e.key === "Enter") {
                    const selected = slashMenu.querySelector(".slash-item.selected");
                    if (selected) {
                        executeSlashCommand(selected.dataset.cmd);
                        e.preventDefault();
                    } else hideSlashMenu();
                } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                    navigateSlashMenu(e.key === "ArrowDown" ? 1 : -1);
                    e.preventDefault();
                }
            }

            if (e.ctrlKey || e.metaKey) {
                switch (e.key.toLowerCase()) {
                    case "b":
                        e.preventDefault();
                        gbFormat("bold");
                        break;
                    case "i":
                        e.preventDefault();
                        gbFormat("italic");
                        break;
                    case "u":
                        e.preventDefault();
                        gbFormat("underline");
                        break;
                    case "s":
                        e.preventDefault();
                        saveDocument();
                        break;
                }
            }
        });

        function showSlashMenu(range) {
            if (!slashMenu) return;
            const rect = typeof range.getBoundingClientRect === "function"
                ? range.getBoundingClientRect()
                : { bottom: 0, left: 0 };
            const editorRect = typeof editor.getBoundingClientRect === "function"
                ? editor.getBoundingClientRect()
                : { top: 0, left: 0 };

            slashMenu.style.top =
                rect.bottom - editorRect.top + editor.scrollTop + 8 + "px";
            slashMenu.style.left = rect.left - editorRect.left + "px";
            filterSlashMenu("");
            slashMenu.classList.remove("hidden");
        }

        function hideSlashMenu() {
            if (slashMenu) slashMenu.classList.add("hidden");
            slashTrigger = null;
        }

        function filterSlashMenu(filter) {
            if (!slashMenu) return;
            const items = slashMenu.querySelectorAll(".slash-item");
            let firstVisible = null;

            items.forEach((item) => {
                const labelEl = item.querySelector(".slash-label");
                const label = (labelEl ? labelEl.textContent : item.textContent || "")
                    .toLowerCase();
                const matches = label.includes(filter);
                item.style.display = matches ? "flex" : "none";
                if (matches && !firstVisible) firstVisible = item;
            });

            items.forEach((item) => item.classList.remove("selected"));
            if (firstVisible) firstVisible.classList.add("selected");
        }

        function updateSlashFilter(range) {
            const trigger = slashTrigger;
            if (!trigger || trigger.editor !== editor || !trigger.node ||
                !editor.contains(trigger.node)) {
                hideSlashMenu();
                return;
            }
            const caret = caretTextPosition(range, editor);
            if (!caret || caret.node !== trigger.node) {
                hideSlashMenu();
                return;
            }
            const value = nodeText(trigger.node);
            if (trigger.startOffset < 0 || trigger.startOffset >= value.length ||
                value.charAt(trigger.startOffset) !== "/" ||
                caret.offset <= trigger.startOffset || caret.offset > value.length) {
                hideSlashMenu();
                return;
            }
            const filter = value.slice(trigger.startOffset + 1, caret.offset);
            // A caret move followed by typing must never absorb the original
            // suffix into the filter, even when the suffix contains no spaces.
            if (/\s/.test(filter) || value.slice(0, trigger.startOffset) !== trigger.prefix ||
                value.slice(caret.offset) !== trigger.suffix) {
                hideSlashMenu();
                return;
            }
            trigger.endOffset = caret.offset;
            trigger.text = "/" + filter;
            if (!setRangeBounds(trigger.range, trigger.node, trigger.startOffset, caret.offset)) {
                trigger.range = makeTextRange(trigger.node, trigger.startOffset, caret.offset);
            }
            filterSlashMenu(filter.toLowerCase());
        }

        function navigateSlashMenu(direction) {
            if (!slashMenu) return;
            const items = Array.from(
                slashMenu.querySelectorAll(".slash-item"),
            ).filter((i) => i.style.display !== "none");
            const current = items.findIndex((i) =>
                i.classList.contains("selected"),
            );

            items.forEach((i) => i.classList.remove("selected"));

            let next = current + direction;
            if (next < 0) next = items.length - 1;
            if (next >= items.length) next = 0;

            if (items[next]) {
                items[next].classList.add("selected");
                if (typeof items[next].scrollIntoView === "function") {
                    items[next].scrollIntoView({ block: "nearest" });
                }
            }
        }

        function consumeSlashTrigger(trigger) {
            if (!trigger || trigger.editor !== editor || !trigger.node ||
                !editor.contains(trigger.node)) return false;
            const node = trigger.node;
            const text = nodeText(node);
            if (trigger.startOffset < 0 || trigger.startOffset >= text.length ||
                text.charAt(trigger.startOffset) !== "/") return false;
            const end = trigger.endOffset;
            if (text !== trigger.prefix + trigger.text + trigger.suffix) return false;

            let caretRange = trigger.range;
            let removedByRange = false;
            if (caretRange && typeof caretRange.deleteContents === "function" &&
                caretRange.startContainer === node && caretRange.endContainer === node &&
                caretRange.startOffset === trigger.startOffset && caretRange.endOffset === end) {
                try {
                    caretRange.deleteContents();
                    if (typeof caretRange.collapse === "function") caretRange.collapse(true);
                    removedByRange = nodeText(node) === text.slice(0, trigger.startOffset) + text.slice(end);
                } catch (error) {
                    removedByRange = false;
                }
            }
            if (!removedByRange) {
                // Touch only this text node; never replace the paragraph or
                // flatten styled runs around the slash.
                const nextValue = text.slice(0, trigger.startOffset) + text.slice(end);
                try { node.nodeValue = nextValue; } catch (error) { return false; }
                if (nodeText(node) !== nextValue) return false;
                caretRange = makeTextRange(node, trigger.startOffset, trigger.startOffset);
            }
            try {
                if (typeof editor.focus === "function") editor.focus({ preventScroll: true });
            } catch (error) { /* focus is best effort */ }
            const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            if (selection && caretRange) {
                try {
                    selection.removeAllRanges();
                    selection.addRange(caretRange);
                } catch (error) { /* selection restore is best effort */ }
            }
            return true;
        }

        function executeSlashCommand(cmd) {
            const trigger = slashTrigger;
            hideSlashMenu();
            if (!consumeSlashTrigger(trigger)) return false;

            switch (cmd) {
                case "h1":
                    gbFormat("formatBlock", "h1");
                    break;
                case "h2":
                    gbFormat("formatBlock", "h2");
                    break;
                case "h3":
                    gbFormat("formatBlock", "h3");
                    break;
                case "bullet":
                    gbFormat("insertUnorderedList");
                    break;
                case "number":
                    gbFormat("insertOrderedList");
                    break;
                case "todo":
                    insertTodo();
                    break;
                case "quote":
                    gbFormat("formatBlock", "blockquote");
                    break;
                case "code":
                    gbFormat("formatBlock", "pre");
                    break;
                case "divider":
                    gbFormat("insertHTML", "<hr>");
                    break;
                case "callout":
                    gbFormat("insertHTML", '<div class="callout">' + (window.GBIcons ? window.GBIcons.html("bulb", 16) : "") + ' </div>',);
                    break;
                case "table":
                    insertTable();
                    break;
                case "image":
                    insertImage();
                    break;
                case "ai-write":
                case "ai-summarize":
                case "ai-expand":
                case "ai-improve":
                case "ai-translate":
                case "ai-extract":
                    openAIPanel(cmd);
                    break;
            }
        }

        function insertTodo() {
            const html =
                '<div class="todo-item"><input type="checkbox" class="todo-checkbox"><span></span></div>';
            gbFormat("insertHTML", html);
        }

        function insertTable() {
            const html = `
            <table style="width: 100%; border-collapse: collapse;">
                <tr>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                </tr>
                <tr>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                    <td style="border: 1px solid var(--border); padding: 8px;"></td>
                </tr>
            </table>
        `.trim();
            // Native insertion otherwise converts an adjacent space to NBSP
            // when it becomes the first character after the table.
            const originalStyle = editor.getAttribute("style");
            editor.style.setProperty("white-space", "pre-wrap");
            try {
                gbFormat("insertHTML", html);
            } finally {
                if (originalStyle === null) editor.removeAttribute("style");
                else editor.setAttribute("style", originalStyle);
            }
        }

        function insertImage() {
            const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            const savedRange = selection && selection.rangeCount && typeof selection.getRangeAt(0).cloneRange === "function"
                ? selection.getRangeAt(0).cloneRange()
                : null;
            function restoreDraftCaret() {
                if (!savedRange || !editor || !editor.contains(savedRange.startContainer)) return;
                const sel = typeof window.getSelection === "function" ? window.getSelection() : null;
                if (!sel) return;
                try {
                    if (typeof editor.focus === "function") editor.focus({ preventScroll: true });
                    sel.removeAllRanges();
                    sel.addRange(savedRange);
                } catch (error) { /* caret restoration is best effort */ }
            }
            GBModal.prompt("Image URL", "", "Insert image", function (url) {
                restoreDraftCaret();
                if (!url) return;
                const safe = String(url).replace(/"/g, "&quot;").trim();
                if (!/^(https?:|data:image\/|\/)/i.test(safe)) {
                    GBModal.alert((typeof window.gbT === "function" ? window.gbT("paper-url-scheme-invalid", "Only http(s), data:image or site-relative URLs are allowed.") : "Only http(s), data:image or site-relative URLs are allowed."));
                    return;
                }
                gbFormat("insertHTML", `<img src="${safe}" style="max-width: 100%;">`);
            });
        }

        function openAIPanel(action) {
            const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            const selectedText = selection ? selection.toString() : "";
            const input = scopedById("selected-text-input");
            if (input) input.value = selectedText;
            if (aiPanel) aiPanel.classList.remove("hidden");
        }

        function updateWordCount() {
            const text = editor.innerText || "";
            const words = text
                .trim()
                .split(/\s+/)
                .filter((w) => w.length > 0).length;
            const chars = text.length;

            const wordEl = scopedById("word-count");
            const charEl = scopedById("char-count");

            if (wordEl) {
                if (window.i18n && window.i18n.loaded) {
                    wordEl.textContent = window.i18n.t("paper-word-count", {
                        count: words,
                    });
                } else {
                    wordEl.textContent = words + " words";
                }
            }
            if (charEl) {
                if (window.i18n && window.i18n.loaded) {
                    charEl.textContent = window.i18n.t("paper-char-count", {
                        count: chars,
                    });
                } else {
                    charEl.textContent = chars + " characters";
                }
            }
        }

        function paperText(key, fallback) {
            if (typeof window.gbT === "function") return window.gbT(key, fallback);
            if (window.i18n && window.i18n.loaded) return window.i18n.t(key);
            return fallback;
        }

        const LOCAL_DRAFT_INDEX = "gb-paper-local-index";

        function readLocalDraftIndex() {
            try {
                const raw = localStorage.getItem(LOCAL_DRAFT_INDEX);
                const entries = raw ? JSON.parse(raw) : [];
                return Array.isArray(entries) ? entries.filter(function (entry) {
                    return entry && entry.id && typeof entry.id === "string";
                }) : [];
            } catch (error) {
                return [];
            }
        }

        function writeLocalDraftIndex(entries) {
            try {
                if (entries.length) localStorage.setItem(LOCAL_DRAFT_INDEX, JSON.stringify(entries));
                else localStorage.removeItem(LOCAL_DRAFT_INDEX);
                return true;
            } catch (error) {
                return false;
            }
        }

        function rememberLocalDraft(id, draft) {
            const entries = readLocalDraftIndex().filter(function (entry) { return entry.id !== id; });
            entries.push({ id: id, title: draft.title || paperText("paper-untitled", "Untitled"), at: draft.at });
            entries.sort(function (a, b) { return (b.at || 0) - (a.at || 0); });
            writeLocalDraftIndex(entries.slice(0, 20));
        }

        function forgetLocalDraft(id) {
            writeLocalDraftIndex(readLocalDraftIndex().filter(function (entry) { return entry.id !== id; }));
        }

        function documentId() {
            const appRoot = scopedById("paper-app");
            let id = appRoot ? appRoot.getAttribute("data-note-id") : "";
            if (!id) {
                try {
                    const candidate = localStorage.getItem("gb-paper-active-id") || "";
                    id = candidate && localStorage.getItem("gb-paper-local:" + candidate) ? candidate : "";
                } catch (error) { id = ""; }
                if (!id) id = "note-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
                if (appRoot) appRoot.setAttribute("data-note-id", id);
                try { localStorage.setItem("gb-paper-active-id", id); } catch (error) { /* storage disabled */ }
            }
            return id;
        }

        function localDraftKey() {
            return "gb-paper-local:" + documentId();
        }

        function persistLocalDraft() {
            try {
                const draft = {
                    content: editor.innerHTML,
                    title: (title && title.innerText ? title.innerText : "").trim(),
                    at: Date.now(),
                };
                const id = documentId();
                localStorage.setItem("gb-paper-local:" + id, JSON.stringify(draft));
                rememberLocalDraft(id, draft);
                return true;
            } catch (error) {
                return false;
            }
        }

        function safeLocalDraftHtml(html) {
            const value = String(html || "");
            if (window.GBSanitize && typeof window.GBSanitize.html === "function") {
                return window.GBSanitize.html(value);
            }
            const holder = document.createElement("div");
            holder.textContent = value;
            return holder.innerHTML;
        }

        function restoreLocalDraftById(id) {
            try {
                const raw = localStorage.getItem("gb-paper-local:" + id);
                if (!raw) return false;
                const draft = JSON.parse(raw);
                if (!draft || typeof draft.content !== "string" ||
                    (!draft.content && !(draft.title && String(draft.title).trim()))) return false;
                const appRoot = scopedById("paper-app");
                if (appRoot) appRoot.setAttribute("data-note-id", id);
                try { localStorage.setItem("gb-paper-active-id", id); } catch (error) { /* storage disabled */ }
                if (title && draft.title) title.innerText = draft.title;
                editor.innerHTML = safeLocalDraftHtml(draft.content);
                editor.dispatchEvent(new Event("input", { bubbles: true }));
                const status = scopedById("save-status");
                if (status) {
                    status.textContent = paperText("paper-local-restored", "Local draft restored — not yet saved");
                    status.className = "status-item save-status error";
                    status.setAttribute("data-state", "error");
                    status.onclick = saveDocument;
                }
                return true;
            } catch (error) {
                return false;
            }
        }

        function renderLocalDraftChoices(entries) {
            if (!entries.length) return;
            const host = scopedQuery(".paper-main") || scopedById("paper-app");
            if (!host || scopedById("paper-local-recovery")) return;
            const panel = document.createElement("div");
            panel.id = "paper-local-recovery";
            panel.className = "paper-local-recovery";
            panel.setAttribute("role", "region");
            panel.setAttribute("aria-live", "polite");
            entries.forEach(function (entry) {
                const button = document.createElement("button");
                button.type = "button";
                button.className = "btn-secondary";
                button.textContent = paperText("action-restore", "Restore") + " " + (entry.title || paperText("paper-untitled", "Untitled"));
                button.addEventListener("click", function () {
                    if (restoreLocalDraftById(entry.id)) panel.remove();
                });
                panel.appendChild(button);
            });
            host.insertBefore(panel, host.firstChild || null);
        }

        function restoreLocalDraft() {
            const current = scopedById("paper-app");
            const explicitId = current && current.getAttribute("data-note-id");
            if (explicitId && restoreLocalDraftById(explicitId)) return true;
            const entries = readLocalDraftIndex().filter(function (entry) {
                try { return !!localStorage.getItem("gb-paper-local:" + entry.id); } catch (error) { return false; }
            });
            writeLocalDraftIndex(entries);
            if (!entries.length) return false;
            if (entries.length === 1) return restoreLocalDraftById(entries[0].id);
            renderLocalDraftChoices(entries);
            return false;
        }

        function saveDocument() {
            const status = scopedById("save-status");
            if (!status) return;
            const saveOwner = paperOwnerToken();
            const saveRevision = documentRevision;
            const saveId = documentId();
            const saveTitle = (title && title.innerText ? title.innerText : "").trim() || "Untitled";
            const saveContent = editor.innerHTML;
            status.textContent = paperText("paper-saving", "Saving...");
            status.className = "status-item save-status saving";
            status.setAttribute("data-state", "syncing");
            status.onclick = null;

            // #3362 — only a 2xx response is an acknowledged write. The old
            // htmx form post always resolved, so Ctrl+S announced "Saved" even
            // when the JSON route rejected the body.
            fetch("/api/ui/paper/save", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                credentials: "same-origin",
                body: JSON.stringify({
                    id: saveId,
                    title: saveTitle,
                    content: saveContent,
                }),
            }).then(function (resp) {
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                if (saveOwner !== paperOwnerToken()) return;
                if (saveRevision !== documentRevision) {
                    persistLocalDraft();
                    status.textContent = paperText("paper-save-offline", "Saved locally — retry when online");
                    status.className = "status-item save-status error";
                    status.setAttribute("data-state", "stale");
                    status.onclick = saveDocument;
                    return;
                }
                try { localStorage.removeItem("gb-paper-local:" + saveId); } catch (error) { /* storage disabled */ }
                forgetLocalDraft(saveId);
                try { localStorage.removeItem("gb-paper-active-id"); } catch (error) { /* storage disabled */ }
                status.textContent = paperText("paper-saved", "Saved");
                status.className = "status-item save-status saved";
                status.setAttribute("data-state", "saved");
                status.title = "";
                status.onclick = null;
            }).catch(function (error) {
                if (saveOwner !== paperOwnerToken()) return;
                console.warn("[paper] save failed:", error);
                // #3506 — a failed write keeps the note and the selection and is
                // labelled as a local copy; the retry reads the same editor DOM.
                var local = persistLocalDraft();
                status.textContent = local
                    ? paperText("paper-save-offline", "Saved locally — retry when online")
                    : paperText("paper-save-failed", "Not saved — retry");
                status.className = "status-item save-status error";
                status.setAttribute("data-state", "error");
                status.onclick = saveDocument;
                status.title = paperText("paper-save-retry-hint", "Click to retry saving");
            });
        }

        app.bindToolbar({
            editor: editor,
            sidebar: sidebar,
            aiPanel: aiPanel,
            slashMenu: slashMenu,
            hideSlashMenu: hideSlashMenu,
            executeSlashCommand: executeSlashCommand,
            insertTodo: insertTodo,
            insertTable: insertTable,
            insertImage: insertImage,
        });

        restoreLocalDraft();
        updateWordCount();
        app.saveDocument = saveDocument;
        app.persistLocalDraft = persistLocalDraft;
    }

    Object.assign(app, { boot: boot, init: init });
})(window.__gbPaper = window.__gbPaper || {});
