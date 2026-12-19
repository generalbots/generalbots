/* Portfolio records are ordinary branch accounts and contacts. Category metadata
   defines their fields and allowed transitions, including branch pipeline clones. */
(() => {
    "use strict";
    const pageSize = 100;
    const esc = value => String(value ?? "").replace(/[&<>"']/g,
        char => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]);
    const xrmT = (key, fallback) => esc(window.gbT?.("xrm-" + key, fallback) || fallback);
    const label = (key, fallback) => xrmT("rel-" + key, fallback);
    const options = (entries, selected) => entries.map(([key, name]) =>
        `<option value="${esc(key)}" ${key === selected ? "selected" : ""}>${name}</option>`).join("");
    const displayName = row => row.name || [row.first_name, row.last_name].filter(Boolean).join(" ")
        || row.company || row.email || row.phone || "—";
    const keyOf = stage => stage.key || stage.name;
    const portfolios = () => ({
        investor_fund: label("funds", "Investment funds"), investor_angel: label("angels", "Angel investors"),
        partner: label("partners", "Partners"), customer: label("customers", "Customers")
    });

    async function api(path, body, revision) {
        const headers = { Accept: "application/json" };
        const init = { credentials: "same-origin", headers };
        if (path.includes("?") && !path.startsWith("pipelines")) headers.Prefer = "count=stages";
        if (revision) headers["If-Match"] = JSON.stringify(revision);
        if (body) {
            init.method = path.includes("/") ? "PUT" : "POST";
            init.body = JSON.stringify(body);
            headers["Content-Type"] = "application/json";
            const csrf = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (csrf) headers["X-CSRF-Token"] = decodeURIComponent(csrf[1]);
        }
        const url = "/api/xrm/" + path;
        const response = await (window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init));
        if (!response.ok) throw new Error(String(response.status));
        const data = await response.json();
        if (Array.isArray(data?.rows) && Array.isArray(data.stage_counts)) {
            return { data: data.rows, groups: data.stage_counts, total: data.total };
        }
        return { data, total: Number(response.headers.get("X-Total-Count") ?? data.length) };
    }

    let active;
    const loadRelationships = window.loadXrmRelationships = async function (category, scopeRoot) {
        const root = (scopeRoot && scopeRoot.querySelector
            ? scopeRoot.querySelector("#xrm-relationships-view") : null)
            || document.getElementById("xrm-relationships-view");
        if (!root) return;
        if (!Object.hasOwn(portfolios(), category)) category = active?.category || "investor_fund";
        const state = { category, offset: 0, search: "", mode: "board", version: 0, root };
        active = state;
        const live = () => state === active && root.isConnected;
        const find = selector => root.querySelector(selector);
        const waiting = xrmT("loading", "Loading…");
        const retry = () => `${label("failed", "Unable to load this portfolio. Please retry.")}
            <button type="button" data-action="retry">${label("retry", "Retry")}</button>`;
        root.innerHTML = `<section class="xr-wrap">
            <div class="xr-portfolios" role="group" aria-label="${label("portfolio", "Portfolio")}">
                ${Object.entries(portfolios()).map(([key, name]) =>
                    `<button type="button" data-portfolio="${key}" aria-pressed="${key === category}">${name}</button>`).join("")}
            </div>
            <div class="xr-tools">
                <select class="xr-category" aria-label="${label("portfolio", "Portfolio")}">
                    ${options(Object.entries(portfolios()), category)}</select>
                <select class="xr-kind" aria-label="${label("kind", "Record type")}" disabled>
                    ${options([["accounts", xrmT("accounts", "Accounts")], ["contacts", xrmT("contacts", "Contacts")]])}</select>
                <input type="search" placeholder="${label("search", "Search this portfolio")}"
                    aria-label="${label("search", "Search this portfolio")}" disabled>
                <div class="xr-switch">
                    <button type="button" data-action="board" aria-pressed="true">${label("board", "Board")}</button>
                    <button type="button" data-action="list" aria-pressed="false">${label("list", "List")}</button>
                </div>
                <button type="button" data-action="campaign" hidden>${xrmT("campaigns-empty-action", "Create a campaign")}</button>
                <button type="button" data-action="edit">${label("edit-pipeline", "Edit pipeline")}</button>
                <button type="button" class="xr-primary" data-action="new" disabled>+</button>
            </div>
            <div class="xr-meta">
                <span class="xr-status" role="status" aria-live="polite">${waiting}</span>
                <span class="xr-count" role="status" aria-live="polite"></span>
                <button data-action="previous" disabled>${label("previous", "Previous")}</button>
                <form class="xr-jump" hidden><label>${esc(window.gbT?.("pagination-go-to-page", "Go to page") || "Go to page")}
                    <input type="number" min="1" required><span></span></label>
                    <button type="submit" aria-label="${esc(window.gbT?.("pagination-go-to-page", "Go to page") || "Go to page")}">→</button></form>
                <button data-action="next" disabled>${label("next", "Next")}</button>
            </div>
            <div class="xr-results"></div>
            <dialog class="xr-dialog" aria-labelledby="xr-heading"></dialog>
        </section>`;
        const status = find(".xr-status");
        const results = find(".xr-results");
        const dialog = find("dialog");
        const kind = find(".xr-kind");
        const search = find("input[type=search]");
        const create = find('[data-action="new"]');
        const previous = find('[data-action="previous"]');
        const next = find('[data-action="next"]');
        const jump = find(".xr-jump");
        const page = jump.querySelector("input");
        jump.onsubmit = event => {
            event.preventDefault();
            state.offset = (page.valueAsNumber - 1) * pageSize;
            load();
        };
        find(".xr-category").onchange = event => loadRelationships(event.target.value, root);
        const defaultView = () => state.views.find(view => view.pipeline.id === state.meta.default_pipeline_id)
            || state.views.find(view => view.pipeline.is_default) || state.views[0];
        const viewFor = row => row.custom_fields?.pipeline_id
            ? state.views.find(view => view.pipeline.id === row.custom_fields.pipeline_id) : defaultView();
        const stageFor = row => viewFor(row)?.stages.find(stage =>
            [keyOf(stage), stage.name].includes(row.custom_fields?.stage));
        const unassigned = label("unassigned", "Unassigned");

        // Use the category schema for labels and values, including renamed fields.
        function highlights(fields) {
            const keys = {
                investor_fund: ["stage_focus", "sector_focus", "fund_size"],
                investor_angel: ["sectors", "ticket_max", "intro_path"],
                partner: ["partnership_type", "territory", "commission"],
                customer: ["plan", "arr", "renewal"]
            };
            const schema = state.meta.field_schema?.fields || [];
            return keys[category].map(key => {
                const definition = schema.find(field => field.key === key);
                const value = fields[key];
                if (!definition || value == null || value === "") return "";
                const text = typeof value === "number" ? value.toLocaleString(document.documentElement?.lang || undefined) : value;
                return `<span><small>${esc(definition.label || key)}</small> ${esc(text)}</span>`;
            }).join("");
        }

        function record(row) {
            const fields = row.custom_fields || {};
            const stage = stageFor(row);
            const due = fields.follow_up_date;
            const deadline = window.GBDateTime && window.GBDateTime.formatDeadline
                ? window.GBDateTime.formatDeadline(due)
                : null;
            const overdue = deadline
                ? deadline.days < 0
                : due && new Date(due + "T23:59:59") < new Date();
            const dueText = deadline && deadline.date ? deadline.date : due;
            const context = [row.company || row.industry, row.email || row.phone].filter(Boolean).join(" · ");
            return `<button type="button" class="xr-row" data-record="${esc(row.id)}" draggable="true">
                <span class="xr-person"><strong>${esc(displayName(row))}</strong><small>${esc(context)}</small></span>
                ${state.mode === "list" ? `<span>${esc(stage?.label || stage?.name) || unassigned}</span>` : ""}
                ${state.mode === "board" ? `<span class="xr-facts">${highlights(fields)}</span>` : ""}
                <span>${esc(fields.next_action)}</span>
                ${due ? `<time class="${overdue ? "xr-late" : ""}">${overdue ? label("overdue", "Overdue") + " · " : ""}${esc(dueText)}</time>` : ""}
            </button>`;
        }

        function render() {
            if (!state.rows) return;
            status.innerHTML = state.message || (state.total > pageSize && state.mode === "board" ?
                state.groups ? label("counts", "Stage counts show this page / all matches") : label("page-only", "Stage counts show this page") : "");
            const rows = state.rows;
            if (state.mode === "list" && rows.length) {
                results.innerHTML = `<div class="xr-list">
                    <div class="xr-head"><span>${xrmT("col-name", "Name")}</span><span>${xrmT("stage", "Stage")}</span>
                    <span>${label("next-step", "Next action")}</span><span>${label("due", "Follow-up date")}</span></div>
                    ${rows.map(record).join("")}</div>`;
                return;
            }
            const columns = state.views.flatMap(view => view.stages.map(stage => ({ view, stage,
                rows: rows.filter(row => stageFor(row) === stage) })));
            const loose = rows.filter(row => !stageFor(row));
            const totals = new Map();
            for (const [pipeline_id, stage, count] of state.groups || []) {
                const key = stageFor({ custom_fields: { pipeline_id, stage } });
                totals.set(key, (totals.get(key) || 0) + count);
            }
            if (loose.length || totals.has(undefined)) columns.unshift({ rows: loose });
            const empty = !rows.length ? `<p class="xr-empty">${label("empty", "No matching records")}</p>` : "";
            results.innerHTML = empty + (state.mode === "list" ? "" : `<div class="xr-board">${columns.map(({ stage, view, rows }) =>
                `<section class="xr-lane ${stage?.is_won ? "xr-won" : stage?.is_lost ? "xr-lost" : ""}"
                    data-pipeline="${esc(view?.pipeline.id)}" data-stage="${stage ? esc(keyOf(stage)) : ""}">
                    ${view && state.views.length > 1 ? `<small>${esc(view.pipeline.name)}</small>` : ""}
                    <h3>${stage ? esc(stage.label || stage.name) : unassigned}<span>${rows.length}${state.groups && state.total > pageSize ? " / " + (totals.get(stage) || 0) : ""}</span></h3>
                    ${rows.map(record).join("")}
                </section>`).join("") || label("incomplete", "No stages configured")}</div>`);
        }

        async function load(message = "") {
            if (!live()) return;
            const version = ++state.version;
            state.rows = null;
            jump.hidden = previous.disabled = next.disabled = true;
            results.replaceChildren();
            find(".xr-count").textContent = "";
            status.innerHTML = waiting;
            find('[data-action="campaign"]').hidden = kind.value !== "contacts";
            create.innerHTML = "+ " + (kind.value === "accounts" ? label("new-account", "New account") : label("new-contact", "New contact"));
            const query = new URLSearchParams({ category, limit: pageSize, offset: state.offset });
            if (state.search) query.set("search", state.search);
            try {
                const { data, groups, total } = await api(kind.value + "?" + query);
                if (!live() || version !== state.version) return;
                if (!data.length && state.offset && state.offset >= total) {
                    state.offset = Math.max(0, Math.ceil(total / pageSize) - 1) * pageSize;
                    return load(message);
                }
                Object.assign(state, { rows: data, total, groups, message });
                jump.hidden = total <= pageSize;
                page.max = Math.ceil(total / pageSize);
                page.value = state.offset / pageSize + 1;
                jump.querySelector("span").textContent = " / " + page.max;
                find(".xr-count").textContent = total ? `${state.offset + 1}–${state.offset + data.length} / ${total}` : "0";
                previous.disabled = !state.offset;
                next.disabled = state.offset + data.length >= total;
                render();
            } catch {
                if (live() && version === state.version) status.innerHTML = retry();
            }
        }

        const open = (id, lane) => {
            const row = state.rows?.find(item => item.id === id);
            if (id && !row) return;
            if (id && dialog.resume === id && !lane) {
                dialog.resume = null;
                return dialog.showModal();
            }
            dialog.resume = null;
            editor({ dialog, row, lane, views: state.views, meta: state.meta, kind: kind.value,
                view: row ? viewFor(row) : defaultView(), stage: row && stageFor(row), category,
                onSaved(message) {
                    if (!live()) return;
                    if (!row) {
                        state.offset = 0;
                        search.value = state.search = "";
                    }
                    load(message);
                } });
        };
        results.ondragstart = event => {
            const row = event.target.closest("[data-record]");
            if (row) event.dataTransfer.setData("application/x-xrm-record", row.dataset.record);
        };
        results.ondragover = event => {
            if (event.target.closest(".xr-lane[data-stage]")) event.preventDefault();
        };
        results.ondrop = event => {
            event.preventDefault();
            const lane = event.target.closest(".xr-lane")?.dataset;
            const id = event.dataTransfer.getData("application/x-xrm-record");
            if (lane?.stage && id) open(id, lane);
        };
        find(".xr-wrap").onclick = event => {
            const button = event.target.closest("button");
            if (!button || dialog.contains(button)) return;
            if (button.dataset.portfolio) {
                if (button.dataset.portfolio !== category) loadRelationships(button.dataset.portfolio, root);
                return;
            }
            if (jump.contains(button)) return;
            const { action, record } = button.dataset;
            if (record || action === "new") return open(record);
            if (action === "retry") return state.meta ? load() : loadRelationships(category, root);
            if (action === "campaign") return window.openXrmView("campaigns", category, root);
            if (action === "edit") return window.openXrmPipelineEditor(category, state.views && defaultView()?.pipeline.id);
            if (action === "previous" || action === "next") {
                state.offset += action === "previous" ? -pageSize : pageSize;
                return load();
            }
            if (!["list", "board"].includes(action)) return;
            state.mode = action;
            find(".xr-switch").querySelectorAll("button").forEach(item =>
                item.setAttribute("aria-pressed", String(item === button)));
            render();
        };
        try {
            const [meta, pipelines] = await Promise.all([api("categories/" + category), api("pipelines?category=" + category)]);
            if (!live()) return;
            state.meta = meta.data;
            state.views = pipelines.data;
            kind.value = state.meta.applies_to === "contact" ? "contacts" : "accounts";
            search.disabled = kind.disabled = create.disabled = false;
            let debounce;
            kind.onchange = () => {
                clearTimeout(debounce);
                state.offset = 0;
                state.search = search.value.trim();
                load();
            };
            search.oninput = () => {
                clearTimeout(debounce);
                debounce = setTimeout(kind.onchange, 250);
            };
            await load();
        } catch {
            if (live()) status.innerHTML = retry();
        }
    };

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

    window.xrmRelationshipEvents?.abort();
    window.xrmRelationshipEvents = new AbortController();
    document.addEventListener("xrm:pipelines-changed", event => {
        if (active && event.detail?.categorySlug === active.category) loadRelationships(active.category, active.root);
    }, { signal: window.xrmRelationshipEvents.signal });
})();
