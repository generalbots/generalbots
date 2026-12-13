"use strict";
(function () {
    const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
    function request(url, options = {}) {
        const headers = { Accept: "application/json" };
        if (options.body) headers["Content-Type"] = "application/json";
        if (options.method === "POST") {
            const token = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (token) headers["X-CSRF-Token"] = decodeURIComponent(token[1]);
        }
        const init = { ...options, credentials: "same-origin", headers };
        return window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init);
    }
    function node(parent, tag, text, css) {
        const el = document.createElement(tag);
        if (text) el.textContent = text;
        if (css) el.className = css;
        parent.appendChild(el);
        return el;
    }
    function field(parent, label, name, type = "text", attrs = {}) {
        const wrapper = node(parent, "label", "", "xrm-form-group");
        node(wrapper, "span", label, "xrm-form-label");
        const input = node(wrapper, "input", "", "xrm-form-input");
        return Object.assign(input, { name, type }, attrs);
    }
    function status(parent) {
        const message = node(parent, "p", "", "xrm-form-error");
        message.setAttribute("role", "status");
        message.setAttribute("aria-live", "polite");
        return message;
    }
    // A selectable result is retained while another query is loading.
    function lookup(parent, name, label, empty, url, changed) {
        const group = node(parent, "div", "", "xrm-form-group");
        const select = node(group, "select", "", "xrm-form-select");
        select.name = name;
        select.setAttribute("aria-label", label);
        select.add(new Option(empty, ""));
        const input = field(group, label, name + "_search", "search", {
            placeholder: t("action-search", "Search"), autocomplete: "off"
        });
        group.prepend(input.parentElement);
        const notice = status(group);
        let selected, timer, version = 0;
        let options = new Map();
        async function populate(queryVersion) {
            notice.textContent = t("xrm-loading", "Loading…");
            try {
                const response = await request(url + "&search=" + encodeURIComponent(input.value.trim()));
                if (!response.ok) throw new Error();
                const data = await response.json();
                if (queryVersion !== version) return;
                const items = Array.isArray(data) ? data : data.items;
                if (!Array.isArray(items)) throw new Error();
                options = new Map();
                if (selected) options.set(selected.id, selected);
                items.forEach(item => { if (item?.id) options.set(item.id, item); });
                select.length = 1;
                for (const [id, row] of options) {
                    const title = row.name || row.title || row.sku || id;
                    select.add(new Option([title, row.sku, row.price, row.currency].filter(Boolean).join(" · "), id));
                }
                select.value = selected?.id || "";
                notice.textContent = items.length ? "" : t("label-no-results", "No results found");
            } catch {
                if (queryVersion === version) notice.textContent = t("sales-lookup-error", "Could not load options. Search again to retry.");
            }
        }
        input.oninput = () => {
            clearTimeout(timer);
            const queryVersion = ++version;
            timer = setTimeout(() => populate(queryVersion), 250);
        };
        input.onkeydown = event => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            clearTimeout(timer);
            populate(++version);
        };
        select.onchange = () => {
            selected = options.get(select.value);
            changed();
        };
        populate(version);
        return () => selected;
    }
    function createDialog(view, quote, onCreated) {
        const dialog = node(view, "dialog", "", "xs-create");
        dialog.setAttribute("aria-labelledby", "xs-new-heading");
        const form = node(dialog, "form", "", "xrm-form");
        form.id = "xrm-document-form";
        const heading = node(form, "h2", quote ? t("xrm-quote-new", "New quote") : t("xrm-order-new", "New order"));
        heading.id = "xs-new-heading";
        const grid = node(form, "div", "", "xs-fields");
        const deal = lookup(grid, "deal_id", t("xrm-quote-from-deal", "Deal"),
            t("xrm-quote-no-deal", "No deal"), "/api/xrm/deals?limit=100", inherit);
        const product = lookup(grid, "product_id", t("xrm-quote-product", "Product"),
            t("xrm-quote-no-product", "No catalog product"), "/api/products/items?is_active=true&limit=100", inherit);
        const customer = field(grid, t("xrm-col-customer", "Customer"), "customer", "text", {
            required: true, pattern: ".*\\S.*"
        });
        const title = quote ? field(grid, t("xrm-col-title", "Title"), "title", "text", {
            required: true, pattern: ".*\\S.*"
        }) : null;
        const delivery = quote ? null : field(grid, t("xrm-col-delivery", "Delivery"), "delivery", "date");
        const valid = quote ? field(grid, t("xrm-col-valid-until", "Valid until"), "valid_until", "date") : null;
        const quantity = quote ? null : field(grid, t("xrm-col-items", "Items"), "items", "number",
            { min: 1, max: 2147483647, required: true, step: 1, value: "1" });
        const amount = field(grid, quote ? t("xrm-col-value", "Value") : t("xrm-col-total", "Total"),
            quote ? "amount" : "total", "number", { required: true, min: 0, step: "0.01" });
        const currency = field(grid, t("xrm-currency", "Currency"), "currency", "text",
            { required: true, maxLength: 3, pattern: "[a-zA-Z]{3}", value: "USD" });
        const tax = field(grid, t("sales-tax", "Tax rate (%)"), "tax_rate", "number",
            { min: 0, max: 100, step: "0.01", value: "0", required: true });
        const defaults = new Map([[amount, ""], [currency, "USD"], [tax, "0"], [title, ""]]);
        function update(control, value) {
            if (!control || (control.value !== defaults.get(control) && control.value !== "")) return;
            control.value = value;
            defaults.set(control, control.value);
        }
        function inherit() {
            const item = product(), linked = deal();
            const value = item?.price != null ? Number(item.price) * (quantity ? quantity.valueAsNumber : 1) : linked?.value;
            update(amount, value != null && Number.isFinite(Number(value)) ? Number(value).toFixed(2) : "");
            update(title, item?.name || linked?.title || linked?.name || "");
            update(currency, item?.currency || linked?.currency || "USD");
            update(tax, item?.tax_rate ?? "0");
        }
        if (quantity) quantity.oninput = inherit;
        const error = status(form);
        const actions = node(form, "div", "", "xrm-form-actions");
        const cancel = node(actions, "button", t("action-cancel", "Cancel"), "xrm-form-btn secondary");
        cancel.type = "button";
        cancel.onclick = () => dialog.close();
        const create = node(actions, "button", t("action-create", "Create"), "xrm-form-btn primary");
        create.type = "submit";
        dialog.onclose = () => dialog.remove();
        dialog.oncancel = event => { if (create.disabled) event.preventDefault(); };
        form.onsubmit = async event => {
            event.preventDefault();
            if (create.disabled) return;
            const body = {
                customer: customer.value.trim(),
                deal_id: deal()?.id || null,
                product_id: product()?.id || null,
                currency: currency.value.toUpperCase(),
                tax_rate: tax.value
            };
            if (quote) Object.assign(body, { title: title.value.trim(), valid_until: valid.value || null, amount: amount.value });
            else Object.assign(body, { delivery: delivery.value, total: amount.value, items: quantity.valueAsNumber });
            error.textContent = "";
            cancel.disabled = create.disabled = true;
            try {
                const response = await request(quote ? "/api/xrm/quotes" : "/api/xrm/orders",
                    { method: "POST", body: JSON.stringify(body) });
                if (!response.ok) throw new Error();
                const { item } = await response.json();
                if (!item?.id) throw new Error();
                dialog.close();
                onCreated(item);
            } catch {
                error.textContent = t("xrm-order-create-failed", "Could not create the document.");
            } finally { cancel.disabled = create.disabled = false; }
        };
        dialog.showModal();
        customer.focus();
    }
    function wire({ onCreated }) {
        const view = document.getElementById("xrm-quotes-view");
        if (!view || view.dataset.documentsBound) return;
        const quoteButton = view.querySelector("#xrm-quote-new-btn");
        const orderHeader = view.querySelectorAll(".xrm-list-header")[1];
        if (!quoteButton || !orderHeader) return;
        view.dataset.documentsBound = "true";
        const orderButton = node(orderHeader, "button", t("xrm-order-new", "New order"), "xrm-form-btn primary");
        orderButton.type = "button";
        orderButton.id = "xrm-order-new-btn";
        quoteButton.onclick = () => createDialog(view, true, onCreated);
        orderButton.onclick = () => createDialog(view, false, onCreated);
    }
    window.gbXrmDocForm = { wire, request };
})();
