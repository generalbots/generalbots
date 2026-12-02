/* #3077 — the create form for the two billable documents.
 *
 * A quote is raised from a deal, and so is the order that gets invoiced. One
 * form serves both: it offers the pipeline, carries the deal/contact/account
 * ids into the created document, and lets the API inherit amount, currency and
 * tax from the deal or the catalog product. Before this file the orders table
 * was read-only, so the only way to obtain an order was an API call.
 *
 * The tab owns the lists and the approval; this module owns creation and asks
 * the tab to reload through `onCreated`, so neither file carries both jobs. */
"use strict";
(function () {
    var dealsById = {};
    var formKind = 'quotes';
    var refs = {};
    var onCreated = function () {};

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    // `authHeaders` merges an object; JSON bodies need the explicit header
    // (#3077 — a bare `true` produced a 415 the dialog never showed).
    function headers(json) {
        var extra = json ? { 'Content-Type': 'application/json' } : {};
        return window.authHeaders ? window.authHeaders(extra) : extra;
    }

    function items(data) {
        if (Array.isArray(data)) return data;
        if (data && Array.isArray(data.items)) return data.items;
        return [];
    }

    function failure(res) {
        return res.text().then(function (text) {
            throw new Error((text && text.trim()) || 'HTTP ' + res.status);
        });
    }

    function field(labelText, control) {
        var group = document.createElement('div');
        group.className = 'crm-form-group';
        var name = document.createElement('label');
        name.className = 'crm-form-label';
        name.textContent = labelText;
        group.appendChild(name);
        group.appendChild(control);
        return group;
    }

    function input(type, name) {
        var el = document.createElement('input');
        el.type = type;
        el.name = name;
        el.className = 'crm-form-input';
        return el;
    }

    function select(name) {
        var el = document.createElement('select');
        el.name = name;
        el.className = 'crm-form-select';
        return el;
    }

    function option(value, label) {
        var el = document.createElement('option');
        el.value = value;
        el.textContent = label;
        return el;
    }

    function setLabel(group, text) {
        var label = group ? group.querySelector('.crm-form-label') : null;
        if (label) label.textContent = text;
    }

    function dealOptions(deal) {
        deal.appendChild(option('', t('crm-quote-no-deal', 'No deal')));
        fetch('/api/crm/opportunities', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : { items: [] }; })
            .then(function (data) {
                items(data).forEach(function (d) {
                    if (!d || !d.id) return;
                    dealsById[d.id] = d;
                    deal.appendChild(option(d.id, d.name || d.title || d.id));
                });
            })
            .catch(function () { /* the select keeps "No deal" */ });
    }

    function productOptions(product, unitPrices) {
        product.appendChild(option('', t('crm-quote-no-product', 'No catalog product')));
        fetch('/api/products/items?limit=100', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : []; })
            .then(function (data) {
                items(data).forEach(function (p) {
                    if (!p || !p.id) return;
                    unitPrices[p.id] = p.price;
                    product.appendChild(option(p.id, (p.name || p.sku || p.id) +
                        (p.price != null ? ' — ' + p.price : '')));
                });
            })
            .catch(function () { /* the select keeps "No catalog product" */ });
    }

    function submit(form, body, error) {
        error.hidden = true;
        fetch('/api/crm/' + formKind, {
            method: 'POST',
            headers: headers(true),
            body: JSON.stringify(body),
        })
            .then(function (res) {
                if (!res.ok) return failure(res);
                form.reset();
                form.hidden = true;
                onCreated();
            })
            .catch(function (failed) {
                console.error('document create failed', failed);
                error.textContent = t(
                    'crm-order-create-failed',
                    'Could not create the document.'
                ) + (failed && failed.message ? ' ' + failed.message : '');
                error.hidden = false;
            });
    }

    function payload(ref) {
        var picked = dealsById[ref.deal.value] || {};
        var body = {
            deal_id: ref.deal.value || null,
            product_id: ref.product.value || null,
            contact_id: picked.contact_id || null,
            account_id: picked.account_id || null,
            customer: ref.customer.value || picked.contact_id || '',
        };
        if (formKind === 'quotes') {
            body.title = ref.name.value || '';
            body.amount = ref.amount.value || '0';
            body.valid_until = ref.valid.value || null;
        } else {
            body.delivery = ref.name.value || '';
            body.total = ref.amount.value || '0';
            body.items = parseInt(ref.quantity.value, 10) || 1;
        }
        return body;
    }

    function build() {
        var form = document.createElement('form');
        form.id = 'crm-document-form';
        form.className = 'crm-form';
        form.hidden = true;

        var deal = select('deal_id');
        dealOptions(deal);
        var product = select('product_id');
        var unitPrices = {};
        productOptions(product, unitPrices);

        var customer = input('text', 'customer');
        var name = input('text', 'title');
        var amount = input('number', 'amount');
        amount.step = '0.01';
        amount.min = '0';
        var quantity = input('number', 'items');
        quantity.min = '1';
        quantity.value = '1';
        quantity.defaultValue = '1';
        var valid = input('date', 'valid_until');

        product.addEventListener('change', function () {
            var price = unitPrices[product.value];
            if (price != null && price !== '') amount.value = price;
        });
        deal.addEventListener('change', function () {
            var picked = dealsById[deal.value];
            if (!picked) return;
            name.value = name.value || picked.name || picked.title || '';
            amount.value = amount.value || (picked.value != null ? picked.value : '');
            customer.value = customer.value || picked.contact_id || '';
        });

        var nameGroup = field(t('label-name', 'Name'), name);
        var itemsGroup = field(t('crm-col-items', 'Items'), quantity);
        var amountGroup = field(t('crm-col-value', 'Value'), amount);
        var validGroup = field(t('crm-col-valid-until', 'Valid until'), valid);

        var error = document.createElement('p');
        error.className = 'crm-form-error';
        error.setAttribute('role', 'status');
        error.setAttribute('aria-live', 'polite');
        error.hidden = true;

        var actions = document.createElement('div');
        actions.className = 'crm-form-actions';
        var cancel = document.createElement('button');
        cancel.type = 'button';
        cancel.className = 'crm-form-btn secondary';
        cancel.textContent = t('action-cancel', 'Cancel');
        cancel.addEventListener('click', function () {
            form.hidden = true;
            form.reset();
            error.hidden = true;
        });
        var create = document.createElement('button');
        create.type = 'submit';
        create.className = 'crm-form-btn primary';
        create.textContent = t('action-create', 'Create');
        actions.appendChild(cancel);
        actions.appendChild(create);

        form.appendChild(field(t('crm-quote-product', 'Product'), product));
        form.appendChild(field(t('crm-quote-from-deal', 'Deal'), deal));
        form.appendChild(field(t('crm-col-customer', 'Customer'), customer));
        form.appendChild(nameGroup);
        form.appendChild(itemsGroup);
        form.appendChild(amountGroup);
        form.appendChild(validGroup);
        form.appendChild(error);
        form.appendChild(actions);

        refs = {
            form: form,
            deal: deal,
            product: product,
            customer: customer,
            name: name,
            nameGroup: nameGroup,
            itemsGroup: itemsGroup,
            amount: amount,
            amountGroup: amountGroup,
            quantity: quantity,
            valid: valid,
            validGroup: validGroup,
            error: error,
        };
        form.addEventListener('submit', function (event) {
            event.preventDefault();
            submit(form, payload(refs), error);
        });
        return form;
    }

    /* The form is shown next to the table it creates rows for (quotes first,
       orders second), so an order is never minted under the quotes heading. */
    function show(kind) {
        var view = document.getElementById('crm-quotes-view');
        var form = refs.form;
        if (!view || !form) return;
        formKind = kind;
        var orders = kind === 'orders';
        setLabel(refs.nameGroup, orders
            ? t('crm-col-delivery', 'Delivery')
            : t('label-name', 'Name'));
        setLabel(refs.amountGroup, orders
            ? t('crm-col-total', 'Total')
            : t('crm-col-value', 'Value'));
        refs.itemsGroup.hidden = !orders;
        refs.validGroup.hidden = orders;
        refs.error.hidden = true;
        var table = view.querySelectorAll('.crm-table')[orders ? 1 : 0];
        if (table) view.insertBefore(form, table);
        form.hidden = false;
        refs.name.focus();
    }

    function orderButton(quoteButton) {
        var existing = document.getElementById('crm-order-new-btn');
        if (existing) return existing;
        var button = document.createElement('button');
        button.type = 'button';
        button.id = 'crm-order-new-btn';
        button.className = 'crm-form-btn secondary';
        button.setAttribute('data-i18n', 'crm-order-new');
        button.textContent = t('crm-order-new', 'New order');
        quoteButton.insertAdjacentElement('afterend', button);
        return button;
    }

    function wire(options) {
        var quoteButton = document.getElementById('crm-quote-new-btn');
        var view = document.getElementById('crm-quotes-view');
        if (!quoteButton || !view || document.getElementById('crm-document-form')) return;
        onCreated = (options && options.onCreated) || onCreated;
        var form = build();
        view.insertBefore(form, view.querySelector('.crm-table'));
        var orders = orderButton(quoteButton);
        quoteButton.addEventListener('click', function () { show('quotes'); });
        if (orders) orders.addEventListener('click', function () { show('orders'); });
    }

    window.gbCrmDocForm = { wire: wire };
})();
