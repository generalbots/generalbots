/* #4440 — link a named POS sale to the selected XRM customer/account.
 *
 * Selection is by existing record id only; the register never guesses a
 * customer from a name, total or payment method. An empty selection stays an
 * anonymous walk-in and the server never invoices it. The receipt shows the
 * XRM/Billing handoff status and retries only the pending downstream step. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;
    var KEY = 'gb-pos-cart-recovery';

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    app.state.contacts = Array.isArray(app.state.contacts) ? app.state.contacts : [];
    app.state.accounts = Array.isArray(app.state.accounts) ? app.state.accounts : [];
    app.state.contactId = app.state.contactId || '';
    app.state.accountId = app.state.accountId || '';

    function labelForContact(contact) {
        var name = [contact.first_name, contact.last_name]
            .filter(function (part) { return part != null && String(part).trim() !== ''; })
            .join(' ').trim();
        return name || contact.email || contact.company || contact.id;
    }

    function labelForAccount(account) {
        return account.name || account.email || account.id;
    }

    function fillSelect(select, rows, placeholderKey, placeholderFallback, selected, labelFn, selectedKey, selectedFallback) {
        if (!select) return;
        select.textContent = '';
        var placeholder = document.createElement('option');
        placeholder.value = '';
        placeholder.textContent = t(placeholderKey, placeholderFallback);
        select.appendChild(placeholder);
        var found = false;
        (rows || []).forEach(function (row) {
            if (!row || !row.id) return;
            var option = document.createElement('option');
            option.value = String(row.id);
            option.textContent = String(labelFn(row));
            if (String(row.id) === String(selected)) found = true;
            select.appendChild(option);
        });
        if (selected && !found) {
            var kept = document.createElement('option');
            kept.value = String(selected);
            kept.textContent = t(selectedKey, selectedFallback) + ' (' + String(selected).slice(0, 8) + ')';
            select.appendChild(kept);
        }
        select.value = selected ? String(selected) : '';
    }

    app.syncCustomerSelects = function () {
        fillSelect(
            document.getElementById('pos-customer'), this.state.contacts,
            'pos-walk-in', 'Walk-in (no customer)', this.state.contactId,
            labelForContact, 'pos-customer-selected', 'Selected customer'
        );
        fillSelect(
            document.getElementById('pos-account'), this.state.accounts,
            'pos-no-account', 'No account', this.state.accountId,
            labelForAccount, 'pos-account-selected', 'Selected account'
        );
    };

    function rowsFrom(data) {
        if (Array.isArray(data)) return data;
        if (data && Array.isArray(data.items)) return data.items;
        return [];
    }

    app.renderCustomerStatus = function () {
        var el = document.getElementById('pos-customer-status');
        var retry = document.getElementById('pos-customer-retry');
        if (!el) return;
        var state = this.state.customerState || 'loading';
        var text = '';
        var showRetry = false;
        if (state === 'loading') {
            text = t('pos-customers-loading', 'Loading customers…');
        } else if (state === 'denied') {
            text = t('pos-customers-denied', 'You do not have permission to view customers. Walk-in checkout still works.');
        } else if (state === 'error') {
            text = t('pos-customers-error', 'Customers could not be loaded. Walk-in checkout still works.');
            showRetry = true;
        } else if (state === 'partial') {
            text = t('pos-customers-partial', 'Some customer lists could not be loaded. Walk-in checkout still works.');
            showRetry = true;
        } else if (state === 'ready' && !(this.state.contacts || []).length && !(this.state.accounts || []).length) {
            text = t('pos-customers-empty', 'No customers in this branch yet. Walk-in checkout still works.');
        }
        el.textContent = text;
        el.hidden = !text;
        if (retry) retry.hidden = !showRetry;
    };

    function deniedError(result) {
        var status = result && result.error && Number(result.error.status);
        return status === 401 || status === 403;
    }

    app.loadCustomers = async function () {
        if (this.state.customerLoading) return;
        this.state.customerLoading = true;
        this.state.customerState = 'loading';
        this.renderCustomerStatus();
        try {
            var results = await Promise.all([
                this.api('/api/xrm/contacts?limit=500').then(function (data) { return { ok: true, data: data }; },
                    function (error) { return { ok: false, error: error }; }),
                this.api('/api/xrm/accounts?limit=500').then(function (data) { return { ok: true, data: data }; },
                    function (error) { return { ok: false, error: error }; })
            ]);
            var contacts = results[0];
            var accounts = results[1];
            if (contacts.ok) this.state.contacts = rowsFrom(contacts.data);
            if (accounts.ok) this.state.accounts = rowsFrom(accounts.data);
            if (contacts.ok && accounts.ok) {
                this.state.customerState = 'ready';
            } else if (!contacts.ok && !accounts.ok) {
                this.state.customerState = deniedError(contacts) && deniedError(accounts) ? 'denied' : 'error';
            } else {
                this.state.customerState = 'partial';
            }
        } catch (error) {
            this.state.customerState = 'error';
        } finally {
            this.state.customerLoading = false;
            this.syncCustomerSelects();
            this.renderCustomerStatus();
        }
    };

    function canEditIdentity(target) {
        if (target.state.submitting) {
            target.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            target.syncCustomerSelects();
            return false;
        }
        if (target.state.pendingOrder) {
            target.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            target.syncCustomerSelects();
            return false;
        }
        return true;
    }

    app.setCustomer = function (id) {
        if (!canEditIdentity(this)) return;
        var next = id ? String(id) : '';
        if (next === this.state.contactId) return;
        this.state.contactId = next;
        this.state.checkoutReference = null;
        if (typeof this.persistCart === 'function') this.persistCart();
        var contact = (this.state.contacts || []).filter(function (row) {
            return String(row && row.id) === next;
        })[0];
        if (contact) {
            this.announce(this.t('pos-customer-selected-ack', 'Customer selected: {name}.', {
                name: labelForContact(contact)
            }), 'status');
        } else {
            this.announce(this.t('pos-customer-walk-in-ack', 'Walk-in: no customer will be linked.'), 'status');
        }
    };

    app.setAccount = function (id) {
        if (!canEditIdentity(this)) return;
        var next = id ? String(id) : '';
        if (next === this.state.accountId) return;
        this.state.accountId = next;
        this.state.checkoutReference = null;
        if (typeof this.persistCart === 'function') this.persistCart();
        var account = (this.state.accounts || []).filter(function (row) {
            return String(row && row.id) === next;
        })[0];
        if (account) {
            this.announce(this.t('pos-account-selected-ack', 'Account selected: {name}.', {
                name: labelForAccount(account)
            }), 'status');
        }
    };

    var baseBuildOrder = app.buildOrder;
    app.buildOrder = function () {
        var order = baseBuildOrder.call(this);
        order.contact_id = this.state.contactId || null;
        order.account_id = this.state.accountId || null;
        order.currency = this.state.currency || 'USD';
        return order;
    };

    var baseConflict = app.conflictMessage;
    app.conflictMessage = function (error) {
        var payload = error && error.payload ? error.payload : {};
        var code = (error && error.code) || payload.code || '';
        if (code === 'pos-customer-invalid') {
            return this.t('pos-customer-stale', 'The selected customer is unavailable in this branch. Choose again.');
        }
        if (code === 'pos-handoff-failed') {
            return this.t('pos-handoff-retry-failed', 'The pending link could not be completed. Check the status again.');
        }
        return baseConflict.call(this, error);
    };

    function stepLabel(target, step) {
        return typeof target.handoffStepLabel === 'function'
            ? target.handoffStepLabel(step)
            : t('pos-handoff-step-unknown', 'Downstream record');
    }

    app.renderSaleReceipt = function (orderId, order) {
        var receipt = document.getElementById('pos-receipt');
        if (!receipt) return;
        receipt.hidden = false;
        var html = '<strong>' + this.esc(this.t('pos-receipt', 'Receipt')) + '</strong> ' +
            this.esc(this.t('pos-receipt-once', 'One receipt was stored for this sale.')) +
            (orderId ? ' <code>' + this.esc(String(orderId).slice(0, 12)) + '</code>' : '');
        if (order) {
            var status = String(order.handoff_status || 'walk_in');
            var linked = Boolean(order.contact_id || order.account_id);
            if (!linked) {
                html += '<div>' + this.esc(this.t('pos-handoff-walk-in',
                    'Walk-in sale: no customer, XRM order or invoice was linked.')) + '</div>';
            } else if (status === 'completed') {
                html += '<div>' + this.esc(this.t('pos-handoff-completed',
                    'Linked to XRM order {order} and invoice {invoice}.', {
                        order: order.xrm_order_id || '',
                        invoice: order.invoice_id || ''
                    })) + '</div>';
            } else if (status === 'pending' || status === 'failed') {
                var key = status === 'failed' ? 'pos-handoff-failed-receipt' : 'pos-handoff-pending';
                var fallback = status === 'failed'
                    ? 'Sale recorded. Link failed at {step}.'
                    : 'Sale recorded. Still pending: {step}.';
                var step = this.handoffStepLabel(order.handoff_pending_step);
                html += '<div>' + this.esc(this.t(key, fallback, { step: step })) +
                    ' <button type="button" class="pos-clear-btn" onclick="PosApp.retryHandoff(\'' +
                    this.escAttr(orderId || order.id || '') + '\')">' +
                    this.esc(this.t('pos-handoff-retry', 'Retry linking')) + '</button></div>';
            } else {
                html += '<div>' + this.esc(this.handoffStatusLabel(order)) + '</div>';
            }
            if (order.payment_method) {
                html += '<div>' + this.esc(this.t('pos-receipt-payment', 'Payment method: {method}', {
                    method: this.paymentLabel(order.payment_method)
                })) + '</div>';
            }
            var settlement = String(order.settlement_status || 'method_recorded');
            var settlementText = settlement === 'method_recorded'
                ? this.t('pos-receipt-settlement-method', 'Method recorded; settlement not confirmed')
                : settlement;
            html += '<div>' + this.esc(this.t('pos-receipt-status', 'Receipt status: {status}', {
                status: settlementText
            })) + '</div>';
            html += '<div>' + this.esc(this.t('pos-lifecycle-limits',
                'Returns, reversals and shift close are recorded locally only; Billing, bank and fiscal posting require review.')) + '</div>';
            html += '<div id="pos-lifecycle-trace" class="pos-lifecycle-trace" data-order-id="' +
                this.escAttr(orderId || order.id || '') + '"></div>';
        }
        receipt.innerHTML = html;
        receipt.setAttribute('data-order-id', String(orderId || ''));
    };

    var baseMarkSold = app.markSold;
    app.markSold = function (orderId, order) {
        baseMarkSold.call(this, orderId, order);
        if (order) this.renderSaleReceipt(orderId, order);
        this.state.contactId = '';
        this.state.accountId = '';
        this.syncCustomerSelects();
        if (order && (order.handoff_status === 'pending' || order.handoff_status === 'failed')) {
            var key = order.handoff_status === 'failed' ? 'pos-handoff-failed-receipt' : 'pos-handoff-pending';
            var fallback = order.handoff_status === 'failed'
                ? 'Sale recorded. Link failed at {step}.'
                : 'Sale recorded. Still pending: {step}.';
            this.announce(this.t(key, fallback, {
                step: stepLabel(this, order.handoff_pending_step)
            }), 'alert');
        }
    };

    app.retryHandoff = async function (orderId) {
        if (!orderId || this.state.handoffBusy) return null;
        this.state.handoffBusy = orderId;
        this.announce(this.t('pos-handoff-retrying', 'Retrying the pending link…'), 'status');
        try {
            var updated = await this.api('/api/pos/orders/' + encodeURIComponent(orderId) + '/handoff', { method: 'POST' });
            this.renderSaleReceipt(orderId, updated);
            if (updated && updated.handoff_status === 'completed') {
                this.announce(this.t('pos-handoff-completed',
                    'Linked to XRM order {order} and invoice {invoice}.', {
                        order: updated.xrm_order_id || '',
                        invoice: updated.invoice_id || ''
                    }), 'status');
            } else if (updated && (updated.handoff_status === 'pending' || updated.handoff_status === 'failed')) {
                var key = updated.handoff_status === 'failed' ? 'pos-handoff-failed-receipt' : 'pos-handoff-pending';
                var fallback = updated.handoff_status === 'failed'
                    ? 'Sale recorded. Link failed at {step}.'
                    : 'Sale recorded. Still pending: {step}.';
                this.announce(this.t(key, fallback, {
                    step: stepLabel(this, updated.handoff_pending_step)
                }), 'alert');
            }
            return updated;
        } catch (error) {
            this.announce(this.t('pos-handoff-retry-failed',
                'The pending link could not be completed. Check the status again.'), 'alert');
            return null;
        } finally {
            this.state.handoffBusy = false;
        }
    };

    var basePersist = app.persistCart;
    app.persistCart = function () {
        basePersist.call(this);
        try {
            if (!this.state.cart.length && !this.state.pendingOrder) return;
            var raw = sessionStorage.getItem(KEY);
            if (!raw) return;
            var data = JSON.parse(raw);
            data.contactId = this.state.contactId || '';
            data.accountId = this.state.accountId || '';
            sessionStorage.setItem(KEY, JSON.stringify(data));
        } catch (error) { /* storage unavailable */ }
    };

    function restoreIdentity(target) {
        try {
            var data = JSON.parse(sessionStorage.getItem(KEY) || 'null');
            if (!data || typeof data !== 'object') return;
            if (typeof data.contactId === 'string' && data.contactId) target.state.contactId = data.contactId;
            if (typeof data.accountId === 'string' && data.accountId) target.state.accountId = data.accountId;
        } catch (error) { /* storage unavailable */ }
    }

    var baseRestore = app.restoreCart;
    app.restoreCart = function () {
        baseRestore.call(this);
        restoreIdentity(this);
        this.syncCustomerSelects();
    };

    restoreIdentity(app);
    app.syncCustomerSelects();
    app.renderCustomerStatus();
    app.loadCustomers();
})();
