
(function (app) {
    // #3673 — several app windows share one document. Modal dismissal must be
    // scoped to the window that owns this toolbar.
    function appScope(el) {
        return (el && el.closest &&
            (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
    }

    const moduleRoot = appScope(document.currentScript);

    function ownerRootFor(editor) {
        if (editor && editor.closest) {
            const scope = editor.closest('#paper-app, .paper-container, [data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app');
            if (scope) return scope;
        }
        return moduleRoot || document;
    }

    app.bindToolbar = function (ctx) {
        const { editor, sidebar, aiPanel, slashMenu, hideSlashMenu, executeSlashCommand, insertTodo, insertTable, insertImage } = ctx;
        const ownRoot = moduleRoot && moduleRoot !== document &&
            typeof moduleRoot.querySelector === "function" && moduleRoot.querySelector("#editor-content")
            ? moduleRoot
            : null;
        const scope = ownRoot || ownerRootFor(editor);
        const colorEditor = (scope && typeof scope.querySelector === "function" &&
            (scope.querySelector(".editor-content") || scope.querySelector("#editor-content"))) || editor;
        const query = function (selector) {
            if (scope && typeof scope.querySelector === "function") return scope.querySelector(selector);
            return document.querySelector ? document.querySelector(selector) : null;
        };
        const queryAll = function (selector) {
            if (scope && typeof scope.querySelectorAll === "function") return scope.querySelectorAll(selector);
            return document.querySelectorAll ? document.querySelectorAll(selector) : [];
        };

        // #4489 — bind only the buttons owned by this Paper toolbar. A
        // document-wide selector also bound Docs toolbars and Paper's own
        // slash-menu items, dispatching every slash command twice and acting
        // on another window.
        const toolbar = query("#editor-toolbar") || query(".editor-toolbar");
        const toolbarButtons = toolbar && typeof toolbar.querySelectorAll === "function"
            ? Array.from(toolbar.querySelectorAll("[data-cmd]"))
            : [];
        toolbarButtons.forEach((btn) => {
            btn.addEventListener("click", function () {
                const cmd = this.dataset.cmd;
                // #3506 — a toolbar click must act on the selection the writer
                // made, not on the collapsed caret the button leaves behind.
                if (window.PaperActions && window.PaperActions.restore) window.PaperActions.restore();
                switch (cmd) {
                    case "bold":
                        gbFormat("bold");
                        break;
                    case "italic":
                        gbFormat("italic");
                        break;
                    case "underline":
                        gbFormat("underline");
                        break;
                    case "strikethrough":
                        gbFormat("strikeThrough");
                        break;
                    case "highlight":
                        gbFormat("hiliteColor", "#ffff00");
                        break;
                    case "alignLeft":
                        gbFormat("justifyLeft");
                        break;
                    case "alignCenter":
                        gbFormat("justifyCenter");
                        break;
                    case "alignRight":
                        gbFormat("justifyRight");
                        break;
                    case "bulletList":
                        gbFormat("insertUnorderedList");
                        break;
                    case "numberedList":
                        gbFormat("insertOrderedList");
                        break;
                    case "todoList":
                        insertTodo();
                        break;
                    case "link":
                        GBModal.prompt("Link URL", "", "Insert link", function (url) {
                            if (!url) return;
                            const safe = String(url).trim();
                            if (!/^https?:\/\//i.test(safe)) {
                                GBModal.alert((typeof window.gbT === "function" ? window.gbT("paper-link-scheme-invalid", "Links must start with http:// or https://") : "Links must start with http:// or https://"));
                                return;
                            }
                            gbFormat("createLink", safe);
                        });
                        break;
                    case "image":
                        insertImage();
                        break;
                    case "table":
                        insertTable();
                        break;
                    case "code":
                        gbFormat("formatBlock", "pre");
                        break;
                    case "quote":
                        gbFormat("formatBlock", "blockquote",);
                        break;
                    case "undo":
                        gbFormat("undo");
                        break;
                    case "redo":
                        gbFormat("redo");
                        break;
                }
                // Modal commands own focus until the dialog settles; stealing
                // focus back to the editor makes the prompt unusable and can
                // run a second insertion on Enter.
                if (cmd !== "image" && cmd !== "link") editor.focus();
            });
        });

        const headingSelect = query("#heading-select");
        if (headingSelect) {
            headingSelect.addEventListener("change", function () {
                const value = this.value;
                if (window.PaperActions && window.PaperActions.restore) window.PaperActions.restore();
                if (value === "p") {
                    gbFormat("formatBlock", "p");
                } else {
                    gbFormat("formatBlock", value);
                }
                editor.focus();
            });
        }

        const toggleSidebar = query("#toggle-sidebar");
        if (toggleSidebar && sidebar) {
            toggleSidebar.addEventListener("click", function () {
                sidebar.classList.toggle("collapsed");
            });
        }

        const aiAssist = query("#ai-assist-btn");
        if (aiAssist) {
            aiAssist.addEventListener("click", function () {
                const selectedText = window.getSelection().toString();
                const input = query("#selected-text-input");
                if (input) input.value = selectedText;
                if (aiPanel) aiPanel.classList.toggle("hidden");
            });
        }

        const closeAiPanel = query("#close-ai-panel");
        if (closeAiPanel && aiPanel) {
            closeAiPanel.addEventListener("click", function () {
                aiPanel.classList.add("hidden");
            });
        }

        const exportBtn = query("#export-btn");
        if (exportBtn) {
            exportBtn.addEventListener("click", function () {
                const modal = query("#export-modal");
                if (modal) modal.classList.remove("hidden");
            });
        }

        queryAll(".close-modal").forEach((btn) => {
            btn.addEventListener("click", function () {
                const modal = this.closest(".modal");
                if (modal) modal.classList.add("hidden");
            });
        });

        queryAll(".modal").forEach((modal) => {
            modal.addEventListener("click", function (e) {
                if (e.target === this) {
                    this.classList.add("hidden");
                }
            });
        });

        document.addEventListener("click", function (e) {
            if (slashMenu && !slashMenu.contains(e.target) && !editor.contains(e.target)) {
                hideSlashMenu();
            }
        });

        if (slashMenu) {
            slashMenu.querySelectorAll(".slash-item").forEach((item) => {
                item.addEventListener("click", function () {
                    executeSlashCommand(this.dataset.cmd);
                });
            });
        }

        queryAll(".tone-btn").forEach((btn) => {
            btn.addEventListener("click", function () {
                queryAll(".tone-btn").forEach((b) => b.classList.remove("active"));
                this.classList.add("active");

                const tone = this.dataset.tone;
                const input = query("#selected-text-input");
                const selectedText = input ? input.value : "";

                htmx.ajax("POST", "/api/ui/paper/ai/tone", {
                    target: "#ai-response-content",
                    values: {
                        tone: tone,
                        text: selectedText,
                    },
                }).then(() => {
                    const response = query("#ai-response");
                    if (response) response.classList.remove("hidden");
                });
            });
        });

        const copyAi = query("#copy-ai-response");
        if (copyAi) {
            copyAi.addEventListener("click", function () {
                const content = query("#ai-response-content");
                if (content) navigator.clipboard.writeText(content.innerText);
            });
        }

        const insertAi = query("#insert-ai-response");
        if (insertAi) {
            insertAi.addEventListener("click", function () {
                const content = query("#ai-response-content");
                if (!content) return;
                editor.focus();
                gbFormat("insertHTML", content.innerHTML);
            });
        }

        const replaceAi = query("#replace-ai-response");
        if (replaceAi) {
            replaceAi.addEventListener("click", function () {
                const content = query("#ai-response-content");
                if (!content) return;
                gbFormat("insertHTML", content.innerHTML);
            });
        }

        // #4490 — the native colour input is a commit control: only a change
        // event writes to the owning editor, through the shared format/history path.
        const colorControl = query("#text-color");
        if (window.__gbPaperTextColor && typeof window.__gbPaperTextColor.bind === "function") {
            window.__gbPaperTextColor.bind(colorEditor, colorControl);
        }

    };

    app.boot();
})(window.__gbPaper);
