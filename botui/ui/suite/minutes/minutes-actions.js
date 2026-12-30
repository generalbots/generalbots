"use strict";
/*
 * Minutes actions & export enhancer.
 *
 * - Loads the branch's action items from the owned `/api/minutes/actions`
 *   endpoint so the tab no longer depends on the legacy fragment that decoded
 *   `due` with the wrong column type.
 * - Adds document export controls (TXT/MD/CSV/DOCX/PDF), routes approval to the
 *   branch-scoped owned endpoint, and wires the transcript CSV export button.
 */
(function (window, document) {
    if (window.__GBMinutesEnhanceInit) return;
    window.__GBMinutesEnhanceInit = true;

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function csrfToken() {
        var fromSecurity = window.GBSecurity?.getCsrfToken?.();
        if (fromSecurity) return fromSecurity;
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (!match) return "";
        try { return decodeURIComponent(match[1]); }
        catch (_) { return ""; }
    }

    function apiFetch(url, init) {
        var options = Object.assign({}, init || {});
        options.credentials = "same-origin";
        options.mode = "same-origin";
        options.cache = "no-store";
        options.redirect = "error";
        if (window.GBSession && typeof window.GBSession.fetch === "function") {
            return window.GBSession.fetch(url, options);
        }
        var headers = new Headers(options.headers || {});
        var csrf = csrfToken();
        if (csrf && !headers.has("X-CSRF-Token")) headers.set("X-CSRF-Token", csrf);
        options.headers = headers;
        return window.fetch(url, options);
    }

    function readJson(response) {
        return response.text().then(function (text) {
            var body = null;
            try { body = JSON.parse(text); } catch (_) { body = null; }
            if (!response.ok || !body) {
                var detail = (body && (body.message || body.error)) || ("HTTP " + response.status);
                throw new Error(detail);
            }
            return body;
        });
    }

    function toast(message, ok) {
        var host = document.querySelector(".min-container") || document.body;
        if (!host) return;
        var note = document.createElement("div");
        note.className = "min-toast " + (ok ? "min-toast-ok" : "min-toast-err");
        note.setAttribute("role", "status");
        note.setAttribute("aria-live", "polite");
        note.textContent = message;
        host.insertBefore(note, host.firstChild);
        window.setTimeout(function () { note.remove(); }, 4000);
    }

    function activateTab(btn) {
        document.querySelectorAll("[data-tab-trigger]").forEach(function (b) {
            b.classList.toggle("active", b === btn);
        });
    }

    function badge(text, cls) {
        var span = document.createElement("span");
        span.className = "gb-badge " + (cls || "");
        span.textContent = text;
        return span;
    }

    function completeAction(id, button, statusNode) {
        if (!id || (button && button.disabled)) return;
        if (button) button.disabled = true;
        apiFetch("/api/minutes/actions/" + encodeURIComponent(id) + "/done", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        })
            .then(readJson)
            .then(function () {
                return loadActions();
            })
            .catch(function () {
                if (button) button.disabled = false;
                if (statusNode) {
                    statusNode.textContent = t("minutes-actions-error", "Could not load actions.");
                    statusNode.setAttribute("data-state", "err");
                }
            });
    }

    function renderActions(container, items) {
        while (container.firstChild) container.removeChild(container.firstChild);
        var root = document.createElement("div");
        root.className = "min-actions";
        var header = document.createElement("header");
        header.className = "gb-toolbar";
        var newBtn = document.createElement("button");
        newBtn.type = "button";
        newBtn.className = "gb-btn gb-btn-primary";
        newBtn.textContent = t("minutes-action-new", "New action");
        newBtn.addEventListener("click", function () {
            if (typeof window.openMinModal === "function") window.openMinModal("min-action-modal");
        });
        header.appendChild(newBtn);
        root.appendChild(header);

        var status = document.createElement("p");
        status.className = "min-inline-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        root.appendChild(status);

        var wrap = document.createElement("div");
        wrap.className = "gb-table-wrapper";
        var table = document.createElement("table");
        table.className = "gb-table";
        var thead = document.createElement("thead");
        var headRow = document.createElement("tr");
        [
            t("minutes-label-title", "Title"),
            t("minutes-col-owner", "Owner"),
            t("minutes-col-due", "Due date"),
            t("minutes-col-priority", "Priority"),
            t("minutes-label-status", "Status"),
            t("minutes-col-actions", "Actions"),
        ].forEach(function (label) {
            var th = document.createElement("th");
            th.textContent = label;
            headRow.appendChild(th);
        });
        thead.appendChild(headRow);
        table.appendChild(thead);
        var tbody = document.createElement("tbody");
        if (!items.length) {
            var emptyRow = document.createElement("tr");
            var emptyCell = document.createElement("td");
            emptyCell.colSpan = 6;
            emptyCell.className = "gb-empty";
            emptyCell.textContent = t("minutes-actions-empty", "No actions recorded.");
            emptyRow.appendChild(emptyCell);
            tbody.appendChild(emptyRow);
        } else {
            items.forEach(function (item) {
                var row = document.createElement("tr");
                var titleCell = document.createElement("td");
                titleCell.textContent = item.title || "";
                row.appendChild(titleCell);
                var ownerCell = document.createElement("td");
                ownerCell.textContent = item.owner || "";
                row.appendChild(ownerCell);
                var dueCell = document.createElement("td");
                dueCell.textContent = item.due || "—";
                row.appendChild(dueCell);
                var priorityCell = document.createElement("td");
                priorityCell.appendChild(badge(
                    item.priority || "medium",
                    item.priority === "critical" ? "err" : "warn"
                ));
                row.appendChild(priorityCell);
                var statusCell = document.createElement("td");
                var done = item.status === "done";
                statusCell.appendChild(badge(
                    done ? t("minutes-status-done", "Done") : (item.status || "open"),
                    done ? "ok" : "warn"
                ));
                row.appendChild(statusCell);
                var actionCell = document.createElement("td");
                if (done) {
                    var check = document.createElement("span");
                    check.className = "gb-ok";
                    check.textContent = "✓";
                    actionCell.appendChild(check);
                } else {
                    var doneBtn = document.createElement("button");
                    doneBtn.type = "button";
                    doneBtn.className = "gb-btn";
                    doneBtn.textContent = t("minutes-action-complete", "Complete");
                    doneBtn.addEventListener("click", function () {
                        completeAction(item.id, doneBtn, status);
                    });
                    actionCell.appendChild(doneBtn);
                }
                row.appendChild(actionCell);
                tbody.appendChild(row);
            });
        }
        table.appendChild(tbody);
        wrap.appendChild(table);
        root.appendChild(wrap);
        container.appendChild(root);
    }

    function loadActions() {
        var container = document.getElementById("min-content");
        if (!container) return Promise.resolve();
        while (container.firstChild) container.removeChild(container.firstChild);
        var loading = document.createElement("p");
        loading.className = "min-loading";
        loading.setAttribute("role", "status");
        loading.setAttribute("aria-live", "polite");
        loading.textContent = t("minutes-actions-loading", "Loading actions…");
        container.appendChild(loading);
        return apiFetch("/api/minutes/actions")
            .then(readJson)
            .then(function (body) {
                if (!container.isConnected) return;
                renderActions(container, Array.isArray(body.items) ? body.items : []);
            })
            .catch(function () {
                if (!container.isConnected) return;
                while (container.firstChild) container.removeChild(container.firstChild);
                var err = document.createElement("p");
                err.className = "gb-empty";
                err.setAttribute("role", "alert");
                err.textContent = t("minutes-actions-error", "Could not load actions.");
                container.appendChild(err);
            });
    }
    window.minutesLoadActions = loadActions;

    function exportDocument(id, format) {
        var url = "/api/minutes/documents/" + encodeURIComponent(id) + "/export?format=" + encodeURIComponent(format);
        var fallback = "minutes." + format;
        return apiFetch(url)
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                var disposition = response.headers.get("Content-Disposition") || "";
                var match = /filename="([^"]+)"/i.exec(disposition);
                var filename = match ? match[1] : fallback;
                return response.blob().then(function (blob) {
                    var link = document.createElement("a");
                    var objectUrl = URL.createObjectURL(blob);
                    link.href = objectUrl;
                    link.download = filename;
                    document.body.appendChild(link);
                    link.click();
                    document.body.removeChild(link);
                    window.setTimeout(function () { URL.revokeObjectURL(objectUrl); }, 1000);
                });
            })
            .catch(function () {
                toast(t("minutes-export-error", "Could not export."), false);
            });
    }

    function rowDocumentId(row) {
        var buttons = row.querySelectorAll("[hx-post], [hx-get]");
        for (var i = 0; i < buttons.length; i += 1) {
            var raw = buttons[i].getAttribute("hx-post") || buttons[i].getAttribute("hx-get") || "";
            var match = /\/(?:document|edit)\/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/i.exec(raw);
            if (match) return match[1];
        }
        return "";
    }

    function injectExports(root) {
        var scope = root && root.querySelectorAll ? root : document;
        var rows = scope.querySelectorAll("#min-documents-body tbody tr, .min-documents .gb-table tbody tr");
        rows.forEach(function (row) {
            if (row.getAttribute("data-minutes-export-added") === "1") return;
            var id = rowDocumentId(row);
            var cell = row.lastElementChild;
            if (!id || !cell) return;
            var controls = document.createElement("span");
            controls.className = "min-export-controls";
            var select = document.createElement("select");
            select.setAttribute("aria-label", t("minutes-export-action", "Export"));
            [
                ["txt", t("minutes-export-format-txt", "TXT")],
                ["md", t("minutes-export-format-md", "Markdown")],
                ["csv", t("minutes-export-format-csv", "CSV")],
                ["docx", t("minutes-export-format-docx", "DOCX")],
                ["pdf", t("minutes-export-format-pdf", "PDF")],
            ].forEach(function (entry) {
                var option = document.createElement("option");
                option.value = entry[0];
                option.textContent = entry[1];
                select.appendChild(option);
            });
            var button = document.createElement("button");
            button.type = "button";
            button.className = "gb-btn";
            button.textContent = t("minutes-export-action", "Export");
            button.addEventListener("click", function () {
                exportDocument(id, select.value || "txt");
            });
            controls.appendChild(select);
            controls.appendChild(button);
            cell.appendChild(controls);
            row.setAttribute("data-minutes-export-added", "1");
        });
    }

    function approveFromOwnedEndpoint(button) {
        var raw = button.getAttribute("hx-post") || "";
        var match = /^\/api\/minutes\/forms\/document\/([0-9a-f-]{36})\/approve$/i.exec(raw);
        if (!match) return false;
        button.disabled = true;
        apiFetch("/api/minutes/documents/" + match[1] + "/approve", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        })
            .then(readJson)
            .then(function () {
                if (window.htmx && typeof window.htmx.ajax === "function") {
                    window.htmx.ajax("GET", "/suite/minutes/fragments/documents", {
                        target: "#min-content",
                        swap: "innerHTML",
                    });
                } else {
                    window.location.reload();
                }
            })
            .catch(function (error) {
                button.disabled = false;
                toast(t("minutes-save-error", "Error: {message}", { message: error.message }), false);
            });
        return true;
    }

    document.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || !target.closest) return;
        var actionsTab = target.closest('[data-tab-trigger="actions"]');
        if (actionsTab) {
            event.preventDefault();
            event.stopPropagation();
            activateTab(actionsTab);
            loadActions();
            return;
        }
        var approve = target.closest('button[hx-post*="/api/minutes/forms/document/"][hx-post$="/approve"]');
        if (approve) {
            if (approveFromOwnedEndpoint(approve)) {
                event.preventDefault();
                event.stopPropagation();
            }
            return;
        }
        var transcriptCsv = target.closest(".min-transcripts .gb-toolbar button.gb-btn");
        if (transcriptCsv) {
            event.preventDefault();
            apiFetch("/api/minutes/transcripts/export")
                .then(function (response) {
                    if (!response.ok) throw new Error("HTTP " + response.status);
                    return response.blob().then(function (blob) {
                        var link = document.createElement("a");
                        var objectUrl = URL.createObjectURL(blob);
                        link.href = objectUrl;
                        link.download = "minutes-transcripts.csv";
                        document.body.appendChild(link);
                        link.click();
                        document.body.removeChild(link);
                        window.setTimeout(function () { URL.revokeObjectURL(objectUrl); }, 1000);
                    });
                })
                .catch(function () {
                    toast(t("minutes-export-error", "Could not export."), false);
                });
        }
    }, true);

    document.addEventListener("htmx:afterSwap", function () {
        injectExports(document);
    });
    document.addEventListener("htmx:afterSettle", function () {
        injectExports(document);
    });
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", function () { injectExports(document); }, { once: true });
    } else {
        injectExports(document);
    }
})(window, document);
