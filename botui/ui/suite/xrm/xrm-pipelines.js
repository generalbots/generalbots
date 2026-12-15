"use strict";
/* #3328 — branch pipelines. Persisted stage keys identify records and must
   survive label edits. PUT upserts stages and cannot remove persisted rows. */
(function () {
    const endpoint = "/api/xrm/pipelines";
    const t = (key, fallback) => window.gbT ? window.gbT(key, fallback) : fallback;
    const esc = value => String(value ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;")
        .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    const tr = (key, fallback) => esc(t(key, fallback));

    async function request(url, method = "GET", body) {
        const headers = { Accept: "application/json" };
        if (body) {
            headers["Content-Type"] = "application/json";
            const token = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (token) headers["X-CSRF-Token"] = decodeURIComponent(token[1]);
        }
        const options = { method, credentials: "include", headers, body: JSON.stringify(body) };
        if (!window.GBSession?.fetch && window.authHeaders) options.headers = window.authHeaders(headers);
        const response = window.GBSession?.fetch
            ? await window.GBSession.fetch(url, options)
            : await fetch(url, options);
        if (!response.ok) {
            const error = new Error();
            error.status = response.status;
            throw error;
        }
        return response.json();
    }

    function stageRow(stage) {
        const name = stage.label || stage.name;
        const fields = Array.isArray(stage.required_fields) ? stage.required_fields.join(", ") : "";
        const outcome = stage.is_won ? tr("xrm-stage-won", "Won") : stage.is_lost ? tr("xrm-stage-lost", "Lost") : "";
        return `<div class="xp-stage-row" data-stage-id="${esc(stage.id)}">
            <div class="xp-position"></div>
            <label class="xp-name"><span>${tr("xrm-col-stage", "Stage")}</span>
                <input class="xrm-form-input xp-label" required maxlength="120" value="${esc(name)}">
                ${outcome ? `<small class="${stage.is_won ? "xp-won" : "xp-lost"}">${outcome}</small>` : ""}
            </label>
            <label><span>${tr("xrm-col-probability", "Probability")} (%)</span>
                <input class="xrm-form-input xp-prob" type="number" required min="0" max="100" value="${esc(stage.probability ?? 0)}">
            </label>
            <label><span>${tr("xrm-editor-sla", "SLA (days)")}</span>
                <input class="xrm-form-input xp-sla" type="number" min="0" max="2147483647" value="${esc(stage.sla_days)}">
            </label>
            <label class="xp-fields"><span>${tr("xrm-editor-fields", "Required fields")}</span>
                <input class="xrm-form-input xp-required" value="${esc(fields)}"
                    placeholder="${tr("xrm-required-fields", "Required fields (comma separated)")}">
            </label>
            <div class="xp-controls">
                <button type="button" class="xp-up" aria-label="${tr("xrm-move-up", "Move up")}">↑</button>
                <button type="button" class="xp-down" aria-label="${tr("xrm-move-down", "Move down")}">↓</button>
                ${stage.id ? "" : `<button type="button" class="xp-remove" aria-label="${tr("action-remove", "Remove")}">×</button>`}
            </div>
        </div>`;
    }

    function collectStages(list, selected) {
        const keys = new Set(selected.stages.map(stage => stage.key || stage.name));
        const names = new Set();
        const stages = [];
        for (const row of list.children) {
            const current = selected.stages.find(stage => stage.id === row.dataset.stageId);
            const input = row.querySelector(".xp-label");
            const label = input.value.trim();
            const normalized = label.toLowerCase();
            if (!label || names.has(normalized)) {
                input.focus();
                input.setCustomValidity(label ? t("xrm-editor-duplicate", "Use a different name for each stage.")
                    : t("xrm-name-required", "Name is required"));
                input.reportValidity();
                input.setCustomValidity("");
                return null;
            }
            names.add(normalized);
            let key = current?.key || current?.name;
            if (!key) {
                // New stages are intermediate, even if a user calls one "Won".
                const stem = "stage_" + normalized.normalize("NFKD").replace(/[^a-z0-9]+/g, "_").slice(0, 45);
                key = stem;
                for (let suffix = 2; keys.has(key); suffix++) key = stem + "_" + suffix;
                keys.add(key);
            }
            const fields = row.querySelector(".xp-required");
            const sla = row.querySelector(".xp-sla");
            stages.push({
                id: current?.id ?? null, key, label, stage_order: stages.length + 1,
                probability: row.querySelector(".xp-prob").valueAsNumber,
                sla_days: sla.value === "" ? null : sla.valueAsNumber,
                required_fields: current && fields.value === fields.defaultValue ? current.required_fields :
                    [...new Set(fields.value.split(",").map(value => value.trim()).filter(Boolean))]
            });
        }
        return stages;
    }

    function openEditor(categorySlug, pipelineId) {
        const modal = document.getElementById("xrm-modal");
        const content = document.getElementById("xrm-modal-content");
        if (!modal || !content) return;
        const opener = document.activeElement;
        content.innerHTML = `<form id="xp-editor" role="dialog" aria-modal="true" aria-labelledby="xp-title">
            <header><h3 id="xp-title">${tr("xrm-pipelines-editor", "Pipelines")}</h3>
                <p>${tr("xrm-editor-branch", "Changes apply to this branch. Clone a pipeline to create a separate workflow.")}</p>
            </header>
            <fieldset disabled>
                <div class="xp-toolbar">
                    <label>${tr("xrm-pipeline", "Pipeline")}<select id="xp-pipeline" class="xrm-form-select"></select></label>
                    <label>${tr("xrm-clone-name", "Clone name")}
                        <input id="xp-clone-name" maxlength="120" class="xrm-form-input" placeholder="${tr("xrm-clone-placeholder", "Custom pipeline")}">
                    </label>
                    <button type="button" class="xrm-form-btn secondary" id="xp-clone">${tr("xrm-clone", "Clone")}</button>
                </div>
                <div id="xp-stages"></div>
                <p id="xp-empty" hidden>${tr("xrm-stages-empty", "This pipeline has no stages yet")}</p>
                <button type="button" class="xrm-form-btn secondary" id="xp-add">+ ${tr("xrm-editor-add", "Add stage")}</button>
            </fieldset>
            <footer>
                <p id="xp-result" role="status" aria-live="polite"></p>
                <button type="button" class="xrm-form-btn secondary" id="xp-retry" hidden>${tr("action-retry", "Retry")}</button>
                <button type="button" class="xrm-form-btn secondary" id="xp-close">${tr("action-cancel", "Cancel")}</button>
                <button type="submit" class="xrm-form-btn primary" id="xp-save" disabled>${tr("action-save", "Save")}</button>
            </footer>
        </form>`;
        modal.classList.add("open");
        if (typeof window.xrmInitToolbarOverflow === "function") window.xrmInitToolbarOverflow();
        const form = content.querySelector("#xp-editor");
        const find = selector => form.querySelector(selector);
        const select = find("#xp-pipeline");
        const list = find("#xp-stages");
        const cloneName = find("#xp-clone-name");
        const status = find("#xp-result");
        let rows = [], selected = null, busy = false, dirty = false;

        function report(message, error = false) {
            status.textContent = message;
            status.classList.toggle("xp-error", error);
        }

        function update() {
            find("fieldset").disabled = busy || !selected;
            find("#xp-save").disabled = busy || !dirty || !list.children.length;
            find("#xp-add").disabled = list.children.length >= 999;
            find("#xp-empty").hidden = !!list.children.length || !selected;
            for (const row of list.children) {
                row.querySelector(".xp-up").disabled = !row.previousElementSibling;
                row.querySelector(".xp-down").disabled = !row.nextElementSibling;
            }
        }

        function choose(view) {
            selected = view;
            dirty = false;
            select.replaceChildren();
            for (const { pipeline } of rows) {
                const slug = pipeline.category_slug;
                const category = t("xrm-cat-" + slug.replace(/_/g, "-"), slug.replace(/_/g, " "));
                select.add(new Option(category + " · " + pipeline.name, pipeline.id));
            }
            select.value = view.pipeline.id;
            list.innerHTML = view.stages.map(stageRow).join("");
            cloneName.value = "";
            report("");
            update();
        }

        async function load() {
            find("#xp-retry").hidden = true;
            report(t("xrm-loading", "Loading…"));
            try {
                rows = await request(endpoint);
                const match = rows.find(view => view.pipeline.id === pipelineId)
                    || rows.find(view => view.pipeline.category_slug === categorySlug && view.pipeline.is_default)
                    || rows.find(view => view.pipeline.category_slug === categorySlug)
                    || rows[0];
                if (!match) {
                    report(t("xrm-editor-empty", "No pipelines available."));
                    find("#xp-retry").hidden = false;
                    return;
                }
                choose(match);
                if (form.isConnected) select.focus();
            } catch (error) {
                report(t("xrm-load-failed", "Could not load records") + (error.status ? " (" + error.status + ")" : ""), true);
                find("#xp-retry").hidden = false;
            }
        }

        async function persist(clone) {
            if (busy || !selected) return;
            const source = selected.pipeline;
            const name = cloneName.value.trim();
            if (clone && dirty) return report(t("xrm-editor-clone-dirty", "Save your stage changes before cloning."), true);
            if (clone && !name) {
                cloneName.focus();
                return report(t("xrm-clone-name-required", "Clone name is required"), true);
            }
            const stages = clone ? null : collectStages(list, selected);
            if (!clone && !stages?.length) return;
            busy = true;
            update();
            report(t("label-saving", "Saving..."));
            try {
                const view = clone ? await request(endpoint, "POST", {
                    category_slug: source.category_slug, name, clone_from: source.id, entity_type: source.entity_type
                }) : await request(endpoint + "/" + encodeURIComponent(source.id) + "/stages", "PUT", { stages });
                if (clone) rows.push(view);
                else rows[rows.indexOf(selected)] = view;
                choose(view);
                report(clone ? t("xrm-cloned", "Pipeline cloned") : t("xrm-saved", "Saved"));
                document.dispatchEvent(new CustomEvent("xrm:pipelines-changed", {
                    detail: { categorySlug: view.pipeline.category_slug, pipelineId: view.pipeline.id }
                }));
            } catch (error) {
                if (error.status === 403) report(t("xrm-editor-admin", "Only branch administrators can edit pipelines."), true);
                else if (clone && error.status === 422) report(t("xrm-editor-bot", "This branch needs an active bot to create a pipeline."), true);
                else if (!error.status) report(t("xrm-editor-network", "Connection interrupted. Reload the pipeline to check for saved changes."), true);
                else report(t("xrm-save-failed", "Save failed") + " (" + error.status + ")", true);
            } finally {
                busy = false;
                update();
            }
        }

        function change() {
            dirty = true;
            report("");
            update();
        }

        function discard() {
            if (busy) return Promise.resolve(false);
            if (!dirty) return Promise.resolve(true);
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                return window.GBModal.confirm(t("xrm-editor-discard", "Discard unsaved stage changes?"), { destructive: true });
            }
            return Promise.resolve(false);
        }

        function close() {
            discard().then(function (ok) {
                if (!ok) return;
                var toolbar = document.querySelector("#xp-editor .xp-toolbar");
                if (toolbar && window.GBToolbarOverflow) window.GBToolbarOverflow.destroy(toolbar);
                window.closeXrmModal();
                opener?.focus();
            });
        }

        select.onchange = () => {
            const wanted = select.value;
            discard().then(function (ok) {
                if (!ok) {
                    select.value = selected.pipeline.id;
                    return;
                }
                choose(rows.find(view => view.pipeline.id === wanted));
            });
        };
        list.oninput = change;
        list.onclick = event => {
            const button = event.target.closest("button");
            if (!button) return;
            const row = button.closest(".xp-stage-row");
            if (button.matches(".xp-remove")) row.remove();
            else if (button.matches(".xp-up")) list.insertBefore(row, row.previousElementSibling);
            else if (button.matches(".xp-down")) list.insertBefore(row.nextElementSibling, row);
            change();
            (row.isConnected ? row.querySelector(".xp-label") : find("#xp-add")).focus();
        };
        find("#xp-add").onclick = () => {
            list.insertAdjacentHTML("beforeend", stageRow({}));
            change();
            list.lastElementChild.querySelector(".xp-label").focus();
        };
        find("#xp-retry").onclick = load;
        find("#xp-close").onclick = close;
        find("#xp-clone").onclick = () => persist(true);
        cloneName.onkeydown = event => {
            if (event.key === "Enter") { event.preventDefault(); persist(true); }
        };
        form.onsubmit = event => {
            event.preventDefault();
            if (dirty) persist(false);
        };
        form.onkeydown = event => {
            if (event.key === "Escape") { event.stopPropagation(); close(); }
            if (event.key !== "Tab") return;
            const controls = [...form.querySelectorAll("button:enabled:not([hidden]), input:enabled, select:enabled")];
            const first = controls[0], last = controls[controls.length - 1];
            if (event.shiftKey && event.target === first) { event.preventDefault(); last.focus(); }
            if (!event.shiftKey && event.target === last) { event.preventDefault(); first.focus(); }
        };
        find("#xp-close").focus();
        load();
    }

    window.openXrmPipelineEditor = openEditor;
    if (window.__xrmEditorBound) return;
    window.__xrmEditorBound = true;
    document.addEventListener("click", event => {
        if (event.target.closest("#pipeline-editor-btn")) window.openXrmPipelineEditor();
        if (event.target.closest("#xrm-modal.open .xrm-modal-backdrop")) {
            const close = document.querySelector("#xp-editor #xp-close");
            if (close) { event.stopPropagation(); close.click(); }
        }
    }, true);
})();
