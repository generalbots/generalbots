"use strict";
/* #3328 — pipeline editor: pick a category pipeline, clone it for the branch,
   rename/reorder stages, set probability and the required fields per stage. */
(function() {
    var state = { pipelines: [], selected: null };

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

    function result(text) {
        var el = document.getElementById("xp-result");
        if (el) el.textContent = text || "";
    }

    function requiredText(stage) {
        if (Array.isArray(stage.required_fields)) return stage.required_fields.join(", ");
        return "";
    }

    function renderStages() {
        var box = document.getElementById("xp-stages");
        if (!box || !state.selected) return;
        var stages = state.selected.stages || [];
        if (!stages.length) {
            box.innerHTML = '<p class="xrm-bulk-result">' + esc(t("xrm-stages-empty", "This pipeline has no stages yet")) + "</p>";
            return;
        }
        box.innerHTML = stages.map(function(stage, index) {
            return '<div class="xp-stage-row" data-stage-id="' + esc(stage.id) + '" data-key="' + esc(stage.key || stage.name) + '">' +
                '<input class="xrm-form-input xp-label" value="' + esc(stage.label || stage.name) + '" aria-label="' + esc(t("xrm-col-stage", "Stage")) + '">' +
                '<input class="xrm-form-input xp-prob" type="number" min="0" max="100" value="' + esc(stage.probability) + '" aria-label="' + esc(t("xrm-col-probability", "Probability")) + '">' +
                '<input class="xrm-form-input xp-required" value="' + esc(requiredText(stage)) + '" placeholder="' + esc(t("xrm-required-fields", "Required fields (comma separated)")) + '">' +
                '<button type="button" class="btn-secondary xp-up" data-index="' + index + '" aria-label="' + esc(t("xrm-move-up", "Move up")) + '">↑</button>' +
                '<button type="button" class="btn-secondary xp-down" data-index="' + index + '" aria-label="' + esc(t("xrm-move-down", "Move down")) + '">↓</button>' +
                "</div>";
        }).join("");
    }

    function collectStages() {
        var rows = document.querySelectorAll("#xp-stages .xp-stage-row");
        return Array.prototype.map.call(rows, function(row, index) {
            var required = (row.querySelector(".xp-required").value || "")
                .split(",").map(function(value) { return value.trim(); }).filter(Boolean);
            return {
                id: row.getAttribute("data-stage-id"),
                key: row.getAttribute("data-key"),
                label: row.querySelector(".xp-label").value.trim(),
                stage_order: index + 1,
                probability: parseInt(row.querySelector(".xp-prob").value, 10) || 0,
                required_fields: required
            };
        });
    }

    function loadPipelines(selectedCategory) {
        return api("/api/xrm/pipelines").then(function(r) {
            if (!r.ok) throw r.status;
            return r.json();
        }).then(function(rows) {
            state.pipelines = rows;
            var select = document.getElementById("xp-pipeline");
            if (!select) return;
            select.innerHTML = rows.map(function(view) {
                var pipeline = view.pipeline;
                return '<option value="' + esc(pipeline.id) + '" data-category="' + esc(pipeline.category_slug) + '">' +
                    esc(pipeline.category_slug + " · " + pipeline.name) + "</option>";
            }).join("");
            var match = rows.filter(function(view) {
                return !selectedCategory || view.pipeline.category_slug === selectedCategory;
            })[0] || rows[0];
            if (match) {
                select.value = match.pipeline.id;
                state.selected = match;
                renderStages();
            }
        }).catch(function() {
            result(t("xrm-load-failed", "Could not load pipelines"));
        });
    }

    function openEditor() {
        var modal = document.getElementById("xrm-modal");
        var content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        content.innerHTML = "<h3>" + esc(t("xrm-pipelines-editor", "Pipelines")) + "</h3>" +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + esc(t("xrm-pipeline", "Pipeline")) +
            '</label><select id="xp-pipeline" class="xrm-form-select"></select></div>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">' + esc(t("xrm-clone-name", "Clone name")) +
            '</label><input id="xp-clone-name" class="xrm-form-input" placeholder="' + esc(t("xrm-clone-placeholder", "Custom pipeline")) + '">' +
            '<button type="button" class="btn-secondary" id="xp-clone">' + esc(t("xrm-clone", "Clone")) + "</button></div>" +
            '<div id="xp-stages" class="xp-stages"></div>' +
            '<div class="xrm-form-actions"><button type="button" class="xrm-form-btn secondary" onclick="closeXrmModal()">' +
            esc(t("action-cancel", "Cancel")) + '</button><button type="button" class="xrm-form-btn primary" id="xp-save">' +
            esc(t("action-save", "Save")) + "</button></div>" +
            '<p class="xrm-bulk-result" id="xp-result" role="status" aria-live="polite"></p>';
        modal.classList.add("open");
        loadPipelines(null);

        document.getElementById("xp-pipeline").addEventListener("change", function() {
            var id = this.value;
            state.selected = state.pipelines.filter(function(view) { return view.pipeline.id === id; })[0] || null;
            renderStages();
        });
        document.getElementById("xp-clone").addEventListener("click", function() {
            if (!state.selected) return;
            var name = (document.getElementById("xp-clone-name").value || "").trim();
            if (!name) { result(t("xrm-clone-name-required", "Clone name is required")); return; }
            api("/api/xrm/pipelines", {
                method: "POST",
                body: JSON.stringify({
                    category_slug: state.selected.pipeline.category_slug,
                    name: name,
                    clone_from: state.selected.pipeline.id
                })
            }).then(function(resp) {
                if (!resp.ok) { result(t("xrm-save-failed", "Save failed") + " (" + resp.status + ")"); return; }
                result(t("xrm-cloned", "Pipeline cloned"));
                loadPipelines(state.selected.pipeline.category_slug);
            });
        });
        document.getElementById("xp-save").addEventListener("click", function() {
            if (!state.selected) return;
            var stages = collectStages();
            if (!stages.length) { result(t("xrm-stages-empty", "This pipeline has no stages yet")); return; }
            api("/api/xrm/pipelines/" + state.selected.pipeline.id + "/stages", {
                method: "PUT",
                body: JSON.stringify({ stages: stages })
            }).then(function(resp) {
                if (!resp.ok) { result(t("xrm-save-failed", "Save failed") + " (" + resp.status + ")"); return; }
                result(t("xrm-saved", "Saved"));
                if (window.loadXrmStages) window.loadXrmStages();
            });
        });
    }

    document.addEventListener("click", function(event) {
        if (event.target.closest("#pipeline-editor-btn")) { openEditor(); return; }
        var row = event.target.closest("#xp-stages .xp-stage-row");
        if (!row) return;
        var list = document.querySelector("#xp-stages");
        if (event.target.closest(".xp-up") && row.previousElementSibling) {
            list.insertBefore(row, row.previousElementSibling);
        } else if (event.target.closest(".xp-down") && row.nextElementSibling) {
            list.insertBefore(row.nextElementSibling, row);
        }
    });
})();
