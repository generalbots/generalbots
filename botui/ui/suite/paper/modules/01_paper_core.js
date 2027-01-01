
if (window.GBAppLifecycle) GBAppLifecycle.begin("paper");

(function (app) {
    // #4489 — scope every Paper lookup to the window that owns this script so
    // a second Paper window or Docs alongside cannot redirect the editor,
    // toolbar or slash menu of another app.
    if (typeof app.__teardown === "function") {
        try { app.__teardown(); } catch (error) { /* stale instance already detached */ }
    }
    if (typeof app.__dispose === "function") {
        try { app.__dispose(); } catch (error) { /* stale instance already disposed */ }
    }

    function appScope(el) {
        return (el && el.closest &&
            (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
    }

    const moduleRoot = appScope(document.currentScript);

    function scopedById(id) {
        if (!id) return null;
        const root = livePaperRoot();
        if (!root) {
            if (id === "paper-app" && typeof document !== "undefined" && document &&
                typeof document.getElementById === "function") {
                const appNode = document.getElementById("paper-app");
                return isVisibleNode(appNode) ? appNode : null;
            }
            return null;
        }
        if (root.id === id) return root;
        let found = null;
        if (typeof root.querySelector === "function") {
            try { found = root.querySelector("#" + id); } catch (error) { found = null; }
        }
        if (!found && moduleRoot && moduleRoot !== document && moduleRoot.id === id) found = moduleRoot;
        return isConnectedNode(found) ? found : null;
    }

    function scopedQuery(selector) {
        const root = livePaperRoot();
        if (root && typeof root.querySelector === "function") {
            try { return root.querySelector(selector); } catch (error) { return null; }
        }
        return null;
    }

    function visibleById(id) {
        const node = scopedById(id);
        return isVisibleNode(node) ? node : null;
    }

    function liveEditorEl() {
        const node = visibleById("editor-content");
        return node && node.nodeType === 1 ? node : null;
    }

    function liveTitleEl() {
        const node = visibleById("paper-title");
        return node && node.nodeType === 1 ? node : null;
    }

    function liveSlashMenuEl() { return scopedById("slash-menu"); }
    function liveAiPanelEl() { return scopedById("ai-panel"); }
    function liveSidebarEl() { return scopedById("paper-sidebar"); }

    let editor = null;
    let title = null;
    let slashMenu = null;
    let aiPanel = null;
    let sidebar = null;
    let documentRevision = 0;
    let lastPersisted = "";
    let autosaveTimer = null;
    let instanceActive = true;
    let initialized = false;
    let bootQueued = false;
    let openRequestSeq = 0;
    let pendingOpenId = "";
    let pendingApply = null;
    let lastAppliedDoc = null;
    let liveDraft = null;
    let lastSaveStatus = null;
    let cleanups = [];
    let timerIds = new Set();

    function isConnectedNode(node) {
        if (!node || node.nodeType !== 1) return false;
        if (typeof node.isConnected === "boolean") return node.isConnected;
        const doc = node.ownerDocument || (typeof document !== "undefined" ? document : null);
        if (doc && typeof doc.contains === "function") {
            try { return doc.contains(node); } catch (error) { return false; }
        }
        return true;
    }

    function isHiddenNode(node) {
        let cur = node;
        while (cur && cur.nodeType === 1) {
            if (cur.hidden === true) return true;
            if (cur.getAttribute) {
                if (cur.getAttribute("hidden") !== null) return true;
                if (cur.getAttribute("aria-hidden") === "true") return true;
            }
            if (cur.classList && typeof cur.classList.contains === "function" &&
                cur.classList.contains("hidden")) return true;
            if (cur.style && (cur.style.display === "none" || cur.style.visibility === "hidden")) return true;
            cur = cur.parentElement || cur.parentNode;
        }
        return false;
    }

    function isVisibleNode(node) {
        return isConnectedNode(node) && !isHiddenNode(node);
    }

    function livePaperRoot() {
        const roots = [];
        const add = function (node) {
            if (!isConnectedNode(node) || roots.indexOf(node) >= 0) return;
            if (node.querySelector || node.id === "paper-app") roots.push(node);
        };
        if (typeof document !== "undefined" && document) {
            if (document.querySelectorAll) {
                let list = [];
                try { list = Array.from(document.querySelectorAll("#paper-app")); } catch (error) { list = []; }
                list.forEach(add);
            }
            if (!roots.length && document.getElementById) add(document.getElementById("paper-app"));
        }
        if (!roots.length && moduleRoot && moduleRoot !== document) {
            if (moduleRoot.id === "paper-app") add(moduleRoot);
            else if (moduleRoot.querySelector) add(moduleRoot.querySelector("#paper-app"));
        }
        const visible = roots.filter(function (root) { return isVisibleNode(root); });
        if (!visible.length) return null;
        if (visible.length === 1) return visible[0];
        let preferred = null;
        if (moduleRoot && moduleRoot !== document && typeof moduleRoot.contains === "function") {
            visible.forEach(function (root) {
                if (root === moduleRoot || moduleRoot.contains(root)) preferred = root;
            });
        }
        return preferred || visible[visible.length - 1];
    }

    function isInstanceActive() {
        if (!instanceActive) return false;
        if (moduleRoot && moduleRoot !== document && !isConnectedNode(moduleRoot)) return false;
        return true;
    }

    function listen(target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, options);
        cleanups.push(function () { target.removeEventListener(type, handler, options); });
    }

    function later(fn, delay) {
        const id = setTimeout(function () {
            timerIds.delete(id);
            if (!isInstanceActive()) return;
            fn();
        }, delay);
        timerIds.add(id);
        return id;
    }

    function clearLater(id) {
        if (id == null) return;
        clearTimeout(id);
        timerIds.delete(id);
    }

    function teardown() {
        instanceActive = false;
        if (autosaveTimer) clearLater(autosaveTimer);
        autosaveTimer = null;
        timerIds.forEach(function (id) { clearTimeout(id); });
        timerIds.clear();
        while (cleanups.length) {
            const remove = cleanups.pop();
            try { remove(); } catch (error) { /* already detached */ }
        }
    }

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
        const root = liveEditorEl();
        if (!range || !range.startContainer || !root) return null;
        if (!root.contains(range.startContainer)) return null;
        if (range.endContainer && !root.contains(range.endContainer)) return null;
        return range;
    }

    function scheduleBoot() {
        if (bootQueued || initialized || !isInstanceActive()) return;
        bootQueued = true;
        later(function () {
            bootQueued = false;
            boot();
        }, 50);
    }

    function boot() {
        if (!isInstanceActive() || initialized) return;
        const liveEditor = liveEditorEl();
        if (!liveEditor) { scheduleBoot(); return; }
        init(liveEditor);
    }

    function init(editorArg) {
        if (initialized) {
            if (typeof app.reconcile === "function") app.reconcile();
            return;
        }
        initialized = true;
        editor = liveEditorEl() || (editorArg && isVisibleNode(editorArg) ? editorArg : null);
        title = liveTitleEl();
        slashMenu = liveSlashMenuEl();
        aiPanel = liveAiPanelEl();
        sidebar = liveSidebarEl();

        function titleValue(node) {
            if (!node) return "";
            if (typeof node.innerText === "string") return node.innerText.trim();
            return typeof node.textContent === "string" ? node.textContent.trim() : "";
        }

        function eventTouchesPaper(event) {
            const target = event && event.detail && event.detail.target;
            if (!target) return false;
            const root = livePaperRoot();
            if (target === document || target === document.body) return true;
            if (moduleRoot && moduleRoot !== document &&
                (target === moduleRoot || (moduleRoot.contains && moduleRoot.contains(target)))) return true;
            if (!root) return !moduleRoot || moduleRoot === document || target === moduleRoot ||
                (target.contains && target.contains(moduleRoot));
            if (target === root) return true;
            if (typeof root.contains === "function" && root.contains(target)) return true;
            return !!(typeof target.contains === "function" && target.contains(root));
        }

        function captureLiveDraft() {
            const liveEditor = liveEditorEl();
            if (!liveEditor) return null;
            const root = livePaperRoot();
            const id = root ? root.getAttribute("data-note-id") || "" : "";
            if (!id) return null;
            liveDraft = {
                id: id,
                title: titleValue(liveTitleEl()),
                content: liveEditor.innerHTML,
                revision: documentRevision,
            };
            lastAppliedDoc = null;
            return liveDraft;
        }

        function onPaperInput(event) {
            if (!isInstanceActive()) return;
            const target = event && event.target;
            const liveEditor = liveEditorEl();
            if (liveEditor && (target === liveEditor ||
                (liveEditor.contains && liveEditor.contains(target)))) {
                documentRevision += 1;
                updateWordCount();
                captureLiveDraft();
                scheduleAutosave();
                const menu = liveSlashMenuEl();
                const range = selectionInsideEditor();
                if (!range) {
                    if (menu && !menu.classList.contains("hidden")) hideSlashMenu();
                    return;
                }
                if (menu && !menu.classList.contains("hidden")) {
                    if (slashTrigger) updateSlashFilter(range);
                    else hideSlashMenu();
                    return;
                }
                const caret = caretTextPosition(range, liveEditor);
                if (!caret) return;
                const value = nodeText(caret.node);
                if (caret.offset > 0 && value.charAt(caret.offset - 1) === "/") {
                    slashTrigger = {
                        editor: liveEditor,
                        node: caret.node,
                        startOffset: caret.offset - 1,
                        endOffset: caret.offset,
                        prefix: value.slice(0, caret.offset - 1),
                        suffix: value.slice(caret.offset),
                        text: "/",
                        range: makeTextRange(caret.node, caret.offset - 1, caret.offset),
                    };
                    showSlashMenu(range, liveEditor);
                }
                return;
            }
            const liveTitle = liveTitleEl();
            if (liveTitle && (target === liveTitle ||
                (liveTitle.contains && liveTitle.contains(target)))) {
                documentRevision += 1;
                captureLiveDraft();
                scheduleAutosave();
            }
        }

        function onPaperKeydown(event) {
            if (!isInstanceActive()) return;
            const liveEditor = liveEditorEl();
            if (!liveEditor) return;
            const target = event && event.target;
            if (!(target === liveEditor ||
                (liveEditor.contains && liveEditor.contains(target)))) return;
            const menu = liveSlashMenuEl();
            if (menu && !menu.classList.contains("hidden")) {
                if (event.key === "Escape") {
                    hideSlashMenu();
                    event.preventDefault();
                } else if (event.key === "Enter") {
                    const selected = menu.querySelector(".slash-item.selected");
                    if (selected) {
                        executeSlashCommand(selected.dataset.cmd);
                        event.preventDefault();
                    } else hideSlashMenu();
                } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                    navigateSlashMenu(event.key === "ArrowDown" ? 1 : -1);
                    event.preventDefault();
                }
            }
            if (event.ctrlKey || event.metaKey) {
                switch (String(event.key || "").toLowerCase()) {
                    case "b":
                        event.preventDefault();
                        gbFormat("bold");
                        break;
                    case "i":
                        event.preventDefault();
                        gbFormat("italic");
                        break;
                    case "u":
                        event.preventDefault();
                        gbFormat("underline");
                        break;
                    case "s":
                        event.preventDefault();
                        saveDocument();
                        break;
                }
            }
        }

        function onPaperBeforeSwap(event) {
            if (!isInstanceActive() || !eventTouchesPaper(event)) return;
            captureLiveDraft();
        }

        function onPaperAfterSwap(event) {
            if (!isInstanceActive()) return;
            if (event && !eventTouchesPaper(event)) return;
            reconcile();
        }

        function showSlashMenu(range, liveEditor) {
            const menu = liveSlashMenuEl();
            if (!menu) return;
            const ed = liveEditor || liveEditorEl();
            if (!ed) return;
            const rect = typeof range.getBoundingClientRect === "function"
                ? range.getBoundingClientRect()
                : { bottom: 0, left: 0 };
            const editorRect = typeof ed.getBoundingClientRect === "function"
                ? ed.getBoundingClientRect()
                : { top: 0, left: 0 };

            menu.style.top =
                rect.bottom - editorRect.top + ed.scrollTop + 8 + "px";
            menu.style.left = rect.left - editorRect.left + "px";
            filterSlashMenu("");
            menu.classList.remove("hidden");
        }

        function hideSlashMenu() {
            const menu = liveSlashMenuEl();
            if (menu) menu.classList.add("hidden");
            if (slashMenu) slashMenu.classList.add("hidden");
            slashTrigger = null;
        }

        function filterSlashMenu(filter) {
            const menu = liveSlashMenuEl() || slashMenu;
            if (!menu) return;
            const items = menu.querySelectorAll(".slash-item");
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
            const liveEditor = liveEditorEl();
            if (!trigger || !liveEditor || trigger.editor !== liveEditor || !trigger.node ||
                !liveEditor.contains(trigger.node)) {
                hideSlashMenu();
                return;
            }
            const caret = caretTextPosition(range, liveEditor);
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
            const menu = liveSlashMenuEl() || slashMenu;
            if (!menu) return;
            const items = Array.from(
                menu.querySelectorAll(".slash-item"),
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
            const liveEditor = liveEditorEl();
            if (!trigger || !liveEditor || trigger.editor !== liveEditor || !trigger.node ||
                !liveEditor.contains(trigger.node)) return false;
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
                if (typeof liveEditor.focus === "function") liveEditor.focus({ preventScroll: true });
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
            const liveEditor = liveEditorEl();
            if (!liveEditor) return;
            const originalStyle = liveEditor.getAttribute("style");
            liveEditor.style.setProperty("white-space", "pre-wrap");
            try {
                gbFormat("insertHTML", html);
            } finally {
                if (originalStyle === null) liveEditor.removeAttribute("style");
                else liveEditor.setAttribute("style", originalStyle);
            }
        }

        function insertImage() {
            const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            const savedRange = selection && selection.rangeCount && typeof selection.getRangeAt(0).cloneRange === "function"
                ? selection.getRangeAt(0).cloneRange()
                : null;
            function restoreDraftCaret() {
                const liveEditor = liveEditorEl();
                if (!savedRange || !liveEditor || !liveEditor.contains(savedRange.startContainer)) return;
                const sel = typeof window.getSelection === "function" ? window.getSelection() : null;
                if (!sel) return;
                try {
                    if (typeof liveEditor.focus === "function") liveEditor.focus({ preventScroll: true });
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
            const panel = liveAiPanelEl() || aiPanel;
            if (panel) panel.classList.remove("hidden");
        }

        function updateWordCount() {
            const liveEditor = liveEditorEl();
            const text = liveEditor ? (liveEditor.innerText || "") : "";
            const words = text
                .trim()
                .split(/\s+/)
                .filter((w) => w.length > 0).length;
            const chars = text.length;

            const wordEl = scopedById("word-count");
            const charEl = scopedById("char-count");

            if (wordEl) {
                wordEl.textContent = paperText("paper-word-count", words + " words", { count: words });
            }
            if (charEl) {
                charEl.textContent = paperText("paper-char-count", chars + " characters", { count: chars });
            }
        }

        function paperText(key, fallback, params) {
            if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
            if (window.i18n && window.i18n.loaded) return window.i18n.t(key, params);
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
                const liveEditor = liveEditorEl();
                const liveTitle = liveTitleEl();
                let id = documentId();
                let content = "";
                let draftTitle = "";
                if (liveEditor) {
                    content = liveEditor.innerHTML;
                    draftTitle = titleValue(liveTitle);
                } else if (liveDraft && liveDraft.id) {
                    id = liveDraft.id;
                    content = liveDraft.content || "";
                    draftTitle = liveDraft.title || "";
                } else {
                    return false;
                }
                const draft = {
                    content: content,
                    title: draftTitle,
                    at: Date.now(),
                };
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
                const liveEditor = liveEditorEl();
                if (!liveEditor) return false;
                const raw = localStorage.getItem("gb-paper-local:" + id);
                if (!raw) return false;
                const draft = JSON.parse(raw);
                if (!draft || typeof draft.content !== "string" ||
                    (!draft.content && !(draft.title && String(draft.title).trim()))) return false;
                const appRoot = scopedById("paper-app");
                if (appRoot) appRoot.setAttribute("data-note-id", id);
                try { localStorage.setItem("gb-paper-active-id", id); } catch (error) { /* storage disabled */ }
                const liveTitle = liveTitleEl();
                if (liveTitle && draft.title) liveTitle.textContent = draft.title;
                liveEditor.innerHTML = safeLocalDraftHtml(draft.content);
                if (typeof Event === "function") {
                    liveEditor.dispatchEvent(new Event("input", { bubbles: true }));
                } else {
                    documentRevision += 1;
                    updateWordCount();
                    scheduleAutosave();
                }
                const status = scopedById("save-status");
                if (status) {
                    status.textContent = paperText("paper-local-restored", "Local draft restored — not yet saved");
                    status.className = "status-item save-status error";
                    status.setAttribute("data-state", "error");
                    status.onclick = saveDocument;
                    lastSaveStatus = { state: "error", label: status.textContent, retry: saveDocument, title: "" };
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

        function contentLooksHtml(content) {
            // #4761 — contenteditable can start with a bare text node followed
            // by block/inline tags (for example `Heading<div>...</div>`). Any
            // real tag sequence marks the payload as HTML; plain comparisons
            // such as `2 < 3` stay escaped text.
            return /<\/?[a-z][a-z0-9-]*(?:\s[^<>]*?)?\/?>/i.test(String(content || ""));
        }

        function escapePaperHtml(value) {
            return String(value || "")
                .replace(/&/g, "&amp;")
                .replace(/</g, "&lt;")
                .replace(/>/g, "&gt;")
                .replace(/"/g, "&quot;")
                .replace(/'/g, "&#39;");
        }

        function safePaperHtml(html) {
            const value = String(html || "");
            if (window.GBSanitize && typeof window.GBSanitize.html === "function") {
                return window.GBSanitize.html(value);
            }
            // No shared sanitizer loaded: never inject raw stored markup.
            return escapePaperHtml(value);
        }

        function normalizePaperHtml(html) {
            const clean = safePaperHtml(html);
            if (typeof document === "undefined" || !document ||
                typeof document.createElement !== "function") return clean;
            const holder = document.createElement("div");
            holder.innerHTML = clean;
            const children = Array.prototype.slice.call(holder.childNodes || []);
            const hasElement = children.some(function (node) { return node.nodeType === 1; });
            const hasBareText = children.some(function (node) {
                return node.nodeType === 3 && String(node.nodeValue || "").trim().length > 0;
            });
            if (!hasElement || !hasBareText) return holder.innerHTML;
            const normalized = document.createElement("div");
            let paragraph = null;
            children.forEach(function (node) {
                if (node.nodeType === 1) {
                    paragraph = null;
                    normalized.appendChild(node.cloneNode(true));
                    return;
                }
                if (node.nodeType !== 3) return;
                const text = String(node.nodeValue || "");
                if (!text.trim()) return;
                if (!paragraph) {
                    paragraph = document.createElement("p");
                    normalized.appendChild(paragraph);
                }
                paragraph.appendChild(document.createTextNode(text));
            });
            return normalized.innerHTML;
        }

        function paperContentHtml(content) {
            const value = String(content || "");
            if (contentLooksHtml(value)) return normalizePaperHtml(value);
            if (typeof window.__gbPaperMarkdown === "function") return window.__gbPaperMarkdown(value);
            const escaped = value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
            return "<p>" + escaped.split(/\r?\n/).join("<br>") + "</p>";
        }

        function currentTitle() {
            const value = titleValue(liveTitleEl());
            return value || paperText("paper-untitled", "Untitled");
        }

        function newId() {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return window.crypto.randomUUID();
            }
            return "note-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
        }

        function applySaveStatusRecord(node, record) {
            if (!node || !record) return;
            const state = record.state;
            node.className = "status-item save-status " +
                (state === "saved" ? "saved" : state === "syncing" ? "saving" : "error");
            node.setAttribute("data-state", state);
            node.textContent = record.label;
            node.title = record.title || "";
            node.onclick = record.retry || null;
        }

        function setSaveStatus(state, label, retry, titleHint) {
            lastSaveStatus = {
                state: state,
                label: label,
                retry: retry || null,
                title: titleHint || "",
            };
            const status = scopedById("save-status");
            if (status) applySaveStatusRecord(status, lastSaveStatus);
        }

        function setSaveFailure(local) {
            setSaveStatus(
                "error",
                local
                    ? paperText("paper-save-offline", "Saved locally — retry when online")
                    : paperText("paper-save-failed", "Not saved — retry"),
                saveDocument,
                paperText("paper-save-retry-hint", "Click to retry saving")
            );
        }

        function setActiveItem(id) {
            const host = liveSidebarEl() || document;
            const items = host.querySelectorAll ? host.querySelectorAll(".paper-item") : [];
            Array.prototype.forEach.call(items, function (item) {
                item.classList.toggle("is-active", item.getAttribute("data-id") === id);
            });
        }

        function updateLastEdited(updatedAt) {
            const node = scopedById("last-edited");
            if (!node) return;
            const date = updatedAt ? new Date(updatedAt) : new Date();
            const time = isNaN(date.getTime())
                ? new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
                : date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
            node.textContent = paperText("paper-last-edited", "Last edited: {time}", { time: time });
        }

        function renderDocument(doc) {
            if (!doc || !doc.id) return false;
            const appRoot = scopedById("paper-app");
            if (appRoot) appRoot.setAttribute("data-note-id", doc.id);
            const liveEditor = liveEditorEl();
            const liveTitle = liveTitleEl();
            if (!liveEditor) {
                pendingApply = { doc: doc };
                return false;
            }
            pendingApply = null;
            if (liveTitle) liveTitle.textContent = doc.title || paperText("paper-untitled", "Untitled");
            liveEditor.innerHTML = paperContentHtml(doc.content || "");
            documentRevision = 0;
            lastPersisted = JSON.stringify({ title: currentTitle(), content: liveEditor.innerHTML });
            lastAppliedDoc = doc;
            liveDraft = {
                id: doc.id,
                title: titleValue(liveTitle),
                content: liveEditor.innerHTML,
                revision: 0,
            };
            updateWordCount();
            updateLastEdited(doc.updated_at);
            setSaveStatus("saved", paperText("paper-saved", "Saved"));
            setActiveItem(doc.id);
            hideSlashMenu();
            const response = scopedById("ai-response");
            if (response) response.classList.add("hidden");
            const aiInput = scopedById("selected-text-input");
            if (aiInput) aiInput.value = "";
            return true;
        }

        function applyDocument(doc) {
            openRequestSeq += 1;
            pendingOpenId = "";
            return renderDocument(doc);
        }

        function openDocument(id) {
            if (!id) return Promise.resolve(null);
            openRequestSeq += 1;
            const seq = openRequestSeq;
            pendingOpenId = id;
            pendingApply = null;
            return fetch("/api/ui/paper/" + encodeURIComponent(id), {
                method: "GET",
                headers: { Accept: "application/json" },
                credentials: "same-origin",
            }).then(function (resp) {
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                return resp.json();
            }).then(function (doc) {
                if (!isInstanceActive() || seq !== openRequestSeq) return null;
                pendingOpenId = "";
                renderDocument(doc);
                return doc;
            }).catch(function (error) {
                if (seq === openRequestSeq) pendingOpenId = "";
                console.warn("[paper] open failed:", error);
                if (seq === openRequestSeq) {
                    setSaveStatus("error", paperText("paper-load-failed", "Could not load documents."));
                }
                return null;
            });
        }

        function refreshList() {
            const list = scopedById("paper-list");
            if (!list) return;
            if (window.htmx && typeof window.htmx.ajax === "function") {
                window.htmx.ajax("GET", "/api/ui/paper/list", { target: list, swap: "innerHTML" });
                return;
            }
            fetch("/api/ui/paper/list", { credentials: "same-origin" })
                .then(function (resp) { return resp.ok ? resp.text() : ""; })
                .then(function (html) {
                    if (!html) return;
                    const liveList = scopedById("paper-list");
                    if (!liveList) return;
                    liveList.innerHTML = html;
                    if (window.gbTranslations && typeof window.gbTranslations.translatePage === "function") {
                        window.gbTranslations.translatePage();
                    }
                    openFirstIfNeeded();
                })
                .catch(function (error) { console.warn("[paper] list refresh failed:", error); });
        }

        function openFirstIfNeeded() {
            const appRoot = scopedById("paper-app");
            if (appRoot && appRoot.getAttribute("data-note-id")) return;
            if (pendingOpenId || pendingApply) return;
            const liveEditor = liveEditorEl();
            if (liveEditor && (liveEditor.innerText || "").trim()) return;
            const host = liveSidebarEl() || document;
            const first = host.querySelector ? host.querySelector(".paper-item[data-id]") : null;
            if (first) openDocument(first.getAttribute("data-id"));
        }

        function createDocument(endpoint) {
            openRequestSeq += 1;
            const seq = openRequestSeq;
            pendingOpenId = "";
            pendingApply = null;
            return fetch(endpoint, {
                method: "POST",
                headers: { Accept: "application/json" },
                credentials: "same-origin",
            }).then(function (resp) {
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                return resp.json();
            }).then(function (doc) {
                if (!isInstanceActive() || seq !== openRequestSeq) return null;
                renderDocument(doc);
                refreshList();
                return doc;
            }).catch(function (error) {
                console.warn("[paper] create failed:", error);
                setSaveStatus("error", paperText("paper-save-failed", "Not saved — retry"), saveDocument);
                return null;
            });
        }

        function scheduleAutosave() {
            if (autosaveTimer) clearLater(autosaveTimer);
            autosaveTimer = later(function () {
                autosaveTimer = null;
                autosaveDocument();
            }, 3500);
        }

        function autosaveDocument() {
            if (!isInstanceActive()) return;
            const liveEditor = liveEditorEl();
            if (!liveEditor) {
                const local = persistLocalDraft();
                setSaveFailure(local);
                return;
            }
            const saveId = documentId();
            const saveTitle = currentTitle();
            const saveContent = liveEditor.innerHTML;
            const snapshot = JSON.stringify({ title: saveTitle, content: saveContent });
            if (snapshot === lastPersisted && scopedById("paper-app") && scopedById("paper-app").getAttribute("data-note-id")) {
                return;
            }
            const saveRevision = documentRevision;
            setSaveStatus("syncing", paperText("paper-saving", "Saving..."));
            fetch("/api/ui/paper/autosave", {
                method: "POST",
                headers: { "Content-Type": "application/json", Accept: "application/json" },
                credentials: "same-origin",
                body: JSON.stringify({ id: saveId, title: saveTitle, content: saveContent }),
            }).then(function (resp) {
                if (!isInstanceActive()) return;
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                if (saveOwner !== paperOwnerToken()) return;
                lastPersisted = snapshot;
                if (saveRevision !== documentRevision) {
                    scheduleAutosave();
                    return;
                }
                const currentEditor = liveEditorEl();
                if (!currentEditor || currentEditor !== liveEditor ||
                    currentEditor.innerHTML !== saveContent || currentTitle() !== saveTitle) {
                    captureLiveDraft();
                    const local = persistLocalDraft();
                    setSaveFailure(local);
                    return;
                }
                lastPersisted = snapshot;
                setSaveStatus("saved", paperText("paper-saved", "Saved"));
                refreshList();
            }).catch(function (error) {
                if (!isInstanceActive()) return;
                console.warn("[paper] autosave failed:", error);
                const local = persistLocalDraft();
                setSaveFailure(local);
            });
        }

        function saveDocument() {
            if (!isInstanceActive()) return;
            const status = scopedById("save-status");
            if (!status) return;
            const saveOwner = paperOwnerToken();
            const saveRevision = documentRevision;
            if (autosaveTimer) {
                clearLater(autosaveTimer);
                autosaveTimer = null;
            }
            const liveEditor = liveEditorEl();
            if (!liveEditor) {
                const local = persistLocalDraft();
                setSaveFailure(local);
                return;
            }
            const saveId = documentId();
            const saveTitle = currentTitle();
            const saveContent = liveEditor.innerHTML;
            const snapshot = JSON.stringify({ title: saveTitle, content: saveContent });
            const verifyEditor = liveEditorEl();
            if (!verifyEditor || verifyEditor !== liveEditor ||
                verifyEditor.innerHTML !== saveContent || currentTitle() !== saveTitle) {
                captureLiveDraft();
                const local = persistLocalDraft();
                setSaveFailure(local);
                return;
            }
            captureLiveDraft();
            setSaveStatus("syncing", paperText("paper-saving", "Saving..."));

            // #3362 — only a 2xx response is an acknowledged write.
            fetch("/api/ui/paper/save", {
                method: "POST",
                headers: { "Content-Type": "application/json", Accept: "application/json" },
                credentials: "same-origin",
                body: JSON.stringify({
                    id: saveId,
                    title: saveTitle,
                    content: saveContent,
                }),
            }).then(function (resp) {
                if (!isInstanceActive()) return;
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                if (saveOwner !== paperOwnerToken()) return;
                if (saveRevision !== documentRevision) {
                    lastPersisted = snapshot;
                    captureLiveDraft();
                    persistLocalDraft();
                    lastSaveStatus = {
                        state: "stale",
                        label: paperText("paper-save-offline", "Saved locally — retry when online"),
                        retry: saveDocument,
                        title: "",
                    };
                    applySaveStatusRecord(scopedById("save-status"), lastSaveStatus);
                    return;
                }
                const currentEditor = liveEditorEl();
                if (!currentEditor || currentEditor !== liveEditor ||
                    currentEditor.innerHTML !== saveContent || currentTitle() !== saveTitle) {
                    captureLiveDraft();
                    const local = persistLocalDraft();
                    setSaveFailure(local);
                    return;
                }
                lastPersisted = snapshot;
                try { localStorage.removeItem("gb-paper-local:" + saveId); } catch (error) { /* storage disabled */ }
                forgetLocalDraft(saveId);
                try { localStorage.removeItem("gb-paper-active-id"); } catch (error) { /* storage disabled */ }
                setSaveStatus("saved", paperText("paper-saved", "Saved"));
                updateLastEdited(null);
                refreshList();
            }).catch(function (error) {
                if (!isInstanceActive()) return;
                if (saveOwner !== paperOwnerToken()) return;
                console.warn("[paper] save failed:", error);
                // #3506 — a failed write keeps the note and the selection and is
                // labelled as a local copy; the retry reads the same editor DOM.
                const local = persistLocalDraft();
                setSaveFailure(local);
            });
        }

        function ownsNode(node) {
            if (!node) return false;
            const root = livePaperRoot();
            if (!root) return false;
            if (root === node) return true;
            if (typeof root.contains === "function" && root.contains(node)) return true;
            return !!(moduleRoot && moduleRoot !== document &&
                typeof moduleRoot.contains === "function" && moduleRoot.contains(node));
        }

        function bindDelegated() {
            listen(document, "click", function (event) {
                if (!isInstanceActive()) return;
                const target = event.target;
                if (!target || !target.closest) return;
                const item = target.closest("[data-paper-open]");
                if (item && ownsNode(item)) {
                    event.preventDefault();
                    openDocument(item.getAttribute("data-id"));
                    return;
                }
                const newButton = target.closest("[data-paper-new]");
                if (newButton && ownsNode(newButton)) {
                    event.preventDefault();
                    createDocument("/api/ui/paper/new");
                    return;
                }
                const templateButton = target.closest("[data-paper-template]");
                if (templateButton && ownsNode(templateButton)) {
                    event.preventDefault();
                    const name = templateButton.getAttribute("data-paper-template") || "blank";
                    createDocument("/api/ui/paper/template/" + encodeURIComponent(name));
                }
            });
            listen(document, "keydown", function (event) {
                if (!isInstanceActive()) return;
                if (event.key !== "Enter" && event.key !== " ") return;
                const item = event.target && event.target.closest ? event.target.closest("[data-paper-open]") : null;
                if (!item || !ownsNode(item)) return;
                event.preventDefault();
                openDocument(item.getAttribute("data-id"));
            });
            listen(document, "htmx:afterSwap", function (event) {
                if (!isInstanceActive()) return;
                const target = event.detail && event.detail.target;
                if (!target || target.id !== "paper-list") return;
                if (window.gbTranslations && typeof window.gbTranslations.translatePage === "function") {
                    window.gbTranslations.translatePage();
                }
                openFirstIfNeeded();
            });
        }

        let initialLoadHandled = false;

        function ensureInitialLoad() {
            if (initialLoadHandled || !liveEditorEl()) return;
            initialLoadHandled = true;
            const restoredLocal = restoreLocalDraft();
            updateWordCount();
            if (!restoredLocal) {
                later(openFirstIfNeeded, 250);
            }
        }

        function toolbarContext() {
            return {
                editor: editor,
                sidebar: sidebar,
                aiPanel: aiPanel,
                slashMenu: slashMenu,
                getEditor: liveEditorEl,
                getTitle: liveTitleEl,
                getSidebar: liveSidebarEl,
                getAiPanel: liveAiPanelEl,
                getSlashMenu: liveSlashMenuEl,
                getRoot: livePaperRoot,
                hideSlashMenu: hideSlashMenu,
                executeSlashCommand: executeSlashCommand,
                insertTodo: insertTodo,
                insertTable: insertTable,
                insertImage: insertImage,
            };
        }

        function reconcile() {
            if (!isInstanceActive()) return;
            const previousEditor = editor;
            const nextEditor = liveEditorEl();
            const nextTitle = liveTitleEl();
            editor = nextEditor;
            title = nextTitle;
            slashMenu = liveSlashMenuEl();
            aiPanel = liveAiPanelEl();
            sidebar = liveSidebarEl();
            if (previousEditor !== nextEditor && slashTrigger) {
                slashTrigger = null;
                const menu = liveSlashMenuEl();
                if (menu) menu.classList.add("hidden");
            }
            if (pendingApply && nextEditor) {
                const doc = pendingApply.doc;
                pendingApply = null;
                renderDocument(doc);
            } else if (nextEditor && nextEditor !== previousEditor) {
                const root = scopedById("paper-app");
                const rootId = root ? root.getAttribute("data-note-id") || "" : "";
                if (liveDraft && liveDraft.id && rootId === liveDraft.id) {
                    if (nextEditor.innerHTML !== liveDraft.content) {
                        nextEditor.innerHTML = liveDraft.content;
                    }
                    if (nextTitle && liveDraft.title && titleValue(nextTitle) !== liveDraft.title) {
                        nextTitle.textContent = liveDraft.title;
                    }
                } else if (lastAppliedDoc && lastAppliedDoc.id === rootId) {
                    renderDocument(lastAppliedDoc);
                }
            }
            if (nextEditor) updateWordCount();
            if (lastSaveStatus) {
                const status = scopedById("save-status");
                if (status) applySaveStatusRecord(status, lastSaveStatus);
            }
            ensureInitialLoad();
            if (!initialized) {
                boot();
                return;
            }
            if (typeof app.bindToolbar === "function") app.bindToolbar(toolbarContext());
        }

        listen(document, "input", onPaperInput);
        listen(document, "keydown", onPaperKeydown);
        listen(document, "htmx:beforeSwap", onPaperBeforeSwap);
        listen(document, "htmx:afterSwap", onPaperAfterSwap);
        listen(document, "htmx:afterSettle", onPaperAfterSwap);

        bindDelegated();

        if (typeof app.bindToolbar === "function") app.bindToolbar(toolbarContext());

        ensureInitialLoad();
        app.saveDocument = saveDocument;
        app.persistLocalDraft = persistLocalDraft;
        app.openDocument = openDocument;
        app.applyDocument = applyDocument;
        app.refreshList = refreshList;
        app.newId = newId;
        app.scheduleAutosave = scheduleAutosave;
        app.setSaveStatus = setSaveStatus;
        app.reconcile = reconcile;
        app.captureDraft = captureLiveDraft;
        app.getRoot = livePaperRoot;
        app.getElementById = scopedById;
        app.getActiveDocumentId = function () {
            const root = scopedById("paper-app");
            return root ? root.getAttribute("data-note-id") || "" : "";
        };
        app.getEditor = liveEditorEl;
        app.getTitle = liveTitleEl;
        app.getTitleText = currentTitle;
        app.getContent = function () {
            const liveEditor = liveEditorEl();
            return liveEditor ? liveEditor.innerHTML : "";
        };
        app.setContent = function (html) {
            const liveEditor = liveEditorEl();
            if (!liveEditor) return false;
            liveEditor.innerHTML = safePaperHtml(html);
            captureLiveDraft();
            updateWordCount();
            return true;
        };

        function dispose() {
            app.__teardown = null;
            if (app.__instance === instance) app.__instance = null;
        }
        app.__dispose = dispose;
    }

    const instance = {};
    app.__instance = instance;
    app.__teardown = teardown;
    Object.assign(app, { boot: boot, init: init, teardown: teardown });
})(window.__gbPaper = window.__gbPaper || {});
