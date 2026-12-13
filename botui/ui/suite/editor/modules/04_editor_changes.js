"use strict";
/* #3495 — changed-files view, next/previous change and in-place comparison.
 * Each open file owns its own textarea, so cursor, scroll, native undo and
 * dirty state survive switching tabs. */
(function (window, document) {
    if (window.__GB_EDITOR_CHANGES__) return;
    window.__GB_EDITOR_CHANGES__ = true;

    var buffers = {};
    var activePath = "";
    var panesEl = null;
    var tabsEl = null;
    var barEl = null;
    var listEl = null;
    var compareEl = null;
    var conflictEl = null;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function token() {
        return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
    }

    function api(path, options) {
        var opts = Object.assign({ headers: { "Content-Type": "application/json" } }, options || {});
        var tok = token();
        if (tok) opts.headers.Authorization = "Bearer " + tok;
        return fetch(path, opts);
    }

    function projectId() {
        return window.vibeProjectId || window.__EDITOR_VIBE_PROJECT__ || "";
    }

    function fileUrl(path) {
        return "/api/vibe/projects/" + encodeURIComponent(projectId()) +
            "/files/content?path=" + encodeURIComponent(path);
    }

    function showState(text, error) {
        var el = document.getElementById("editor-change-state");
        if (!el) return;
        el.textContent = text || "";
        el.dataset.state = error ? "error" : "";
    }

    function lineDiff(oldText, newText) {
        var oldLines = String(oldText || "").split("\n");
        var newLines = String(newText || "").split("\n");
        if (oldLines.length * newLines.length > 360000) {
            return prefixSuffixDiff(oldLines, newLines);
        }
        var rows = oldLines.length + 1;
        var cols = newLines.length + 1;
        var lcs = new Uint16Array(rows * cols);
        for (var i = oldLines.length - 1; i >= 0; i--) {
            for (var j = newLines.length - 1; j >= 0; j--) {
                lcs[i * cols + j] = oldLines[i] === newLines[j]
                    ? lcs[(i + 1) * cols + j + 1] + 1
                    : Math.max(lcs[(i + 1) * cols + j], lcs[i * cols + j + 1]);
            }
        }
        var ops = [];
        var a = 0;
        var b = 0;
        while (a < oldLines.length && b < newLines.length) {
            if (oldLines[a] === newLines[b]) {
                ops.push({ type: "same", text: oldLines[a], oldLine: a + 1, newLine: b + 1 });
                a += 1; b += 1;
            } else if (lcs[(a + 1) * cols + b] >= lcs[a * cols + b + 1]) {
                ops.push({ type: "del", text: oldLines[a], oldLine: a + 1, newLine: b + 1 });
                a += 1;
            } else {
                ops.push({ type: "add", text: newLines[b], oldLine: a + 1, newLine: b + 1 });
                b += 1;
            }
        }
        while (a < oldLines.length) { ops.push({ type: "del", text: oldLines[a], oldLine: a + 1, newLine: b + 1 }); a += 1; }
        while (b < newLines.length) { ops.push({ type: "add", text: newLines[b], oldLine: a + 1, newLine: b + 1 }); b += 1; }
        return ops;
    }

    function prefixSuffixDiff(oldLines, newLines) {
        var prefix = 0;
        while (prefix < oldLines.length && prefix < newLines.length && oldLines[prefix] === newLines[prefix]) prefix += 1;
        var suffix = 0;
        while (suffix < oldLines.length - prefix && suffix < newLines.length - prefix &&
            oldLines[oldLines.length - 1 - suffix] === newLines[newLines.length - 1 - suffix]) suffix += 1;
        var ops = [];
        for (var p = 0; p < prefix; p++) ops.push({ type: "same", text: oldLines[p], oldLine: p + 1, newLine: p + 1 });
        for (var d = prefix; d < oldLines.length - suffix; d++) {
            ops.push({ type: "del", text: oldLines[d], oldLine: d + 1, newLine: prefix + 1 });
        }
        for (var a = prefix; a < newLines.length - suffix; a++) {
            ops.push({ type: "add", text: newLines[a], oldLine: oldLines.length - suffix + 1, newLine: a + 1 });
        }
        for (var s = suffix; s > 0; s--) {
            ops.push({
                type: "same",
                text: oldLines[oldLines.length - s],
                oldLine: oldLines.length - s + 1,
                newLine: newLines.length - s + 1
            });
        }
        return ops;
    }

    function stats(buffer) {
        var ops = lineDiff(buffer.saved, buffer.value);
        var added = 0;
        var removed = 0;
        var changed = [];
        ops.forEach(function (op) {
            if (op.type === "add") { added += 1; changed.push(op.newLine); }
            if (op.type === "del") { removed += 1; changed.push(op.newLine); }
        });
        return { added: added, removed: removed, changed: changed };
    }

    function isDirty(buffer) {
        return !!buffer && buffer.value !== buffer.saved;
    }

    function syncDirtyIndicator() {
        var indicator = document.getElementById("dirty-indicator");
        if (!indicator) return;
        var any = Object.keys(buffers).some(function (path) { return isDirty(buffers[path]); });
        indicator.style.display = any ? "inline-block" : "none";
        indicator.title = any ? t("editor-unsaved-changes", "Unsaved changes") : "";
    }

    function updateTab(path) {
        var tab = tabsEl && tabsEl.querySelector('[data-editor-tab="' + CSS.escape(path) + '"]');
        if (!tab) return;
        tab.classList.toggle("dirty", isDirty(buffers[path]));
        var name = tab.querySelector(".editor-tab-name");
        if (name) name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " •" : "");
    }

    function renderTabs() {
        if (!tabsEl) return;
        tabsEl.innerHTML = "";
        Object.keys(buffers).forEach(function (path) {
            var tab = document.createElement("div");
            tab.className = "editor-tab" + (path === activePath ? " active" : "") +
                (isDirty(buffers[path]) ? " dirty" : "");
            tab.dataset.editorTab = path;
            tab.setAttribute("role", "tab");
            tab.setAttribute("aria-selected", path === activePath ? "true" : "false");
            tab.tabIndex = path === activePath ? 0 : -1;
            var name = document.createElement("span");
            name.className = "editor-tab-name";
            name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " •" : "");
            tab.appendChild(name);
            var close = document.createElement("button");
            close.type = "button";
            close.className = "editor-tab-close";
            close.textContent = "\u00d7";
            close.setAttribute("aria-label", t("editor-close-file", "Close file"));
            close.addEventListener("click", function (event) {
                event.stopPropagation();
                closeBuffer(path);
            });
            tab.appendChild(close);
            tab.addEventListener("click", function () { activate(path); });
            tab.addEventListener("keydown", function (event) {
                if (event.key === "Enter" || event.key === " ") { event.preventDefault(); activate(path); }
            });
            tabsEl.appendChild(tab);
        });
    }

    function renderChangedList() {
        if (!listEl) return;
        var dirty = Object.keys(buffers).filter(function (path) { return isDirty(buffers[path]); });
        var section = document.getElementById("editor-changed-section");
        if (section) section.hidden = !dirty.length;
        listEl.innerHTML = "";
        dirty.sort().forEach(function (path) {
            var info = stats(buffers[path]);
            var row = document.createElement("button");
            row.type = "button";
            row.className = "editor-changed-row" + (path === activePath ? " active" : "");
            row.innerHTML = '<span class="editor-changed-name">' + escapeHtml(path) + "</span>" +
                '<span class="editor-changed-stat"><span class="add">+' + info.added +
                '</span> <span class="del">−' + info.removed + "</span></span>";
            row.addEventListener("click", function () {
                activate(path, info.changed.length ? info.changed[0] : 1);
            });
            listEl.appendChild(row);
        });
        var count = document.getElementById("editor-changed-count");
        if (count) count.textContent = dirty.length ? String(dirty.length) : "";
    }

    function escapeHtml(value) {
        return String(value == null ? "" : value).replace(/&/g, "&amp;")
            .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function updateBar() {
        if (!barEl) return;
        var buffer = buffers[activePath];
        barEl.hidden = !buffer;
        if (!buffer) return;
        var info = stats(buffer);
        var pos = document.getElementById("editor-change-position");
        if (pos) {
            pos.textContent = info.changed.length
                ? t("editor-change-count", "{count} changed line(s)", { count: info.changed.length })
                : t("editor-no-changes", "No changes");
        }
    }

    function setActivePane(path) {
        Object.keys(buffers).forEach(function (item) {
            buffers[item].pane.hidden = item !== path;
        });
    }

    function activate(path, line) {
        var buffer = buffers[path];
        if (!buffer) return;
        activePath = path;
        window.vibeFilePath = path;
        setActivePane(path);
        renderTabs();
        renderChangedList();
        updateBar();
        if (typeof window.vibeSetActiveFile === "function") window.vibeSetActiveFile(path);
        syncDirtyIndicator();
        if (line) gotoLine(buffer, line);
        else buffer.textarea.focus();
    }

    function gotoLine(buffer, line) {
        var text = buffer.value;
        var offset = 0;
        for (var i = 1; i < line; i++) {
            var next = text.indexOf("\n", offset);
            if (next === -1) break;
            offset = next + 1;
        }
        var end = text.indexOf("\n", offset);
        buffer.textarea.focus();
        buffer.textarea.setSelectionRange(offset, end === -1 ? text.length : end);
        var lineHeight = parseFloat(getComputedStyle(buffer.textarea).lineHeight) || 18;
        buffer.textarea.scrollTop = Math.max(0, (line - 4) * lineHeight);
    }

    function stepChange(delta) {
        var buffer = buffers[activePath];
        if (!buffer) return;
        var info = stats(buffer);
        if (!info.changed.length) {
            showState(t("editor-no-changes", "No changes"), false);
            return;
        }
        var current = 1;
        var offset = buffer.textarea.selectionStart;
        for (var i = 0; i < offset; i++) if (buffer.value[i] === "\n") current += 1;
        var target = info.changed.find(function (line) { return line > current; });
        if (delta < 0) {
            var before = info.changed.filter(function (line) { return line < current; });
            target = before.length ? before[before.length - 1] : info.changed[info.changed.length - 1];
        } else if (!target) {
            target = info.changed[0];
        }
        gotoLine(buffer, target);
        showState("", false);
    }

    function toggleCompare() {
        var buffer = buffers[activePath];
        if (!buffer || !compareEl) return;
        if (!compareEl.hidden) { compareEl.hidden = true; buffer.textarea.focus(); return; }
        var info = lineDiff(buffer.saved, buffer.value);
        var body = compareEl.querySelector("[data-editor-compare-body]");
        body.innerHTML = info.slice(0, 800).map(function (op) {
            var prefix = op.type === "add" ? "+" : (op.type === "del" ? "−" : " ");
            return '<div class="editor-diff-line ' + op.type + '"><span class="editor-diff-gutter">' +
                (op.type === "same" ? "" : (op.newLine || op.oldLine)) + "</span>" +
                prefix + " " + escapeHtml(op.text) + "</div>";
        }).join("");
        compareEl.hidden = false;
    }

    function createPane(path, content) {
        var pane = document.createElement("div");
        pane.className = "editor-file-pane";
        pane.hidden = true;
        var textarea = document.createElement("textarea");
        textarea.className = "editor-file-textarea";
        textarea.value = content;
        textarea.setAttribute("spellcheck", "false");
        textarea.setAttribute("aria-label", path);
        pane.appendChild(textarea);
        panesEl.appendChild(pane);
        var buffer = { path: path, pane: pane, textarea: textarea, value: content, saved: content, server: content };
        textarea.addEventListener("input", function () {
            buffer.value = textarea.value;
            updateTab(path);
            renderChangedList();
            updateBar();
            syncDirtyIndicator();
            if (buffer.path === activePath) window.vibeFilePath = path;
        });
        textarea.addEventListener("scroll", function () {
            buffer.scroll = textarea.scrollTop;
        });
        buffers[path] = buffer;
        return buffer;
    }

    async function openVibe(path) {
        if (!projectId() || !path) return;
        if (buffers[path]) { activate(path); return; }
        var response = await api(fileUrl(path));
        if (!response.ok) {
            showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }), true);
            return;
        }
        var data = await response.json();
        var buffer = createPane(path, data && typeof data.content === "string" ? data.content : "");
        activate(path);
        buffer.textarea.focus();
    }

    function closeBuffer(path) {
        var buffer = buffers[path];
        if (!buffer) return;
        if (isDirty(buffer)) {
            showState(t("editor-save-before-close", "Save or discard your changes before closing this file."), true);
            return;
        }
        buffer.pane.remove();
        delete buffers[path];
        if (activePath === path) {
            var next = Object.keys(buffers)[0] || "";
            activePath = "";
            if (next) activate(next);
            else {
                renderTabs(); renderChangedList(); updateBar(); syncDirtyIndicator();
            }
        } else {
            renderTabs(); renderChangedList();
        }
    }

    function showConflict(buffer) {
        if (!conflictEl) return;
        conflictEl.querySelector("[data-editor-disk]").textContent = buffer.server;
        conflictEl.querySelector("[data-editor-mine]").textContent = buffer.value;
        conflictEl.hidden = false;
        compareEl.hidden = true;
    }

    async function saveBuffer(buffer, force) {
        if (!buffer) return;
        if (!force) {
            var check = await api(fileUrl(buffer.path));
            if (check.ok) {
                var data = await check.json();
                var disk = data && typeof data.content === "string" ? data.content : "";
                if (disk !== buffer.saved) {
                    buffer.server = disk;
                    showConflict(buffer);
                    showState(t("editor-concurrent-change", "This file changed on disk. Compare both versions before saving."), true);
                    return;
                }
            }
        }
        var spinner = document.getElementById("save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        try {
            var response = await api("/api/vibe/projects/" + encodeURIComponent(projectId()) + "/files", {
                method: "POST",
                body: JSON.stringify({ path: buffer.path, content: buffer.value })
            });
            if (!response.ok) throw new Error("HTTP " + response.status);
            buffer.saved = buffer.value;
            buffer.server = buffer.value;
            conflictEl.hidden = true;
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: true } });
            }
            showState(t("editor-file-saved", "Saved."), false);
            renderTabs(); renderChangedList(); updateBar(); syncDirtyIndicator();
        } catch (err) {
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: false } });
            }
            showState(t("editor-save-failed-inline", "Save failed: {error}. Your draft is kept.", { error: err.message }), true);
        } finally {
            if (spinner) spinner.style.display = "none";
        }
    }

    function buildUi() {
        var main = document.querySelector(".editor-main-col");
        var sidebar = document.getElementById("editor-sidebar");
        var tree = document.getElementById("editor-tree");
        if (!main || !panesEl) return;
        barEl = document.createElement("div");
        barEl.className = "editor-change-bar";
        barEl.hidden = true;
        barEl.innerHTML = '<button type="button" class="btn btn-small" data-editor-prev>' +
            escapeHtml(t("editor-previous-change", "Previous change")) + "</button>" +
            '<span id="editor-change-position" role="status" aria-live="polite"></span>' +
            '<button type="button" class="btn btn-small" data-editor-next>' +
            escapeHtml(t("editor-next-change", "Next change")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-compare>' +
            escapeHtml(t("editor-compare", "Compare")) + "</button>" +
            '<span id="editor-change-state" class="editor-change-state" role="status" aria-live="polite"></span>';
        main.insertBefore(barEl, main.firstChild);
        barEl.querySelector("[data-editor-prev]").addEventListener("click", function () { stepChange(-1); });
        barEl.querySelector("[data-editor-next]").addEventListener("click", function () { stepChange(1); });
        barEl.querySelector("[data-editor-compare]").addEventListener("click", toggleCompare);

        compareEl = document.createElement("div");
        compareEl.className = "editor-compare";
        compareEl.hidden = true;
        compareEl.innerHTML = '<header class="editor-overlay-head"><span>' +
            escapeHtml(t("editor-compare-title", "Saved version vs current buffer")) + "</span>" +
            '<button type="button" class="btn btn-small" data-editor-compare-close>' +
            escapeHtml(t("action-close", "Close")) + "</button></header>" +
            '<div class="editor-diff" data-editor-compare-body></div>';
        panesEl.appendChild(compareEl);
        compareEl.querySelector("[data-editor-compare-close]").addEventListener("click", toggleCompare);

        conflictEl = document.createElement("div");
        conflictEl.className = "editor-conflict";
        conflictEl.hidden = true;
        conflictEl.innerHTML = '<header class="editor-overlay-head"><span>' +
            escapeHtml(t("editor-conflict-title", "The file changed on disk")) + "</span></header>" +
            '<div class="editor-conflict-cols"><div><h4>' +
            escapeHtml(t("editor-disk-version", "Saved on disk")) + '</h4><pre data-editor-disk></pre></div>' +
            '<div><h4>' + escapeHtml(t("editor-my-version", "Your version")) +
            '</h4><pre data-editor-mine></pre></div></div>' +
            '<footer class="editor-conflict-actions">' +
            '<button type="button" class="btn btn-small" data-editor-use-disk>' +
            escapeHtml(t("editor-use-disk", "Use the disk version")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-keep-mine>' +
            escapeHtml(t("editor-keep-mine", "Keep my version")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-later>' +
            escapeHtml(t("editor-decide-later", "Decide later")) + "</button></footer>";
        panesEl.appendChild(conflictEl);
        conflictEl.querySelector("[data-editor-use-disk]").addEventListener("click", function () {
            var buffer = buffers[activePath];
            if (!buffer) return;
            buffer.textarea.value = buffer.server;
            buffer.value = buffer.server;
            buffer.saved = buffer.server;
            conflictEl.hidden = true;
            renderTabs(); renderChangedList(); updateBar(); syncDirtyIndicator();
        });
        conflictEl.querySelector("[data-editor-keep-mine]").addEventListener("click", function () {
            saveBuffer(buffers[activePath], true);
        });
        conflictEl.querySelector("[data-editor-later]").addEventListener("click", function () {
            conflictEl.hidden = true;
        });

        if (sidebar && tree) {
            var section = document.createElement("div");
            section.className = "editor-changed-section";
            section.id = "editor-changed-section";
            section.hidden = true;
            section.innerHTML = '<div class="editor-sidebar-head"><span>' +
                escapeHtml(t("editor-changed-files", "CHANGED FILES")) +
                ' <span id="editor-changed-count" class="editor-changed-count"></span></span></div>' +
                '<div class="editor-changed-list" id="editor-changed-list"></div>';
            tree.insertAdjacentElement("afterend", section);
            listEl = section.querySelector("#editor-changed-list");
        }
    }

    function init() {
        var root = document.querySelector(".editor-container");
        if (!root) return;
        var main = document.querySelector(".editor-main-col");
        if (!main) return;
        tabsEl = document.createElement("div");
        tabsEl.className = "editor-tabstrip";
        tabsEl.id = "editor-tabstrip";
        tabsEl.setAttribute("role", "tablist");
        tabsEl.hidden = true;
        panesEl = document.createElement("div");
        panesEl.className = "editor-tab-panes";
        panesEl.id = "editor-tab-panes";
        panesEl.hidden = true;
        var content = document.getElementById("editor-content");
        main.insertBefore(tabsEl, content);
        main.insertBefore(panesEl, content);
        buildUi();
        var originalOpen = window.vibeOpenFile;
        window.vibeOpenFile = function (path) {
            if (!projectId()) {
                if (typeof originalOpen === "function") return originalOpen.apply(this, arguments);
                return;
            }
            tabsEl.hidden = false;
            panesEl.hidden = false;
            content.hidden = true;
            Promise.resolve(openVibe(path)).catch(function (err) {
                showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }) + " " + (err.message || ""), true);
            });
        };
        var originalSave = window.saveEditorFile;
        window.saveEditorFile = function () {
            var buffer = buffers[activePath];
            if (!buffer) return typeof originalSave === "function" ? originalSave.apply(this, arguments) : undefined;
            return saveBuffer(buffer, false);
        };
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})(window, document);
