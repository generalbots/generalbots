/* #4389 — imported credit review actions: load, preview, confirm, dismiss,
   cancel, discrepancy decision and panel hooks. */
(function (app) {
    "use strict";

    const state = app.state;
    const t = app.t;
    const render = app.render;
    const selected = app.selected;
    const setStatus = app.setStatus;
    const decisionKey = app.decisionKey;
    const clearDecisionKey = app.clearDecisionKey;

    async function loadReview() {
        const view = document.getElementById("billing-credit-review");
        if (!view || !state.invoice) return;
        const seq = ++state.loadSeq;
        view.hidden = false;
        try {
            const response = await fetch("/api/billing/invoices/" + encodeURIComponent(state.invoice.id) + "/credit-review",
                { credentials: "same-origin" });
            if (!response.ok) throw new Error("credit review " + response.status);
            const data = await response.json();
            if (seq !== state.loadSeq) return;
            if (!data || !Array.isArray(data.credits)) throw new Error("invalid credit review payload");
            state.credits = data.credits;
            state.allocations = Array.isArray(data.allocations) ? data.allocations : [];
            state.discrepancies = Array.isArray(data.discrepancies) ? data.discrepancies : [];
            state.history = Array.isArray(data.review_history) ? data.review_history : [];
            if (data.revision) state.revision = String(data.revision);
            if (state.selectedId && !selected()) {
                state.selectedId = null;
                state.preview = null;
            }
            render();
            if (state.selectedId) await loadPreview();
        } catch (error) {
            if (seq !== state.loadSeq) return;
            window.console.error("credit review load failed", error);
            app.renderUnavailable();
        }
    }

    async function selectCredit(creditId) {
        if (state.busy) return;
        state.selectedId = creditId;
        state.preview = null;
        state.previewError = false;
        clearDecisionKey();
        render();
        setStatus("");
        await loadPreview();
    }

    async function loadPreview() {
        const credit = selected();
        if (!credit || !state.invoice) return;
        state.previewLoading = true;
        state.preview = null;
        state.previewError = false;
        render();
        try {
            const response = await fetch("/api/billing/invoices/" + encodeURIComponent(state.invoice.id) + "/credit-review/preview", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ credit_id: credit.credit_id, amount_minor: credit.remaining_minor })
            });
            if (!response.ok) throw new Error("preview " + response.status);
            state.preview = await response.json();
        } catch (error) {
            window.console.error("credit preview failed", error);
            state.preview = null;
            state.previewError = true;
        } finally {
            state.previewLoading = false;
            render();
        }
    }

    async function decide(action) {
        const credit = selected();
        if (state.busy || !credit || !state.invoice) return;
        state.busy = true;
        render();
        setStatus(t(action === "confirm" ? "billing-credit-confirming" : "billing-credit-dismissing",
            action === "confirm" ? "Confirming allocation…" : "Dismissing match…"));
        const key = decisionKey(action, credit.credit_id);
        try {
            const response = await fetch("/api/billing/invoices/" + encodeURIComponent(state.invoice.id) + "/credit-review/" + action, {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    credit_id: credit.credit_id,
                    reason: state.reason,
                    expected_invoice_revision: state.revision,
                    expected_credit_revision: credit.revision,
                    idempotency_key: key
                })
            });
            if (response.status === 409) {
                clearDecisionKey();
                state.selectedId = null;
                state.preview = null;
                await refreshAfterStale();
                setStatus(t("billing-credit-stale",
                    "The invoice or credit changed. Review the refreshed balance and decide again."), "warn");
                return;
            }
            if (!response.ok) {
                let detail = "";
                try { const body = await response.json(); detail = body.error || ""; } catch (error) { /* ignore */ }
                throw new Error(detail || ("decision " + response.status));
            }
            clearDecisionKey();
            state.selectedId = null;
            state.preview = null;
            state.reason = "";
            await refreshAfterStale();
            setStatus(t(action === "confirm" ? "billing-credit-confirmed" : "billing-credit-dismissed",
                action === "confirm"
                    ? "Allocation confirmed. The refreshed balance is shown above."
                    : "Match dismissed. The invoice balance is unchanged."), "success");
        } catch (error) {
            window.console.error("credit decision failed", error);
            setStatus(t("billing-credit-failed", "The decision was not recorded. Refresh and try again."), "error");
        } finally {
            state.busy = false;
            render();
        }
    }

    async function refreshAfterStale() {
        if (window.BillingBalance && typeof window.BillingBalance.refresh === "function") {
            await window.BillingBalance.refresh();
            if (state.invoice) await loadReview();
        } else {
            await loadReview();
        }
    }

    async function cancelReview() {
        if (state.busy) return;
        state.selectedId = null;
        state.preview = null;
        state.reason = "";
        clearDecisionKey();
        setStatus("");
        if (window.BillingBalance && typeof window.BillingBalance.close === "function") {
            window.BillingBalance.close();
        }
    }

    async function resolveDiscrepancy(discrepancyId, decision) {
        if (state.busy || !state.invoice) return;
        state.busy = true;
        try {
            const response = await fetch("/api/billing/invoices/" + encodeURIComponent(state.invoice.id) +
                "/credit-review/discrepancies/" + encodeURIComponent(discrepancyId) + "/resolve", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    decision,
                    reason: state.reason,
                    idempotency_key: decisionKey("discrepancy-" + decision, discrepancyId)
                })
            });
            if (!response.ok) throw new Error("discrepancy " + response.status);
            clearDecisionKey();
            await loadReview();
            setStatus(t("billing-credit-discrepancy-resolved", "Correction decision recorded."), "success");
        } catch (error) {
            window.console.error("discrepancy decision failed", error);
            setStatus(t("billing-credit-failed", "The decision was not recorded. Refresh and try again."), "error");
        } finally {
            state.busy = false;
            render();
        }
    }

    app.selectCredit = selectCredit;
    app.loadPreview = loadPreview;
    app.decide = decide;
    app.cancelReview = cancelReview;
    app.resolveDiscrepancy = resolveDiscrepancy;
    app.onInvoiceOpened = function (detail) {
        const invoice = detail && detail.invoice;
        if (!invoice) return;
        state.invoice = invoice;
        state.revision = String((detail && detail.revision) || invoice.updated_at || "");
        state.credits = [];
        state.allocations = [];
        state.discrepancies = [];
        state.history = [];
        state.selectedId = null;
        state.preview = null;
        state.previewError = false;
        state.previewLoading = false;
        state.reason = "";
        state.busy = false;
        state.status = { message: "", tone: "" };
        clearDecisionKey();
        loadReview();
    };
    app.onBalanceUpdated = function (detail) {
        const invoice = detail && detail.invoice;
        if (!invoice || !state.invoice || invoice.id !== state.invoice.id) return;
        state.invoice = invoice;
        state.revision = String((detail && detail.revision) || invoice.updated_at || "");
        loadReview();
    };
    app.onPanelClosed = function () {
        state.invoice = null;
        state.credits = [];
        state.allocations = [];
        state.discrepancies = [];
        state.history = [];
        state.selectedId = null;
        state.preview = null;
        state.status = { message: "", tone: "" };
        clearDecisionKey();
        const view = document.getElementById("billing-credit-review");
        if (view) {
            view.hidden = true;
            view.replaceChildren();
        }
    };
})(window.BillingCredits = window.BillingCredits || {});
