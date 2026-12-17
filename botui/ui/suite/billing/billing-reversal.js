/* #4384 — linked payment reversal from the invoice balance history. */
(function () {
    "use strict";

    const keys = new Map();

    function t(key, fallback, params) {
        const text = window.gbT?.(key, fallback, params) || fallback;
        return Object.keys(params || {}).reduce(
            (out, name) => out.split("{" + name + "}").join(String(params[name])), text);
    }

    function money(value, currency) {
        const amount = Number(value || 0);
        try {
            return new Intl.NumberFormat(undefined, {
                style: "currency", currency: currency || "USD",
                minimumFractionDigits: 2, maximumFractionDigits: 2
            }).format(amount);
        } catch (error) {
            return (currency || "USD") + " " + amount.toFixed(2);
        }
    }

    function setStatus(message, tone) {
        const node = document.getElementById("billing-balance-status");
        if (!node) return;
        node.textContent = message || "";
        node.dataset.tone = tone || "";
    }

    function newKey(paymentId) {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return "reverse-" + paymentId + "-" + window.crypto.randomUUID();
            }
        } catch (error) { /* fall through */ }
        return "reverse-" + paymentId + "-" + Date.now().toString(36) + "-" +
            Math.random().toString(36).slice(2);
    }

    function refreshedBalance() {
        const node = document.querySelector(".billing-balance-fact.is-balance .billing-balance-fact-value");
        return node ? node.textContent : "";
    }

    function keyFor(paymentId) {
        if (!keys.has(paymentId)) keys.set(paymentId, newKey(paymentId));
        return keys.get(paymentId);
    }

    async function askConfirm(question) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            try {
                return await window.GBModal.confirm(question, { destructive: true });
            } catch (error) {
                return false;
            }
        }
        return window.confirm(question);
    }

    async function reversePayment(button) {
        const paymentId = button.dataset.paymentId;
        const invoiceId = button.dataset.invoiceId;
        if (!paymentId || button.disabled) return;
        if (!(await askConfirm(t("billing-reverse-confirm",
            "Reverse this payment and restore the invoice balance?")))) return;
        button.disabled = true;
        setStatus(t("billing-reverse-working", "Reversing payment…"));
        try {
            const response = await fetch("/api/billing/payments/" + encodeURIComponent(paymentId) + "/reverse", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    operation_key: keyFor(paymentId),
                    reason: t("billing-reverse-reason", "Reversed in invoice balance review")
                })
            });
            if (response.status === 409) {
                keys.delete(paymentId);
                if (window.BillingBalance && typeof window.BillingBalance.refresh === "function") {
                    await window.BillingBalance.refresh();
                }
                setStatus(t("billing-reverse-stale",
                    "The payment or invoice changed. Refreshed balance: {balance}. Review it before trying again.",
                    { balance: refreshedBalance() }), "warn");
                return;
            }
            if (!response.ok) throw new Error("reversal " + response.status);
            keys.delete(paymentId);
            if (window.BillingBalance && typeof window.BillingBalance.refresh === "function") {
                await window.BillingBalance.refresh();
            }
            setStatus(t("billing-reverse-done", "Payment reversed. The refreshed balance is shown above."), "success");
        } catch (error) {
            window.console.error("payment reversal failed", error);
            setStatus(t("billing-reverse-failed", "The reversal was not recorded. Refresh and try again."), "error");
        } finally {
            if (button.isConnected) button.disabled = false;
        }
    }

    document.addEventListener("click", function (event) {
        const button = event.target.closest?.(".billing-reverse-payment");
        if (!button) return;
        event.preventDefault();
        reversePayment(button);
    });

    window.GBBillingReversal = { reversePayment };
})();
