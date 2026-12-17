/* #3528 — fast scanning, cart correction and checkout recovery.
 *
 * Scanning: Enter prefers an exact SKU match (a keyboard-wedge barcode
 * scanner types the code then presses Enter) and falls back to the first
 * visible product; focus returns to the search field for the next scan.
 *
 * Correction: quantities can be typed and every cart change can be undone
 * until the cart is committed or cleared.
 *
 * Recovery: the cart survives a reload inside this window; a confirmation
 * without a response reuses its client_reference, so the server cannot record
 * the same sale twice.
 *
 * Sample mode (#4022): the demonstration owns an empty cart, undo history,
 * payment selection and checkout reference. Leaving it restores the working
 * basket; no demo line, undo step or storage entry reaches a normal checkout. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;
    var KEY = 'gb-pos-cart-recovery';
    var VERSION = 1;
    var undo = [];
    var recording = 0;
    var statusSequence = 0;

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    function cloneCart(cart) {
        return (cart || []).map(function (item) {
            return { id: item.id, name: item.name, price: item.price, qty: item.qty, sample: item.sample === true };
        });
    }

    function isSampleLine(item) {
        return Boolean(item && (item.sample === true || /^sample-/.test(String(item.id || ''))));
    }

    function storageUndo(entries) {
        var out = [];
        (entries || []).forEach(function (entry) {
            if (!entry || entry.mode !== 'normal') return;
            out.push({
                cart: cloneCart(entry.cart).filter(function (line) { return !isSampleLine(line); }),
                mode: 'normal'
            });
        });
        return out.slice(-20);
    }

    function applyPaymentMethod(target) {
        var buttons = document.querySelectorAll ? document.querySelectorAll('.pos-pay-btn') : [];
        Array.prototype.forEach.call(buttons, function (button) {
            button.classList.toggle('active',
                button.getAttribute('data-method') === target.state.paymentMethod);
        });
    }

    function newReference() {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === 'function') {
                return window.crypto.randomUUID();
            }
        } catch (error) { /* fall through to the local reference */ }
        return 'pos-' + Date.now().toString(36) + '-' + Math.floor(Math.random() * 1e9).toString(36);
    }

    function snapshot(target) {
        if (recording) return;
        statusSequence += 1;
        undo.push({ cart: cloneCart(target.state.cart), mode: target.state.sampleMode ? 'sample' : 'normal' });
        if (undo.length > 20) undo.shift();
        // A changed cart is a new sale: the next confirmation gets a new key.
        target.state.checkoutReference = null;
    }

    function mutate(target, work) {
        snapshot(target);
        recording += 1;
        try { return work.call(target); } finally { recording -= 1; }
    }

    function syncUndo(target) {
        var button = document.getElementById('pos-undo');
        if (button) button.disabled = undo.length === 0;
    }

    function syncConfirm(target) {
        var button = document.getElementById('pos-confirm');
        if (!button || target.state.submitting) return;
        // A demo or a stray demo line must never look ready for a normal sale.
        var demo = target.state.sampleMode || (target.state.cart || []).some(isSampleLine);
        button.textContent = target.state.pendingOrder ? t('pos-retry-confirm', 'Check status and retry')
            : t('pos-confirm-order', 'Confirm order');
        button.disabled = demo || !target.state.cart.length;
    }

    function restoredLine(item) {
        if (!item || typeof item.id !== 'string' || isSampleLine(item)) return null;
        var qty = Number(item.qty);
        if (!Number.isSafeInteger(qty) || qty <= 0) return null;
        var price = Number(item.price);
        return { id: item.id, name: String(item.name || ''), price: Number.isFinite(price) ? price : 0, qty: qty };
    }

    app.bindSearch = function () {
        var input = document.getElementById('posSearch');
        if (!input) return;
        input.addEventListener('keydown', function (event) {
            if (event.key === 'Escape') {
                input.value = '';
                this.filterProducts('');
                return;
            }
            if (event.key !== 'Enter') return;
            event.preventDefault();
            this.submitScan();
        }.bind(this));
        document.addEventListener('keydown', function (event) { this.handleShortcut(event); }.bind(this));
        window.setTimeout(function () { input.focus({ preventScroll: true }); }, 60);
    };

    app.bindChat = function () {
        var button = document.getElementById('pos-ask-chat');
        var host = document.getElementById('pos-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'pos',
                entity: { type: 'app', id: 'pos', name: t('pos-chat-context', 'POS checkout') },
                context: app.state.cart.length ? t('pos-chat-context', 'POS checkout') : '',
                question: t('pos-chat-question', 'How do I correct this cart?'),
                recheck: function () {
                    return fetch('/api/pos/products', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    };

    app.handleShortcut = function (event) {
        var target = event.target || {};
        var tag = String(target.tagName || '').toLowerCase();
        var role = target.getAttribute ? String(target.getAttribute('role') || '').toLowerCase() : '';
        var editing = tag === 'input' || tag === 'textarea' || tag === 'select' || target.isContentEditable;
        if (editing) return;
        var input = document.getElementById('posSearch');
        if (!input) return;
        if (event.key === '/' || event.key === 'F2') {
            event.preventDefault();
            input.focus();
            input.select();
            return;
        }
        if (event.key === 'Escape') {
            event.preventDefault();
            input.value = '';
            this.filterProducts('');
            input.focus();
            return;
        }
        // Leave buttons, links and role=button cards to their own Enter/Space handling.
        if (tag === 'button' || tag === 'a' || role === 'button' || role === 'link') return;
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        if (String(event.key || '').length !== 1) return;
        event.preventDefault();
        input.focus();
        input.value = String(input.value || '') + event.key;
        this.filterProducts(input.value);
    };

    app.submitScan = function () {
        var input = document.getElementById('posSearch');
        if (!input) return;
        var raw = String(input.value || '').trim();
        if (!raw) return;
        var needle = raw.toLowerCase();
        var exact = null;
        for (var i = 0; i < this.state.products.length; i += 1) {
            if (String(this.state.products[i].sku || '').toLowerCase() === needle) {
                exact = this.state.products[i];
                break;
            }
        }
        if (!exact) exact = this.visibleProducts()[0] || null;
        if (!exact) {
            this.announce(t('pos-scan-no-match', 'No product matches {query}.', { query: raw }), 'alert');
            return;
        }
        if (typeof this.hasStock === 'function' ? !this.hasStock(exact) : (exact.stock || 0) <= 0) {
            var unavailable = exact.active === false || exact.availability === 'unavailable';
            this.announce((unavailable ? t('pos-unavailable', 'Unavailable') : t('pos-out-of-stock', 'Out of stock')) + ' — ' + exact.name, 'alert');
            return;
        }
        this.addToCart(exact.id);
    };

    var baseAdd = app.addToCart;
    app.addToCart = function (id) {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        var product = this.state.products.find(function (item) { return item.id === id; });
        if (!product || (typeof this.hasStock === 'function' ? !this.hasStock(product) : (product.stock || 0) <= 0)) return baseAdd.call(this, id);
        mutate(this, function () {
            var result = baseAdd.call(this, id);
            if (this.state.sampleMode) {
                this.state.cart.forEach(function (line) {
                    if (line.id === id) line.sample = true;
                });
            }
            return result;
        });
    };

    var baseRemove = app.removeFromCart;
    app.removeFromCart = function (id) {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        if (!this.state.cart.some(function (item) { return item.id === id; })) return;
        mutate(this, function () { return baseRemove.call(this, id); });
    };

    var baseUpdate = app.updateQty;
    app.updateQty = function (id, delta) {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        var item = this.state.cart.find(function (line) { return line.id === id; });
        if (!item) return;
        var product = this.state.products.find(function (line) { return line.id === id; });
        var stock = product ? Number(product.stock) : NaN;
        var max = Number.isSafeInteger(stock) && stock > 0 ? stock : null;
        if (max !== null && item.qty + delta > max) {
            // Let the base handler announce the stock limit without recording
            // an undo snapshot for a change that never happened.
            baseUpdate.call(this, id, delta);
            return;
        }
        mutate(this, function () { return baseUpdate.call(this, id, delta); });
    };

    var baseSetQty = app.setQty;
    app.setQty = function (id, value) {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        if (!this.state.cart.some(function (item) { return item.id === id; })) return;
        // Validate the full entry before `mutate` records an undo snapshot, so an
        // invalid or incomplete quantity leaves the undo history untouched.
        var edit = typeof this.qtyEdit === 'function' ? this.qtyEdit(id, value) : null;
        if (edit && !edit.ok) {
            this.showQtyError(id, edit);
            return;
        }
        mutate(this, function () { return baseSetQty.call(this, id, value); });
    };

    var baseClear = app.clearCart;
    app.clearCart = function () {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) return baseClear.call(this);
        mutate(this, function () {
            this.state.checkoutReference = null;
            return baseClear.call(this);
        });
    };

    app.undoCart = function () {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        var mode = this.state.sampleMode ? 'sample' : 'normal';
        var previous = null;
        while (undo.length) {
            var candidate = undo.pop();
            if (candidate && candidate.mode === mode) { previous = candidate; break; }
        }

        if (!previous) { syncUndo(this); return; }
        var cart = cloneCart(previous.cart);
        if (mode === 'normal') cart = cart.filter(function (line) { return !isSampleLine(line); });
        this.state.cart = cart;
        this.state.checkoutReference = null;
        this.renderCart();
        this.announce(t('pos-undo-done', 'Last cart change undone.'), 'status');
    };

    var basePayment = app.setPayment;
    app.setPayment = function (method, el) {
        if (this.state.submitting) {
            this.announce(t('pos-sale-submitting', 'The sale is being submitted. Wait for it to finish before changing the cart.'), 'alert');
            return;
        }
        if (this.state.pendingOrder) {
            this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
            return;
        }
        var result = basePayment.call(this, method, el);
        this.persistCart();
        return result;
    };

    var baseRender = app.renderCart;
    app.renderCart = function () {
        baseRender.call(this);
        syncUndo(this);
        syncConfirm(this);
    };

    var baseBuildOrder = app.buildOrder;
    app.buildOrder = function () {
        if (!this.state.checkoutReference) this.state.checkoutReference = newReference();
        var order = baseBuildOrder.call(this);
        order.client_reference = this.state.checkoutReference;
        return order;
    };

    var baseConfirm = app.confirmOrder;
    app.confirmOrder = function () {
        // Recheck provenance at the last moment: Confirm never posts a demo line.
        if (!this.state.sampleMode && (this.state.cart || []).some(isSampleLine)) {
            this.announce(t('pos-sample-lines-blocked', 'Sample lines cannot be confirmed. Exit sample mode first.'), 'alert');
            this.renderCart();
            return Promise.resolve();
        }
        if (this.state.sampleMode) {
            this.announce(t('pos-sample-banner', 'Sample mode is on: these products are synthetic and no sale is recorded.'), 'alert');
            return Promise.resolve();
        }
        statusSequence += 1;
        return baseConfirm.call(this);
    };

    var baseMarkSold = app.markSold;
    app.markSold = function (orderId, order) {
        statusSequence += 1;
        if (this.state.sampleMode || (this.state.cart || []).some(isSampleLine)) return;
        undo.length = 0;
        this.state.checkoutReference = null;
        baseMarkSold.call(this, orderId, order);
    };

    app.checkSaleStatus = async function () {
        var pending = this.state.pendingOrder;
        if (!pending || !pending.order) return;
        if (this.state.sampleMode || (this.state.cart || []).some(isSampleLine)) return;
        var reference = pending.order.client_reference || this.state.checkoutReference || '';
        var sequence = ++statusSequence;
        var cartSnapshot = JSON.stringify(cloneCart(this.state.cart));
        var url = '/api/pos/orders' + (reference ? '?client_reference=' + encodeURIComponent(reference) : '');
        this.announce(t('pos-checking-sale', 'Checking whether the sale was recorded…'), 'status');
        try {
            var data = await this.api(url);
            if (sequence !== statusSequence) return;
            if (this.state.pendingOrder !== pending) return;
            if (this.state.sampleMode || (this.state.cart || []).some(isSampleLine)) return;
            if (JSON.stringify(cloneCart(this.state.cart)) !== cartSnapshot) {
                this.announce(t('pos-cart-locked', 'Check the pending sale status before changing this cart.'), 'alert');
                return;
            }
            var orders = Array.isArray(data) ? data : (data.items || []);
            var match = reference ? orders.filter(function (order) {
                return String(order.client_reference || '') === String(reference);
            })[0] : null;
            if (match) {
                if (match.status === 'created' || match.status === 'draft') {
                    this.announce(t('pos-draft-pending', 'The sale is still pending and has not been finalized.'), 'alert');
                    return;
                }
                this.markSold(match.id, match);
                return;
            }
            this.state.pendingOrder = null;
            this.persistCart();
            this.renderCart();
            this.announce(t('pos-sale-not-found', 'No sale was found for this cart. You can retry the confirmation.'), 'status');
        } catch (error) {
            if (sequence !== statusSequence) return;
            if (typeof this.persistCart === 'function') this.persistCart();
            this.announce(t('pos-check-failed', 'The sale status could not be checked. The cart is preserved.'), 'alert');
        }
    };

    app.toggleSampleMode = function () {
        var button = document.getElementById('pos-sample-toggle');
        var banner = document.getElementById('pos-sample-banner');
        var badge = document.getElementById('pos-sample-state');
        if (this.state.submitting || this.state.pendingOrder) {
            this.announce(t('pos-sample-locked', 'Check the pending sale status before switching sample mode.'), 'alert');
            return;
        }
        var mode = this.state.sampleMode ? 'sample' : 'normal';
        if (mode === 'normal' && (this.state.cart || []).some(isSampleLine)) {
            this.announce(t('pos-sample-lines-blocked', 'Sample lines cannot be confirmed. Exit sample mode first.'), 'alert');
            return;
        }
        if (!this.state.sampleMode) {
            statusSequence += 1;
            // The demonstration owns an empty basket; everything the operator
            // built before it is parked here and restored on exit.
            this.state.sampleBackup = {
                products: this.state.products.slice(), cart: cloneCart(this.state.cart),
                paymentMethod: this.state.paymentMethod || 'cash',
                checkoutReference: this.state.checkoutReference || null, undo: undo.slice()
            };
            undo.length = 0;
            this.state.sampleMode = true;
            this.state.cart = [];
            this.state.checkoutReference = null;
            this.state.products = [
                { id: 'sample-1', sku: 'SAMPLE-1', name: t('pos-sample-example', 'Sample product') + ' 1', price: 9.9, stock: 10, category: 'sample' },
                { id: 'sample-2', sku: 'SAMPLE-2', name: t('pos-sample-example', 'Sample product') + ' 2', price: 4.5, stock: 5, category: 'sample' }
            ];
            this.buildCategories(); this.renderProducts(); this.renderCart();
            if (button) button.textContent = t('pos-sample-clear', 'Exit sample mode');
            if (banner) banner.hidden = false;
            if (badge) badge.textContent = t('pos-sample-mode', 'Sample mode');
            this.announce(t('pos-sample-banner', 'Sample mode is on: these products are synthetic and no sale is recorded.'), 'status');
        } else {
            var saved = this.state.sampleBackup || {};
            this.state.sampleMode = false;
            this.state.products = Array.isArray(saved.products) ? saved.products : [];
            this.state.cart = cloneCart(saved.cart || []).filter(function (line) { return !isSampleLine(line); });
            this.state.paymentMethod = saved.paymentMethod || 'cash';
            this.state.checkoutReference = saved.checkoutReference || null;
            undo.length = 0;
            (saved.undo || []).forEach(function (entry) { if (entry && entry.mode !== 'sample') undo.push(entry); });
            this.state.sampleBackup = null;
            applyPaymentMethod(this);
            this.buildCategories(); this.renderProducts(); this.renderCart();
            if (button) button.textContent = t('pos-sample-on', 'Load sample products');
            if (banner) banner.hidden = true;
            if (badge) badge.textContent = '';
            this.announce(t('pos-sample-exited', 'Sample mode is off. The previous basket was restored.'), 'status');
        }
    };

    app.persistCart = function () {
        // Ephemeral demo: the pre-demo basket stays in storage, never a demo line.
        if (this.state.sampleMode) return;
        try {
            if (!this.state.cart.length && !this.state.pendingOrder) {
                sessionStorage.removeItem(KEY);
                return;
            }
            sessionStorage.setItem(KEY, JSON.stringify({
                version: VERSION,
                cart: this.state.cart,
                pendingOrder: this.state.pendingOrder,
                checkoutReference: this.state.checkoutReference || null,
                paymentMethod: this.state.paymentMethod || 'cash',
                undo: storageUndo(undo)
            }));
        } catch (error) { /* storage unavailable: the in-memory cart still works */ }
    };

    app.restoreCart = function () {
        statusSequence += 1;
        var data;
        try {
            data = JSON.parse(sessionStorage.getItem(KEY) || 'null');
        } catch (error) {
            return;
        }
        if (!data || !Array.isArray(data.cart)) return;
        var cart = data.cart.map(restoredLine).filter(Boolean);
        if (cart.length) this.state.cart = cart;
        if (typeof data.checkoutReference === 'string' && data.checkoutReference) {
            this.state.checkoutReference = data.checkoutReference;
        }
        if (typeof data.paymentMethod === 'string' && data.paymentMethod) {
            this.state.paymentMethod = data.paymentMethod;
            applyPaymentMethod(this);
        }
        if (data.pendingOrder && data.pendingOrder.order) this.state.pendingOrder = data.pendingOrder;
        if (!this.state.cart.length && !this.state.pendingOrder) return;
        undo.length = 0;
        if (Array.isArray(data.undo)) {
            data.undo.slice(-20).forEach(function (entry) {
                if (!entry || entry.mode === 'sample' || !Array.isArray(entry.cart)) return;
                undo.push({
                    cart: entry.cart.map(restoredLine).filter(Boolean),
                    mode: 'normal'
                });
            });
        }
        this.renderCart();
        if (this.state.pendingOrder) {
            this.announce(t('pos-pending-restored',
                'An unconfirmed sale was restored. Check its status before charging again.'), 'alert');
            var self = this;
            window.setTimeout(function () { self.checkSaleStatus(); }, 0);
        } else {
            this.announce(t('pos-cart-restored', 'Restored the cart from this window.'), 'status');
        }
    };

    // pos.js runs `init()` as soon as it executes, before this module loads in
    // the HTMX fragment. Run the hooks it could not see yet; when init is
    // deferred, the flag is false and init calls them itself.
    if (app.initialized) {
        app.bindSearch();
        app.bindChat();
        app.restoreCart();
    }
})();
