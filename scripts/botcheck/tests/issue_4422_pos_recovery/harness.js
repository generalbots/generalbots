(function () {
    'use strict';

    globalThis.window = globalThis;

    function escapeHtml(value) {
        return String(value == null ? '' : value)
            .replace(/&/g, '&amp;')
            .replace(/</g, '&lt;')
            .replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;');
    }

    function El(tag) {
        this.tagName = String(tag || 'div').toUpperCase();
        this.id = '';
        this.className = '';
        this.attributes = {};
        this.children = [];
        this.listeners = {};
        this._text = '';
        this._html = '';
        this.hidden = false;
        this.disabled = false;
        this.value = '';
        this.dataset = {};
        this.parentNode = null;
        var owner = this;
        this.classList = {
            add: function (name) {
                if (String(owner.className).split(/\s+/).indexOf(name) === -1) {
                    owner.className = (owner.className ? owner.className + ' ' : '') + name;
                }
            },
            remove: function (name) {
                owner.className = String(owner.className).split(/\s+/).filter(function (part) {
                    return part && part !== name;
                }).join(' ');
            },
            toggle: function (name, force) {
                var on = force === undefined ? !this.contains(name) : !!force;
                if (on) this.add(name); else this.remove(name);
            },
            contains: function (name) {
                return String(owner.className).split(/\s+/).indexOf(name) !== -1;
            }
        };
    }
    Object.defineProperty(El.prototype, 'textContent', {
        get: function () { return this._text; },
        set: function (value) {
            this._text = String(value == null ? '' : value);
            this._html = escapeHtml(this._text);
        }
    });
    Object.defineProperty(El.prototype, 'innerHTML', {
        get: function () { return this._html; },
        set: function (value) {
            this._html = String(value == null ? '' : value);
            this._text = '';
        }
    });
    El.prototype.setAttribute = function (name, value) {
        this.attributes[name] = String(value);
        if (name === 'id') this.id = String(value);
        if (name === 'class') this.className = String(value);
    };
    El.prototype.getAttribute = function (name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
    };
    El.prototype.removeAttribute = function (name) { delete this.attributes[name]; };
    El.prototype.addEventListener = function (type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    };
    El.prototype.appendChild = function (child) { child.parentNode = this; this.children.push(child); return child; };
    El.prototype.focus = function () { document.activeElement = this; };
    El.prototype.select = function () {};
    El.prototype.scrollIntoView = function () {};

    var elements = {};
    function addElement(id, tag, attrs) {
        var el = new El(tag || 'div');
        el.id = id;
        if (attrs) Object.keys(attrs).forEach(function (name) { el.setAttribute(name, attrs[name]); });
        elements[id] = el;
        return el;
    }

    var root = addElement('pos-root', 'div', { 'data-gb-app': 'pos', 'data-currency': 'USD', 'data-tax-rate': '0' });
    addElement('posSearch', 'input');
    addElement('pos-grid', 'div');
    addElement('pos-categories', 'div');
    addElement('cart-count', 'span');
    addElement('cart-items', 'div');
    addElement('cart-subtotal', 'span');
    addElement('cart-tax', 'span');
    addElement('cart-total', 'span');
    addElement('pos-confirm', 'button');
    addElement('pos-live-status', 'p');
    addElement('pos-receipt', 'div');
    elements['pos-receipt'].hidden = true;
    addElement('pos-sample-toggle', 'button');
    addElement('pos-sample-banner', 'div');
    elements['pos-sample-banner'].hidden = true;
    addElement('pos-sample-state', 'span');
    addElement('pos-undo', 'button');
    addElement('pos-clear', 'button');
    var taxLabel = addElement('pos-tax-label', 'span', { 'data-i18n': 'pos-tax' });
    taxLabel.className = 'pos-tax-label';

    var paymentButtons = ['cash', 'card', 'pix'].map(function (method) {
        var button = new El('button');
        button.className = method === 'cash' ? 'pos-pay-btn active' : 'pos-pay-btn';
        button.setAttribute('data-method', method);
        return button;
    });
    globalThis.__paymentButton = function (method) {
        return paymentButtons.filter(function (button) { return button.getAttribute('data-method') === method; })[0];
    };

    var document = {
        readyState: 'loading',
        activeElement: null,
        body: root,
        createElement: function (tag) { return new El(tag); },
        getElementById: function (id) { return elements[id] || null; },
        addEventListener: function () {},
        querySelector: function (selector) {
            if (selector === '[data-gb-app="pos"]') return root;
            if (selector === '.pos-tax-label' || selector === '[data-i18n="pos-tax"]') return taxLabel;
            return null;
        },
        querySelectorAll: function (selector) {
            if (selector === '.pos-pay-btn') return paymentButtons;
            return [];
        }
    };
    globalThis.document = document;
    globalThis.__els = elements;

    function memoryStorage() {
        var map = {};
        return {
            getItem: function (key) { return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : null; },
            setItem: function (key, value) { map[key] = String(value); },
            removeItem: function (key) { delete map[key]; },
            _dump: function () { return map; }
        };
    }
    globalThis.localStorage = memoryStorage();
    globalThis.sessionStorage = memoryStorage();

    var referenceCounter = 0;
    globalThis.crypto = {
        randomUUID: function () {
            referenceCounter += 1;
            return 'ref-' + referenceCounter;
        }
    };
    globalThis.gbT = function (key, fallback, params) {
        var text = fallback == null ? key : String(fallback);
        if (params) {
            Object.keys(params).forEach(function (name) {
                text = text.split('{' + name + '}').join(String(params[name]));
            });
        }
        return text;
    };
    globalThis.GBMoney = {
        normalizeCurrency: function (value) { return String(value || 'USD').trim().toUpperCase() || 'USD'; },
        format: function (args) { return '$' + Number(args && args.amount || 0).toFixed(2); }
    };
    globalThis.setTimeout = function (fn) { if (typeof fn === 'function') fn(); return 1; };
    globalThis.clearTimeout = function () {};

    /* A deterministic in-memory order sandbox: no payment or fiscal action. */
    var server = {
        branch: 'branch-a',
        products: [
            { id: 'p-30', sku: 'P30', name: 'Thirty dollar item', price: 30, stock: 10, category: 'general', active: true },
            { id: 'p-15', sku: 'P15', name: 'Fifteen dollar item', price: 15, stock: 10, category: 'general', active: true },
            { id: 'p-5', sku: 'P5', name: 'Five dollar item', price: 5, stock: 10, category: 'general', active: true }
        ],
        orders: [],
        requests: [],
        nextId: 1,
        loseNextPostResponse: 0,
        postRejectBeforeInsert: 0,
        statusFailures: 0,
        getOrdersHandler: null,
        duplicateReplays: 0,
        conflicts: 0
    };
    globalThis.__server = server;

    function cents(value) {
        var number = Number(value);
        return Number.isFinite(number) ? Math.round(number * 100) : 0;
    }
    function normalizeItems(items) {
        return (items || []).map(function (item) {
            return {
                product_id: String(item.product_id || ''),
                quantity: Number(item.quantity),
                unit_price: cents(item.unit_price)
            };
        }).sort(function (left, right) {
            if (left.product_id !== right.product_id) return left.product_id < right.product_id ? -1 : 1;
            if (left.quantity !== right.quantity) return left.quantity - right.quantity;
            return left.unit_price - right.unit_price;
        });
    }
    function sameSnapshot(order, body) {
        if (cents(order.total) !== cents(body.total)) return false;
        if (cents(order.tax) !== cents(body.tax)) return false;
        if (String(order.payment_method) !== String(body.payment_method)) return false;
        return JSON.stringify(normalizeItems(order.items)) === JSON.stringify(normalizeItems(body.items));
    }
    function makeResponse(status, payload) {
        return {
            ok: status >= 200 && status < 300,
            status: status,
            json: function () { return Promise.resolve(payload); }
        };
    }
    globalThis.makeResponse = makeResponse;

    function ordersGet(url) {
        if (server.statusFailures > 0) {
            server.statusFailures -= 1;
            return Promise.reject(new Error('status unavailable'));
        }
        if (typeof server.getOrdersHandler === 'function') return server.getOrdersHandler(url);
        var reference = null;
        var marker = url.indexOf('client_reference=');
        if (marker >= 0) {
            reference = decodeURIComponent(url.slice(marker + 'client_reference='.length).split('&')[0]);
        }
        var list = reference === null
            ? server.orders.slice()
            : server.orders.filter(function (order) { return order.client_reference === reference; });
        return Promise.resolve(makeResponse(200, list));
    }

    function ordersPost(body) {
        if (server.postRejectBeforeInsert > 0) {
            server.postRejectBeforeInsert -= 1;
            return Promise.reject(new Error('checkout unavailable'));
        }
        var reference = body.client_reference || null;
        var existing = reference === null ? null : server.orders.filter(function (order) {
            return order.client_reference === reference;
        })[0];
        if (existing) {
            if (sameSnapshot(existing, body)) {
                server.duplicateReplays += 1;
                return Promise.resolve(makeResponse(200, existing));
            }
            server.conflicts += 1;
            return Promise.resolve(makeResponse(409, {
                code: 'pos-reference-conflict',
                message: 'client_reference already used for a different order'
            }));
        }
        var order = {
            id: 'ord-' + (server.nextId++),
            items: JSON.parse(JSON.stringify(body.items || [])),
            tax: Number(body.tax || 0),
            total: Number(body.total || 0),
            status: 'completed',
            stock_committed: true,
            payment_method: String(body.payment_method || ''),
            client_reference: reference,
            created_at: '2026-12-17T00:00:00Z',
            branch_id: server.branch
        };
        server.orders.push(order);
        if (server.loseNextPostResponse > 0) {
            server.loseNextPostResponse -= 1;
            return Promise.reject(new Error('response lost after insert'));
        }
        return Promise.resolve(makeResponse(200, order));
    }

    globalThis.fetch = function (url, options) {
        options = options || {};
        var method = String(options.method || 'GET').toUpperCase();
        var body = null;
        if (options.body) {
            try { body = JSON.parse(options.body); } catch (error) { body = options.body; }
        }
        server.requests.push({ url: String(url), method: method, body: body });
        if (url === '/api/pos/products' && method === 'GET') {
            return Promise.resolve(makeResponse(200, server.products.slice()));
        }
        if (String(url).indexOf('/api/pos/orders') === 0 && method === 'GET') return ordersGet(String(url));
        if (url === '/api/pos/orders' && method === 'POST') return ordersPost(body || {});
        return Promise.resolve(makeResponse(404, { message: 'not found' }));
    };

    globalThis.deferred = function () {
        var resolve;
        var reject;
        var promise = new Promise(function (res, rej) { resolve = res; reject = rej; });
        return { promise: promise, resolve: resolve, reject: reject };
    };
    globalThis.flush = async function (rounds) {
        for (var i = 0; i < (rounds || 8); i += 1) await Promise.resolve();
    };
    globalThis.check = function (condition, message) {
        if (!condition) throw new Error(message || 'check failed');
    };
    globalThis.cartText = function () {
        return PosApp.state.cart.map(function (line) { return line.id + 'x' + line.qty; }).join(',');
    };
    globalThis.requestsTo = function (method, prefix) {
        return server.requests.filter(function (request) {
            return request.method === method && request.url.indexOf(prefix) === 0;
        });
    };
    globalThis.storedRecovery = function () {
        var raw = sessionStorage.getItem('gb-pos-cart-recovery');
        return raw ? JSON.parse(raw) : null;
    };
})()
