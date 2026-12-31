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

    var analyses = new WeakMap();

    function capture(content, editor) {
        var root = rootOf(content);
        var engine = root?.__gbEditorInstance;
        var ctx = window.gbEditorFileCtx?.(root) || {};
        var active = {
            editor: editor,
            model: engine?.getModel?.(),
            code: engine?.getValue?.() ?? editor.value,
            scope: JSON.stringify([root?.__vibeProjectId, root?.__vibeFilePath,
                ctx.path, ctx.bucket, ctx.scope, window.GBSession?.credentialVersion?.(),
                window.__GB_SESSION__?.user_id])
        };
        return active;
    }

    function current(content, active) {
        if (!active || content.isConnected === false || analyses.get(content) !== active) return false;
        var editor = query(content, "#text-editor");
        if (!editor || editor !== active.editor) return false;
        var now = capture(content, editor);
        return now.model === active.model && now.code === active.code && now.scope === active.scope;
    }

    function clearAnalysis(content) {
        if (!content) return;
        analyses.get(content)?.controller?.abort();
        analyses.delete(content);
        content.replaceChildren();
    }

    function clearAll() {
        document.querySelectorAll(".editor-container .magic-content").forEach(clearAnalysis);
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
        clearAnalysis(query(panel, "#magic-content"));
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
        clearAnalysis(content);
        var active = capture(content, editor);
        analyses.set(content, active);
        var code = active.code;
        if (!code.trim()) {
            content.innerHTML = '<p style="color:var(--text-secondary, var(--id-muted));text-align:center;padding:40px;">' +
                escapeHtml(t("editor-magic-empty", "No code to analyze. Start typing or open a file.")) + "</p>";
            return;
        }
        content.innerHTML = '<div class="magic-loading">\u2728 ' +
            escapeHtml(t("editor-magic-analyzing", "Analyzing your code...")) + "</div>";
        try {
            active.controller = new AbortController();
            var init = {
                method: "POST", signal: active.controller.signal,
                mode: "same-origin", credentials: "same-origin", cache: "no-store", redirect: "error",
                headers: typeof window.gbEditorCsrfHeaders === "function"
                    ? window.gbEditorCsrfHeaders({ "Content-Type": "application/json" })
                    : { "Content-Type": "application/json" },
                body: JSON.stringify({ code: code })
            };
            var url = "/api/editor/magic";
            var response = await (window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init));
            if (!current(content, active)) return;
            if (response.ok) {
                var result = await response.json();
                if (current(content, active)) renderMagicResult(result, content, active);
            } else {
                content.innerHTML = '<p style="color:var(--error);padding:20px;">' + escapeHtml(t("editor-magic-failed", "Failed to analyze. Try again.")) + "</p>";
            }
        } catch (e) {
            if (!current(content, active)) return;
            content.innerHTML = '<p style="color:var(--error);padding:20px;">' + escapeHtml(t("editor-magic-connection-error", "Error connecting to AI service.")) + "</p>";
        }
    }

    function renderMagicResult(result, invoker, active) {
        var content = query(invoker, "#magic-content");
        var editor = query(invoker, "#text-editor");
        if (!content || !editor || !result) return;
        if (!active) {
            clearAnalysis(content);
            active = capture(content, editor);
            analyses.set(content, active);
        }
        if (typeof result.improved_code === "string" && result.improved_code) {
            content.innerHTML =
                '<div class="magic-result">' +
                "<p><strong>" + escapeHtml(t("editor-magic-suggested-improvements", "Suggested improvements:")) + "</strong></p>" +
                '<p style="color:var(--text-secondary, var(--id-muted));margin:8px 0;">' + escapeHtml(result.explanation || t("editor-magic-default-explanation", "Improved code structure and patterns.")) + "</p>" +
                "<pre>" + escapeHtml(result.improved_code) + "</pre>" +
                '<button class="magic-apply-btn" onclick="applyMagicCode(this)">' + escapeHtml(t("editor-magic-apply", "Apply Changes")) + "</button>" +
                "</div>";
            active.improvement = result.improved_code;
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
                var titleText = item.title_key ? t(item.title_key, item.title || "") : (typeof item.title === "string" ? item.title : "");
                title.textContent = titleText;
                heading.appendChild(title);
                var description = document.createElement("p");
                description.className = "magic-description";
                var descriptionText = item.description_key ? t(item.description_key, item.description || "") : (typeof item.description === "string" ? item.description : "");
                description.textContent = descriptionText;
                card.append(heading, description);
                content.appendChild(card);
            });
        } else {
            content.innerHTML = '<p style="padding:20px;">' + escapeHtml(t("editor-magic-no-suggestions", "Your code looks good! No suggestions at this time.")) + "</p>";
        }
    }

    function applyMagicCode(invoker) {
        var root = rootOf(invoker);
        var content = query(invoker, "#magic-content");
        var active = analyses.get(content);
        if (!active?.improvement || !current(content, active) || !content.contains(invoker)) return;
        active.editor.value = active.improvement;
        root?.__gbEditorInstance?.setValue?.(active.improvement);
        active.editor.dispatchEvent(new Event("input", { bubbles: true }));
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
        window.addEventListener("gb:auth:logout", clearAll);
        window.addEventListener("gb:session:cleared", clearAll);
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
