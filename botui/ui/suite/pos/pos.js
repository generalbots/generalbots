(function() {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("pos");
const PosApp = {
    state: { products: [], cart: [], paymentMethod: 'cash', categories: [], activeCategory: 'all', submitting: false, taxRate: 0, catalogState: 'loading', sampleMode: false, sampleBackup: null, pendingOrder: null, receiptFor: null, checkoutReference: null },

    init() {
        // The fragment root is the only element that can carry the rate the
        // server rendered; `#pos-app` never existed, so a configured rate was
        // silently replaced by the local default.
        const root = document.querySelector('[data-gb-app="pos"]') || document.body;
        this.state.currency = window.GBMoney
            ? window.GBMoney.normalizeCurrency(root.getAttribute('data-currency'))
            : null;
        const rawRate = root && typeof root.getAttribute === 'function' ? root.getAttribute('data-tax-rate') : null;
        const attrRate = rawRate === null || String(rawRate).trim() === '' ? NaN : Number(rawRate);
        let storedRate = 0;
        try {
            const stored = Number(localStorage.getItem('gb-pos-tax-rate'));
            if (Number.isFinite(stored) && stored >= 0) storedRate = stored;
        } catch (e) { storedRate = 0; }
        this.state.taxRate = Number.isFinite(attrRate) && attrRate >= 0 ? Math.min(attrRate, 100) : storedRate;
        document.getElementById('posSearch').addEventListener('input', e => this.filterProducts(e.target.value));
        const taxInput = document.getElementById('posTaxRate');
        if (taxInput) {
            taxInput.value = String(this.state.taxRate);
            taxInput.addEventListener('input', () => {
                const rate = Number(taxInput.value);
                this.state.taxRate = Number.isFinite(rate) && rate >= 0 ? Math.min(rate, 100) : 0;
                try { localStorage.setItem('gb-pos-tax-rate', String(this.state.taxRate)); } catch (e) { /* storage unavailable */ }
                this.updateTaxLabel();
                this.renderCart();
            });
        }
        this.updateTaxLabel();
        if (typeof this.bindSearch === 'function') this.bindSearch();
        if (typeof this.bindChat === 'function') this.bindChat();
        if (typeof this.restoreCart === 'function') this.restoreCart();
        this.loadProducts();
        // Modules loaded after this file (pos-recovery.js) augment `init`'s
        // hooks; the flag lets them run their pending bind/restore once.
        this.initialized = true;
    },

    t(key, fallback, params) {
        var text = fallback;
        try { text = window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (e) { text = fallback; }
        if (text == null || text === '') text = fallback;
        text = String(text);
        if (params && typeof params === 'object') {
            Object.keys(params).forEach(function(name) {
                var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
                var value = params[name] == null ? '' : String(params[name]);
                text = text.replace(new RegExp('\\{\\s*\\$?\\s*' + escaped + '\\s*\\}', 'g'), function() { return value; });
            });
        }
        return text;
    },

    taxCents(subtotalCents) {
        return Math.round(subtotalCents * this.state.taxRate / 100);
    },

    updateTaxLabel() {
        // The tax row owns the label; the first `.pos-cart-total-row span` is
        // the Subtotal label, so target the translated tax span explicitly.
        const label = document.querySelector('[data-i18n="pos-tax"]') ||
            document.querySelector('.pos-tax-label');
        if (!label) return;
        if (this.state.taxRate > 0) {
            label.removeAttribute('data-i18n');
            label.textContent = this.t('pos-tax-with-rate', 'Tax ({rate}%)', { rate: this.state.taxRate });
        } else {
            label.setAttribute('data-i18n', 'pos-tax');
            label.textContent = this.t('pos-tax', 'Tax');
        }
    },

    authToken() {
        // The POS API needs the tenant JWT. The suite session token
        // (`gb_…`) is accepted by suite endpoints but rejected here with
        // "missing tenant claims", so read the shared management-token
        // resolver before the shell's access-token helper.
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getToken === 'function') {
                const live = window.GBSecurity.getToken();
                if (live) return live;
            }
            if (window.GBSession && typeof window.GBSession.token === 'function') {
                const live = window.GBSession.token();
                if (live) return live;
            }
        } catch (e) { /* shared session unavailable */ }
        return null;
    },

    async api(path, opts) {
        const options = Object.assign({}, opts || {});
        const headers = Object.assign({ 'Content-Type': 'application/json' }, options.headers || {});
        const token = this.authToken();
        if (token) headers.Authorization = 'Bearer ' + token;
        const method = String(options.method || 'GET').toUpperCase();
        if (method !== 'GET' && method !== 'HEAD') {
            let csrf = '';
            try {
                if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === 'function') {
                    csrf = window.GBSecurity.getCsrfToken() || '';
                }
            } catch (e) { /* shared security unavailable */ }
            if (!csrf) {
                const match = String(document.cookie || '').match(/(?:^|;\s*)csrf_token=([^;]+)/);
                if (match) csrf = decodeURIComponent(match[1]);
            }
            if (csrf && !headers['X-CSRF-Token'] && !headers['x-csrf-token']) {
                headers['X-CSRF-Token'] = csrf;
            }
        }
        options.headers = headers;
        const res = await fetch(path, options);
        if (!res.ok) throw await this.httpError(res);
        return res.json();
    },

    toCents(v) {
        const n = Number(v);
        if (!Number.isFinite(n)) return 0;
        return Math.round(n * 100);
    },

    lineCents(price, qty) {
        // A line is only ever a positive whole number of units; never round a
        // fraction into a charge that differs from the committed quantity.
        const q = Number(qty);
        const safeQty = Number.isSafeInteger(q) && q > 0 ? q : 0;
        return this.toCents(price) * safeQty;
    },

    cartSubtotalCents() {
        return this.state.cart.reduce((sum, item) => sum + this.lineCents(item.price, item.qty), 0);
    },

    async loadProducts() {
        this.state.catalogState = 'loading';
        try {
            const data = await this.api('/api/pos/products');
            this.state.products = Array.isArray(data) ? data : (data.items || []);
            this.state.catalogState = 'ready';
            this.buildCategories();
            this.renderProducts();
        } catch (e) {
            this.state.catalogState = 'error';
            const grid = document.getElementById('pos-grid');
            if (grid) {
                grid.setAttribute('role', 'alert');
                grid.setAttribute('aria-live', 'assertive');
                grid.innerHTML = '<div class="loading-row">' + this.esc(this.t('pos-empty-error', 'The catalog could not be loaded.')) +
                    ' <button class="pos-clear-btn" type="button" onclick="PosApp.loadProducts()">' +
                    this.esc(this.t('pos-retry', 'Retry catalog')) + '</button></div>';
            }
        }
    },

    visibleProducts() {
        const query = String((document.getElementById('posSearch') || {}).value || '').toLowerCase();
        let products = this.state.products;
        if (this.state.activeCategory !== 'all') {
            products = products.filter((p) => p.category === this.state.activeCategory);
        }
        if (query) {
            products = products.filter((p) =>
                (p.name || '').toLowerCase().includes(query) ||
                (p.sku || '').toLowerCase().includes(query)
            );
        }
        return products;
    },

    buildCategories() {
        const cats = new Set(this.state.products.map(p => p.category).filter(Boolean));
        this.state.categories = ['all', ...cats];
        document.getElementById('pos-categories').innerHTML = this.state.categories.map(c =>
            `<button class="pos-cat-btn ${c === 'all' ? 'active' : ''}" type="button" onclick="PosApp.filterCategory('${c}',this)">${c === 'all' ? this.esc(this.t('label-all', 'All')) : this.esc(c)}</button>`
        ).join('');
    },

    filterCategory(cat, el) {
        this.state.activeCategory = cat;
        document.querySelectorAll('.pos-cat-btn').forEach(b => b.classList.remove('active'));
        el.classList.add('active');
        this.renderProducts();
    },

    renderProducts() {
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
        grid.innerHTML = products.map(p => {
            const stock = p.stock || 0;
            const unavailable = p.active === false || p.availability === 'unavailable';
            const unlimited = this.isUnlimited(p);
            const stockClass = unavailable || (!unlimited && stock <= 0) ? 'out' : unlimited ? 'in' : stock <= 5 ? 'low' : 'in';
            const stockText = unavailable
                ? this.t('pos-unavailable', 'Unavailable')
                : unlimited
                    ? this.t('pos-unlimited', 'Unlimited')
                    : stock <= 0 ? this.t('pos-out-of-stock', 'Out of stock') : stock <= 5 ? this.t('pos-left', '{count} left', { count: stock }) : this.t('pos-in-stock', '{count} in stock', { count: stock });
            return `
                <div class="pos-product-card ${unavailable || (!unlimited && stock <= 0) ? 'out-of-stock' : ''}" role="button" tabindex="0" data-product-id="${this.esc(p.id)}" onclick="PosApp.addToCart('${this.escAttr(p.id)}')" onkeydown="if(event.key==='Enter'||event.key===' '){event.preventDefault();PosApp.addToCart('${this.escAttr(p.id)}')}">
                    <div class="pos-product-img">
                        <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>
                    </div>
                    <span class="pos-product-name">${this.esc(p.name)}</span>
                    <span class="pos-product-price">${this.fmt(p.price)}</span>
                    <span class="pos-product-stock ${stockClass}">${this.esc(stockText)}</span>
                    <button class="pos-goal-btn" type="button" title="${this.esc(goalLabel)}" aria-label="${this.esc(goalLabel)}" onclick="event.stopPropagation();PosApp.linkGoal('${this.escAttr(p.id)}')">&#9678;</button>
                </div>
            `;
        }).join('');
    },
    linkGoal(id) {
        const panel = document.getElementById('pos-goal-panel');
        if (!panel || !id) return;
        if (!window.GBGoalPicker || typeof window.GBGoalPicker.mount !== 'function') return;
        panel.hidden = false;
        window.GBGoalPicker.mount(panel, 'product:' + id);
        if (typeof panel.scrollIntoView === 'function') panel.scrollIntoView({ block: 'nearest' });
    },

    filterProducts() {
        this.renderProducts();
    },
    addToCart(id) {
        const product = this.state.products.find(p => p.id === id);
        if (!this.hasStock(product)) return;
        const existing = this.state.cart.find(i => i.id === id);
        if (existing) {
            const unlimited = this.isUnlimited(product);
            if (unlimited || existing.qty < (Number(product.stock) || 0)) existing.qty++;
        } else {
            this.state.cart.push({ id: product.id, name: product.name, price: product.price || 0, qty: 1 });
        }
        this.renderCart();
        this.flashRow(id);
        const search = document.getElementById('posSearch');
        if (search && typeof search.select === 'function') search.select();
    },

    flashRow(id) {
        const row = Array.prototype.slice.call(document.querySelectorAll('.pos-cart-item'))
            .filter((node) => node.getAttribute('data-cart-id') === String(id))[0];
        if (!row) return;
        row.classList.add('pos-cart-item--flash');
        window.setTimeout(() => row.classList.remove('pos-cart-item--flash'), 900);
    },

    removeFromCart(id) {
        this.state.cart = this.state.cart.filter(i => i.id !== id);
        this.renderCart();
    },
    renderCart() {
        const items = this.state.cart;
        // Re-rendering shows committed quantities, so any inline edit that is
        // still unresolved disappears with the row it belonged to.
        if (typeof this.clearPendingQtyEdit === 'function') this.clearPendingQtyEdit();
        const count = items.reduce((s, i) => s + i.qty, 0);
        document.getElementById('cart-count').textContent =
            this.t('pos-count', '{count} items', { count: count });
        const container = document.getElementById('cart-items');
        if (!items.length) {
            container.innerHTML = `<div class="pos-cart-empty"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><circle cx="9" cy="21" r="1"/><circle cx="20" cy="21" r="1"/><path d="M1 1h4l2.68 13.39a2 2 0 0 0 2 1.61h9.72a2 2 0 0 0 2-1.61L23 6H6"/></svg><p>${this.esc(this.t('pos-cart-empty', 'Cart is empty'))}</p></div>`;
        } else {
            container.innerHTML = items.map(i => {
                const bounds = typeof this.qtyBounds === 'function' ? this.qtyBounds(i.id) : { min: 1, max: i.qty };
                const range = typeof this.qtyRangeText === 'function'
                    ? this.qtyRangeText(bounds)
                    : 'Qty ' + bounds.min + '–' + bounds.max;
                return `
                <div class="pos-cart-item" data-cart-id="${this.escAttr(i.id)}">
                    <div class="pos-cart-item-info">
                        <div class="pos-cart-item-name">${this.esc(i.name)}</div>
                        <div class="pos-cart-item-price">${this.fmt(i.price)} ${this.esc(this.t('pos-line-unit', 'each'))}</div>
                    </div>
                    <div class="pos-cart-qty">
                        <div class="pos-cart-qty-controls">
                            <button type="button" aria-label="${this.esc(this.t('pos-decrease', 'Decrease quantity'))}" onclick="PosApp.updateQty('${this.escAttr(i.id)}',-1)">-</button>
                            <input class="pos-qty-input" id="pos-qty-${this.escAttr(i.id)}" type="number" min="1" max="${bounds.max}" step="1" inputmode="numeric" value="${i.qty}" aria-label="${this.escAttr(this.t('pos-qty-input', 'Quantity for {name}', { name: i.name }))}" aria-describedby="pos-qty-hint-${this.escAttr(i.id)} pos-qty-error-${this.escAttr(i.id)}" oninput="PosApp.previewQty('${this.escAttr(i.id)}',this.value)" onchange="PosApp.setQty('${this.escAttr(i.id)}',this.value)" onkeydown="if(event.key==='Enter'){event.preventDefault();this.blur()}else if(event.key==='Escape'){event.preventDefault();PosApp.resetQty('${this.escAttr(i.id)}')}">
                            <button type="button" aria-label="${this.esc(this.t('pos-increase', 'Increase quantity'))}" onclick="PosApp.updateQty('${this.escAttr(i.id)}',1)">+</button>
                        </div>
                        <span class="pos-qty-range" id="pos-qty-hint-${this.escAttr(i.id)}">${this.esc(range)}</span>
                        <p class="pos-qty-error" id="pos-qty-error-${this.escAttr(i.id)}" hidden></p>
                    </div>
                    <div class="pos-cart-item-amount">
                        <span class="pos-cart-item-total">${this.fmt(this.lineCents(i.price, i.qty) / 100)}</span>
                        <button type="button" class="pos-cart-item-remove" aria-label="${this.esc(this.t('pos-remove-item', 'Remove item'))}" onclick="PosApp.removeFromCart('${this.escAttr(i.id)}')">&times;</button>
                    </div>
                </div>
            `;
            }).join('');
        }
        const subtotalCents = this.cartSubtotalCents();
        const taxCents = this.taxCents(subtotalCents);
        const totalCents = subtotalCents + taxCents;
        document.getElementById('cart-subtotal').textContent = this.fmt(subtotalCents / 100);
        document.getElementById('cart-tax').textContent = this.fmt(taxCents / 100);
        document.getElementById('cart-total').textContent = this.fmt(totalCents / 100);
        document.getElementById('pos-confirm').disabled = !items.length;
        if (typeof this.persistCart === 'function') this.persistCart();
    },

    setPayment(method, el) {
        this.state.paymentMethod = method;
        document.querySelectorAll('.pos-pay-btn').forEach(b => b.classList.remove('active'));
        el.classList.add('active');
    },

    buildOrder() {
        const subtotalCents = this.cartSubtotalCents();
        const taxCents = this.taxCents(subtotalCents);
        return {
            items: this.state.cart.map(i => ({
                product_id: i.id,
                quantity: i.qty,
                unit_price: (this.toCents(i.price) / 100).toFixed(2)
            })),
            payment_method: this.state.paymentMethod,
            subtotal: subtotalCents / 100,
            tax: taxCents / 100,
            total: (subtotalCents + taxCents) / 100
        };
    },

    async confirmOrder() {
        if (!this.state.cart.length || this.state.submitting) return;
        if (this.state.sampleMode) {
            this.announce(this.t('pos-sample-banner', 'Sample mode is on: these products are synthetic and no sale is recorded.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            await this.checkSaleStatus();
            if (this.state.pendingOrder) return;
        }
        const pendingQtyId = typeof this.pendingQtyId === 'function' ? this.pendingQtyId() : null;
        if (pendingQtyId) {
            const pending = this.state.cart.find(i => i.id === pendingQtyId);
            const nodes = typeof this.qtyNodes === 'function' ? this.qtyNodes(pendingQtyId) : {};
            if (nodes.input && typeof nodes.input.focus === 'function') nodes.input.focus();
            this.announce(this.t('pos-qty-confirm-blocked', 'Fix the highlighted quantity for {name} before confirming.', { name: pending ? pending.name : '' }), 'alert');
            return;
        }
        this.state.submitting = true;
        const confirmBtn = document.getElementById('pos-confirm');
        if (confirmBtn) { confirmBtn.disabled = true; confirmBtn.textContent = this.t('pos-checking-sale', 'Checking whether the sale was recorded…'); }
        const order = this.buildOrder();
        // Persist the immutable pending attempt and exact reference before the request leaves.
        this.state.pendingOrder = { order, at: Date.now() }; if (typeof this.persistCart === 'function') this.persistCart();
        try {
            const saved = await this.api('/api/pos/orders', { method: 'POST', body: JSON.stringify(order) });
            if (this.isDraftOrder(saved)) {
                this.announce(this.t('pos-draft-pending', 'The sale is still pending and has not been finalized.'), 'alert');
                return;
            }
            this.markSold(saved && saved.id ? saved.id : '', saved);
        } catch (e) {
            await this.handleCheckoutError(e, order);
        } finally {
            this.state.submitting = false;
            if (confirmBtn) {
                confirmBtn.textContent = this.state.pendingOrder
                    ? this.t('pos-retry-confirm', 'Check status and retry')
                    : this.t('pos-confirm-order', 'Confirm order');
                confirmBtn.disabled = !this.state.cart.length;
            }
        }
    },

    async checkSaleStatus() {
        const pending = this.state.pendingOrder;
        if (!pending || !pending.order) return;
        if (this.state.sampleMode || (this.state.cart || []).some((line) => line.sample === true || /^sample-/.test(String(line.id || '')))) return;
        const reference = pending.order.client_reference || this.state.checkoutReference || '';
        const sequence = (this.state.statusSequence || 0) + 1;
        this.state.statusSequence = sequence;
        const cartSnapshot = JSON.stringify(this.state.cart || []);
        const url = '/api/pos/orders' + (reference ? '?client_reference=' + encodeURIComponent(reference) : '');
        this.announce(this.t('pos-checking-sale', 'Checking whether the sale was recorded…'), 'status');
        try {
            const data = await this.api(url);
            if (this.state.statusSequence !== sequence || this.state.pendingOrder !== pending) return;
            if (this.state.sampleMode || JSON.stringify(this.state.cart || []) !== cartSnapshot) return;
            const orders = Array.isArray(data) ? data : (data.items || []);
            const match = reference ? orders.find((o) => String(o.client_reference || '') === String(reference)) : null;
            if (match) {
                if (this.isDraftOrder(match)) {
                    this.announce(this.t('pos-draft-pending', 'The sale is still pending and has not been finalized.'), 'alert');
                    return;
                }
                this.markSold(match.id, match);
                return;
            }
            this.state.pendingOrder = null;
            this.announce(this.t('pos-sale-not-found', 'No sale was found for this cart. You can retry the confirmation.'), 'status');
        } catch (e) {
            if (this.state.statusSequence !== sequence) return;
            this.announce(this.t('pos-check-failed', 'The sale status could not be checked. The cart is preserved.'), 'alert');
        }
    },

    markSold(orderId, order) {
        const key = String(orderId || 'pending');
        if (this.state.receiptFor === key) return;
        this.state.receiptFor = key;
        this.state.pendingOrder = null;
        this.state.cart = [];
        this.renderCart();
        this.loadProducts();
        const receipt = document.getElementById('pos-receipt');
        if (receipt) {
            receipt.hidden = false;
            receipt.innerHTML = '<strong>' + this.esc(this.t('pos-receipt', 'Receipt')) + '</strong> ' +
                this.esc(this.t('pos-receipt-once', 'One receipt was stored for this sale.')) +
                (orderId ? ' <code>' + this.esc(String(orderId).slice(0, 12)) + '</code>' : '');
        }
        this.announce(this.t('pos-sale-confirmed', 'Sale recorded.'), 'status');
        if (window.GBToasts && typeof window.GBToasts.show === 'function') {
            window.GBToasts.show('POS', this.t('pos-sale-confirmed', 'Sale recorded.'), 'success');
        }
    },

    clearCart() {
        if (this.state.pendingOrder) {
            this.announce(this.t('pos-clear-blocked',
                'Check the pending sale status before clearing this cart.'), 'alert');
            return;
        }
        this.state.cart = [];
        this.renderCart();
    },
    announce(text, kind) {
        const el = document.getElementById('pos-live-status');
        if (!el) return;
        const alert = kind === 'alert';
        el.setAttribute('role', alert ? 'alert' : 'status');
        el.setAttribute('aria-live', alert ? 'assertive' : 'polite');
        el.textContent = '';
        setTimeout(() => { el.textContent = text || ''; }, 20);
    },
    fmt(v) {
        const amount = v == null ? 0 : Number(v);
        if (window.GBMoney && typeof window.GBMoney.format === 'function') {
            return window.GBMoney.format({ amount: amount, currency: this.state.currency || 'USD' });
        }
        return new Intl.NumberFormat(undefined, { style: 'currency', currency: this.state.currency || 'USD' }).format(amount || 0);
    },
    esc(s) { const d = document.createElement('div'); d.textContent = s == null ? '' : s; return d.innerHTML; },
    escAttr(s) { return this.esc(s).replace(/"/g, '&quot;'); }
};

// The product grid and the cart are rendered as HTML strings with inline
// `onclick="PosApp.…"` handlers, so the object has to be reachable from the
// global scope; a `const` inside this IIFE left every card inert.
window.PosApp = PosApp;
(function(){ var __cb = () => PosApp.init(); if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
})();
