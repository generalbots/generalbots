/* #3511 — invoice balance review: original amount, applied, balance and the
   payment history stay together while a payment is previewed and confirmed.
   Nothing is written before the preview; a repeated click cannot allocate twice. */
(function () {
    "use strict";

    const state = {
        invoice: null,
        items: [],
        payments: [],
        revision: "",
        busy: false,
        trigger: null,
        filter: "all",
        chatPanel: null
    };

    function t(key, fallback, params) {
        const text = window.gbT?.(key, fallback, params) || fallback;
        return Object.keys(params || {}).reduce(
            (out, name) => out.split("{" + name + "}").join(String(params[name])), text);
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

    function panel() {
        return document.getElementById("billing-balance-panel");
    }

    function setStatus(message, tone) {
        const node = document.getElementById("billing-balance-status");
        if (!node) return;
        node.textContent = message || "";
        node.dataset.tone = tone || "";
    }

    function ensurePanel() {
        const view = document.getElementById("billing-invoices-view");
        if (!view) return null;
        let host = panel();
        if (host) return host;
        host = el("section", "billing-balance-panel");
        host.id = "billing-balance-panel";
        host.hidden = true;
        host.setAttribute("aria-labelledby", "billing-balance-title");
        host.setAttribute("role", "region");

        const header = el("div", "billing-balance-header");
        const title = el("h2", "billing-balance-title", t("billing-balance-title", "Invoice balance review"));
        title.id = "billing-balance-title";
        const close = el("button", "billing-balance-close", "×");
        close.type = "button";
        close.setAttribute("aria-label", t("action-close", "Close"));
        close.addEventListener("click", closePanel);
        header.append(title, close);

        const grid = el("div", "billing-balance-grid");
        const facts = el("div", "billing-balance-facts");
        facts.id = "billing-balance-facts";
        const history = el("div", "billing-balance-history");
        const historyHead = el("div", "billing-balance-history-head");
        historyHead.append(el("h3", "", t("billing-payment-history", "Payment history")));
        const filter = el("select", "billing-balance-filter");
        filter.id = "billing-payment-filter";
        filter.setAttribute("aria-label", t("billing-payment-filter", "Filter payments"));
        [["all", t("billing-filter-all", "All")], ["completed", t("billing-paid", "Paid")],
            ["pending", t("billing-pending", "Pending")], ["refunded", t("billing-reversed", "Reversed")],
            ["failed", t("billing-failed", "Failed")]].forEach(([value, label]) => {
            const option = el("option", "", label);
            option.value = value;
            filter.append(option);
        });
        filter.addEventListener("change", function () {
            state.filter = this.value;
            renderHistory();
        });
        historyHead.append(filter);
        const list = el("ul", "billing-balance-payments");
        list.id = "billing-balance-payments";
        list.setAttribute("role", "list");
        history.append(historyHead, list);
        grid.append(facts, history);

        const allocation = el("div", "billing-balance-allocation");
        allocation.append(el("h3", "", t("billing-allocate-title", "Allocate a payment")));
        const form = el("form", "billing-balance-form");
        form.id = "billing-allocation-form";
        form.addEventListener("submit", submitAllocation);
        const amountLabel = el("label", "", t("billing-allocate-amount", "Amount to allocate"));
        amountLabel.setAttribute("for", "billing-allocation-amount");
        const amount = el("input", "billing-allocation-amount");
        amount.id = "billing-allocation-amount";
        amount.type = "number";
        amount.step = "0.01";
        amount.min = "0.01";
        amount.required = true;
        amount.inputMode = "decimal";
        const methodLabel = el("label", "", t("billing-col-method", "Method"));
        methodLabel.setAttribute("for", "billing-allocation-method");
        const method = el("select", "billing-allocation-method");
        method.id = "billing-allocation-method";
        [["bank", t("billing-method-bank", "Bank Transfer")], ["card", t("billing-method-card", "Credit Card")],
            ["pix", t("billing-method-pix", "PIX")], ["boleto", t("billing-method-boleto", "Boleto")],
            ["cash", t("billing-method-cash", "Cash")]].forEach(([value, label]) => {
            const option = el("option", "", label);
            option.value = value;
            method.append(option);
        });
        const preview = el("div", "billing-balance-preview");
        preview.id = "billing-balance-preview";
        preview.setAttribute("role", "status");
        preview.setAttribute("aria-live", "polite");
        const actions = el("div", "billing-balance-actions");
        const confirm = el("button", "btn-primary", t("billing-allocate-confirm", "Confirm allocation"));
        confirm.type = "submit";
        confirm.id = "billing-allocation-confirm";
        const ask = el("button", "btn-secondary", t("entity-chat-open", "Ask in Chat"));
        ask.type = "button";
        ask.id = "billing-ask-chat";
        ask.addEventListener("click", openChat);
        actions.append(confirm, ask);
        form.append(amountLabel, amount, methodLabel, method, preview, actions);
        const chatHost = el("div");
        chatHost.id = "billing-chat-host";
        chatHost.hidden = true;
        allocation.append(form, chatHost);

        const credits = el("div", "billing-credit-review");
        credits.id = "billing-credit-review";
        credits.hidden = true;

        const lines = el("div", "billing-balance-lines");
        lines.id = "billing-balance-lines";

        const status = el("p", "billing-balance-status");
        status.id = "billing-balance-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");

        host.append(header, grid, lines, credits, allocation, status);
        view.append(host);
        amount.addEventListener("input", renderPreview);
        method.addEventListener("change", renderPreview);
        return host;
    }

    function factsRow(label, value, className) {
        const row = el("div", "billing-balance-fact" + (className ? " " + className : ""));
        row.append(el("span", "billing-balance-fact-label", label));
        row.append(el("span", "billing-balance-fact-value", value));
        return row;
    }

    function renderFacts() {
        const host = document.getElementById("billing-balance-facts");
        if (!host || !state.invoice) return;
        const invoice = state.invoice;
        host.replaceChildren();
        host.append(factsRow(t("billing-invoice-number", "Invoice Number"), invoice.invoice_number || ""));
        host.append(factsRow(t("billing-customer", "Customer"), invoice.customer_name || "—"));
        host.append(factsRow(t("billing-col-status", "Status"), invoice.status || "—", "billing-balance-status-fact"));
        host.append(factsRow(t("billing-total", "Total"), money(invoice.total, invoice.currency)));
        host.append(factsRow(t("billing-applied", "Applied"), money(invoice.amount_paid, invoice.currency)));
        host.append(factsRow(t("billing-balance", "Balance"), money(invoice.amount_due, invoice.currency), "is-balance"));
        host.append(factsRow(t("billing-currency", "Currency"), invoice.currency || ""));
    }

    function renderLines() {
        const host = document.getElementById("billing-balance-lines");
        if (!host || !state.invoice) return;
        const invoice = state.invoice;
        host.replaceChildren();

        const heading = el("h3", "", t("billing-line-items", "Line Items"));
        const dates = el("div", "billing-balance-dates");
        const issueLabel = t("billing-invoice-date", "Invoice Date *").replace(/\s*\*$/, "");
        dates.append(factsRow(issueLabel, invoice.issue_date || "—"));
        dates.append(factsRow(t("billing-due-date", "Due Date"), invoice.due_date || "—"));
        host.append(heading, dates);

        if (!Array.isArray(state.items) || !state.items.length) return;
        const list = el("div", "billing-balance-line-list");
        list.setAttribute("role", "list");
        const head = el("div", "billing-balance-line billing-balance-line-head");
        head.append(
            el("span", "billing-balance-line-desc", t("billing-item-description", "Description")),
            el("span", "billing-balance-line-qty", t("billing-item-qty", "Qty")),
            el("span", "billing-balance-line-price", t("billing-item-price", "Price")),
            el("span", "billing-balance-line-amount", t("billing-item-total", "Total"))
        );
        list.append(head);
        state.items.forEach(function (item) {
            const qty = item.quantity === undefined || item.quantity === null ? "—" : String(item.quantity);
            const row = el("div", "billing-balance-line");
            row.setAttribute("role", "listitem");
            row.append(
                el("span", "billing-balance-line-desc", item.description || "—"),
                el("span", "billing-balance-line-qty", qty),
                el("span", "billing-balance-line-price", money(item.unit_price, invoice.currency)),
                el("span", "billing-balance-line-amount", money(item.amount, invoice.currency))
            );
            list.append(row);
        });
        host.append(list);
    }

    function renderHistory() {
        const list = document.getElementById("billing-balance-payments");
        if (!list) return;
        list.replaceChildren();
        const rows = state.payments.filter((payment) => {
            if (!state.invoice || payment.invoice_id !== state.invoice.id) return false;
            return state.filter === "all" || payment.status === state.filter;
        });
        if (!rows.length) {
            list.append(el("li", "billing-balance-empty", t("billing-payment-history-empty", "No payments match this invoice yet.")));
            return;
        }
        rows.forEach((payment) => {
            const item = el("li", "billing-balance-payment");
            const head = el("div", "billing-balance-payment-head");
            head.append(el("span", "billing-balance-payment-number", payment.payment_number || "—"));
            head.append(el("span", "billing-balance-payment-status", payment.status || ""));
            const amount = money(payment.amount, payment.currency);
            const refunded = payment.refunded_at
                ? " · " + t("billing-reversed-amount", "Reversed {amount}", {
                    amount: money(payment.refund_amount || payment.amount, payment.currency)
                })
                : "";
            item.append(head, el("span", "billing-balance-payment-amount", amount + refunded));
            const meta = [payment.payment_method, payment.paid_at ? String(payment.paid_at).slice(0, 16).replace("T", " ") : ""]
                .filter(Boolean).join(" · ");
            if (meta) item.append(el("span", "billing-balance-payment-meta", meta));
            list.append(item);
        });
    }

    function renderPreview() {
        if (!state.invoice) return;
        const preview = document.getElementById("billing-balance-preview");
        const amount = document.getElementById("billing-allocation-amount");
        const confirm = document.getElementById("billing-allocation-confirm");
        if (!preview || !amount || !confirm) return;
        const value = Number(amount.value || 0);
        const due = Number(state.invoice.amount_due || 0);
        if (!amount.value) {
            preview.textContent = t("billing-allocate-preview-empty", "Enter an amount to preview the resulting balance.");
            confirm.disabled = true;
            return;
        }
        if (!Number.isFinite(value) || value <= 0) {
            preview.textContent = t("billing-allocate-invalid", "Enter an amount greater than zero.");
            confirm.disabled = true;
            return;
        }
        if (value > due + 0.0001) {
            preview.textContent = t("billing-allocate-over", "This is more than the open balance of {balance}. Reduce it before confirming.", {
                balance: money(due, state.invoice.currency)
            });
            confirm.disabled = true;
            return;
        }
        const after = Math.round((due - value) * 100) / 100;
        preview.textContent = t("billing-allocate-preview", "Balance after allocation: {balance} (was {before}).", {
            balance: money(after, state.invoice.currency),
            before: money(due, state.invoice.currency)
        });
        confirm.disabled = state.busy;
    }

    function renderAll() {
        if (!state.invoice) return;
        renderFacts();
        renderLines();
        renderHistory();
        renderPreview();
    }

    async function loadInvoice(id) {
        const [invoiceBody, payments] = await Promise.all([
            fetch("/api/billing/invoices/" + encodeURIComponent(id), { credentials: "same-origin" }),
            fetch("/api/billing/payments?limit=200", { credentials: "same-origin" })
        ]);
        if (!invoiceBody.ok) throw new Error("invoice " + invoiceBody.status);
        if (!payments.ok) throw new Error("payments " + payments.status);
        const body = await invoiceBody.json();
        state.invoice = body.invoice || body;
        state.items = Array.isArray(body.items) ? body.items : [];
        state.revision = state.invoice.updated_at || "";
        state.payments = await payments.json();
    }

    async function openReview(id, trigger) {
        const host = ensurePanel();
        if (!host) return;
        state.trigger = trigger || document.activeElement;
        state.busy = false;
        try {
            await loadInvoice(id);
        } catch (error) {
            window.console.error("balance review failed", error);
            setStatus(t("billing-balance-load-failed", "The balance could not be loaded. Try again."), "error");
            return;
        }
        state.filter = "all";
        const filter = document.getElementById("billing-payment-filter");
        if (filter) filter.value = "all";
        const amount = document.getElementById("billing-allocation-amount");
        if (amount) amount.value = "";
        host.hidden = false;
        renderAll();
        setStatus("");
        notifyCredits("onInvoiceOpened", { invoice: state.invoice, revision: state.revision });
        host.scrollIntoView({ block: "nearest" });
        const close = host.querySelector(".billing-balance-close");
        if (close) close.focus({ preventScroll: true });
    }

    function notifyCredits(hook, detail) {
        const api = window.BillingCredits;
        if (api && typeof api[hook] === "function") {
            try { api[hook](detail); } catch (error) { window.console.error("credit review hook failed", error); }
        }
    }

    async function refreshBalance() {
        if (!state.invoice) return;
        try {
            await loadInvoice(state.invoice.id);
            renderAll();
            notifyCredits("onBalanceUpdated", { invoice: state.invoice, revision: state.revision });
        } catch (error) {
            window.console.error("balance refresh failed", error);
        }
    }

    function closePanel() {
        const host = panel();
        if (host) host.hidden = true;
        if (state.trigger && state.trigger.isConnected) state.trigger.focus({ preventScroll: true });
        notifyCredits("onPanelClosed", {});
        setStatus("");
    }

    async function submitAllocation(event) {
        event.preventDefault();
        if (state.busy || !state.invoice) return;
        const amountInput = document.getElementById("billing-allocation-amount");
        const methodInput = document.getElementById("billing-allocation-method");
        const confirm = document.getElementById("billing-allocation-confirm");
        if (!amountInput || !methodInput || !confirm) return;
        const value = Number(amountInput.value || 0);
        const due = Number(state.invoice.amount_due || 0);
        if (!Number.isFinite(value) || value <= 0 || value > due + 0.0001) {
            renderPreview();
            return;
        }
        state.busy = true;
        confirm.disabled = true;
        setStatus(t("billing-allocate-checking", "Checking the latest invoice…"));
        try {
            const latest = await fetch("/api/billing/invoices/" + encodeURIComponent(state.invoice.id),
                { credentials: "same-origin" });
            if (!latest.ok) throw new Error("invoice " + latest.status);
            const freshBody = await latest.json();
            const fresh = freshBody.invoice || freshBody;
            if ((fresh.updated_at || "") !== state.revision) {
                state.invoice = fresh;
                state.revision = fresh.updated_at || "";
                renderAll();
                setStatus(t("billing-allocate-stale", "The invoice changed. Review the refreshed balance before allocating."), "warn");
                return;
            }
            const response = await fetch("/api/billing/payments", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    invoice_id: state.invoice.id,
                    amount: value,
                    payment_method: methodInput.value
                })
            });
            if (!response.ok) throw new Error("payment " + response.status);
            await loadInvoice(state.invoice.id);
            amountInput.value = "";
            renderAll();
            notifyCredits("onBalanceUpdated", { invoice: state.invoice, revision: state.revision });
            setStatus(t("billing-allocate-done", "Allocation recorded. The refreshed balance is shown above."), "success");
            refreshInvoiceTable();
        } catch (error) {
            window.console.error("allocation failed", error);
            setStatus(t("billing-allocate-failed", "The allocation was not recorded. Refresh and try again."), "error");
        } finally {
            state.busy = false;
            const current = document.getElementById("billing-allocation-confirm");
            if (current) current.disabled = false;
        }
    }

    function refreshInvoiceTable() {
        if (!window.htmx || typeof window.htmx.ajax !== "function") return;
        const target = document.getElementById("invoices-table-body");
        if (!target) return;
        window.htmx.ajax("GET", "/api/ui/billing/invoices", {
            target: "#invoices-table-body",
            swap: "innerHTML"
        });
    }

    function openChat() {
        const host = document.getElementById("billing-chat-host");
        if (!host || !state.invoice) return;
        if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
            setStatus(t("entity-chat-chat-unavailable", "Chat is not available here."), "error");
            return;
        }
        const invoice = state.invoice;
        host.hidden = false;
        state.chatPanel = window.GBEntityChat.attach(host, {
            entity: {
                type: "invoice",
                id: invoice.id,
                name: invoice.invoice_number || t("billing-invoice", "Invoice")
            },
            context: t("billing-chat-context",
                "Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.", {
                    number: invoice.invoice_number || "",
                    status: invoice.status || "",
                    total: money(invoice.total, invoice.currency),
                    applied: money(invoice.amount_paid, invoice.currency),
                    balance: money(invoice.amount_due, invoice.currency),
                    currency: invoice.currency || ""
                }),
            question: t("billing-chat-question", "Explain how this balance is calculated."),
            recheck: function () {
                return { allowed: !!(state.invoice && state.invoice.id === invoice.id) };
            },
            id: invoice.id
        });
        const textarea = host.querySelector("textarea");
        if (textarea) textarea.focus();
    }

    document.addEventListener("click", function (event) {
        const button = event.target.closest?.(".invoice-review");
        if (!button) return;
        const row = button.closest("tr[data-id]");
        if (!row) return;
        event.preventDefault();
        openReview(row.dataset.id, button);
    });

    window.BillingBalance = {
        refresh: refreshBalance,
        close: closePanel
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", ensurePanel, { once: true });
    } else {
        ensurePanel();
    }
})();
