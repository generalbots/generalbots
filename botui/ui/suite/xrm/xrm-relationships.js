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

    const editor = window.GBXrmRelationshipEditor.create({
        api, esc, xrmT, label, options, portfolios, displayName, keyOf
    });

    window.xrmRelationshipEvents?.abort();
    window.xrmRelationshipEvents = new AbortController();
    document.addEventListener("xrm:pipelines-changed", event => {
        if (active && event.detail?.categorySlug === active.category) loadRelationships(active.category, active.root);
    }, { signal: window.xrmRelationshipEvents.signal });
})();
