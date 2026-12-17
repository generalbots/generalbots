"use strict";
/* #4505 — editor file/CSV helpers resolve their root per call and bind the
 * shared HTMX auth hook once, so reopening a window never stacks listeners. */
(function (window, document) {
    var RT = window.GBEditorRuntime || null;
    var __editorModuleRoot = (function () {
        var script = document.currentScript;
        return script && script.closest ? script.closest('[id^="window-body-"]') : null;
    })();

    function currentToken() {
        try {
            return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
        } catch (e) {
            return "";
        }
    }
    var gbToken = currentToken();

    if (gbToken && window.htmx && !window.__gbEditorHtmxAuthBound) {
        window.__gbEditorHtmxAuthBound = true;
        document.body.addEventListener("htmx:configRequest", function (e) {
            var token = currentToken() || gbToken;
            if (token && e.detail && e.detail.headers) {
                e.detail.headers["Authorization"] = "Bearer " + token;
            }
        });
    }

    function authFetch(url, options) {
        options = options || {};
        options.headers = options.headers || {};
        var token = currentToken() || gbToken;
        if (token) options.headers["Authorization"] = "Bearer " + token;
        return fetch(url, options);
    }

    function gbEditorResolveRoot(el) {
        if (RT) return RT.resolveRoot(el);
        var node = el && el.nodeType ? el : (el && el.target ? el.target : null);
        if (node && node.closest) {
            var fromNode = node.closest('[id^="window-body-"]');
            if (fromNode) return fromNode;
            var container = node.closest(".editor-container");
            if (container) return container;
        }
        var active = document.activeElement;
        if (active && active.closest) {
            var fromActive = active.closest('[id^="window-body-"]');
            if (fromActive) return fromActive;
        }
        return __editorModuleRoot || document;
    }

    function rootQuery(root, selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }

    function gbEditorFileCtx(root) {
        root = root || document;
        var ds = root.dataset || {};
        if (ds.gbFilePath) {
            return { bucket: ds.gbFileBucket || "", path: ds.gbFilePath, scope: ds.gbFileScope || "bot" };
        }
        var wid = ds.windowId || (root.id || "").replace("window-body-", "");
        var map = (window.__EDITOR_FILE_CTX && window.__EDITOR_FILE_CTX[wid]) ||
            (window.__GB_WINDOW_FILE_CTX && window.__GB_WINDOW_FILE_CTX[wid]);
        if (map && map.path) return { bucket: map.bucket || "", path: map.path, scope: map.scope || "bot" };
        if (root && root !== document && (ds.windowId || root.id)) {
            return { bucket: "", path: "", scope: "bot" };
        }
        var params = new URLSearchParams(window.location.search);
        return {
            bucket: window.__EDITOR_FILE_BUCKET || params.get("bucket") || "",
            path: window.__EDITOR_FILE_PATH || params.get("file") || "",
            scope: window.__EDITOR_FILE_SCOPE || "bot"
        };
    }

    function closeEditorWindow(el) {
        var root = gbEditorResolveRoot(el);
        var w = root && root.id ? document.getElementById(root.id.replace("window-body-", "window-")) : null;
        if (!w && root && root.closest) w = root.closest('[id^="window-"]');
        if (w) {
            var id = w.id.replace("window-", "");
            if (window.WindowManager) window.WindowManager.close(id);
            return;
        }
        if (window.htmx) htmx.ajax("GET", "/api/files/list", { target: "#main-content", pushUrl: true });
        else window.location.href = "/suite/drive/drive.html";
    }

    function utf8Base64(value) {
        var bytes = new TextEncoder().encode(String(value == null ? "" : value));
        var binary = "";
        for (var i = 0; i < bytes.length; i += 0x8000) {
            binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
        }
        return btoa(binary);
    }

    function saveEditorFile(el) {
        var root = gbEditorResolveRoot(el);
        var changes = window.GBEditorChanges;
        if (changes && typeof changes.saveEditorForRoot === "function" &&
            changes.saveEditorForRoot(root) === true) {
            return;
        }
        if (root && typeof root.__gbEditorVibeSave === "function") {
            if (root.__gbEditorVibeSave(el) !== false) return;
        }
        var ctx = gbEditorFileCtx(root);
        var filePath = ctx.path || "";
        var bucket = ctx.bucket || "";
        var scope = ctx.scope || "bot";
        if (!filePath) { window.showSaveNotification({ detail: { successful: false } }, root); return; }
        var content = "";
        var csvActive = root && root.__csvActive;
        if (csvActive) {
            var table = rootQuery(root, "#csv-editor table.csv-table") || rootQuery(root, ".csv-table");
            if (table) {
                var rows = Array.from(table.querySelectorAll("tbody tr"));
                var headers = Array.from(table.querySelectorAll("thead th")).slice(1).map(function (th) { return th.textContent; });
                var lines = [headers.join(",")];
                rows.forEach(function (tr) {
                    var inputs = Array.from(tr.querySelectorAll(".csv-input"));
                    var vals = inputs.map(function (inp) { return '"' + inp.value.replace(/"/g, '""') + '"'; });
                    lines.push(vals.join(","));
                });
                content = lines.join("\n");
            }
        } else {
            var ta = rootQuery(root, "#text-editor");
            content = ta ? ta.value : "";
            if (root && root.__monacoEditorInstance) content = root.__monacoEditorInstance.getValue();
            else if (window.monacoEditorInstance && !root.__vibeProjectId) content = window.monacoEditorInstance.getValue();
        }
        var spinner = rootQuery(root, "#save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        var pathParts = filePath.split("/");
        var relativePath = pathParts.slice(2).join("/");
        if (!relativePath) relativePath = filePath;
        authFetch("/api/files/write", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ bucket: bucket, path: relativePath, content: utf8Base64(content), scope: scope })
        }).then(function (r) {
            if (spinner) spinner.style.display = "none";
            if (r.ok) {
                window.showSaveNotification({ detail: { successful: true } }, root);
                var dirty = rootQuery(root, "#dirty-indicator");
                if (dirty) dirty.style.display = "none";
            } else {
                window.showSaveNotification({ detail: { successful: false } }, root);
            }
        }).catch(function () {
            if (spinner) spinner.style.display = "none";
            window.showSaveNotification({ detail: { successful: false } }, root);
        });
    }

    function switchToCsvMode(csvData, rootEl) {
        var root = gbEditorResolveRoot(rootEl);
        var textWrapper = rootQuery(root, "#text-editor-wrapper");
        var csvSection = rootQuery(root, "#csv-editor");
        var textTools = rootQuery(root, "#text-tools");
        var csvTools = rootQuery(root, "#csv-tools");
        if (textWrapper) textWrapper.style.display = "none";
        if (csvSection) { csvSection.style.display = "block"; csvSection.innerHTML = ""; }
        if (csvTools) csvTools.style.display = "flex";
        if (textTools) textTools.style.display = "none";
        var monacoContainer = rootQuery(root, "#monaco-editor");
        if (monacoContainer) monacoContainer.style.display = "none";
        if (!csvData) return;
        var lines = csvData.split("\n").filter(function (l) { return l.trim(); });
        if (lines.length === 0) return;
        var headers = lines[0].split(",").map(function (h) { return h.trim().replace(/^"|"$/g, ""); });
        var table = document.createElement("table");
        table.className = "csv-table";
        var thead = document.createElement("thead");
        var headRow = document.createElement("tr");
        var cornerTh = document.createElement("th");
        cornerTh.className = "row-num";
        cornerTh.textContent = "#";
        headRow.appendChild(cornerTh);
        headers.forEach(function (h) {
            var th = document.createElement("th");
            th.textContent = h;
            headRow.appendChild(th);
        });
        thead.appendChild(headRow);
        table.appendChild(thead);
        var tbody = document.createElement("tbody");
        for (var ri = 1; ri < lines.length; ri++) {
            var vals = parseCsvLine(lines[ri]);
            var tr = document.createElement("tr");
            var tdNum = document.createElement("td");
            tdNum.className = "row-num";
            tdNum.textContent = ri;
            tr.appendChild(tdNum);
            vals.forEach(function (v) {
                var td = document.createElement("td");
                var input = document.createElement("input");
                input.type = "text";
                input.className = "csv-input";
                input.value = v;
                input.dataset.row = ri - 1;
                input.dataset.col = headers.indexOf(v);
                tr.appendChild(td);
                td.appendChild(input);
            });
            tbody.appendChild(tr);
        }
        table.appendChild(tbody);
        csvSection = rootQuery(root, "#csv-editor");
        if (csvSection) { csvSection.innerHTML = ""; csvSection.appendChild(table); }
        if (root) {
            root.__csvActive = true;
            root.__csvDirty = false;
            root.__csvData = csvData;
        }
        window.__CSV_DATA = csvData;
        window.__CSV_ACTIVE = true;
    }

    function csvAddRow(el) {
        var root = gbEditorResolveRoot(el);
        var table = rootQuery(root, "#csv-editor table.csv-table");
        if (!table) return;
        var tbody = table.querySelector("tbody");
        if (!tbody) { tbody = document.createElement("tbody"); table.appendChild(tbody); }
        var cols = table.querySelectorAll("thead th").length - 1;
        var rowNum = tbody.children.length + 1;
        var tr = document.createElement("tr");
        var tdNum = document.createElement("td");
        tdNum.className = "row-num";
        tdNum.textContent = rowNum;
        tr.appendChild(tdNum);
        for (var c = 0; c < cols; c++) {
            var td = document.createElement("td");
            var input = document.createElement("input");
            input.type = "text";
            input.className = "csv-input";
            input.value = "";
            td.appendChild(input);
            tr.appendChild(td);
        }
        tbody.appendChild(tr);
        window.__CSV_DIRTY = true;
        if (root) root.__csvDirty = true;
        var dirty = rootQuery(root, "#dirty-indicator");
        if (dirty) dirty.style.display = "inline-block";
    }

    function csvAddColumn(el) {
        var root = gbEditorResolveRoot(el);
        var table = rootQuery(root, "#csv-editor table.csv-table");
        if (!table) return;
        var thead = table.querySelector("thead");
        if (thead) {
            var th = document.createElement("th");
            var count = thead.querySelectorAll("th").length;
            th.textContent = window.gbT
                ? window.gbT("editor-column-number", "Column " + count, { number: count })
                : "Column " + count;
            thead.appendChild(th);
        }
        var rows = table.querySelectorAll("tbody tr");
        rows.forEach(function (tr) {
            var td = document.createElement("td");
            var input = document.createElement("input");
            input.type = "text";
            input.className = "csv-input";
            input.value = "";
            td.appendChild(input);
            tr.appendChild(td);
        });
        window.__CSV_DIRTY = true;
        if (root) root.__csvDirty = true;
        var dirty = rootQuery(root, "#dirty-indicator");
        if (dirty) dirty.style.display = "inline-block";
    }

    function parseCsvLine(line) {
        var result = [], current = "", inQuotes = false;
        for (var i = 0; i < line.length; i++) {
            var c = line[i];
            if (inQuotes) {
                if (c === '"' && line[i + 1] === '"') { current += '"'; i++; }
                else if (c === '"') { inQuotes = false; }
                else { current += c; }
            } else {
                if (c === '"') { inQuotes = true; }
                else if (c === ",") { result.push(current.trim()); current = ""; }
                else { current += c; }
            }
        }
        result.push(current.trim());
        return result;
    }

    window.authFetch = authFetch;
    window.gbEditorResolveRoot = gbEditorResolveRoot;
    window.gbEditorFileCtx = gbEditorFileCtx;
    window.closeEditorWindow = closeEditorWindow;
    window.utf8Base64 = utf8Base64;
    window.saveEditorFile = saveEditorFile;
    window.switchToCsvMode = switchToCsvMode;
    window.csvAddRow = csvAddRow;
    window.csvAddColumn = csvAddColumn;
    window.parseCsvLine = parseCsvLine;
})(window, document);
