"use strict";
/* #4505 — magic panel and save notification helpers are installed once and
 * resolve their DOM root per mounted Editor window instead of document globals. */
(function (window, document) {
    var RT = window.GBEditorRuntime || null;

    function rootOf(el) {
        if (RT) return RT.resolveRoot(el);
        var node = el && el.nodeType ? el : (el && el.target ? el.target : null);
        if (node && node.closest) {
            var body = node.closest('[id^="window-body-"]');
            if (body) return body;
            var container = node.closest(".editor-container");
            if (container) return container;
        }
        return document;
    }

    function query(el, selector) {
        var root = rootOf(el);
        if (root && typeof root.querySelector === "function") {
            var found = root.querySelector(selector);
            if (found) return found;
        }
        return root === document && document.querySelector ? document.querySelector(selector) : null;
    }

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function showSaveNotification(event, source) {
        var root = rootOf(source);
        var notification = query(root, "#notification");
        if (!notification) return;
        if (event && event.detail && event.detail.successful) {
            notification.textContent = "\u2713 " + t("editor-saved", "File saved");
            notification.className = "notification success show";
            var dirty = query(root, "#dirty-indicator");
            if (dirty) dirty.style.display = "none";
        } else {
            notification.textContent = "\u2717 " + t("editor-save-failed", "Save failed");
            notification.className = "notification error show";
        }
        if (notification.__gbHideTimer) window.clearTimeout(notification.__gbHideTimer);
        var timer = window.setTimeout(function () {
            notification.classList.remove("show");
            notification.__gbHideTimer = null;
        }, 3000);
        notification.__gbHideTimer = timer;
        if (RT) {
            RT.onCleanup(root, function () {
                if (notification.__gbHideTimer) window.clearTimeout(notification.__gbHideTimer);
                notification.__gbHideTimer = null;
            });
        }
    }

    function showMagicPanel(invoker) {
        var panel = query(invoker, "#magic-panel");
        if (!panel) return;
        panel.magicPanelInvoker = invoker || document.activeElement;
        panel.classList.add("visible");
        runMagicAnalysis(invoker);
    }

    function hideMagicPanel(invoker) {
        var panel = query(invoker, "#magic-panel");
        if (!panel) return;
        panel.classList.remove("visible");
        var magicPanelInvoker = panel.magicPanelInvoker;
        if (magicPanelInvoker && typeof magicPanelInvoker.focus === "function") {
            magicPanelInvoker.focus({ preventScroll: true });
        } else {
            var textEditor = query(invoker, "#text-editor");
            if (textEditor && typeof textEditor.focus === "function") {
                textEditor.focus({ preventScroll: true });
            }
        }
        panel.magicPanelInvoker = null;
    }

    async function runMagicAnalysis(invoker) {
        var content = query(invoker, "#magic-content");
        var editor = query(invoker, "#text-editor");
        if (!content || !editor) return;
        var code = editor.value;
        if (!code.trim()) {
            content.innerHTML = '<p style="color:var(--text-secondary, var(--id-muted));text-align:center;padding:40px;">No code to analyze. Start typing or open a file.</p>';
            return;
        }
        content.innerHTML = '<div class="magic-loading">\u2728 Analyzing your code...</div>';
        try {
            var response = await fetch("/api/editor/magic", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ code: code })
            });
            if (response.ok) {
                var result = await response.json();
                renderMagicResult(result, invoker);
            } else {
                content.innerHTML = '<p style="color:var(--error);padding:20px;">' + escapeHtml(t("editor-magic-failed", "Failed to analyze. Try again.")) + "</p>";
            }
        } catch (e) {
            content.innerHTML = '<p style="color:var(--error);padding:20px;">' + escapeHtml(t("editor-magic-connection-error", "Error connecting to AI service.")) + "</p>";
        }
    }

    function renderMagicResult(result, invoker) {
        var content = query(invoker, "#magic-content");
        if (!content) return;
        if (result.improved_code) {
            content.innerHTML =
                '<div class="magic-result">' +
                "<p><strong>" + escapeHtml(t("editor-magic-suggested-improvements", "Suggested improvements:")) + "</strong></p>" +
                '<p style="color:var(--text-secondary, var(--id-muted));margin:8px 0;">' + escapeHtml(result.explanation || t("editor-magic-default-explanation", "Improved code structure and patterns.")) + "</p>" +
                "<pre>" + escapeHtml(result.improved_code) + "</pre>" +
                '<button class="magic-apply-btn" onclick="applyMagicCode(this)">' + escapeHtml(t("editor-magic-apply", "Apply Changes")) + "</button>" +
                "</div>";
            window.magicImprovedCode = result.improved_code;
            var root = rootOf(content);
            if (root && root !== document) root.__magicImprovedCode = result.improved_code;
        } else if (Array.isArray(result.suggestions) && result.suggestions.length) {
            content.replaceChildren();
            result.suggestions.forEach(function (item) {
                if (!item || typeof item !== "object") return;
                var card = document.createElement("div");
                card.className = "magic-result";
                var heading = document.createElement("p");
                var title = document.createElement("strong");
                title.textContent = typeof item.title === "string" ? item.title : "";
                heading.appendChild(title);
                var description = document.createElement("p");
                description.className = "magic-description";
                description.textContent = typeof item.description === "string" ? item.description : "";
                card.append(heading, description);
                content.appendChild(card);
            });
        } else {
            content.innerHTML = '<p style="padding:20px;">' + escapeHtml(t("editor-magic-no-suggestions", "Your code looks good! No suggestions at this time.")) + "</p>";
        }
    }

    function applyMagicCode(invoker) {
        var root = rootOf(invoker);
        var code = (root && root !== document && root.__magicImprovedCode) || window.magicImprovedCode;
        if (!code) return;
        var editor = query(invoker, "#text-editor");
        if (editor) editor.value = code;
        var monaco = root && root.__monacoEditorInstance;
        if (monaco && typeof monaco.setValue === "function") monaco.setValue(code);
        hideMagicPanel(invoker);
    }

    function escapeHtml(value) {
        if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    if (!window.__gbEditorMagicInstalled) {
        window.__gbEditorMagicInstalled = true;
        window.t = window.t || t;
        window.showSaveNotification = showSaveNotification;
        window.showMagicPanel = showMagicPanel;
        window.hideMagicPanel = hideMagicPanel;
        window.runMagicAnalysis = runMagicAnalysis;
        window.renderMagicResult = renderMagicResult;
        window.applyMagicCode = applyMagicCode;
        window.escapeHtml = escapeHtml;
        document.addEventListener("keydown", function (e) {
            if (e.defaultPrevented || !e.target.closest || !e.target.closest(".editor-container")) return;
            var panel = query(e.target, "#magic-panel");
            if (e.key === 'Escape' && panel && panel.classList.contains("visible")) {
                e.preventDefault();
                hideMagicPanel(e.target);
                return;
            }
            if (e.ctrlKey && e.key === "m") {
                e.preventDefault();
                showMagicPanel(document.activeElement);
            }
        });
    }

    var scriptRoot = RT ? RT.scriptRoot() : ((document.currentScript && document.currentScript.closest)
        ? document.currentScript.closest('[id^="window-body-"]') : null);
    if (scriptRoot && !scriptRoot.__gbEditorMagicInputBound) {
        scriptRoot.__gbEditorMagicInputBound = true;
        var textarea = query(scriptRoot, "#text-editor");
        if (textarea) {
            var onInput = function () {
                var dirty = query(textarea, "#dirty-indicator");
                if (dirty) dirty.style.display = "inline-block";
            };
            if (RT) RT.listen(scriptRoot, textarea, "input", onInput);
            else textarea.addEventListener("input", onInput);
        }
        if (RT) {
            RT.onCleanup(scriptRoot, function () { delete scriptRoot.__gbEditorMagicInputBound; });
        }
    }
})(window, document);
