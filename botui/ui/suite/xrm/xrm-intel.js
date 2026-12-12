"use strict";
/* #3328 — XRM Programs and Intel sub-tabs (competitors, keywords, tools,
   signals, sources). Simple tables plus a create/edit modal. */
(function() {
    var state = { intelTab: "competitors", intel: [], programmes: [] };

    var INTEL = {
        competitors: {
            path: "/api/xrm/intel/competitors",
            columns: ["name", "url", "description"],
            fields: [
                { key: "name", required: true },
                { key: "url" },
                { key: "description", long: true }
            ]
        },
        keywords: {
            path: "/api/xrm/intel/keywords",
            columns: ["term", "intent", "volume", "difficulty"],
            fields: [
                { key: "term", required: true },
                { key: "intent" },
                { key: "volume", number: true },
                { key: "difficulty", number: true }
            ]
        },
        tools: {
            path: "/api/xrm/intel/tools",
            columns: ["name", "url", "category"],
            fields: [
                { key: "name", required: true },
                { key: "url" },
                { key: "category" }
            ]
        },
        signals: {
            path: "/api/xrm/intel/signals",
            columns: ["title", "kind", "score", "observed_at"],
            fields: [
                { key: "title", required: true },
                { key: "kind" },
                { key: "score", number: true }
            ]
        },
        sources: {
            path: "/api/xrm/intel/sources",
            columns: ["name", "url", "kind", "cadence"],
            fields: [
                { key: "name", required: true },
                { key: "url" },
                { key: "kind" },
                { key: "cadence" }
            ]
        }
    };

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

    function setResult(id, text) {
        var el = document.getElementById(id);
        if (el) el.textContent = text || "";
    }

    function label(key) {
        return esc(t("xrm-field-" + key, key));
    }

    function loadProgrammes() {
        var body = document.getElementById("xrm-programmes-body");
        if (!body) return;
        api("/api/xrm/programmes").then(function(r) {
            if (!r.ok) throw r.status;
            return r.json();
        }).then(function(rows) {
            state.programmes = rows;
            if (!rows.length) {
                body.innerHTML = '<tr><td colspan="5">' + esc(t("xrm-programs-empty", "No programmes yet")) + "</td></tr>";
                return;
            }
            body.innerHTML = rows.map(function(row) {
                return '<tr class="xrm-row" data-programme-id="' + esc(row.id) + '">' +
                    "<td>" + esc(row.name) + "</td>" +
                    "<td>" + esc(row.funder || "-") + "</td>" +
                    "<td>" + esc(row.metadata && row.metadata.deadline ? row.metadata.deadline : "-") + "</td>" +
                    "<td>" + esc(row.status) + "</td>" +
                    '<td class="row-actions"><button class="row-action" data-programme-open="' + esc(row.id) + '">' +
                    esc(t("action-view", "Open")) + '</button><button class="row-action" data-programme-edit="' + esc(row.id) + '">' +
                    esc(t("action-edit", "Edit")) + "</button></td></tr>";
            }).join("");
        }).catch(function() {
            body.innerHTML = '<tr><td colspan="5">' + esc(t("xrm-load-failed", "Could not load programmes")) + "</td></tr>";
        });
    }

    function openProgramme(record) {
        var modal = document.getElementById("xrm-modal");
        var content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        var editing = !!record;
        content.innerHTML = "<h3>" + esc(t(editing ? "action-edit" : "xrm-new-programme", editing ? "Edit" : "New programme")) + "</h3>" +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + label("name") +
            '</label><input id="xrm-programme-name" class="xrm-form-input" value="' + esc(editing ? record.name : "") + '" required></div>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + label("funder") +
            '</label><input id="xrm-programme-funder" class="xrm-form-input" value="' + esc(editing ? (record.funder || "") : "") + '"></div>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + label("url") +
            '</label><input id="xrm-programme-url" class="xrm-form-input" value="' + esc(editing ? (record.url || "") : "") + '"></div>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + label("criteria") +
            '</label><textarea id="xrm-programme-criteria" class="xrm-form-input" rows="4">' + esc(editing ? (record.criteria || "") : "") + "</textarea></div>" +
            '<div class="xrm-form-actions"><button type="button" class="xrm-form-btn secondary" onclick="closeXrmModal()">' +
            esc(t("action-cancel", "Cancel")) + '</button><button type="button" class="xrm-form-btn primary" id="xrm-programme-save">' +
            esc(t("action-save", "Save")) + "</button></div>";
        modal.classList.add("open");
        document.getElementById("xrm-programme-save").addEventListener("click", function() {
            var payload = {
                name: document.getElementById("xrm-programme-name").value.trim(),
                funder: document.getElementById("xrm-programme-funder").value,
                url: document.getElementById("xrm-programme-url").value,
                criteria: document.getElementById("xrm-programme-criteria").value
            };
            if (!payload.name) { setResult("xrm-intel-result", t("xrm-name-required", "Name is required")); return; }
            var url = "/api/xrm/programmes" + (editing ? "/" + record.id : "");
            api(url, { method: editing ? "PUT" : "POST", body: JSON.stringify(payload) }).then(function(resp) {
                if (!resp.ok) { setResult("xrm-intel-result", t("xrm-save-failed", "Save failed") + " (" + resp.status + ")"); return; }
                window.closeXrmModal();
                loadProgrammes();
            });
        });
    }

    function renderIntelHead() {
        var head = document.getElementById("xrm-intel-head");
        if (!head) return;
        var config = INTEL[state.intelTab];
        head.innerHTML = "<tr>" + config.columns.map(function(column) {
            return "<th>" + label(column) + "</th>";
        }).join("") + '<th>' + esc(t("xrm-col-actions", "Actions")) + "</th></tr>";
    }

    function loadIntel() {
        var body = document.getElementById("xrm-intel-body");
        if (!body) return;
        var config = INTEL[state.intelTab];
        renderIntelHead();
        api(config.path).then(function(r) {
            if (!r.ok) throw r.status;
            return r.json();
        }).then(function(rows) {
            state.intel = rows;
            if (!rows.length) {
                body.innerHTML = '<tr><td colspan="' + (config.columns.length + 1) + '">' +
                    esc(t("xrm-intel-empty", "No records yet")) + "</td></tr>";
                return;
            }
            body.innerHTML = rows.map(function(row) {
                var cells = config.columns.map(function(column) {
                    var value = row[column];
                    if (column === "url" && value) {
                        return '<td><a href="' + esc(value) + '" target="_blank" rel="noopener">' + esc(value) + "</a></td>";
                    }
                    return "<td>" + esc(value == null ? "-" : value) + "</td>";
                }).join("");
                return '<tr class="xrm-row" data-intel-id="' + esc(row.id) + '">' + cells +
                    '<td class="row-actions"><button class="row-action" data-intel-edit="' + esc(row.id) + '">' +
                    esc(t("action-edit", "Edit")) + "</button></td></tr>";
            }).join("");
        }).catch(function() {
            body.innerHTML = '<tr><td colspan="5">' + esc(t("xrm-load-failed", "Could not load intel")) + "</td></tr>";
        });
    }


    function openProgrammeDetail(record) {
        var modal = document.getElementById("xrm-modal");
        var content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        content.innerHTML = "<h3>" + esc(record.name) + '</h3><p class="text-muted">' +
            esc(record.funder || "") + "</p><h4>" + esc(t("xrm-programme-fields", "Form fields")) + "</h4>" +
            '<div id="xrm-programme-field-list">' + esc(t("status-loading", "Loading…")) + "</div>" +
            "<h4>" + esc(t("xrm-programme-applications", "Applications")) + "</h4>" +
            '<div id="xrm-programme-application-list">' + esc(t("status-loading", "Loading…")) + "</div>";
        modal.classList.add("open");
        api("/api/xrm/programmes/" + record.id + "/fields").then(function(r) { return r.json(); }).then(function(fields) {
            var box = document.getElementById("xrm-programme-field-list");
            if (box) {
                box.innerHTML = fields.length ? fields.map(function(field) {
                    return "<div class=\"detail-field\"><label>" + esc(field.label) + "</label><span>" +
                        esc(field.field_type) + (field.required ? " · " + esc(t("xrm-required", "required")) : "") + "</span></div>";
                }).join("") : "<p>" + esc(t("xrm-programme-no-fields", "No fields defined")) + "</p>";
            }
        });
        api("/api/xrm/applications?programme_id=" + encodeURIComponent(record.id)).then(function(r) { return r.json(); }).then(function(rows) {
            var box = document.getElementById("xrm-programme-application-list");
            if (!box) return;
            if (!rows.length) {
                box.innerHTML = "<p>" + esc(t("xrm-programme-no-applications", "No applications yet")) + "</p>";
                return;
            }
            box.innerHTML = rows.map(function(row) {
                return "<div class=\"detail-field\"><label>" + esc(row.status) + "</label><span>" +
                    esc(row.deadline || "-") + " · " + esc(JSON.stringify(row.answers || {})) + "</span></div>";
            }).join("");
        });
    }

    function openIntel(record) {
        var modal = document.getElementById("xrm-modal");
        var content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        var config = INTEL[state.intelTab];
        var editing = !!record;
        var form = config.fields.map(function(field) {
            var value = editing && record[field.key] != null ? record[field.key] : "";
            if (field.long) {
                return '<div class="xrm-form-group"><label class="xrm-form-label">' + label(field.key) +
                    '</label><textarea class="xrm-form-input" data-intel-field="' + esc(field.key) + '" rows="3">' + esc(value) + "</textarea></div>";
            }
            return '<div class="xrm-form-group"><label class="xrm-form-label">' + label(field.key) +
                '</label><input class="xrm-form-input" data-intel-field="' + esc(field.key) + '"' +
                (field.number ? ' type="number"' : "") + ' value="' + esc(value) + '"></div>';
        }).join("");
        content.innerHTML = "<h3>" + esc(t("xrm-intel-new", "New entry")) + "</h3>" + form +
            '<div class="xrm-form-actions"><button type="button" class="xrm-form-btn secondary" onclick="closeXrmModal()">' +
            esc(t("action-cancel", "Cancel")) + '</button><button type="button" class="xrm-form-btn primary" id="xrm-intel-save">' +
            esc(t("action-save", "Save")) + "</button></div>";
        modal.classList.add("open");
        document.getElementById("xrm-intel-save").addEventListener("click", function() {
            var payload = {};
            config.fields.forEach(function(field) {
                var input = content.querySelector('[data-intel-field="' + field.key + '"]');
                if (!input) return;
                var raw = input.value;
                payload[field.key] = field.number ? (raw === "" ? null : parseInt(raw, 10)) : raw;
            });
            var required = config.fields.filter(function(field) { return field.required; });
            for (var i = 0; i < required.length; i++) {
                if (!payload[required[i].key]) {
                    setResult("xrm-intel-result", t("xrm-required", "Required field missing"));
                    return;
                }
            }
            var url = config.path + (editing ? "/" + record.id : "");
            api(url, { method: editing ? "PUT" : "POST", body: JSON.stringify(payload) }).then(function(resp) {
                if (!resp.ok) { setResult("xrm-intel-result", t("xrm-save-failed", "Save failed") + " (" + resp.status + ")"); return; }
                window.closeXrmModal();
                loadIntel();
            });
        });
    }

    document.addEventListener("click", function(event) {
        var tab = event.target.closest("[data-intel-tab]");
        if (tab) {
            document.querySelectorAll("[data-intel-tab]").forEach(function(button) {
                button.classList.toggle("active", button === tab);
            });
            state.intelTab = tab.getAttribute("data-intel-tab");
            loadIntel();
            return;
        }
        if (event.target.closest("#xrm-programme-new")) { openProgramme(null); return; }
        var programmeOpen = event.target.closest("[data-programme-open]");
        if (programmeOpen) {
            var opened = state.programmes.filter(function(row) { return row.id === programmeOpen.getAttribute("data-programme-open"); })[0];
            if (opened) openProgrammeDetail(opened);
            return;
        }
        var programmeEdit = event.target.closest("[data-programme-edit]");
        if (programmeEdit) {
            var programme = state.programmes.filter(function(row) { return row.id === programmeEdit.getAttribute("data-programme-edit"); })[0];
            if (programme) openProgramme(programme);
            return;
        }
        if (event.target.closest("#xrm-intel-new")) { openIntel(null); return; }
        var intelEdit = event.target.closest("[data-intel-edit]");
        if (intelEdit) {
            var record = state.intel.filter(function(row) { return row.id === intelEdit.getAttribute("data-intel-edit"); })[0];
            if (record) openIntel(record);
        }
    });

    window.loadXrmProgrammes = loadProgrammes;
    window.loadXrmIntel = loadIntel;
})();
