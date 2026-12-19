/* #4023 — validated quantity editing for the POS cart.
 *
 * A typed quantity is a whole number of units inside the product's current
 * stock. The entry is validated as a whole before it can mutate the cart, so a
 * fractional, over-stock or blank value keeps the committed line, total,
 * recovery record and undo history untouched. An explicit zero removes the
 * line, and Escape restores the committed value. */
(function () {
    'use strict';
    var app = window.PosApp;
    if (!app) return;
    var pending = null;

    function qtyRangeText(bounds) {
        if (bounds.max == null) {
            return app.t('pos-qty-unlimited', 'Qty {min} or more', { min: bounds.min });
        }
        return app.t('pos-qty-range', 'Qty {min}–{max}', { min: bounds.min, max: bounds.max });
    }

    app.qtyBounds = function (id) {
        const item = app.state.cart.find(i => i.id === id);
        if (!item) return null;
        const product = app.state.products.find(p => p.id === id);
        const stock = product ? Number(product.stock) : NaN;
        if (Number.isFinite(stock) && stock < 0) return { min: 1, max: null };
        const max = Number.isSafeInteger(stock) && stock > 0 ? stock : Math.max(1, item.qty);
        return { min: 1, max: max };
    };

    app.qtyEdit = function (id, raw) {
        const bounds = app.qtyBounds(id);
        if (!bounds) return { ok: false, reason: 'missing', min: 1, max: 1 };
        const text = String(raw == null ? '' : raw).trim();
        if (text === '') return { ok: false, reason: 'blank', min: bounds.min, max: bounds.max };
        // Validate the typed text, not only its Number() value, so inputs such
        // as "-0" or "0.0" are refused instead of being treated as an explicit
        // zero removal or a whole unit.
        if (!/^[0-9]+$/.test(text)) return { ok: false, reason: 'integer', min: bounds.min, max: bounds.max };
        const value = Number(text);
        if (!Number.isSafeInteger(value)) return { ok: false, reason: 'integer', min: bounds.min, max: bounds.max };
        if (value === 0) return { ok: true, qty: 0, remove: true, min: bounds.min, max: bounds.max };
        if (value < bounds.min || (bounds.max !== null && value > bounds.max)) return { ok: false, reason: 'range', min: bounds.min, max: bounds.max };
        return { ok: true, qty: value, min: bounds.min, max: bounds.max };
    };

    app.qtyRangeText = qtyRangeText;

    app.qtyMessage = function (id, edit) {
        const item = app.state.cart.find(i => i.id === id);
        const params = { name: item ? item.name : '', min: edit.min, max: edit.max, committed: item ? item.qty : 0 };
        if (edit.reason === 'blank') {
            if (edit.max == null) {
                return app.t('pos-qty-blank-unlimited', '{name}: enter a whole number of at least {min}. The line still has {committed}.', params);
            }
            return app.t('pos-qty-blank', '{name}: enter a quantity from {min} to {max}. The line still has {committed}.', params);
        }
        if (edit.max == null) {
            return app.t('pos-qty-invalid-unlimited', '{name}: enter a whole number of at least {min}. The line still has {committed}.', params);
        }
        return app.t('pos-qty-invalid', '{name}: enter a whole number from {min} to {max}. The line still has {committed}.', params);
    };

    app.qtyNodes = function (id) {
        return {
            input: document.getElementById('pos-qty-' + id),
            hint: document.getElementById('pos-qty-hint-' + id),
            error: document.getElementById('pos-qty-error-' + id)
        };
    };

    app.paintQtyError = function (id, edit, spoken) {
        const nodes = app.qtyNodes(id);
        const message = app.qtyMessage(id, edit);
        if (nodes.input) {
            nodes.input.setAttribute('aria-invalid', 'true');
            nodes.input.setAttribute('aria-describedby', 'pos-qty-hint-' + id + ' pos-qty-error-' + id);
        }
        if (nodes.hint) nodes.hint.textContent = qtyRangeText(edit);
        if (nodes.error) {
            nodes.error.hidden = false;
            nodes.error.textContent = message;
        }
        if (typeof app.revealQtyLine === 'function') app.revealQtyLine(id);
        if (spoken) app.announce(message, 'alert');
        return message;
    };

    app.clearQtyError = function (id) {
        const nodes = app.qtyNodes(id);
        if (nodes.input) {
            nodes.input.removeAttribute('aria-invalid');
            nodes.input.setAttribute('aria-describedby', 'pos-qty-hint-' + id);
        }
        if (nodes.error) {
            nodes.error.hidden = true;
            nodes.error.textContent = '';
        }
    };

    app.previewQty = function (id, raw) {
        if (!app.state.cart.some(i => i.id === id)) return;
        pending = { id: id };
        const edit = app.qtyEdit(id, raw);
        if (edit.ok) { app.clearQtyError(id); return; }
        app.paintQtyError(id, edit, false);
    };

    app.showQtyError = function (id, edit) {
        pending = { id: id };
        app.paintQtyError(id, edit, true);
    };

    app.pendingQtyId = function () {
        return pending ? pending.id : null;
    };

    app.hasPendingQtyEdit = function () {
        return pending !== null;
    };

    app.clearPendingQtyEdit = function () {
        pending = null;
    };

    app.resetQty = function (id) {
        const item = app.state.cart.find(i => i.id === id);
        const nodes = app.qtyNodes(id);
        pending = null;
        app.clearQtyError(id);
        if (!item) return;
        if (nodes.input) nodes.input.value = String(item.qty);
        app.announce(app.t('pos-qty-restored', 'Restored the committed quantity for {name}.', { name: item.name }), 'status');
    };

    app.updateQty = function (id, delta) {
        const item = app.state.cart.find(i => i.id === id);
        const product = app.state.products.find(p => p.id === id);
        if (!item) return;
        const stock = product ? Number(product.stock) : NaN;
        const max = Number.isSafeInteger(stock) && stock > 0 ? stock : null;
        if (delta > 0 && max !== null && item.qty >= max) {
            app.announce(app.t('pos-qty-stock-limit', 'Only {max} in stock for {name}.', { max: max, name: item.name }), 'alert');
            return;
        }
        var next = item.qty + delta;
        if (max !== null && next > max) {
            app.announce(app.t('pos-qty-stock-limit', 'Only {max} in stock for {name}.', { max: max, name: item.name }), 'alert');
            return;
        }
        item.qty = next;
        if (item.qty <= 0) {
            app.state.cart = app.state.cart.filter(i => i.id !== id);
            app.renderCart();
            app.announce(app.t('pos-qty-removed', '{name} was removed from the cart.', { name: item.name }), 'status');
            return;
        }
        app.renderCart();
    };

    app.setQty = function (id, value) {
        const item = app.state.cart.find(i => i.id === id);
        if (!item) return false;
        const edit = app.qtyEdit(id, value);
        if (!edit.ok) { app.showQtyError(id, edit); return false; }
        pending = null;
        app.clearQtyError(id);
        if (edit.remove) {
            app.state.cart = app.state.cart.filter(i => i.id !== id);
            app.renderCart();
            app.announce(app.t('pos-qty-removed', '{name} was removed from the cart.', { name: item.name }), 'status');
            return true;
        }
        item.qty = edit.qty;
        app.renderCart();
        return true;
    };
})();
