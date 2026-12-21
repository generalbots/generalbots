/* #4439 — stock/unavailable semantics and recoverable checkout conflicts. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;

    app.isUnlimited = function (product) {
        return Number(product && product.stock) < 0;
    };

    app.hasStock = function (product) {
        if (!product || product.active === false || product.availability === 'unavailable') return false;
        if (this.isUnlimited(product)) return true;
        return Number(product.stock) > 0;
    };

    app.isDraftOrder = function (order) {
        return !!order && (order.status === 'created' || order.status === 'draft') && order.stock_committed !== true;
    };

    app.httpError = async function (res) {
        let payload = null;
        try { payload = await res.json(); } catch (parseError) { payload = null; }
        const text = payload && (payload.message || payload.error)
            ? String(payload.message || payload.error)
            : 'API error: ' + res.status;
        const error = new Error(text);
        error.status = res.status;
        error.code = payload && payload.code ? String(payload.code) : '';
        error.payload = payload || {};
        return error;
    };

    app.handleCheckoutError = async function (error, order) {
        const status = error && Number(error.status);
        if (status >= 400 && status < 500) {
            // A recoverable conflict committed nothing: keep the cart and let
            // the cashier review the reason and refreshed catalog.
            this.state.pendingOrder = null;
            if (error.code === 'pos-reference-conflict') this.state.checkoutReference = null;
            this.announce(this.conflictMessage(error), 'alert');
            this.renderCart();
            if (typeof this.loadProducts === 'function') this.loadProducts();
            return;
        }
        // A lost response is not proof of failure. Keep the cart and ask the
        // server whether the sale exists before allowing another charge.
        this.state.pendingOrder = { order, at: Date.now() };
        if (typeof this.persistCart === 'function') this.persistCart();
        this.announce(this.t('pos-unconfirmed', 'The last confirmation has no response. The cart was preserved.'), 'alert');
        await this.checkSaleStatus();
    };

    app.conflictMessage = function (error) {
        var payload = error && error.payload ? error.payload : {};
        var code = (error && error.code) || payload.code || '';
        var params = {
            name: payload.item_name || payload.name || '',
            price: payload.current_price != null ? this.fmt(Number(payload.current_price)) : '',
            count: payload.available != null ? payload.available : 0
        };
        if (code === 'pos-stale-price') return this.t('pos-conflict-price', 'The price of {name} changed to {price}. Review the cart before confirming again.', params);
        if (code === 'pos-insufficient-stock') return this.t('pos-conflict-stock', 'Only {count} units of {name} are available.', params);
        if (code === 'pos-out-of-stock') return this.t('pos-out-of-stock', 'Out of stock') + ' — ' + params.name;
        if (code === 'pos-item-inactive') return this.t('pos-conflict-inactive', '{name} is no longer active.', params);
        if (code === 'pos-item-unavailable' || code === 'pos-item-ambiguous') return this.t('pos-conflict-unavailable', '{name} is unavailable. Refresh the register and try again.', params);
        if (code === 'pos-sample-item') return this.t('pos-conflict-sample', 'Sample data items cannot be sold. Clear sample data in Settings before confirming a sale.');
        if (code === 'pos-invalid-quantity' || code === 'pos-invalid-price') return this.t('pos-conflict-quantity', 'Enter a whole positive quantity for each item.', params);
        if (code === 'pos-stale-tax') return this.t('pos-conflict-tax', 'The tax for this sale changed. Review the cart before confirming again.', params);
        if (code === 'pos-stale-total') return this.t('pos-conflict-total', 'The sale total changed. Review the cart before confirming again.', params);
        return (payload.message || (error && error.message)) || this.t('pos-conflict-generic', 'The sale could not be confirmed. The cart was preserved for review.');
    };
})();
