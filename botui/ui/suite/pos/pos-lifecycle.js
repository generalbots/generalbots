/* #4438 — POS settlement/return/reversal/shift-close trace.
 *
 * The trace reads the server's branch-scoped lifecycle endpoint. Returns,
 * reversals and shift close are local POS records; the UI never claims that a
 * payment settled, an invoice was credited, a bank credit posted or a fiscal
 * document was issued. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    app.state.lifecycle = app.state.lifecycle || {};
    app.state.receiptOrder = app.state.receiptOrder || null;

    function stepLabel(target, step) {
        var key = 'pos-lifecycle-step-' + String(step || '').replace(/_/g, '-');
        return t(key, String(step || '').replace(/_/g, ' '));
    }

    function stepText(step) {
        if (!step) return '';
        var status = step.status == null ? '' : String(step.status);
        if (step.step === 'invoice') {
            if (status === 'none') return t('pos-lifecycle-invoice-none', 'No invoice for this sale.');
            return t('pos-lifecycle-invoice', 'Invoice: {status} · paid {paid} · due {due}', {
                status: status,
                paid: step.amount_paid == null ? '0.00' : step.amount_paid,
                due: step.amount_due == null ? '0.00' : step.amount_due
            });
        }
        if (step.step === 'settlement') {
            return t('pos-lifecycle-settlement', 'Settlement: {status}', { status: status }) +
                ' — ' + t('pos-lifecycle-settlement-boundary',
                    'Method recorded, not settled. Billing allocation and bank settlement require review.');
        }
        if (step.step === 'banking') {
            return t('pos-lifecycle-banking', 'Banking: {status}', { status: status }) +
                ' — ' + t('pos-lifecycle-banking-boundary', 'Bank credit is not posted by the register.');
        }
        if (step.step === 'fiscal') {
            return t('pos-lifecycle-fiscal', 'Fiscal: not integrated') +
                ' — ' + t('pos-lifecycle-fiscal-boundary', 'No fiscal document is issued by this sale path.');
        }
        if (step.step === 'returns') {
            return t('pos-lifecycle-returns', 'Returns: {count} recorded', { count: step.count || 0 });
        }
        if (step.step === 'reversals') {
            return t('pos-lifecycle-reversals', 'Reversals: {status}', { status: status });
        }
        if (step.step === 'shift_close') {
            return t('pos-lifecycle-shift', 'Shift: {status}', { status: status });
        }
        if (step.step === 'receipt') {
            return t('pos-lifecycle-receipt', 'Receipt: {status} · reference {reference}', {
                status: status,
                reference: step.reference || '—'
            });
        }
        return stepLabel(app, step.step) + ': ' + status;
    }

    app.renderLifecycleTrace = function (orderId, trace) {
        var host = document.getElementById('pos-lifecycle-trace');
        if (!host) return;
        if (String(host.getAttribute('data-order-id') || '') !== String(orderId || '')) {
            host.setAttribute('data-order-id', String(orderId || ''));
        }
        if (!trace) {
            host.innerHTML = '<p class="pos-guidance">' +
                app.esc(t('pos-lifecycle-unavailable',
                    'Lifecycle trace unavailable. The local receipt status above still applies.')) + '</p>';
            return;
        }
        var steps = Array.isArray(trace.steps) ? trace.steps : [];
        // A successful HTTP response without trace rows is not evidence that
        // the lifecycle is complete. Keep the receipt explicit instead of
        // rendering a blank trace with actions that imply usable data.
        if (!steps.length) {
            host.innerHTML = '<p class="pos-guidance">' +
                app.esc(t('pos-lifecycle-unavailable',
                    'Lifecycle trace unavailable. The local receipt status above still applies.')) + '</p>';
            return;
        }
        var rows = steps.map(function (step) {
            return '<li data-lifecycle-step="' + app.escAttr(step && step.step || '') + '">' +
                '<strong>' + app.esc(stepLabel(app, step && step.step)) + '</strong> ' +
                '<span>' + app.esc(stepText(step)) + '</span></li>';
        }).join('');
        var actions = '';
        var status = String(trace.status || '');
        if (status !== 'returned' && status !== 'reversed') {
            actions = '<div class="pos-order-actions">' +
                '<button type="button" class="pos-clear-btn" data-lifecycle-action="return" onclick="PosApp.recordReturn(\'' +
                app.escAttr(orderId) + '\')">' +
                app.esc(t('pos-lifecycle-return-sale', 'Record full return')) + '</button>' +
                '<button type="button" class="pos-clear-btn" data-lifecycle-action="reversal" onclick="PosApp.recordReversal(\'' +
                app.escAttr(orderId) + '\')">' +
                app.esc(t('pos-lifecycle-reverse-payment', 'Record reversal')) + '</button></div>';
        }
        host.innerHTML = '<strong>' + app.esc(t('pos-lifecycle-trace', 'Lifecycle trace')) + '</strong>' +
            '<ul class="pos-lifecycle-steps">' + rows + '</ul>' + actions;
    };

    app.loadLifecycle = async function (orderId) {
        var id = String(orderId || '');
        if (!id) return null;
        this.state.lifecycle[id] = this.state.lifecycle[id] || null;
        try {
            var trace = await this.api('/api/pos/orders/' + encodeURIComponent(id) + '/lifecycle', { cache: 'no-store' });
            this.state.lifecycle[id] = trace;
            if (String(this.state.receiptFor || '') === id) this.renderLifecycleTrace(id, trace);
            return trace;
        } catch (error) {
            if (String(this.state.receiptFor || '') === id) this.renderLifecycleTrace(id, null);
            return null;
        }
    };

    app.recordReturn = async function (orderId) {
        if (!orderId || this.state.lifecycleBusy) return null;
        this.state.lifecycleBusy = true;
        try {
            var order = this.state.receiptOrder;
            if (!order || String(order.id || '') !== String(orderId)) {
                order = await this.api('/api/pos/orders/' + encodeURIComponent(orderId), { cache: 'no-store' });
            }
            var items = (Array.isArray(order.items) ? order.items : []).map(function (item) {
                return { product_id: item.product_id, quantity: item.quantity };
            }).filter(function (item) { return item.product_id && Number(item.quantity) > 0; });
            if (!items.length) return null;
            var saved = await this.api('/api/pos/orders/' + encodeURIComponent(orderId) + '/returns', {
                method: 'POST',
                body: JSON.stringify({ items: items, client_reference: 'return-' + orderId })
            });
            this.announce(t('pos-return-recorded',
                'Return recorded: {total}. Billing credit note and bank refund are not posted.', {
                    total: saved && saved.total != null ? saved.total : ''
                }), 'status');
            this.state.receiptOrder = order;
            await this.loadLifecycle(orderId);
            if (typeof this.loadOrders === 'function') await this.loadOrders();
            return saved;
        } catch (error) {
            this.announce(t('pos-return-failed', 'The return could not be recorded.'), 'alert');
            return null;
        } finally {
            this.state.lifecycleBusy = false;
        }
    };

    app.recordReversal = async function (orderId) {
        if (!orderId || this.state.lifecycleBusy) return null;
        this.state.lifecycleBusy = true;
        try {
            var saved = await this.api('/api/pos/orders/' + encodeURIComponent(orderId) + '/reversals', {
                method: 'POST',
                body: JSON.stringify({ client_reference: 'reversal-' + orderId })
            });
            this.announce(t('pos-reversal-recorded',
                'Reversal recorded with status {status}. Bank posting is not performed.', {
                    status: saved && saved.status ? saved.status : ''
                }), 'status');
            await this.loadLifecycle(orderId);
            if (typeof this.loadOrders === 'function') await this.loadOrders();
            return saved;
        } catch (error) {
            this.announce(t('pos-reversal-failed', 'The reversal could not be recorded.'), 'alert');
            return null;
        } finally {
            this.state.lifecycleBusy = false;
        }
    };

    function shiftSummaryText(saved) {
        var totals = saved && saved.totals ? saved.totals : {};
        var orders = totals.orders != null ? totals.orders : 0;
        var net = totals.net_unreversed_completed != null ? totals.net_unreversed_completed : '0.00';
        return t('pos-shift-closed', 'Shift closed: {orders} orders · net {net}', {
            orders: orders,
            net: net
        }) + ' — ' + t('pos-shift-boundary',
            'Summary recorded locally; no bank deposit or fiscal receipt was posted.');
    }

    app.closeShift = async function () {
        if (this.state.shiftBusy) return null;
        var status = document.getElementById('pos-shift-status');
        this.state.shiftBusy = true;
        if (status) status.textContent = t('pos-shift-closing', 'Closing shift…');
        try {
            var reference = 'shift-' + Date.now().toString(36);
            var saved = await this.api('/api/pos/shifts/close', {
                method: 'POST',
                body: JSON.stringify({ client_reference: reference })
            });
            this.state.lastShift = saved;
            if (status) status.textContent = shiftSummaryText(saved);
            this.announce(shiftSummaryText(saved), 'status');
            if (typeof this.loadOrders === 'function') await this.loadOrders();
            return saved;
        } catch (error) {
            if (status) status.textContent = t('pos-shift-failed', 'The shift could not be closed.');
            this.announce(t('pos-shift-failed', 'The shift could not be closed.'), 'alert');
            return null;
        } finally {
            this.state.shiftBusy = false;
        }
    };

    var baseRenderSaleReceipt = app.renderSaleReceipt;
    app.renderSaleReceipt = function (orderId, order) {
        baseRenderSaleReceipt.call(this, orderId, order);
        var id = String(orderId || (order && order.id) || '');
        if (order) this.state.receiptOrder = order;
        if (id) {
            var cached = this.state.lifecycle && this.state.lifecycle[id];
            if (cached) this.renderLifecycleTrace(id, cached);
            this.loadLifecycle(id);
        }
    };
})();
