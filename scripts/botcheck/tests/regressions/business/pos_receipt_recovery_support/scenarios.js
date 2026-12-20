'use strict';

globalThis.__scenarios = {};

globalThis.__scenarios.equal_total_lost_response = async function () {
    var app = globalThis.PosApp;
    app.init();
    await flush();
    check(app.state.products.length === 3, 'catalog loaded');

    app.addToCart('p-30');
    check(cartText() === 'p-30x1', 'first cart is one 30.00 item');
    await app.confirmOrder();
    check(__server.orders.length === 1, 'first sale stored once');
    var first = __server.orders[0];
    check(first.total === 30 && first.client_reference === 'ref-1', 'first sale total/reference');
    check(app.state.receiptFor === first.id, 'first receipt shown');
    check(app.state.cart.length === 0, 'first sale cleared cart');

    app.addToCart('p-15');
    app.addToCart('p-15');
    check(cartText() === 'p-15x2', 'second cart is two 15.00 units');
    check(app.cartSubtotalCents() === 3000, 'second cart also totals 30.00');
    __server.loseNextPostResponse = 1;
    // Return both equal-total orders, first receipt first, to prove the client
    // matches the exact reference rather than the first matching total.
    __server.getOrdersHandler = function () {
        return Promise.resolve(makeResponse(200, __server.orders.slice()));
    };
    await app.confirmOrder();

    check(__server.orders.length === 2, 'second sale stored once');
    var second = __server.orders[1];
    check(first.total === 30 && second.total === 30, 'both carts total 30.00');
    check(second.client_reference !== first.client_reference, 'carts use different references');
    var statusCalls = requestsTo('GET', '/api/pos/orders?client_reference=');
    check(statusCalls.length === 1, 'lost response checks status once');
    check(
        statusCalls[0].url.indexOf('client_reference=' + encodeURIComponent(second.client_reference)) >= 0,
        'status lookup uses the exact second reference: ' + statusCalls[0].url
    );
    check(app.state.receiptFor === second.id, 'second receipt selected: ' + app.state.receiptFor);
    check(app.state.receiptFor !== first.id, 'first receipt is never selected');
    check(__els['pos-receipt'].innerHTML.indexOf(second.id) >= 0, 'receipt shows second order');
    check(__els['pos-receipt'].innerHTML.indexOf(first.id) < 0, 'receipt never shows first order');
    check(app.state.cart.length === 0, 'confirmed second sale clears only its cart');
    check(__server.conflicts === 0 && __server.duplicateReplays === 0, 'no duplicate or conflict');
    check(requestsTo('POST', '/api/pos/orders').length === 2, 'exactly two checkout posts');
};

globalThis.__scenarios.ambiguous_and_legacy_total_only = async function () {
    var app = globalThis.PosApp;
    app.init();
    await flush();

    app.addToCart('p-30');
    await app.confirmOrder();
    var first = __server.orders[0];
    check(first.total === 30, 'existing first receipt totals 30.00');

    // Same-total second cart; server stores it but the response is lost and
    // the status response is ambiguous (only the first equal-total receipt).
    app.addToCart('p-15');
    app.addToCart('p-15');
    __server.loseNextPostResponse = 1;
    __server.getOrdersHandler = function () {
        return Promise.resolve(makeResponse(200, __server.orders.slice(0, 1)));
    };
    await app.confirmOrder();
    check(__server.orders.length === 2, 'ambiguous second operation stored once server-side');
    var second = __server.orders[1];
    check(second.total === 30 && second.client_reference === 'ref-2', 'second order snapshot');
    check(app.state.receiptFor === first.id, 'ambiguous result never confirms the second cart');
    check(__els['pos-receipt'].innerHTML.indexOf(second.id) < 0, 'ambiguous result shows no receipt for the second cart');
    check(cartText() === 'p-15x2', 'ambiguous result retains the original cart');
    check(app.state.pendingOrder === null, 'ambiguous result leaves pending resolved for retry');
    check(app.state.checkoutReference === 'ref-2', 'key preserved for the retry');

    // Retrying the identical reference/basket returns the stored original.
    __server.getOrdersHandler = null;
    await app.confirmOrder();
    check(__server.orders.length === 2, 'retry adds no extra order');
    check(__server.duplicateReplays === 1 && __server.conflicts === 0, 'retry replay is idempotent');
    check(app.state.receiptFor === second.id, 'retry yields the original second receipt');
    check(app.state.cart.length === 0, 'retry clears the cart');

    // Legacy/missing reference with a same-total receipt: never match by total.
    app.addToCart('p-15');
    app.addToCart('p-15');
    app.state.checkoutReference = null;
    app.state.pendingOrder = {
        order: {
            items: [
                { product_id: 'p-15', quantity: 2, unit_price: '15.00' }
            ],
            payment_method: 'cash',
            subtotal: 30,
            tax: 0,
            total: 30
        },
        at: 1
    };
    __server.getOrdersHandler = function () {
        return Promise.resolve(makeResponse(200, __server.orders.slice()));
    };
    await app.checkSaleStatus();
    check(app.state.receiptFor === second.id, 'missing reference never selects an existing receipt');
    check(cartText() === 'p-15x2', 'missing reference keeps the cart');
    check(app.state.pendingOrder === null, 'missing reference clears only the pending marker');
    check(requestsTo('GET', '/api/pos/orders').some(function (request) {
        return request.url === '/api/pos/orders';
    }), 'missing reference lists without inventing a reference filter');
    check(__server.orders.length === 2, 'no new order from legacy status lookup');
};

globalThis.__scenarios.replay_and_conflict = async function () {
    var app = globalThis.PosApp;
    app.init();
    await flush();

    app.addToCart('p-30');
    __server.postRejectBeforeInsert = 1;
    __server.statusFailures = 1;
    await app.confirmOrder();
    check(__server.orders.length === 0, 'unavailable checkout inserted nothing');
    check(cartText() === 'p-30x1', 'unavailable checkout keeps the cart');
    check(app.state.pendingOrder && app.state.pendingOrder.order.client_reference === 'ref-1', 'pending attempt keeps its key');
    check(app.state.checkoutReference === 'ref-1', 'recovery key preserved');

    // Status recovers and confirms no sale was recorded.
    await app.checkSaleStatus();
    check(app.state.pendingOrder === null, 'no sale clears pending marker');
    check(cartText() === 'p-30x1', 'no sale keeps the cart');
    check(app.state.checkoutReference === 'ref-1', 'retry key preserved after no-sale status');

    await app.confirmOrder();
    var posts = requestsTo('POST', '/api/pos/orders');
    check(posts.length === 2, 'one failed attempt plus one retry post');
    check(posts[0].body.client_reference === 'ref-1' && posts[1].body.client_reference === 'ref-1', 'retry sends identical reference');
    check(JSON.stringify(posts[0].body.items) === JSON.stringify(posts[1].body.items), 'retry sends identical basket');
    check(posts[0].body.payment_method === posts[1].body.payment_method, 'retry sends identical payment method');
    check(__server.orders.length === 1, 'retry creates one order');
    var original = __server.orders[0];
    check(app.state.receiptFor === original.id, 'retry shows original receipt');
    check(app.state.cart.length === 0, 'retry clears cart');

    // Same reference changed payment -> conflict, no extra record, cart intact.
    app.addToCart('p-30');
    __server.loseNextPostResponse = 1;
    __server.getOrdersHandler = function () { return Promise.resolve(makeResponse(200, [])); };
    await app.confirmOrder();
    check(__server.orders.length === 2, 'second operation stored once before conflict test');
    var second = __server.orders[1];
    check(second.client_reference === 'ref-2', 'second operation reference');
    check(app.state.checkoutReference === 'ref-2', 'no-sale status keeps second key');
    check(cartText() === 'p-30x1', 'second cart preserved');
    app.setPayment('card', __paymentButton('card'));
    check(app.state.paymentMethod === 'card', 'payment method changed to card');
    await app.confirmOrder();
    check(__server.conflicts === 1, 'changed payment method conflicts');
    check(__server.orders.length === 2, 'conflict adds no extra record');
    check(app.state.receiptFor === original.id, 'conflict does not replace the last receipt');
    check(cartText() === 'p-30x1', 'conflict preserves the cart');
    check(app.state.pendingOrder === null, 'conflict is not pending');
    check(app.state.checkoutReference === null, 'conflict invalidates the reused key for the next purchase');

    // Sandbox server fixture also proves identical replay and changed item conflict.
    var originalBody = {
        items: [{ product_id: 'p-30', quantity: 1, unit_price: '30.00' }],
        payment_method: 'cash',
        tax: 0,
        total: 30,
        client_reference: 'ref-2'
    };
    var replay = await app.api('/api/pos/orders', { method: 'POST', body: JSON.stringify(originalBody) });
    check(replay.id === second.id, 'identical reference/basket returns original order');
    check(__server.orders.length === 2 && __server.duplicateReplays === 1, 'replay creates no record');
    var changedItem = {
        items: [{ product_id: 'p-15', quantity: 2, unit_price: '15.00' }],
        payment_method: 'cash',
        tax: 0,
        total: 30,
        client_reference: 'ref-2'
    };
    var conflictStatus = 0;
    try {
        await app.api('/api/pos/orders', { method: 'POST', body: JSON.stringify(changedItem) });
    } catch (error) {
        conflictStatus = error && Number(error.status);
        check(error && error.code === 'pos-reference-conflict', 'changed item reports typed conflict');
    }
    check(conflictStatus === 409, 'changed item conflict is 409');
    check(__server.orders.length === 2 && __server.conflicts === 2, 'changed item conflict adds no record');
};

globalThis.__scenarios.unavailable_confirmation_recovers = async function () {
    var app = globalThis.PosApp;
    app.init();
    await flush();

    app.addToCart('p-30');
    __server.postRejectBeforeInsert = 1;
    __server.statusFailures = 1;
    await app.confirmOrder();
    check(__server.orders.length === 0, 'sandbox store has no order yet');
    check(cartText() === 'p-30x1', 'ordinary cart remains in memory');
    check(app.state.pendingOrder !== null, 'pending attempt remains tracked');
    check(app.state.checkoutReference === 'ref-1', 'checkout reference remains stable');
    check(app.state.receiptFor === null && __els['pos-receipt'].hidden, 'sale stays unconfirmed');
    check(__els['pos-live-status'].textContent.indexOf('preserved') >= 0, 'status explains cart preservation');

    var stored = storedRecovery();
    check(stored && stored.cart && stored.cart.length === 1 && stored.cart[0].id === 'p-30', 'cart persisted');
    check(stored.checkoutReference === 'ref-1', 'reference persisted for recovery');
    check(stored.pendingOrder && stored.pendingOrder.order.client_reference === 'ref-1', 'pending snapshot persisted');

    // Pending cart is locked against edits, payment changes and sample mode.
    app.addToCart('p-15');
    app.removeFromCart('p-30');
    app.setPayment('card', __paymentButton('card'));
    app.toggleSampleMode();
    check(cartText() === 'p-30x1', 'pending cart cannot be edited');
    check(app.state.paymentMethod === 'cash', 'pending payment method cannot change');
    check(app.state.sampleMode === false, 'sample mode cannot start over a pending sale');

    // Reload simulation: same session storage into an empty in-memory app state.
    app.state.cart = [];
    app.state.pendingOrder = null;
    app.state.checkoutReference = null;
    __server.statusFailures = 1;
    app.restoreCart();
    await flush();
    check(cartText() === 'p-30x1', 'reload restores the ordinary cart');
    check(app.state.pendingOrder && app.state.pendingOrder.order.client_reference === 'ref-1', 'reload restores pending attempt');
    check(app.state.checkoutReference === 'ref-1', 'reload restores the reference');
    check(__els['pos-receipt'].hidden, 'reloaded sale remains unconfirmed');
    check(storedRecovery().pendingOrder && storedRecovery().pendingOrder.order.client_reference === 'ref-1', 'reload keeps storage intact while status is unavailable');

    // Once status is available it reports no order; the retry keeps the key and creates one order.
    await app.checkSaleStatus();
    check(app.state.pendingOrder === null, 'no-sale status clears pending marker');
    check(cartText() === 'p-30x1', 'no-sale status keeps the restored cart');
    check(app.state.checkoutReference === 'ref-1', 'no-sale status keeps the restored key');
    await app.confirmOrder();
    check(__server.orders.length === 1, 'recoverable cart retries into one order');
    check(__server.orders[0].client_reference === 'ref-1', 'retry keeps original reference');
    check(app.state.receiptFor === __server.orders[0].id, 'retry shows its receipt');
    check(app.state.cart.length === 0, 'confirmed retry clears the cart');
};

globalThis.__scenarios.late_results_cannot_clear_edited_or_sample_cart = async function () {
    var app = globalThis.PosApp;
    app.init();
    await flush();

    // Seed a confirmed order so a real matching response exists for the late lookup.
    app.addToCart('p-5');
    await app.confirmOrder();
    var seed = __server.orders[0];
    app.state.receiptFor = null;
    __els['pos-receipt'].hidden = true;
    __els['pos-receipt'].innerHTML = '';

    // A delayed status response for a cart that was edited while waiting.
    app.state.cart = [{ id: 'p-30', name: 'Thirty dollar item', price: 30, qty: 1 }];
    app.state.checkoutReference = 'ref-late-edit';
    var pendingEdit = {
        order: {
            items: [{ product_id: 'p-30', quantity: 1, unit_price: '30.00' }],
            payment_method: 'cash',
            tax: 0,
            total: 30,
            client_reference: 'ref-late-edit'
        },
        at: 1
    };
    app.state.pendingOrder = pendingEdit;
    __server.orders.push({
        id: 'ord-late-edit',
        items: pendingEdit.order.items.slice(),
        tax: 0,
        total: 30,
        status: 'completed',
        stock_committed: true,
        payment_method: 'cash',
        client_reference: 'ref-late-edit',
        created_at: '2026-12-17T00:00:00Z',
        branch_id: 'branch-a'
    });
    var editGate = deferred();
    __server.getOrdersHandler = function () { return editGate.promise; };
    var editLookup = app.checkSaleStatus();
    await flush();
    check(requestsTo('GET', '/api/pos/orders?client_reference=ref-late-edit').length >= 1, 'late edit lookup uses exact reference');
    app.state.cart.push({ id: 'p-15', name: 'Fifteen dollar item', price: 15, qty: 1 });
    editGate.resolve(makeResponse(200, [__server.orders[__server.orders.length - 1]]));
    await editLookup;
    await flush();
    check(cartText() === 'p-30x1,p-15x1', 'late result cannot clear an edited cart');
    check(app.state.receiptFor === null && __els['pos-receipt'].hidden, 'edited cart stays unconfirmed');
    check(app.state.pendingOrder === pendingEdit, 'edited cart keeps its pending marker');

    // A delayed status response for a cart that became a sample cart.
    app.state.cart = [{ id: 'p-30', name: 'Thirty dollar item', price: 30, qty: 1 }];
    app.state.pendingOrder = {
        order: {
            items: [{ product_id: 'p-30', quantity: 1, unit_price: '30.00' }],
            payment_method: 'cash',
            tax: 0,
            total: 30,
            client_reference: 'ref-late-edit'
        },
        at: 2
    };
    app.state.checkoutReference = 'ref-late-edit';
    var sampleGate = deferred();
    __server.getOrdersHandler = function () { return sampleGate.promise; };
    var sampleLookup = app.checkSaleStatus();
    await flush();
    app.state.sampleMode = true;
    app.state.cart = [{ id: 'sample-1', name: 'Sample product 1', price: 9.9, qty: 1, sample: true }];
    app.state.checkoutReference = null;
    sampleGate.resolve(makeResponse(200, [__server.orders[__server.orders.length - 1]]));
    await sampleLookup;
    await flush();
    check(app.state.sampleMode === true, 'sample mode stays active');
    check(cartText() === 'sample-1x1', 'late result cannot clear a sample cart');
    check(app.state.receiptFor === null && __els['pos-receipt'].hidden, 'sample cart stays unconfirmed');
    app.markSold(seed.id, seed);
    check(cartText() === 'sample-1x1', 'markSold refuses to clear sample provenance');

    // Stale status from an earlier attempt cannot clear the newer pending cart.
    app.state.sampleMode = false;
    app.state.cart = [{ id: 'p-5', name: 'Five dollar item', price: 5, qty: 1 }];
    var pendingA = {
        order: {
            items: [{ product_id: 'p-5', quantity: 1, unit_price: '5.00' }],
            payment_method: 'cash',
            tax: 0,
            total: 5,
            client_reference: 'ref-stale'
        },
        at: 3
    };
    app.state.pendingOrder = pendingA;
    app.state.checkoutReference = 'ref-stale';
    var gateA = deferred();
    __server.getOrdersHandler = function () { return gateA.promise; };
    var callA = app.checkSaleStatus();
    await flush();
    var pendingB = {
        order: {
            items: [{ product_id: 'p-5', quantity: 1, unit_price: '5.00' }],
            payment_method: 'cash',
            tax: 0,
            total: 5,
            client_reference: 'ref-fresh'
        },
        at: 4
    };
    app.state.pendingOrder = pendingB;
    app.state.checkoutReference = 'ref-fresh';
    var gateB = deferred();
    __server.getOrdersHandler = function () { return gateB.promise; };
    var callB = app.checkSaleStatus();
    await flush();
    __server.orders.push({
        id: 'ord-stale',
        items: pendingA.order.items.slice(),
        tax: 0,
        total: 5,
        status: 'completed',
        stock_committed: true,
        payment_method: 'cash',
        client_reference: 'ref-stale',
        created_at: '2026-12-17T00:00:00Z',
        branch_id: 'branch-a'
    });
    gateA.resolve(makeResponse(200, [__server.orders[__server.orders.length - 1]]));
    await callA;
    await flush();
    check(cartText() === 'p-5x1', 'stale status cannot clear the newer cart');
    check(app.state.receiptFor === null && __els['pos-receipt'].hidden, 'stale status does not confirm');
    check(app.state.pendingOrder === pendingB, 'stale status keeps the newer pending attempt');
    var freshOrder = {
        id: 'ord-fresh',
        items: pendingB.order.items.slice(),
        tax: 0,
        total: 5,
        status: 'completed',
        stock_committed: true,
        payment_method: 'cash',
        client_reference: 'ref-fresh',
        created_at: '2026-12-17T00:00:00Z',
        branch_id: 'branch-a'
    };
    __server.orders.push(freshOrder);
    gateB.resolve(makeResponse(200, [freshOrder]));
    await callB;
    await flush();
    check(app.state.receiptFor === 'ord-fresh', 'current status confirms the fresh attempt');
    check(app.state.cart.length === 0, 'only the fresh confirmed sale clears the cart');
};

void 0;
