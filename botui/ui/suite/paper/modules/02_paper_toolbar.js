
(function (app) {
    // #3673 — several app windows share one document. Modal dismissal must be
    // scoped to the window that owns this toolbar.
    function appScope(el) {
        return (el && el.closest &&
            (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
    }

    const moduleRoot = appScope(document.currentScript);
    let lastCtx = null;
    let lastScope = null;
    let outsideClickBound = false;
    let observerBound = false;

    function ownerRootFor(editor) {
        if (editor && editor.closest) {
            const scope = editor.closest('#paper-app, .paper-container, [data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app');
            if (scope) return scope;
        }
        return moduleRoot || document;
    }

    function queryIn(scope, selector) {
        if (scope && typeof scope.querySelector === "function") return scope.querySelector(selector);
        return document.querySelector ? document.querySelector(selector) : null;
    }

    function queryAllIn(scope, selector) {
        if (scope && typeof scope.querySelectorAll === "function") return scope.querySelectorAll(selector);
        return document.querySelectorAll ? document.querySelectorAll(selector) : [];
    }

    function hasUnbound(scope) {
        const toolbar = queryIn(scope, "#editor-toolbar") || queryIn(scope, ".editor-toolbar");
        if (toolbar && toolbar.getAttribute("data-gb-paper-bound") !== "1") return true;
        if (toolbar && Array.from(toolbar.querySelectorAll("[data-cmd]")).some(function (btn) {
            return btn.getAttribute("data-gb-paper-bound") !== "1";
        })) return true;
        for (const selector of ["#heading-select", "#toggle-sidebar", "#ai-assist-btn", "#close-ai-panel", "#export-btn"]) {
            const control = queryIn(scope, selector);
            if (control && control.getAttribute("data-gb-paper-bound") !== "1") return true;
        }
        const color = queryIn(scope, "#text-color");
        if (color && !color.__gbPaperColorBound) return true;
        if (Array.from(queryAllIn(scope, ".close-modal")).some(function (btn) {
            return btn.getAttribute("data-gb-paper-bound") !== "1";
        })) return true;
        if (Array.from(queryAllIn(scope, ".modal")).some(function (modal) {
            return modal.getAttribute("data-gb-paper-bound") !== "1";
        })) return true;
        const slash = queryIn(scope, "#slash-menu");
        if (slash && Array.from(slash.querySelectorAll(".slash-item")).some(function (item) {
            return item.getAttribute("data-gb-paper-bound") !== "1";
        })) return true;
        return false;
    }

    function ensureObserver(scope) {
        if (observerBound || typeof MutationObserver !== "function") return;
        const target = scope && scope.nodeType === 1 ? scope : (document.body || document.documentElement);
        if (!target) return;
        observerBound = true;
        const observer = new MutationObserver(function () {
            if (!lastCtx || !hasUnbound(lastScope)) return;
            app.bindToolbar(lastCtx);
        });
        observer.observe(target, { childList: true, subtree: true });
    }

    function maybeRebind() {
        if (!lastCtx) return;
        if (!hasUnbound(lastScope)) return;
        app.bindToolbar(lastCtx);
    }

    document.addEventListener("htmx:afterSwap", maybeRebind);
    document.addEventListener("htmx:afterSettle", maybeRebind);

    app.bindToolbar = function (ctx) {
        lastCtx = ctx;
        const { editor, sidebar, aiPanel, slashMenu, hideSlashMenu, executeSlashCommand, insertTodo, insertTable, insertImage } = ctx;
        const ownRoot = moduleRoot && moduleRoot !== document &&
            typeof moduleRoot.querySelector === "function" && moduleRoot.querySelector("#editor-content")
            ? moduleRoot
            : null;
        const scope = ownRoot || ownerRootFor(editor);
        lastScope = scope;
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
            if (btn.getAttribute("data-gb-paper-bound") === "1") return;
            btn.setAttribute("data-gb-paper-bound", "1");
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
        if (toolbar) toolbar.setAttribute("data-gb-paper-bound", "1");

        const headingSelect = query("#heading-select");
        if (headingSelect) {
            if (headingSelect.getAttribute("data-gb-paper-bound") !== "1") {
                headingSelect.setAttribute("data-gb-paper-bound", "1");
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
        }

        const toggleSidebar = query("#toggle-sidebar");
        if (toggleSidebar && sidebar) {
            if (toggleSidebar.getAttribute("data-gb-paper-bound") !== "1") {
                toggleSidebar.setAttribute("data-gb-paper-bound", "1");
                toggleSidebar.addEventListener("click", function () {
                    sidebar.classList.toggle("collapsed");
                });
            }
        }

        const aiAssist = query("#ai-assist-btn");
        if (aiAssist) {
            if (aiAssist.getAttribute("data-gb-paper-bound") !== "1") {
                aiAssist.setAttribute("data-gb-paper-bound", "1");
                aiAssist.addEventListener("click", function () {
                    const selection = window.getSelection();
                    const selectedText = selection ? selection.toString() : "";
                    const input = query("#selected-text-input");
                    if (input) input.value = selectedText || (input.value || "");
                    if (aiPanel) aiPanel.classList.toggle("hidden");
                });
            }
        }

        const closeAiPanel = query("#close-ai-panel");
        if (closeAiPanel && aiPanel) {
            if (closeAiPanel.getAttribute("data-gb-paper-bound") !== "1") {
                closeAiPanel.setAttribute("data-gb-paper-bound", "1");
                closeAiPanel.addEventListener("click", function () {
                    aiPanel.classList.add("hidden");
                });
            }
        }

        const exportBtn = query("#export-btn");
        if (exportBtn) {
            if (exportBtn.getAttribute("data-gb-paper-bound") !== "1") {
                exportBtn.setAttribute("data-gb-paper-bound", "1");
                exportBtn.addEventListener("click", function () {
                    const modal = query("#export-modal");
                    if (modal) modal.classList.remove("hidden");
                });
            }
        }

        queryAll(".close-modal").forEach((btn) => {
            if (btn.getAttribute("data-gb-paper-bound") === "1") return;
            btn.setAttribute("data-gb-paper-bound", "1");
            btn.addEventListener("click", function () {
                const modal = this.closest(".modal");
                if (modal) modal.classList.add("hidden");
            });
        });

        queryAll(".modal").forEach((modal) => {
            if (modal.getAttribute("data-gb-paper-bound") === "1") return;
            modal.setAttribute("data-gb-paper-bound", "1");
            modal.addEventListener("click", function (e) {
                if (e.target === this) {
                    this.classList.add("hidden");
                }
            });
        });

        if (!outsideClickBound) {
            outsideClickBound = true;
            document.addEventListener("click", function (e) {
                if (slashMenu && !slashMenu.contains(e.target) && !editor.contains(e.target)) {
                    hideSlashMenu();
                }
            });
        }

        if (slashMenu) {
            slashMenu.querySelectorAll(".slash-item").forEach((item) => {
                if (item.getAttribute("data-gb-paper-bound") === "1") return;
                item.setAttribute("data-gb-paper-bound", "1");
                item.addEventListener("click", function () {
                    executeSlashCommand(this.dataset.cmd);
                });
            });
        }

        // #4490 — the native colour input is a commit control: only a change
        // event writes to the owning editor, through the shared format/history path.
        const colorControl = query("#text-color");
        if (window.__gbPaperTextColor && typeof window.__gbPaperTextColor.bind === "function") {
            window.__gbPaperTextColor.bind(colorEditor, colorControl);
        }

        ensureObserver(scope);
        if (hasUnbound(scope) && !observerBound) {
            setTimeout(maybeRebind, 50);
        }
    };

    app.boot();
})(window.__gbPaper);
