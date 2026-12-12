"use strict";
/* #3328 — XRM Ideas and Content: list, create and edit from the same tab. */
(function() {
    var state = { showContent: false, ideas: [], content: [] };

    function t(key, fallback) {
        return (typeof window.gbT === "function") ? window.gbT(key, fallback) : fallback;
    }

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function api(url, opts) {
        return fetch(url, Object.assign({
            headers: window.authHeaders ? window.authHeaders({ "Content-Type": "application/json" }) : { "Content-Type": "application/json" }
        }, opts || {}));
    }

    function status(text) {
        var el = document.getElementById("xrm-content-result");
        if (el) el.textContent = text || "";
    }

    function rowsFrom(list, mapper, empty) {
        if (!list.length) return '<tr><td colspan="6">' + esc(empty) + "</td></tr>";
        return list.map(mapper).join("");
    }

    function loadIdeas() {
        var body = document.getElementById("xrm-ideas-body");
        if (!body) return;
        return api("/api/xrm/ideas").then(function(r) {
            if (!r.ok) throw r.status;
            return r.json();
        }).then(function(rows) {
            state.ideas = rows;
            body.innerHTML = rowsFrom(rows, function(row) {
                return '<tr class="xrm-row" data-idea-id="' + esc(row.id) + '">' +
                    "<td>" + esc(row.title) + "</td>" +
                    "<td>" + esc(row.stage) + "</td>" +
                    "<td>" + esc(row.score) + "</td>" +
                    "<td>" + esc(row.source || "-") + "</td>" +
                    "<td>" + esc(row.owner_id || "-") + "</td>" +
                    '<td class="row-actions"><button class="row-action" data-idea-edit="' + esc(row.id) + '">' +
                    esc(t("action-edit", "Edit")) + "</button></td></tr>";
            }, t("xrm-ideas-empty", "No ideas yet"));
        }).catch(function() {
            body.innerHTML = '<tr><td colspan="6">' + esc(t("xrm-load-failed", "Could not load ideas")) + "</td></tr>";
        });
    }

    function loadContent() {
        var body = document.getElementById("xrm-content-body");
        if (!body) return;
        return api("/api/xrm/content").then(function(r) {
            if (!r.ok) throw r.status;
            return r.json();
        }).then(function(rows) {
            state.content = rows;
            body.innerHTML = rowsFrom(rows, function(row) {
                return '<tr class="xrm-row" data-content-id="' + esc(row.id) + '">' +
                    "<td>" + esc(row.title) + "</td>" +
                    "<td>" + esc(row.kind) + "</td>" +
                    "<td>" + esc(row.status) + "</td>" +
                    "<td>" + (row.url ? '<a href="' + esc(row.url) + '" target="_blank" rel="noopener">' + esc(row.url) + "</a>" : "-") + "</td>" +
                    '<td class="row-actions"><button class="row-action" data-content-edit="' + esc(row.id) + '">' +
                    esc(t("action-edit", "Edit")) + "</button></td></tr>";
            }, t("xrm-content-empty", "No content yet"));
        }).catch(function() {
            body.innerHTML = '<tr><td colspan="5">' + esc(t("xrm-load-failed", "Could not load content")) + "</td></tr>";
        });
    }

    function openForm(kind, record) {
        var modal = document.getElementById("xrm-modal");
        var content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        var editing = !!record;
        var title = editing ? record.title : "";
        var body = editing ? (record.body || "") : "";
        var extra = "";
        if (kind === "idea") {
            extra = '<div class="xrm-form-group"><label class="xrm-form-label">' +
                esc(t("xrm-col-stage", "Stage")) + '</label><input id="xrm-idea-stage" class="xrm-form-input" value="' +
                esc(editing ? record.stage : "new") + '"></div>';
        } else {
            extra = '<div class="xrm-form-group"><label class="xrm-form-label">' +
                esc(t("xrm-content-kind", "Kind")) + '</label><select id="xrm-content-kind" class="xrm-form-select">' +
                '<option value="article">' + esc(t("xrm-content-article", "Article")) + "</option>" +
                '<option value="post">' + esc(t("xrm-content-post", "Post")) + "</option>" +
                '<option value="page">' + esc(t("xrm-content-page", "Page")) + "</option></select></div>" +
                '<div class="xrm-form-group"><label class="xrm-form-label">' +
                esc(t("xrm-col-url", "URL")) + '</label><input id="xrm-content-url" class="xrm-form-input" value="' +
                esc(editing ? (record.url || "") : "") + '"></div>';
        }
        content.innerHTML = "<h3>" + esc(t(editing ? "action-edit" : "action-create", editing ? "Edit" : "Create")) + "</h3>" +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + esc(t("xrm-col-title", "Title")) +
            '</label><input id="xrm-content-title" class="xrm-form-input" value="' + esc(title) + '" required></div>' +
            extra +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + esc(t("xrm-field-body", "Body")) +
            '</label><textarea id="xrm-content-body-input" class="xrm-form-input" rows="6">' + esc(body) + "</textarea></div>" +
            '<div class="xrm-form-actions"><button type="button" class="xrm-form-btn secondary" onclick="closeXrmModal()">' +
            esc(t("action-cancel", "Cancel")) + '</button><button type="button" class="xrm-form-btn primary" id="xrm-content-save">' +
            esc(t("action-save", "Save")) + "</button></div>";
        modal.classList.add("open");

        document.getElementById("xrm-content-save").addEventListener("click", function() {
            var payload = {
                title: document.getElementById("xrm-content-title").value.trim(),
                body: document.getElementById("xrm-content-body-input").value
            };
            if (!payload.title) { status(t("xrm-title-required", "Title is required")); return; }
            var url = "/api/xrm/" + kind;
            var method = "POST";
            if (kind === "idea") {
                payload.stage = document.getElementById("xrm-idea-stage").value;
                if (editing) { url += "/" + record.id; method = "PUT"; }
            } else {
                payload.kind = document.getElementById("xrm-content-kind").value;
                payload.url = document.getElementById("xrm-content-url").value;
                if (editing) { url += "/" + record.id; method = "PUT"; }
            }
            api(url, { method: method, body: JSON.stringify(payload) }).then(function(resp) {
                if (!resp.ok) { status(t("xrm-save-failed", "Save failed") + " (" + resp.status + ")"); return; }
                window.closeXrmModal();
                status(t("xrm-saved", "Saved"));
                if (kind === "idea") loadIdeas(); else loadContent();
            });
        });
    }

    document.addEventListener("click", function(event) {
        var toggle = event.target.closest("#xrm-ideas-toggle");
        if (toggle) {
            state.showContent = !state.showContent;
            var ideasTable = document.getElementById("xrm-ideas-table");
            var contentTable = document.getElementById("xrm-content-table");
            if (ideasTable) ideasTable.hidden = state.showContent;
            if (contentTable) contentTable.hidden = !state.showContent;
            toggle.textContent = t(state.showContent ? "xrm-ideas" : "xrm-content", state.showContent ? "Ideas" : "Content");
            if (state.showContent) loadContent();
            return;
        }
        var newIdea = event.target.closest("#xrm-idea-new");
        if (newIdea) { openForm("idea", null); return; }
        var editIdea = event.target.closest("[data-idea-edit]");
        if (editIdea) {
            var idea = state.ideas.filter(function(item) { return item.id === editIdea.getAttribute("data-idea-edit"); })[0];
            if (idea) openForm("idea", idea);
            return;
        }
        var editContent = event.target.closest("[data-content-edit]");
        if (editContent) {
            var item = state.content.filter(function(row) { return row.id === editContent.getAttribute("data-content-edit"); })[0];
            if (item) openForm("content", item);
        }
    });

    window.loadXrmIdeas = function() {
        if (state.showContent) return loadContent();
        return loadIdeas();
    };
    window.loadXrmContent = loadContent;
})();
