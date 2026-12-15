
if (window.GBAppLifecycle) GBAppLifecycle.begin("paper");

(function (app) {
    let editor = null;
    let title = null;
    let slashMenu = null;
    let aiPanel = null;
    let sidebar = null;
    let documentRevision = 0;

    let slashPosition = null;

    function boot() {
        const editor = document.getElementById("editor-content");
        if (!editor) { setTimeout(boot, 100); return; }
        init(editor);
    }

    function init(editorArg) {
        editor = editorArg;
        title = document.getElementById("paper-title");
        slashMenu = document.getElementById("slash-menu");
        aiPanel = document.getElementById("ai-panel");
        sidebar = document.getElementById("paper-sidebar");

        editor.addEventListener("input", function (e) {
            documentRevision += 1;
            updateWordCount();

            const selection = window.getSelection();
            const range = selection.getRangeAt(0);
            const text = range.startContainer.textContent || "";
            const cursorPos = range.startOffset;

            if (text[cursorPos - 1] === "/") {
                showSlashMenu(range);
            } else if (slashMenu && !slashMenu.classList.contains("hidden")) {
                const slashIndex = text.lastIndexOf("/");
                if (slashIndex >= 0 && cursorPos > slashIndex) {
                    const filter = text
                        .substring(slashIndex + 1, cursorPos)
                        .toLowerCase();
                    filterSlashMenu(filter);
                }
            }
        });

        if (title) {
            title.addEventListener("input", function () {
                documentRevision += 1;
            });
        }

        editor.addEventListener("keydown", function (e) {
            if (!slashMenu.classList.contains("hidden")) {
                if (e.key === "Escape") {
                    hideSlashMenu();
                    e.preventDefault();
                } else if (e.key === "Enter") {
                    const selected =
                        slashMenu.querySelector(".slash-item.selected") ||
                        slashMenu.querySelector(".slash-item");
                    if (selected) {
                        executeSlashCommand(selected.dataset.cmd);
                        e.preventDefault();
                    }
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
            const rect = range.getBoundingClientRect();
            const editorRect = editor.getBoundingClientRect();

            slashMenu.style.top =
                rect.bottom - editorRect.top + editor.scrollTop + 8 + "px";
            slashMenu.style.left = rect.left - editorRect.left + "px";
            slashMenu.classList.remove("hidden");
            slashPosition = range.startOffset;
        }

        function hideSlashMenu() {
            slashMenu.classList.add("hidden");
            slashPosition = null;
        }

        function filterSlashMenu(filter) {
            const items = slashMenu.querySelectorAll(".slash-item");
            let firstVisible = null;

            items.forEach((item) => {
                const label = item
                    .querySelector(".slash-label")
                    .textContent.toLowerCase();
                const matches = label.includes(filter);
                item.style.display = matches ? "flex" : "none";
                if (matches && !firstVisible) firstVisible = item;
            });

            items.forEach((item) => item.classList.remove("selected"));
            if (firstVisible) firstVisible.classList.add("selected");
        }

        function navigateSlashMenu(direction) {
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

            items[next]?.classList.add("selected");
            items[next]?.scrollIntoView({ block: "nearest" });
        }

        function executeSlashCommand(cmd) {
            hideSlashMenu();

            const selection = window.getSelection();
            const range = selection.getRangeAt(0);
            const text = range.startContainer.textContent;
            const slashIndex = text.lastIndexOf("/");

            if (slashIndex >= 0) {
                range.startContainer.textContent =
                    text.substring(0, slashIndex) +
                    text.substring(range.startOffset);
                range.setStart(range.startContainer, slashIndex);
                range.collapse(true);
                selection.removeAllRanges();
                selection.addRange(range);
            }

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
        `;
            gbFormat("insertHTML", html);
        }

        function insertImage() {
            GBModal.prompt("Image URL", "", "Insert image", function (url) {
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
            const selectedText = window.getSelection().toString();
            document.getElementById("selected-text-input").value = selectedText;
            aiPanel.classList.remove("hidden");
        }

        function updateWordCount() {
            const text = editor.innerText || "";
            const words = text
                .trim()
                .split(/\s+/)
                .filter((w) => w.length > 0).length;
            const chars = text.length;

            const wordEl = document.getElementById("word-count");
            const charEl = document.getElementById("char-count");

            if (window.i18n && window.i18n.loaded) {
                wordEl.textContent = window.i18n.t("paper-word-count", {
                    count: words,
                });
                charEl.textContent = window.i18n.t("paper-char-count", {
                    count: chars,
                });
            } else {
                wordEl.textContent = words + " words";
                charEl.textContent = chars + " characters";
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
            const appRoot = document.getElementById("paper-app");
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

        function restoreLocalDraftById(id) {
            try {
                const raw = localStorage.getItem("gb-paper-local:" + id);
                if (!raw) return false;
                const draft = JSON.parse(raw);
                if (!draft || typeof draft.content !== "string" ||
                    (!draft.content && !(draft.title && String(draft.title).trim()))) return false;
                const appRoot = document.getElementById("paper-app");
                if (appRoot) appRoot.setAttribute("data-note-id", id);
                try { localStorage.setItem("gb-paper-active-id", id); } catch (error) { /* storage disabled */ }
                if (title && draft.title) title.innerText = draft.title;
                editor.innerHTML = draft.content;
                editor.dispatchEvent(new Event("input", { bubbles: true }));
                const status = document.getElementById("save-status");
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
            const host = document.querySelector(".paper-main") || document.getElementById("paper-app");
            if (!host || document.getElementById("paper-local-recovery")) return;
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
            const current = document.getElementById("paper-app");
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
            const status = document.getElementById("save-status");
            if (!status) return;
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
