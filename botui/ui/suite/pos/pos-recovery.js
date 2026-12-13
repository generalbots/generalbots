/* #3528 — search focus, contextual Chat and a recoverable cart. Recovery keeps
 * the cart on a lost response; only a confirmed sale clears it. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;
    var KEY = 'gb-pos-cart-recovery';

    function t(key, fallback, params) {
        try { return window.gbT ? (window.gbT(key, fallback, params) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    app.bindSearch = function () {
        var input = document.getElementById('posSearch');
        if (!input) return;
        input.addEventListener('keydown', function (event) {
            if (event.key !== 'Enter') return;
            event.preventDefault();
            var first = this.visibleProducts()[0];
            if (first) this.addToCart(first.id);
        }.bind(this));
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

    app.persistCart = function () {
        try {
            if (!this.state.cart.length && !this.state.pendingOrder) {
                sessionStorage.removeItem(KEY);
                return;
            }
            sessionStorage.setItem(KEY, JSON.stringify({
                cart: this.state.cart,
                pendingOrder: this.state.pendingOrder
            }));
        } catch (error) { /* storage unavailable: the in-memory cart still works */ }
    };

    app.restoreCart = function () {
        try {
            var raw = sessionStorage.getItem(KEY);
            if (!raw) return;
            var data = JSON.parse(raw);
            if (data && Array.isArray(data.cart)) this.state.cart = data.cart;
            if (data && data.pendingOrder) this.state.pendingOrder = data.pendingOrder;
            if (typeof this.renderCart === 'function') this.renderCart();
        } catch (error) { /* ignore a corrupt recovery record */ }
    };
})();
