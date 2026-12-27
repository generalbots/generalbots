/* #4768 — branch order history, receipt restore and handoff retry.
 *
 * The list comes from GET /api/pos/orders (branch-scoped). A pending or failed
 * named sale exposes "Retry linking", which calls the idempotent
 * POST /api/pos/orders/:id/handoff route and refreshes the list and receipt. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;
    var RECEIPT_KEY = 'gb-pos-last-receipt';

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    function saveLastReceipt(id) {
        try {
            if (id) sessionStorage.setItem(RECEIPT_KEY, String(id));
            else sessionStorage.removeItem(RECEIPT_KEY);
        } catch (error) { /* storage unavailable */ }
    }

    function lastReceiptId() {
        try { return sessionStorage.getItem(RECEIPT_KEY) || ''; }
        catch (error) { return ''; }
    }

    app.isRetryableHandoff = function (order) {
        if (!order) return false;
        var status = String(order.handoff_status || '').toLowerCase();
        return (status === 'pending' || status === 'failed') &&
            Boolean(order.contact_id || order.account_id);
    };

    app.formatOrderTime = function (value) {
        if (!value) return '';
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        try {
            var lang = (document.documentElement && document.documentElement.lang) || undefined;
            return date.toLocaleString(lang, { dateStyle: 'short', timeStyle: 'short' });
        } catch (error) {
            return date.toLocaleString();
        }
    };

    function orderItemCount(order) {
        if (!order || !Array.isArray(order.items)) return 0;
        return order.items.reduce(function (sum, item) {
            var quantity = Number(item && item.quantity);
            return sum + (Number.isFinite(quantity) && quantity > 0 ? quantity : 0);
        }, 0);
    }

    app.renderOrders = function () {
        var host = document.getElementById('pos-history');
        if (!host) return;
        var state = this.state.ordersState || 'loading';
        var orders = Array.isArray(this.state.orders) ? this.state.orders : [];
        if (state === 'loading' && !orders.length) {
            host.innerHTML = '<p class="pos-guidance">' +
                this.esc(t('pos-history-loading', 'Loading order history…')) + '</p>';
            return;
        }
        if (state === 'denied' || state === 'error') {
            var key = state === 'denied' ? 'pos-history-denied' : 'pos-history-error';
            var fallback = state === 'denied'
                ? 'You do not have permission to view order history.'
                : 'The order history could not be loaded.';
            host.setAttribute('role', 'alert');
            host.setAttribute('aria-live', 'assertive');
            host.innerHTML = '<p class="pos-guidance" role="alert">' + this.esc(t(key, fallback)) +
                ' <button type="button" class="pos-clear-btn" onclick="PosApp.loadOrders()">' +
                this.esc(t('pos-history-retry', 'Retry')) + '</button></p>';
            return;
        }
        host.setAttribute('role', 'status');
        host.setAttribute('aria-live', 'polite');
        if (!orders.length) {
            host.innerHTML = '<p class="pos-guidance">' +
                this.esc(t('pos-history-empty', 'No orders recorded in this branch yet.')) + '</p>';
            return;
        }
        var self = this;
        host.innerHTML = orders.map(function (order) {
            var id = String(order.id || '');
            var shortId = id.slice(0, 8);
            var handoff = String(order.handoff_status || 'walk_in');
            var badgeClass = handoff === 'failed' ? ' failed'
                : handoff === 'pending' ? ' pending'
                : handoff === 'completed' ? ' completed' : '';
            var step = '';
            if ((handoff === 'pending' || handoff === 'failed') && order.handoff_pending_step) {
                step = '<div class="pos-order-meta">' + self.esc(t('pos-handoff-step-label',
                    'Waiting for: {step}', { step: self.handoffStepLabel(order.handoff_pending_step) })) + '</div>';
            }
            var retry = self.isRetryableHandoff(order)
                ? '<button type="button" class="pos-clear-btn" onclick="PosApp.retryHandoff(\'' +
                    self.escAttr(id) + '\', this)">' + self.esc(t('pos-history-retry-link', 'Retry linking')) + '</button>'
                : '';
            return '<article class="pos-order-card" data-order-id="' + self.escAttr(id) +
                '" data-handoff-status="' + self.escAttr(handoff) + '">' +
                '<div class="pos-order-head">' +
                    '<strong class="pos-order-id">' + self.esc(t('pos-history-order', 'Order {id}', { id: shortId })) + '</strong>' +
                    '<span class="pos-order-badge' + badgeClass + '">' + self.esc(self.handoffStatusLabel(order)) + '</span>' +
                '</div>' +
                '<div class="pos-order-meta">' + self.esc(self.formatOrderTime(order.created_at)) +
                    ' · ' + self.esc(self.orderStatusLabel(order.status)) +
                    ' · ' + self.esc(self.fmt(Number(order.total || 0))) +
                    ' · ' + self.esc(t('pos-count', '{count} items', { count: orderItemCount(order) })) + '</div>' +
                '<div class="pos-order-meta">' + self.esc(t('pos-history-payment', 'Paid with {method}', {
                    method: self.paymentLabel(order.payment_method)
                })) + '</div>' + step +
                '<div class="pos-order-actions">' +
                    '<button type="button" class="pos-clear-btn" onclick="PosApp.showOrderReceipt(\'' +
                        self.escAttr(id) + '\')">' +
                        self.esc(t('pos-history-view-receipt', 'View receipt')) + '</button>' + retry +
                '</div>' +
            '</article>';
        }).join('');
    };

    app.loadOrders = async function () {
        if (this.state.ordersLoading) {
            this.state.ordersReload = true;
            return;
        }
        this.state.ordersLoading = true;
        if (!Array.isArray(this.state.orders)) this.state.orders = [];
        this.state.ordersState = 'loading';
        this.renderOrders();
        try {
            var data = await this.api('/api/pos/orders', { cache: 'no-store' });
            this.state.orders = (Array.isArray(data) ? data : (data.items || [])).slice(0, 100);
            this.state.ordersState = 'ready';
        } catch (error) {
            var status = error && Number(error.status);
            this.state.ordersState = status === 401 || status === 403 ? 'denied' : 'error';
        } finally {
            this.state.ordersLoading = false;
            this.renderOrders();
            if (this.state.ordersReload) {
                this.state.ordersReload = false;
                this.loadOrders();
            }
        }
    };

    app.showOrderReceipt = async function (orderId) {
        if (!orderId) return null;
        var id = String(orderId);
        var order = (this.state.orders || []).filter(function (row) {
            return String(row && row.id) === id;
        })[0] || null;
        try {
            if (!order) {
                order = await this.api('/api/pos/orders/' + encodeURIComponent(id), { cache: 'no-store' });
            }
            this.state.receiptFor = id;
            saveLastReceipt(id);
            this.renderSaleReceipt(id, order);
            var receipt = document.getElementById('pos-receipt');
            if (receipt && typeof receipt.scrollIntoView === 'function') receipt.scrollIntoView({ block: 'nearest' });
            return order;
        } catch (error) {
            var status = error && Number(error.status);
            var key = status === 404 ? 'pos-receipt-missing' : 'pos-history-error';
            var fallback = status === 404
                ? 'The receipt for this sale is no longer available.'
                : 'The order history could not be loaded.';
            if (status === 404) saveLastReceipt('');
            this.announce(this.t(key, fallback), 'alert');
            return null;
        }
    };

    app.restoreReceipt = async function () {
        var id = lastReceiptId();
        if (!id) return;
        try {
            var order = await this.api('/api/pos/orders/' + encodeURIComponent(id), { cache: 'no-store' });
            if (!order) return;
            this.state.receiptFor = id;
            this.renderSaleReceipt(id, order);
        } catch (error) {
            if (error && Number(error.status) === 404) saveLastReceipt('');
        }
    };

    var baseMarkSold = app.markSold;
    app.markSold = function (orderId, order) {
        var result = baseMarkSold.call(this, orderId, order);
        var id = orderId || (order && order.id) || '';
        if (id) saveLastReceipt(id);
        this.loadOrders();
        return result;
    };

    var baseRetryHandoff = app.retryHandoff;
    app.retryHandoff = async function (orderId, trigger) {
        if (trigger && typeof trigger.disabled === 'boolean') trigger.disabled = true;
        try {
            var updated = await baseRetryHandoff.call(this, orderId);
            if (updated) {
                var id = updated.id || orderId;
                saveLastReceipt(id);
                this.state.receiptFor = String(id);
            }
            await this.loadOrders();
            return updated;
        } finally {
            if (trigger && typeof trigger.disabled === 'boolean') trigger.disabled = false;
        }
    };

    function startHistory() {
        app.loadOrders();
        app.restoreReceipt();
    }
    if (app.initialized) {
        startHistory();
    } else if (typeof document.addEventListener === 'function') {
        document.addEventListener('DOMContentLoaded', startHistory, { once: true });
    }
})();
