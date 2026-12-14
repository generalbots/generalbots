
(function (app) {
    // #3673 — several app windows share one document. Modal dismissal must be
    // scoped to the window that owns this toolbar.
    function appScope(el) {
        return (el && el.closest &&
            (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
    }

    const moduleRoot = appScope(document.currentScript);

    app.bindToolbar = function (ctx) {
        const { editor, sidebar, aiPanel, slashMenu, hideSlashMenu, executeSlashCommand, insertTodo, insertTable, insertImage } = ctx;

        document.querySelectorAll("[data-cmd]").forEach((btn) => {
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
                editor.focus();
            });
        });

        document
            .getElementById("heading-select")
            .addEventListener("change", function () {
                const value = this.value;
                if (window.PaperActions && window.PaperActions.restore) window.PaperActions.restore();
                if (value === "p") {
                    gbFormat("formatBlock", "p");
                } else {
                    gbFormat("formatBlock", value);
                }
                editor.focus();
            });

        document
            .getElementById("toggle-sidebar")
            .addEventListener("click", function () {
                sidebar.classList.toggle("collapsed");
            });

        document
            .getElementById("ai-assist-btn")
            .addEventListener("click", function () {
                const selectedText = window.getSelection().toString();
                document.getElementById("selected-text-input").value =
                    selectedText;
                aiPanel.classList.toggle("hidden");
            });

        document
            .getElementById("close-ai-panel")
            .addEventListener("click", function () {
                aiPanel.classList.add("hidden");
            });

        document
            .getElementById("export-btn")
            .addEventListener("click", function () {
                document
                    .getElementById("export-modal")
                    .classList.remove("hidden");
            });

        moduleRoot.querySelectorAll(".close-modal").forEach((btn) => {
            btn.addEventListener("click", function () {
                const modal = this.closest(".modal");
                if (modal) modal.classList.add("hidden");
            });
        });

        moduleRoot.querySelectorAll(".modal").forEach((modal) => {
            modal.addEventListener("click", function (e) {
                if (e.target === this) {
                    this.classList.add("hidden");
                }
            });
        });

        document.addEventListener("click", function (e) {
            if (!slashMenu.contains(e.target) && !editor.contains(e.target)) {
                hideSlashMenu();
            }
        });

        slashMenu.querySelectorAll(".slash-item").forEach((item) => {
            item.addEventListener("click", function () {
                executeSlashCommand(this.dataset.cmd);
            });
        });

        document.querySelectorAll(".tone-btn").forEach((btn) => {
            btn.addEventListener("click", function () {
                document
                    .querySelectorAll(".tone-btn")
                    .forEach((b) => b.classList.remove("active"));
                this.classList.add("active");

                const tone = this.dataset.tone;
                const selectedText = document.getElementById(
                    "selected-text-input",
                ).value;

                htmx.ajax("POST", "/api/ui/paper/ai/tone", {
                    target: "#ai-response-content",
                    values: {
                        tone: tone,
                        text: selectedText,
                    },
                }).then(() => {
                    document
                        .getElementById("ai-response")
                        .classList.remove("hidden");
                });
            });
        });

        document
            .getElementById("copy-ai-response")
            ?.addEventListener("click", function () {
                const content = document.getElementById(
                    "ai-response-content",
                ).innerText;
                navigator.clipboard.writeText(content);
            });

        document
            .getElementById("insert-ai-response")
            ?.addEventListener("click", function () {
                const content = document.getElementById(
                    "ai-response-content",
                ).innerHTML;
                editor.focus();
                gbFormat("insertHTML", content);
            });

        document
            .getElementById("replace-ai-response")
            ?.addEventListener("click", function () {
                const content = document.getElementById(
                    "ai-response-content",
                ).innerHTML;
                gbFormat("insertHTML", content);
            });

    };

    app.boot();
})(window.__gbPaper);
