(function() {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("pos");
const PosApp = {
    state: { products: [], cart: [], paymentMethod: 'cash', categories: [], activeCategory: 'all', submitting: false, taxRate: 0 },

    init() {
        const root = document.getElementById('pos-app') || document.body;
        const attrRate = Number(root.getAttribute('data-tax-rate'));
        let storedRate = 0;
        try {
            const stored = Number(localStorage.getItem('gb-pos-tax-rate'));
            if (Number.isFinite(stored) && stored >= 0) storedRate = stored;
        } catch (e) { storedRate = 0; }
        this.state.taxRate = Number.isFinite(attrRate) && attrRate >= 0 ? attrRate : storedRate;
        document.getElementById('posSearch').addEventListener('input', e => this.filterProducts(e.target.value));
        const taxInput = document.getElementById('posTaxRate');
        if (taxInput) {
            taxInput.value = String(this.state.taxRate);
            taxInput.addEventListener('input', () => {
                const rate = Number(taxInput.value);
                this.state.taxRate = Number.isFinite(rate) && rate >= 0 ? Math.min(rate, 100) : 0;
                try { localStorage.setItem('gb-pos-tax-rate', String(this.state.taxRate)); } catch (e) { /* storage unavailable */ }
                this.renderCart();
            });
        }
        this.updateTaxLabel();
        this.loadProducts();
    },

    taxCents(subtotalCents) {
        return Math.round(subtotalCents * this.state.taxRate / 100);
    },

    updateTaxLabel() {
        const label = document.querySelector('.pos-cart-total-row span');
        if (!label) return;
        label.textContent = window.gbT ? window.gbT('pos-tax', 'Tax') : 'Tax';
    },

    authToken() {
        // The POS API needs the tenant JWT. The suite session token
        // (`gb_…`) is accepted by suite endpoints but rejected here with
        // "missing tenant claims", so read the readable management cookie
        // first and fall back to the shell's token helpers.
        try {
            const match = String(document.cookie || '').match(/(?:^|;\s*)management_token=([^;]+)/);
            if (match && match[1]) return decodeURIComponent(match[1]);
        } catch (e) { /* ignore */ }
        if (typeof window.getGBAccessToken === 'function') {
            return window.getGBAccessToken() || null;
        }
        if (window.GBAppKit && typeof window.GBAppKit.getAuthToken === 'function') {
            return window.GBAppKit.getAuthToken();
        }
        try { return localStorage.getItem('gb_token') || null; } catch (e) { return null; }
    },

    async api(path, opts) {
        const options = Object.assign({}, opts || {});
        const headers = Object.assign({ 'Content-Type': 'application/json' }, options.headers || {});
        const token = this.authToken();
        if (token) headers.Authorization = 'Bearer ' + token;
        options.headers = headers;
        const res = await fetch(path, options);
        if (!res.ok) throw new Error('API error: ' + res.status);
        return res.json();
    },

    toCents(v) {
        const n = Number(v);
        if (!Number.isFinite(n)) return 0;
        return Math.round(n * 100);
    },

    lineCents(price, qty) {
        const q = Number(qty);
        const safeQty = Number.isFinite(q) ? Math.round(q) : 0;
        return this.toCents(price) * safeQty;
    },

    cartSubtotalCents() {
        return this.state.cart.reduce((sum, item) => sum + this.lineCents(item.price, item.qty), 0);
    },

    async loadProducts() {
        try {
            const data = await this.api('/api/pos/products');
            this.state.products = Array.isArray(data) ? data : (data.items || []);
            this.buildCategories();
            this.renderProducts();
        } catch (e) {
            const grid = document.getElementById('pos-grid');
            if (grid) {
                grid.setAttribute('role', 'alert');
                grid.setAttribute('aria-live', 'assertive');
                grid.innerHTML = '<div class="loading-row">Failed to load products</div>';
            }
        }
    },

    buildCategories() {
        const cats = new Set(this.state.products.map(p => p.category).filter(Boolean));
        this.state.categories = ['all', ...cats];
        document.getElementById('pos-categories').innerHTML = this.state.categories.map(c =>
            `<button class="pos-cat-btn ${c === 'all' ? 'active' : ''}" onclick="PosApp.filterCategory('${c}',this)">${c === 'all' ? 'All' : this.esc(c)}</button>`
        ).join('');
    },

    filterCategory(cat, el) {
        this.state.activeCategory = cat;
        document.querySelectorAll('.pos-cat-btn').forEach(b => b.classList.remove('active'));
        el.classList.add('active');
        this.renderProducts();
    },

    renderProducts() {
        const query = (document.getElementById('posSearch').value || '').toLowerCase();
        let products = this.state.products;
        if (this.state.activeCategory !== 'all') {
            products = products.filter(p => p.category === this.state.activeCategory);
        }
        if (query) {
            products = products.filter(p =>
                (p.name || '').toLowerCase().includes(query) ||
                (p.sku || '').toLowerCase().includes(query)
            );
        }
        const grid = document.getElementById('pos-grid');
        if (!grid) return;
        grid.setAttribute('role', 'status');
        grid.setAttribute('aria-live', 'polite');
        if (!products.length) { grid.innerHTML = '<div class="loading-row">No products found</div>'; return; }
        const goalLabel = (window.gbT ? window.gbT('goals-link-add', 'Link to objective') : 'Link to objective');
        grid.innerHTML = products.map(p => {
            const stock = p.stock || 0;
            const stockClass = stock <= 0 ? 'out' : stock <= 5 ? 'low' : 'in';
            const stockText = stock <= 0 ? 'Out of stock' : stock <= 5 ? `${stock} left` : `${stock} in stock`;
            return `
                <div class="pos-product-card ${stock <= 0 ? 'out-of-stock' : ''}" onclick="PosApp.addToCart('${p.id}')">
                    <div class="pos-product-img">
                        <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>
                    </div>
                    <span class="pos-product-name">${this.esc(p.name)}</span>
                    <span class="pos-product-price">${this.fmt(p.price)}</span>
                    <span class="pos-product-stock ${stockClass}">${stockText}</span>
                    <button class="pos-goal-btn" type="button" title="${this.esc(goalLabel)}" aria-label="${this.esc(goalLabel)}" onclick="event.stopPropagation();PosApp.linkGoal('${p.id}')">&#9678;</button>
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

    filterProducts(q) {
        this.renderProducts();
    },

    addToCart(id) {
        const product = this.state.products.find(p => p.id === id);
        if (!product || (product.stock || 0) <= 0) return;
        const existing = this.state.cart.find(i => i.id === id);
        if (existing) {
            if (existing.qty < (product.stock || 0)) existing.qty++;
        } else {
            this.state.cart.push({ id: product.id, name: product.name, price: product.price || 0, qty: 1 });
        }
        this.renderCart();
    },

    removeFromCart(id) {
        this.state.cart = this.state.cart.filter(i => i.id !== id);
        this.renderCart();
    },

    updateQty(id, delta) {
        const item = this.state.cart.find(i => i.id === id);
        const product = this.state.products.find(p => p.id === id);
        if (!item) return;
        item.qty += delta;
        if (item.qty <= 0) { this.removeFromCart(id); return; }
        if (product && item.qty > (product.stock || 0)) item.qty = product.stock || 0;
        this.renderCart();
    },

    renderCart() {
        const items = this.state.cart;
        const count = items.reduce((s, i) => s + i.qty, 0);
        document.getElementById('cart-count').textContent = count + ' item' + (count !== 1 ? 's' : '');
        const container = document.getElementById('cart-items');
        if (!items.length) {
            container.innerHTML = `<div class="pos-cart-empty"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="9" cy="21" r="1"/><circle cx="20" cy="21" r="1"/><path d="M1 1h4l2.68 13.39a2 2 0 0 0 2 1.61h9.72a2 2 0 0 0 2-1.61L23 6H6"/></svg><p>Cart is empty</p></div>`;
        } else {
            container.innerHTML = items.map(i => `
                <div class="pos-cart-item">
                    <div class="pos-cart-item-info">
                        <div class="pos-cart-item-name">${this.esc(i.name)}</div>
                        <div class="pos-cart-item-price">${this.fmt(i.price)} each</div>
                    </div>
                    <div class="pos-cart-qty">
                        <button onclick="PosApp.updateQty('${i.id}',-1)">-</button>
                        <span>${i.qty}</span>
                        <button onclick="PosApp.updateQty('${i.id}',1)">+</button>
                    </div>
                    <span class="pos-cart-item-total">${this.fmt(this.lineCents(i.price, i.qty) / 100)}</span>
                    <button class="pos-cart-item-remove" onclick="PosApp.removeFromCart('${i.id}')">&times;</button>
                </div>
            `).join('');
        }
        const subtotalCents = this.cartSubtotalCents();
        const taxCents = this.taxCents(subtotalCents);
        const totalCents = subtotalCents + taxCents;
        document.getElementById('cart-subtotal').textContent = this.fmt(subtotalCents / 100);
        document.getElementById('cart-tax').textContent = this.fmt(taxCents / 100);
        document.getElementById('cart-total').textContent = this.fmt(totalCents / 100);
        document.getElementById('pos-confirm').disabled = !items.length;
    },

    setPayment(method, el) {
        this.state.paymentMethod = method;
        document.querySelectorAll('.pos-pay-btn').forEach(b => b.classList.remove('active'));
        el.classList.add('active');
    },

    async confirmOrder() {
        if (!this.state.cart.length || this.state.submitting) return;
        this.state.submitting = true;
        const confirmBtn = document.getElementById('pos-confirm');
        if (confirmBtn) confirmBtn.disabled = true;
        const subtotalCents = this.cartSubtotalCents();
        const taxCents = this.taxCents(subtotalCents);
        const totalCents = subtotalCents + taxCents;
        const order = {
            items: this.state.cart.map(i => ({
                product_id: i.id,
                name: i.name,
                price: this.toCents(i.price) / 100,
                qty: i.qty,
                line_total: this.lineCents(i.price, i.qty) / 100
            })),
            subtotal: subtotalCents / 100,
            tax: taxCents / 100,
            total: totalCents / 100,
            payment_method: this.state.paymentMethod
        };
        try {
            await this.api('/api/pos/orders', { method: 'POST', body: JSON.stringify(order) });
            this.state.cart = [];
            this.renderCart();
            this.loadProducts();
            this.announce('Order confirmed!', 'status');
            if (window.GBToasts && typeof window.GBToasts.show === 'function') {
                window.GBToasts.show('POS', 'Order confirmed!', 'success');
            } else if (window.GBModal && typeof window.GBModal.alert === 'function') {
                window.GBModal.alert('Order confirmed!', 'POS');
            }
        } catch (e) {
            const msg = 'Order failed: ' + e.message;
            this.announce(msg, 'alert');
            if (window.GBToasts && typeof window.GBToasts.show === 'function') {
                window.GBToasts.show('POS', msg, 'error');
            } else if (window.GBModal && typeof window.GBModal.alert === 'function') {
                window.GBModal.alert(msg, 'POS');
            }
        } finally {
            this.state.submitting = false;
            if (confirmBtn) confirmBtn.disabled = !this.state.cart.length;
        }
    },

    clearCart() {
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
    fmt(v) { return new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(v || 0); },
    esc(s) { const d = document.createElement('div'); d.textContent = s; return d.innerHTML; }
};

// The product grid and the cart are rendered as HTML strings with inline
// `onclick="PosApp.…"` handlers, so the object has to be reachable from the
// global scope; a `const` inside this IIFE left every card inert.
window.PosApp = PosApp;

(function(){ var __cb = () => PosApp.init(); if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
})();
