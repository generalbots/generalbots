"use strict";
(function () {
    const view = document.getElementById("xrm-quotes-view");
    if (!view || view.dataset.salesBound) return;
    view.dataset.salesBound = "true";
    const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
    const pageSize = 20;
    const states = ["quotes", "orders"].map(kind => {
        const body = view.querySelector("#xrm-" + kind + "-body");
        const table = body.closest("table");
        const header = table.previousElementSibling;
        return {kind, table, header, body, rows: [], page: 0};
    });
    const statuses = {
        draft: t("label-draft", "Draft"),
        pending: t("label-pending", "Pending"),
        approved: t("xrm-approved", "Approved")
    };
    const number = row => row.quote_number || row.order_number || row.id;
    function node(parent, tag, text, css) {
        const el = document.createElement(tag);
        if (text != null) el.textContent = text;
        if (css) el.className = css;
        parent.appendChild(el);
        return el;
    }
    function button(parent, text, handler, css = "xrm-form-btn secondary") {
        const el = node(parent, "button", text, css);
        el.type = "button";
        el.onclick = handler;
        return el;
    }
    function live(parent, tag, css) {
        const el = node(parent, tag, "", css);
        el.setAttribute("role", "status");
        el.setAttribute("aria-live", "polite");
        return el;
    }
    function amount(doc) {
        const value = Number(doc.amount ?? doc.total);
        if (!Number.isFinite(value)) return "—";
        try {
            return new Intl.NumberFormat(document.documentElement.lang || undefined, {
                style: "currency", currency: doc.currency || "USD"
            }).format(value);
        } catch { return value.toFixed(2) + " " + (doc.currency || ""); }
    }
    function date(value) {
        if (!value) return "—";
        // Dates have no timezone. Avoid converting midnight UTC to the previous day.
        const day = /^\d{4}-\d{2}-\d{2}$/.test(value) ? new Date(value + "T12:00:00") : null;
        return day && !isNaN(day) ? day.toLocaleDateString(document.documentElement.lang || undefined) : value;
    }
    const bar = node(view, "div", "", "xs-toolbar");
    view.prepend(bar);
    const search = node(bar, "input", "", "xrm-form-input");
    search.type = "search";
    search.placeholder = t("sales-search-documents", "Search numbers, customers, products or invoices");
    search.setAttribute("aria-label", search.placeholder);
    const filter = node(bar, "select", "", "xrm-form-select");
    filter.setAttribute("aria-label", t("label-status", "Status"));
    filter.add(new Option(t("label-all", "All"), ""));
    for (const [key, label] of Object.entries(statuses)) filter.add(new Option(label, key));
    const refresh = button(bar, t("action-refresh", "Refresh"), load);
    const message = live(view, "p", "xs-message");
    bar.after(message);
    const review = node(view, "dialog", "", "xs-approval");
    review.setAttribute("aria-labelledby", "xs-review-heading");
    let submitting = false;
    let generation = 0;
    function confirmApproval(state, doc) {
        if (submitting || review.open) return;
        review.replaceChildren();
        const heading = node(review, "h3", number(doc));
        heading.id = "xs-review-heading";
        node(review, "p", [doc.customer, doc.title, doc.product_name, amount(doc)].filter(Boolean).join(" · "));
        node(review, "p", t("sales-confirm-invoice", "Approval creates or links a billing invoice. The final amount includes any applicable tax."));
        const error = live(review, "p", "xrm-form-error");
        const controls = node(review, "div", "", "xrm-form-actions");
        const cancel = button(controls, t("action-cancel", "Cancel"), () => review.close());
        const accept = button(controls, t("xrm-approve", "Approve"), async () => {
            if (submitting) return;
            cancel.disabled = accept.disabled = submitting = true;
            error.textContent = t("xrm-loading", "Loading…");
            try {
                const response = await window.gbXrmDocForm.request("/api/xrm/" + state.kind + "/" +
                    encodeURIComponent(doc.id) + "/approve", { method: "POST" });
                if (response.status === 409) {
                    error.textContent = t("sales-invoice-conflict", "This deal already has an invoice for a different amount. Review the deal before approval.");
                    return;
                }
                if (!response.ok) throw new Error();
                const { item } = await response.json();
                if (item?.status !== "approved" || item.id !== doc.id || !item.invoice_id) throw new Error();
                review.close();
                message.textContent = [number(doc), statuses.approved, item.invoice_number].filter(Boolean).join(" · ");
                load();
            } catch {
                error.textContent = t("xrm-approve-failed", "Approve failed");
            } finally { cancel.disabled = accept.disabled = submitting = false; }
        }, "xrm-form-btn primary");
        review.oncancel = event => { if (submitting) event.preventDefault(); };
        review.showModal();
        cancel.focus();
    }
    function appendRow(state, doc) {
        const quote = state.kind === "quotes";
        const tr = node(state.body, "tr");
        if (doc.deal_id) tr.dataset.dealId = doc.deal_id;
        const first = node(tr, "td");
        node(first, "strong", number(doc));
        if (window.GBEntityChat?.open) {
            const label = t("entity-chat-open", "Open in Chat");
            const chat = button(first, label, () => window.GBEntityChat.open({
                type: quote ? "quote" : "order", id: doc.id, name: number(doc)
            }), "xs-chat");
            chat.setAttribute("aria-label", label + " · " + number(doc));
        }
        const details = node(tr, "td", (quote ? doc.title : doc.customer) || "—");
        if (doc.product_name) node(details, "small", doc.product_name);
        node(tr, "td", quote ? doc.customer || "—" : doc.items ?? "—");
        node(tr, "td", amount(doc), "xs-amount");
        if (quote) node(tr, "td", date(doc.valid_until));
        const cell = node(tr, "td");
        const status = doc.status || (quote ? "draft" : "pending");
        const badge = node(cell, "span", Object.hasOwn(statuses, status) ? statuses[status] : status, "xs-status");
        if (status === "approved") badge.classList.add("xs-approved");
        if (doc.invoice_id) cell.dataset.invoiceId = doc.invoice_id;
        if (doc.invoice_number) node(cell, "small", doc.invoice_number);
        const retry = status === "approved" && !doc.invoice_id && !doc.invoice_number;
        if (status === "draft" || status === "pending" || retry) {
            const approve = button(cell, retry ? t("xrm-recheck", "Re-check") : t("xrm-approve", "Approve"),
                () => confirmApproval(state, doc), "xrm-form-btn secondary xrm-approve");
            approve.dataset.kind = state.kind;
            approve.dataset.id = doc.id;
        }
        if (!quote) node(tr, "td", date(doc.delivery));
    }
    function draw(state) {
        const query = search.value.trim().toLocaleLowerCase();
        const rows = state.rows.filter(row => (!filter.value || row.status === filter.value) &&
            [number(row), row.title, row.customer, row.product_name, row.invoice_number]
                .some(field => field && field.toLocaleLowerCase().includes(query)));
        const start = state.page * pageSize;
        state.body.replaceChildren();
        state.previous.disabled = !start;
        state.next.disabled = start + pageSize >= rows.length;
        state.next.hidden = state.previous.hidden = rows.length <= pageSize;
        state.count.textContent = state.notice ? "" : rows.length > pageSize ?
            (start + 1) + "–" + Math.min(start + pageSize, rows.length) + " / " + rows.length : String(rows.length);
        if (state.rows.length === 500) state.count.textContent += " · " + t("sales-latest", "Latest 500 only");
        if (!rows.length) {
            const empty = state.kind === "quotes" ? t("xrm-quotes-empty", "No quotes yet") : t("xrm-orders-empty", "No orders yet");
            node(node(state.body, "tr"), "td", state.notice || (state.rows.length ?
                t("label-no-results", "No results found") : empty), "xs-empty").colSpan = 6;
            return;
        }
        rows.slice(start, start + pageSize).forEach(row => appendRow(state, row));
    }
    function reset() {
        for (const state of states) {
            state.page = 0;
            draw(state);
        }
    }
    search.oninput = filter.onchange = reset;
    for (const state of states) {
        const group = state.header.querySelector(".list-filters");
        state.count = live(group, "span", "xs-count");
        state.previous = button(group, t("action-previous", "Previous"), () => { state.page--; draw(state); });
        state.next = button(group, t("action-next", "Next"), () => { state.page++; draw(state); });
        const scroll = document.createElement("div");
        scroll.className = "xs-scroll";
        state.table.before(scroll);
        scroll.appendChild(state.table);
    }
    async function load() {
        const version = ++generation;
        refresh.disabled = true;
        window.gbXrmDocForm.wire({
            onCreated: item => {
                search.value = filter.value = "";
                message.textContent = [number(item), item.customer].filter(Boolean).join(" · ");
                load();
            }
        });
        await Promise.all(states.map(async state => {
            state.rows = [];
            state.page = 0;
            state.notice = t("xrm-loading", "Loading…");
            draw(state);
            try {
                const response = await window.gbXrmDocForm.request("/api/xrm/" + state.kind);
                if (!response.ok) throw new Error();
                const data = await response.json();
                const rows = Array.isArray(data) ? data : data.items;
                if (!Array.isArray(rows)) throw new Error();
                if (version !== generation) return;
                state.rows = rows;
                state.notice = "";
            } catch {
                if (version !== generation) return;
                state.notice = state.kind === "quotes" ? t("xrm-quotes-error", "Could not load quotes.") :
                    t("xrm-orders-error", "Could not load orders.");
            }
            draw(state);
        }));
        if (version === generation) refresh.disabled = false;
    }
    const tab = document.querySelector('.xrm-tab[data-view="quotes"]');
    function activate() { tab?.click(); }
    window.gbXrmQuotes = { load, activate };
    tab?.addEventListener("click", load);
    const params = window.__gbAppParams__ || {};
    const wantsDocuments = p => p.view === "quotes" || p.record === "quote" || p.record === "order";
    if (wantsDocuments(params) || new URLSearchParams(location.search).get("view") === "quotes") activate();
    else if (view.classList.contains("active")) load();
    window.gbXrmSalesEvents?.abort();
    window.gbXrmSalesEvents = new AbortController();
    document.addEventListener("gb:deep-link", event => {
        if (wantsDocuments(event.detail?.params || {})) activate();
    }, { signal: window.gbXrmSalesEvents.signal });
})();
