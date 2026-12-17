"use strict";
/*
 * #4372 — reopening a saved invoice in the local list shows the stored dates,
 * currency and line items returned by GET /api/billing/invoices/:id.
 */
(function () {
    function t(key, fallback, params) {
        let text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (!window.gbT && params && typeof text === "string") {
            Object.keys(params).forEach(function (name) {
                text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
            });
        }
        return text;
    }

    function money(value, currency) {
        const amount = Number(value || 0);
        try {
            return new Intl.NumberFormat(undefined, {
                style: "currency",
                currency: currency || "USD",
                minimumFractionDigits: 2,
                maximumFractionDigits: 2
            }).format(amount);
        } catch (error) {
            return (currency || "USD") + " " + amount.toFixed(2);
        }
    }

    function el(tag, className, text) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }

    function fact(label, value) {
        const row = el("div", "billing-balance-fact");
        row.append(el("span", "billing-balance-fact-label", label));
        row.append(el("span", "billing-balance-fact-value", value));
        return row;
    }

    function render(host, invoice, items) {
        if (!host || !invoice) return;
        host.replaceChildren();

        const dates = el("div", "billing-balance-dates");
        const issueLabel = t("billing-invoice-date", "Invoice Date *").replace(/\s*\*$/, "");
        dates.append(fact(issueLabel, invoice.issue_date || "—"));
        dates.append(fact(t("billing-due-date", "Due Date"), invoice.due_date || "—"));
        host.append(el("h3", "", t("billing-line-items", "Line Items")), dates);

        if (!Array.isArray(items) || !items.length) return;
        const columns = ["desc", "qty", "price", "amount"];
        const labels = [
            t("billing-item-description", "Description"),
            t("billing-item-qty", "Qty"),
            t("billing-item-price", "Price"),
            t("billing-item-total", "Total")
        ];
        const addRow = function (extraClass, values) {
            const row = el("div", "billing-balance-line" + extraClass);
            columns.forEach(function (column, index) {
                row.append(el("span", "billing-balance-line-" + column, values[index]));
            });
            return row;
        };

        const list = el("div", "billing-balance-line-list");
        list.setAttribute("role", "list");
        const head = addRow(" billing-balance-line-head", labels);
        head.setAttribute("role", "presentation");
        list.append(head);
        items.forEach(function (item) {
            const qty = item.quantity === undefined || item.quantity === null
                ? "—"
                : String(item.quantity);
            const row = addRow("", [
                item.description || "—",
                qty,
                money(item.unit_price, invoice.currency),
                money(item.amount, invoice.currency)
            ]);
            row.setAttribute("role", "listitem");
            list.append(row);
        });
        host.append(list);
    }

    window.GBBillingInvoiceLines = { render: render };
})();
