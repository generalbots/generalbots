/* #4389 — imported bank credit review panel (rendering and state). */
(function (app) {
    "use strict";

    const REASONS = {
        amount_and_reference: ["billing-credit-reason-amount-reference", "Amount matches and the reference points to this invoice."],
        existing_payment_evidence: ["billing-credit-reason-existing-payment", "An existing payment already references this credit."],
        exact_amount_unique: ["billing-credit-reason-exact-amount", "This is the only posted credit with this amount."],
        ambiguous_duplicate: ["billing-credit-reason-ambiguous", "Same amount as another credit; select carefully."],
        amount_and_payer_reference: ["billing-credit-reason-payer-reference", "The payer reference also matches."]
    };

    const state = {
        invoice: null,
        revision: "",
        credits: [],
        allocations: [],
        discrepancies: [],
        history: [],
        selectedId: null,
        preview: null,
        previewError: false,
        previewLoading: false,
        reason: "",
        busy: false,
        loadSeq: 0,
        status: { message: "", tone: "" },
        decisionKey: null,
        decisionAction: null,
        decisionCredit: null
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
                style: "currency", currency: currency || "USD",
                minimumFractionDigits: 2, maximumFractionDigits: 2
            }).format(amount);
        } catch (error) {
            return (currency || "USD") + " " + amount.toFixed(2);
        }
    }

    function minorMoney(minor, currency) {
        return money(Number(minor || 0) / 100, currency);
    }

    function el(tag, className, text, i18nKey) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (i18nKey) node.setAttribute("data-i18n", i18nKey);
        if (text !== undefined) node.textContent = i18nKey ? t(i18nKey, text) : text;
        return node;
    }

    function host() {
        return document.getElementById("billing-credit-review");
    }

    function selected() {
        return state.credits.find((credit) => credit.credit_id === state.selectedId) || null;
    }

    function setStatus(message, tone) {
        state.status = { message: message || "", tone: tone || "" };
        const node = document.getElementById("billing-credit-status");
        if (!node) return;
        node.textContent = state.status.message;
        node.dataset.tone = state.status.tone;
    }

    function newKey(prefix) {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return prefix + "-" + window.crypto.randomUUID();
            }
        } catch (error) { /* fall through */ }
        return prefix + "-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
    }

    function decisionKey(action, creditId) {
        if (state.decisionKey && state.decisionAction === action && state.decisionCredit === creditId) {
            return state.decisionKey;
        }
        state.decisionAction = action;
        state.decisionCredit = creditId;
        state.decisionKey = newKey(action);
        return state.decisionKey;
    }

    function clearDecisionKey() {
        state.decisionKey = null;
        state.decisionAction = null;
        state.decisionCredit = null;
    }

    function fact(labelKey, labelFallback, value) {
        const row = el("div", "billing-credit-fact");
        row.append(el("span", "billing-credit-fact-label", labelFallback, labelKey));
        row.append(el("span", "billing-credit-fact-value", value));
        return row;
    }

    function renderReasons(node, reasons) {
        const list = el("ul", "billing-credit-reasons");
        (reasons || []).forEach((reason) => {
            const pair = REASONS[reason] || ["billing-credit-reason-other", "Matched by amount and booking evidence."];
            list.append(el("li", "", pair[1], pair[0]));
        });
        node.append(list);
    }

    function renderCards(list) {
        if (!state.credits.length) {
            list.append(el("p", "billing-credit-empty",
                "No posted incoming credits match this invoice yet.", "billing-credits-empty"));
            return;
        }
        state.credits.forEach((credit) => {
            const active = credit.credit_id === state.selectedId;
            const card = el("button", "billing-credit-card" + (active ? " is-selected" : ""));
            card.type = "button";
            card.dataset.creditId = credit.credit_id;
            card.setAttribute("role", "radio");
            card.setAttribute("aria-checked", active ? "true" : "false");
            const head = el("span", "billing-credit-card-head");
            head.append(el("span", "billing-credit-amount", minorMoney(credit.amount_minor, credit.currency)));
            head.append(el("span", "billing-credit-currency", credit.currency || ""));
            if (active) head.append(el("span", "billing-credit-selected", "Selected", "billing-credits-selected"));
            else head.append(el("span", "billing-credit-review-tag", "Review", "billing-credits-review"));
            card.append(head);
            card.append(fact("billing-credits-account", "Account", credit.masked_account || "—"));
            card.append(fact("billing-credits-booking-date", "Booking date", credit.booking_date || "—"));
            card.append(fact("billing-credits-payer-reference", "Payer reference", credit.safe_payer_reference || "—"));
            card.append(fact("billing-credits-remaining", "Remaining credit", minorMoney(credit.remaining_minor, credit.currency)));
            const reasons = el("div", "billing-credit-reason-block");
            reasons.append(el("span", "billing-credit-fact-label", "Why suggested", "billing-credits-reasons"));
            renderReasons(reasons, credit.reasons);
            card.append(reasons);
            card.addEventListener("click", function () {
                if (typeof app.selectCredit === "function") app.selectCredit(credit.credit_id);
            });
            list.append(card);
        });
    }

    function renderPreview(box, controls) {
        box.replaceChildren();
        const credit = selected();
        if (!credit) {
            box.append(el("p", "billing-credit-preview-empty",
                "Select a credit to preview the allocation.", "billing-credit-preview-empty"));
            controls.confirm.disabled = true;
            controls.dismiss.disabled = true;
            return;
        }
        if (state.previewLoading) {
            box.append(el("p", "billing-credit-preview-empty",
                "Loading allocation preview…", "billing-credit-preview-loading"));
            controls.confirm.disabled = true;
            controls.dismiss.disabled = true;
            return;
        }
        if (state.previewError || !state.preview) {
            box.append(el("p", "billing-credit-preview-blocked",
                "This credit cannot be applied right now. Review the amount, currency, posting status or open balance.",
                "billing-credit-preview-blocked"));
            controls.confirm.disabled = true;
            controls.dismiss.disabled = state.busy;
            return;
        }
        const preview = state.preview;
        const effect = preview.effect === "linked_existing_evidence"
            ? t("billing-credit-preview-link", "Links to existing payment {payment}. No new posting: balance stays {balance} ({status}).", {
                payment: preview.payment_id || "",
                balance: minorMoney(preview.after_due_minor, preview.currency),
                status: preview.after_status || ""
            })
            : t("billing-credit-preview-new", "New payment of {amount} {currency}: balance {before} → {after} ({beforeStatus} → {afterStatus}).", {
                amount: minorMoney(preview.amount_minor, preview.currency),
                currency: preview.currency || "",
                before: minorMoney(preview.before_due_minor, preview.currency),
                after: minorMoney(preview.after_due_minor, preview.currency),
                beforeStatus: preview.before_status || "",
                afterStatus: preview.after_status || ""
            });
        box.append(el("h4", "billing-credit-preview-title", "Allocation preview", "billing-credit-preview-title"));
        box.append(el("p", "billing-credit-preview-text", effect));
        const compare = el("div", "billing-credit-compare");
        const before = el("div", "billing-credit-compare-col");
        before.append(el("span", "billing-credit-fact-label", "Before", "billing-credit-before"));
        before.append(el("span", "billing-credit-compare-value", minorMoney(preview.before_due_minor, preview.currency)));
        const after = el("div", "billing-credit-compare-col");
        after.append(el("span", "billing-credit-fact-label", "After confirmation", "billing-credit-after-title"));
        after.append(el("span", "billing-credit-compare-value", minorMoney(preview.after_due_minor, preview.currency)));
        compare.append(before, after);
        box.append(compare);
        box.append(fact("billing-credit-amount", "Amount", minorMoney(preview.amount_minor, preview.currency) + " " + (preview.currency || "")));
        box.append(fact("billing-credit-after", "After", preview.after_status || "—"));
        controls.confirm.disabled = state.busy;
        controls.dismiss.disabled = state.busy;
    }

    function renderDiscrepancy(disc) {
        const box = el("div", "billing-credit-discrepancy" + (disc.resolved ? " is-resolved" : ""));
        if (disc.resolved) {
            box.append(el("p", "billing-credit-discrepancy-text",
                t("billing-credit-discrepancy-resolved", "Correction decision recorded."), "billing-credit-discrepancy-resolved"));
            const meta = [disc.resolution, disc.resolved_by, disc.resolved_at ? String(disc.resolved_at).slice(0, 16).replace("T", " ") : ""]
                .filter(Boolean).join(" · ");
            if (meta) box.append(el("p", "billing-credit-receipt-meta", meta));
            return box;
        }
        box.append(el("p", "billing-credit-discrepancy-title",
            "Bank correction requires review", "billing-credit-discrepancy-title"));
        box.append(el("p", "billing-credit-discrepancy-text",
            t("billing-credit-discrepancy-detail",
                "Source changed ({reason}). The original allocation is kept.", { reason: disc.reason || "correction" }),
            "billing-credit-discrepancy-detail"));
        box.append(el("p", "billing-credit-discrepancy-unresolved",
            t("billing-receipt-unresolved", "Unresolved") + " · " +
            minorMoney(disc.original_amount_minor, state.invoice.currency),
            "billing-receipt-unresolved"));
        const actions = el("div", "billing-credit-discrepancy-actions");
        const accept = el("button", "btn-primary", "Accept correction", "billing-credit-discrepancy-accept");
        accept.type = "button";
        accept.addEventListener("click", () => app.resolveDiscrepancy(disc.id, "accept"));
        const reject = el("button", "btn-secondary", "Keep allocation", "billing-credit-discrepancy-reject");
        reject.type = "button";
        reject.addEventListener("click", () => app.resolveDiscrepancy(disc.id, "reject"));
        actions.append(accept, reject);
        box.append(actions);
        return box;
    }

    function renderReceipts(view) {
        const section = el("div", "billing-credit-receipts");
        section.append(el("h4", "billing-credit-receipts-title", "Linked receipts", "billing-credit-receipts-title"));
        if (!state.allocations.length && !state.history.some((item) => item.action === "dismiss")) {
            section.append(el("p", "billing-credit-empty",
                "No imported credits are linked to this invoice yet.", "billing-credit-receipts-empty"));
            view.append(section);
            return;
        }
        state.allocations.forEach((allocation) => {
            const card = el("div", "billing-credit-receipt");
            const head = el("div", "billing-credit-receipt-head");
            head.append(el("span", "billing-credit-receipt-amount",
                minorMoney(allocation.amount_minor, allocation.currency) + " " + (allocation.currency || "")));
            head.append(el("span", "billing-credit-receipt-source",
                allocation.masked_source_account || t("billing-credit-masked-account", "Masked account")));
            card.append(head);
            const linkKey = allocation.effect === "linked_existing_evidence"
                ? ["billing-credit-receipt-link", "Linked to existing payment {payment}"]
                : ["billing-credit-receipt-new", "Recorded payment {payment}"];
            card.append(el("p", "billing-credit-receipt-payment",
                t(linkKey[0], linkKey[1], { payment: allocation.payment_number || allocation.payment_id || "—" }),
                linkKey[0]));
            const time = allocation.decided_at ? String(allocation.decided_at).slice(0, 16).replace("T", " ") : "";
            card.append(el("p", "billing-credit-receipt-meta",
                t("billing-credit-receipt-reviewer", "Confirmed by {reviewer} at {time}", {
                    reviewer: allocation.reviewer || "—", time
                }), "billing-credit-receipt-reviewer"));
            if (allocation.reason) card.append(el("p", "billing-credit-receipt-reason", allocation.reason));
            const projection = allocation.erp_projection === "already_posted"
                ? ["billing-receipt-erp-posted", "ERP posted"]
                : ["billing-receipt-erp-unposted", "ERP unposted (no supported mapping)"];
            card.append(el("p", "billing-credit-receipt-erp", t(projection[0], projection[1]), projection[0]));
            const applied = t("billing-receipt-applied", "Applied");
            const received = t("billing-receipt-received", "Received");
            const outstanding = t("billing-receipt-outstanding", "Outstanding");
            card.append(el("p", "billing-credit-receipt-applied",
                received + " " + applied + " · " + outstanding + " · " +
                minorMoney(allocation.amount_minor, allocation.currency)));
            state.discrepancies
                .filter((item) => item.allocation_id === allocation.id)
                .forEach((disc) => card.append(renderDiscrepancy(disc)));
            section.append(card);
        });
        state.history.filter((item) => item.action === "dismiss").forEach((item) => {
            const card = el("div", "billing-credit-receipt is-dismissed");
            const time = item.decided_at ? String(item.decided_at).slice(0, 16).replace("T", " ") : "";
            card.append(el("p", "billing-credit-receipt-meta",
                t("billing-credit-receipt-dismissed-by", "Dismissed by {reviewer} at {time}", {
                    reviewer: item.reviewer || "—", time
                }), "billing-credit-receipt-dismissed-by"));
            if (item.reason) card.append(el("p", "billing-credit-receipt-reason", item.reason));
            section.append(card);
        });
        view.append(section);
    }

    function render() {
        const view = host();
        if (!view || !state.invoice) return;
        view.hidden = false;
        view.replaceChildren();
        const header = el("div", "billing-credit-header");
        header.append(el("h3", "billing-credit-title", "Imported credits", "billing-credits-title"));
        const contextKey = "billing-credit-context";
        const contextText = t(contextKey, "Invoice {number} · {customer}", {
            number: state.invoice.invoice_number || "",
            customer: state.invoice.customer_name || ""
        });
        header.append(el("span", "billing-credit-context", contextText, contextKey));
        view.append(header);
        view.append(el("p", "billing-credit-intro",
            "Posted incoming credits from your bank feed. Nothing is applied until you confirm.",
            "billing-credits-intro"));

        const status = el("p", "billing-credit-status", state.status.message);
        status.id = "billing-credit-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        if (state.status.tone) status.dataset.tone = state.status.tone;
        view.append(status);

        const list = el("div", "billing-credit-list");
        list.id = "billing-credit-list";
        list.setAttribute("role", "radiogroup");
        list.setAttribute("aria-label", t("billing-credits-title", "Imported credits"));
        renderCards(list);
        view.append(list);

        const decision = el("div", "billing-credit-decision");
        decision.append(el("label", "billing-credit-reason-label", "Decision reason", "billing-credit-reason-label"));
        const reason = el("input", "billing-credit-reason");
        reason.id = "billing-credit-reason";
        reason.type = "text";
        reason.maxLength = 500;
        reason.value = state.reason;
        reason.setAttribute("data-i18n-placeholder", "billing-credit-reason-placeholder");
        reason.placeholder = t("billing-credit-reason-placeholder", "Why are you confirming or dismissing this match?");
        reason.addEventListener("input", function () { state.reason = this.value; });
        decision.append(reason);

        const preview = el("div", "billing-credit-preview");
        preview.id = "billing-credit-preview";
        preview.setAttribute("role", "status");
        preview.setAttribute("aria-live", "polite");
        const actions = el("div", "billing-credit-actions");
        const confirm = el("button", "btn-primary", "Confirm allocation", "billing-credit-confirm");
        confirm.id = "billing-credit-confirm";
        confirm.type = "button";
        confirm.addEventListener("click", () => app.decide("confirm"));
        const dismiss = el("button", "btn-secondary", "Dismiss match", "billing-credit-dismiss");
        dismiss.id = "billing-credit-dismiss";
        dismiss.type = "button";
        dismiss.addEventListener("click", () => app.decide("dismiss"));
        const cancel = el("button", "btn-secondary", "Cancel", "billing-credit-cancel");
        cancel.id = "billing-credit-cancel";
        cancel.type = "button";
        cancel.addEventListener("click", () => app.cancelReview());
        actions.append(confirm, dismiss, cancel);
        renderPreview(preview, { confirm, dismiss });
        decision.append(preview, actions);
        view.append(decision);
        renderReceipts(view);
    }

    function renderUnavailable() {
        const view = host();
        if (!view) return;
        view.hidden = false;
        view.replaceChildren();
        const status = el("p", "billing-credit-empty",
            "Imported credits could not be loaded. The balance review is still available.",
            "billing-credits-unavailable");
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        view.append(status);
    }

    app.state = state;
    app.t = t;
    app.el = el;
    app.minorMoney = minorMoney;
    app.render = render;
    app.renderUnavailable = renderUnavailable;
    app.selected = selected;
    app.setStatus = setStatus;
    app.decisionKey = decisionKey;
    app.clearDecisionKey = clearDecisionKey;
})(window.BillingCredits = window.BillingCredits || {});
