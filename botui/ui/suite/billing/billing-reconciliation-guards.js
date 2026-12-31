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

    return { beginSelection: beginSelection, actionBlockReason: actionBlockReason };
});
