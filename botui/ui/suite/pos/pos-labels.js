/* #4768 — shared localized labels for POS checkout, receipts and history. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    app.paymentLabel = function (method) {
        var normalized = String(method || '').trim().toLowerCase();
        if (normalized === 'cash') return t('pos-cash', 'Cash');
        if (normalized === 'card') return t('pos-card', 'Card');
        if (normalized === 'pix') return t('pos-pix', 'Pix');
        if (!normalized) return t('pos-payment-unknown', 'Other');
        return String(method);
    };

    app.orderStatusLabel = function (status) {
        var normalized = String(status || '').trim().toLowerCase();
        if (normalized === 'completed') return t('pos-order-status-completed', 'Completed');
        if (normalized === 'returned') return t('pos-order-status-returned', 'Returned');
        if (normalized === 'partially_returned') return t('pos-order-status-partially-returned', 'Partially returned');
        if (normalized === 'reversed') return t('pos-order-status-reversed', 'Reversed');
        if (normalized === 'created' || normalized === 'draft') {
            return t('pos-order-status-draft', 'Pending sale');
        }
        if (!normalized) return t('pos-order-status-draft', 'Pending sale');
        return t('pos-order-status-other', '{status}', { status: String(status) });
    };

    app.handoffStatusLabel = function (order) {
        var status = String((order && order.handoff_status) || 'walk_in').toLowerCase();
        if (status === 'completed') return t('pos-handoff-status-completed', 'Linked');
        if (status === 'pending') return t('pos-handoff-status-pending', 'Link pending');
        if (status === 'failed') return t('pos-handoff-status-failed', 'Link failed');
        return t('pos-handoff-status-walk-in', 'Walk-in');
    };

    app.handoffStepLabel = function (step) {
        if (step === 'xrm_order') return t('pos-handoff-step-xrm-order', 'XRM order');
        if (step === 'invoice') return t('pos-handoff-step-invoice', 'Billing invoice');
        if (step === 'receipt') return t('pos-handoff-step-receipt', 'Payment receipt');
        return t('pos-handoff-step-unknown', 'Downstream record');
    };
})();
