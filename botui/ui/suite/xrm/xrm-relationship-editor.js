"use strict";

/* Record editor dialog used by xrm-relationships.js. The shared API, labels
   and schema helpers are injected so this module has no duplicate state. */
(function (window) {
    function create(helpers) {
        var api = helpers.api;
        var esc = helpers.esc;
        var xrmT = helpers.xrmT;
        var label = helpers.label;
        var options = helpers.options;
        var portfolios = helpers.portfolios;
        var displayName = helpers.displayName;
        var keyOf = helpers.keyOf;

    function editor({ dialog, row, lane, views, meta, kind, view, stage, category, onSaved }) {
        const account = kind === "accounts";
        const custom = row?.custom_fields || {};
        const heading = row ? esc(displayName(row)) :
            account ? label("new-account", "New account") : label("new-contact", "New contact");
        const base = account ? [
            ["name", xrmT("col-name", "Name")], ["industry", xrmT("col-industry", "Industry")],
            ["website", label("website", "Website")]
        ] : [
            ["first_name", label("first", "First name")], ["last_name", label("last", "Last name")],
            ["company", xrmT("company", "Company")], ["job_title", label("title", "Job title")]
        ];
        base.push(["email", xrmT("email", "Email"), "email"], ["phone", xrmT("phone", "Phone"), "tel"]);
        const fields = new Map(base.map(([key, name, type]) => [key, { name, type, value: row?.[key] }]));
        const notes = account ? "description" : "notes";
        fields.set(notes, { name: xrmT("notes", "Notes"), type: "textarea", value: row?.[notes] });
        function add(key, name, type) {
            if (fields.has(key) || ["pipeline_id", "stage", "__proto__", "constructor", "prototype"].includes(key)) return;
            fields.set(key, { name, type, value: custom[key], custom: true });
        }
        if (!account) {
            add("consent_email", label("consent", "Email marketing consent"), "boolean");
            // Match botmarketing's legacy consent precedence, then write the canonical flag.
            const current = custom.consent_email ?? custom.consent?.email ?? custom["consent.email"]
                ?? custom.email_consent ?? custom.email_opt_in;
            fields.get("consent_email").value = /^(true|1|yes|y|opt_in|opted_in)$/i.test(String(current).trim());
        }
        add("next_action", label("next-step", "Next action"), "text");
        add("follow_up_date", label("due", "Follow-up date"), "date");
        for (const field of meta.field_schema?.fields || []) {
            add(field.key, esc(field.label || field.key), field.key === "invoice_email" ? "email" : field.type);
        }
        for (const item of views.flatMap(item => item.stages)) {
            for (const key of item.required_fields || []) add(key, esc(key), "text");
        }
        const inputs = Array.from(fields, ([key, field]) => {
            let type = field.type === "boolean" ? "checkbox" : field.type;
            if (!["checkbox", "number", "email", "date", "tel", "url", "textarea"].includes(type)) type = "text";
            const input = type === "textarea" ? `<textarea rows="3">${esc(field.value)}</textarea>` :
                `<input type="${type}" ${type === "checkbox" ? (field.value === true ? "checked" : "") :
                    `value="${esc(field.value)}"`} ${type === "number" ? 'step="any"' : ""}>`;
            return `<label class="xr-${type}"><span>${field.name}</span>${input}</label>`;
        });
        dialog.innerHTML = `<form>
            <header><small>${portfolios()[category]}</small><h2 id="xr-heading">${heading}</h2></header>
            <div class="xr-grid">
                <label>${xrmT("pipeline", "Pipeline")}<select class="xr-pipe" ${!row ? "disabled" : ""}>
                    ${options([...(view ? [] : [["", unassignedOption()]]),
                        ...views.map(item => [item.pipeline.id, esc(item.pipeline.name)])], lane?.pipeline || view?.pipeline.id)}</select></label>
                <label>${xrmT("stage", "Stage")}<select class="xr-stage" ${!row ? "disabled" : ""}></select></label>
                ${inputs.join("")}
            </div>
            <footer><span role="status" aria-live="polite"></span>
                <button type="button">${label("cancel", "Cancel")}</button>
                ${row && window.GBEntityChat?.open ? `<button type="button" class="xr-chat">${esc(window.gbT?.("entity-chat-open", "Open in Chat") || "Open in Chat")}</button>` : ""}
                <button type="submit" class="xr-primary">${label("save", "Save")}</button>
            </footer>
        </form>`;
        const form = dialog.querySelector("form");
        const pipeline = form.querySelector(".xr-pipe");
        const phase = form.querySelector(".xr-stage");
        const notice = form.querySelector("footer span");
        const submit = form.querySelector('[type="submit"]');
        const cancel = form.querySelector('[type="button"]');
        const chat = form.querySelector(".xr-chat");
        if (row && chat) chat.onclick = () => {
            if (cancel.disabled) return;
            dialog.close();
            dialog.resume = row.id;
            window.GBEntityChat.open({ type: account ? "account" : "contact", id: row.id,
                name: account ? row.name : [row.first_name, row.last_name].filter(Boolean).join(" ") });
        };
        const selected = () => views.find(item => item.pipeline.id === pipeline.value);
        const moved = () => !!row && (pipeline.value !== (view?.pipeline.id || "") || phase.value !== (stage ? keyOf(stage) : ""));
        function unassignedOption() { return label("unassigned", "Unassigned"); }
        const controls = form.querySelectorAll("input,textarea");
        let index = 0;
        for (const field of fields.values()) {
            field.input = controls[index++];
            field.initial = field.input.type === "checkbox" ? field.input.checked : field.input.value;
        }
        function requirements() {
            const target = selected()?.stages.find(item => keyOf(item) === phase.value);
            const required = moved() ? target?.required_fields || [] : [];
            for (const [key, field] of fields) {
                const needed = (key === (account ? "name" : "first_name") && (!row || field.value)) || required.includes(key);
                field.input.required = needed && field.input.type !== "checkbox";
                field.input.closest("label").classList.toggle("xr-required", field.input.required);
            }
            notice.innerHTML = required.length ? label("missing", "Complete the required fields to enter this stage.") : "";
            submit.disabled = moved() && !target;
        }
        function stages(chosen) {
            const stages = selected()?.stages || [];
            const items = stages.map(item => [keyOf(item), esc(item.label || item.name)]);
            if ((!stage && row && pipeline.value === (view?.pipeline.id || "")) || !items.length) {
                items.unshift(["", unassignedOption()]);
            }
            phase.innerHTML = options(items, chosen);
            requirements();
        }
        stages(lane?.stage || (stage && keyOf(stage)));
        pipeline.onchange = () => stages();
        phase.onchange = requirements;
        cancel.onclick = () => dialog.close();
        dialog.oncancel = event => { if (cancel.disabled) event.preventDefault(); };
        form.onsubmit = async event => {
            event.preventDefault();
            const data = { custom_fields: {} };
            for (const [key, field] of fields) {
                const input = field.input;
                const value = input.type === "checkbox" ? input.checked :
                    input.type === "number" && input.value ? input.valueAsNumber : input.value.trim();
                if (input.required && !value && value !== 0) {
                    notice.innerHTML = label("missing", "Complete the required fields to enter this stage.");
                    input.focus();
                    return;
                }
                if ((input.type === "checkbox" ? input.checked : input.value) !== field.initial) {
                    (field.custom ? data.custom_fields : data)[key] = value;
                }
            }
            if (!row) data.category = category;
            if (moved()) Object.assign(data.custom_fields, { pipeline_id: pipeline.value, stage: phase.value });
            submit.disabled = cancel.disabled = true;
            const path = row ? kind + "/" + encodeURIComponent(row.id) : kind;
            try {
                if (row && (await api(path)).data.updated_at !== row.updated_at) {
                    notice.innerHTML = label("changed", "This record changed. Reopen it before saving.");
                    return;
                }
                const { data: saved } = await api(path, data, row?.updated_at);
                if (!row && Object.entries(data).some(([key, value]) => {
                    if (key === "category") return saved.category_slug !== category;
                    if (key === "custom_fields") return Object.entries(value).some(([k, v]) => saved.custom_fields?.[k] !== v);
                    return saved[key] !== value;
                })) {
                    notice.innerHTML = label("duplicate", "This record already exists. Review the existing details before making changes.");
                    return;
                }
                dialog.close();
                onSaved(label("saved", "Record saved"));
            } catch (error) {
                if (error.message === "412") notice.innerHTML = label("changed", "This record changed. Reopen it before saving.");
                else if (error.message === "403") notice.innerHTML = label("denied", "You do not have permission to edit this record.");
                else notice.innerHTML = label("write-failed", "Could not save the record. Check the fields and try again.");
            } finally {
                submit.disabled = cancel.disabled = false;
            }
        };
        dialog.showModal();
    }

        return editor;
    }

    window.GBXrmRelationshipEditor = { create: create };
})(window);
