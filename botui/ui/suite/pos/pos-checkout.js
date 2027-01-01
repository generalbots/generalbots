/* #4439 — stock/unavailable semantics and recoverable checkout conflicts. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;

    app.stockUnavailable = function (product) {
        if (!product || product.active === false || product.availability === 'unavailable') return true;
        const stock = product.stock;
        if (typeof stock === 'string' && /^-?\d+$/.test(stock.trim())) return !Number.isSafeInteger(Number(stock));
        return !Number.isSafeInteger(stock);
    };

    app.isUnlimited = function (product) {
        return !this.stockUnavailable(product) && Number(product.stock) < 0;
    };

    app.hasStock = function (product) {
        if (this.stockUnavailable(product) || product.sample === true) return false;
        if (this.isUnlimited(product)) return true;
        return Number(product.stock) > 0;
    };

    app.renderProducts = function () {
        const products = this.visibleProducts();
        const grid = document.getElementById('pos-grid');
        if (!grid) return;
        grid.setAttribute('role', 'status');
        grid.setAttribute('aria-live', 'polite');
        if (!products.length) {
            const empty = this.state.catalogState === 'error'
                ? this.t('pos-empty-error', 'The catalog could not be loaded.')
                : this.state.products.length
                    ? this.t('pos-empty-filter', 'No products match this search or category.')
                    : this.t('pos-empty-setup', 'No products are configured for this branch. Add products before selling.');
            grid.innerHTML = '<div class="loading-row">' + this.esc(empty) + '</div>';
            return;
        }
        const goalLabel = this.t('goals-link-add', 'Link to objective');
        const sellable = products.some(p => this.hasStock(p));
        const notice = sellable ? '' : '<p class="pos-catalog-notice" role="status">' +
            this.esc(this.t('pos-catalog-no-sellable',
                'No sellable products are available in this branch. Sample data and out-of-stock items cannot be sold.')) + '</p>';
        grid.innerHTML = notice + products.map(p => {
            const stock = p.stock;
            const sample = p.sample === true;
            const available = !sample && this.hasStock(p);
            const unavailable = this.stockUnavailable(p);
            const unlimited = this.isUnlimited(p);
            const stockClass = sample || unavailable || (!unlimited && stock <= 0) ? 'out' : unlimited ? 'in' : stock <= 5 ? 'low' : 'in';
            const stockText = sample
                ? this.t('pos-product-sample', 'Sample data')
                : unavailable
                    ? this.t('pos-unavailable', 'Unavailable')
                    : unlimited
                        ? this.t('pos-unlimited', 'Unlimited')
                        : stock <= 0 ? this.t('pos-out-of-stock', 'Out of stock') : stock <= 5 ? this.t('pos-left', '{count} left', { count: stock }) : this.t('pos-in-stock', '{count} in stock', { count: stock });
            return `
                <div class="pos-product" data-product-id="${this.escAttr(p.id)}"${sample ? ' data-product-sample="true"' : ''}>
                    <button class="pos-product-card${available ? '' : ' out-of-stock'}" type="button"
                        ${available ? '' : 'disabled'} onclick="PosApp.addToCart(this.parentElement.dataset.productId)">
                        <span class="pos-product-img">
                            <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>
                        </span>
                        <span class="pos-product-name">${this.esc(p.name)}</span>
                        <span class="pos-product-price">${this.esc(this.fmt(p.price))}</span>
                        <span class="pos-product-stock ${stockClass}">${this.esc(stockText)}</span>
                    </button>
                    <button class="pos-goal-btn" type="button" title="${this.escAttr(goalLabel)}"
                        aria-label="${this.escAttr(goalLabel + ' — ' + p.name)}" onclick="PosApp.linkGoal(this.parentElement.dataset.productId, this)">&#9678;</button>
                </div>
            `;
        }).join('');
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

    function startRegister() {
        if (window.PosApp === app && !app.initialized) app.init();
    }
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', startRegister, { once: true });
    } else {
        startRegister();
    }
})();
