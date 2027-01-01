/* Pure state guards for seller reconciliation actions (#4234). */
(function (root, factory) {
    "use strict";
    var guards = factory();
    if (typeof module === "object" && module.exports) module.exports = guards;
    else root.BillingReconciliationGuards = guards;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
    "use strict";

    function beginSelection(state, eventId, reasonInput) {
        var nextId = eventId == null ? null : String(eventId);
        if (state.selectedId !== nextId && reasonInput) reasonInput.value = "";
        state.selectedId = nextId;
        state.selectedEvent = null;
        state.detailGeneration = (state.detailGeneration || 0) + 1;
        return state.detailGeneration;
    }

    function actionBlockReason(state) {
        if (state.busy) return "busy";
        if (!state.selectedId || !state.selectedEvent ||
            String(state.selectedEvent.id || "") !== String(state.selectedId)) return "event-not-ready";
        return null;
    }

    function applyCorrectionTargets(invoiceInput, subscriptionInput, correction) {
        var targets = correction || {};
        if (invoiceInput) invoiceInput.value = targets.invoice_id || "";
        if (subscriptionInput) subscriptionInput.value = targets.subscription_id || "";
    }

    function formatMinor(minor, currency, locale) {
        var code = String(currency || "USD").toUpperCase();
        var formatter = new Intl.NumberFormat(locale, {
            style: "currency",
            currency: code
        });
        var fractionDigits = formatter.resolvedOptions().maximumFractionDigits;
        var amount = Number(minor || 0) / Math.pow(10, fractionDigits);
        return formatter.format(amount);
    }

    return {
        beginSelection: beginSelection,
        actionBlockReason: actionBlockReason,
        applyCorrectionTargets: applyCorrectionTargets,
        formatMinor: formatMinor
    };
});
