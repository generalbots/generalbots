/* #3511/#4384 — invoice balance chat handoff and invoice-table refresh. */
(function () {
    "use strict";

    function refreshInvoiceTable() {
        if (!window.htmx || typeof window.htmx.ajax !== "function") return;
        const target = document.getElementById("invoices-table-body");
        if (!target) return;
        window.htmx.ajax("GET", "/api/ui/billing/invoices", {
            target: "#invoices-table-body",
            swap: "innerHTML"
        });
    }

    function openChat(state, setStatus, t, money) {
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

    window.GBBillingBalanceChat = { openChat, refreshInvoiceTable };
})();
