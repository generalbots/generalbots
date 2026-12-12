"use strict";
(function () {
    var dealsById = {};
    var formKind = 'quotes';
    var refs = {};
    var onCreated = function () {};

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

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
        group.className = 'xrm-form-group';
        var name = document.createElement('label');
        name.className = 'xrm-form-label';
        name.textContent = labelText;
        group.appendChild(name);
        group.appendChild(control);
        return group;
    }

    function input(type, name) {
        var el = document.createElement('input');
        el.type = type;
        el.name = name;
        el.className = 'xrm-form-input';
        return el;
    }

    function select(name) {
        var el = document.createElement('select');
        el.name = name;
        el.className = 'xrm-form-select';
        return el;
    }

    function option(value, label) {
        var el = document.createElement('option');
        el.value = value;
        el.textContent = label;
        return el;
    }

    function setLabel(group, text) {
        var label = group ? group.querySelector('.xrm-form-label') : null;
        if (label) label.textContent = text;
    }

    function dealOptions(deal) {
        deal.appendChild(option('', t('xrm-quote-no-deal', 'No deal')));
        fetch('/api/xrm/opportunities', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : { items: [] }; })
            .then(function (data) {
                items(data).forEach(function (d) {
                    if (!d || !d.id) return;
                    dealsById[d.id] = d;
                    deal.appendChild(option(d.id, d.name || d.title || d.id));
                });
            })
            .catch(function () {   });
    }

    function productOptions(product, unitPrices) {
        product.appendChild(option('', t('xrm-quote-no-product', 'No catalog product')));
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
            .catch(function () {   });
    }

    function submit(form, body, error) {
        error.hidden = true;
        fetch('/api/xrm/' + formKind, {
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
                    'xrm-order-create-failed',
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
        form.id = 'xrm-document-form';
        form.className = 'xrm-form';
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
        var itemsGroup = field(t('xrm-col-items', 'Items'), quantity);
        var amountGroup = field(t('xrm-col-value', 'Value'), amount);
        var validGroup = field(t('xrm-col-valid-until', 'Valid until'), valid);

        var error = document.createElement('p');
        error.className = 'xrm-form-error';
        error.setAttribute('role', 'status');
        error.setAttribute('aria-live', 'polite');
        error.hidden = true;

        var actions = document.createElement('div');
        actions.className = 'xrm-form-actions';
        var cancel = document.createElement('button');
        cancel.type = 'button';
        cancel.className = 'xrm-form-btn secondary';
        cancel.textContent = t('action-cancel', 'Cancel');
        cancel.addEventListener('click', function () {
            form.hidden = true;
            form.reset();
            error.hidden = true;
        });
        var create = document.createElement('button');
        create.type = 'submit';
        create.className = 'xrm-form-btn primary';
        create.textContent = t('action-create', 'Create');
        actions.appendChild(cancel);
        actions.appendChild(create);

        form.appendChild(field(t('xrm-quote-product', 'Product'), product));
        form.appendChild(field(t('xrm-quote-from-deal', 'Deal'), deal));
        form.appendChild(field(t('xrm-col-customer', 'Customer'), customer));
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

    function show(kind) {
        var view = document.getElementById('xrm-quotes-view');
        var form = refs.form;
        if (!view || !form) return;
        formKind = kind;
        var orders = kind === 'orders';
        setLabel(refs.nameGroup, orders
            ? t('xrm-col-delivery', 'Delivery')
            : t('label-name', 'Name'));
        setLabel(refs.amountGroup, orders
            ? t('xrm-col-total', 'Total')
            : t('xrm-col-value', 'Value'));
        refs.itemsGroup.hidden = !orders;
        refs.validGroup.hidden = orders;
        refs.error.hidden = true;
        var table = view.querySelectorAll('.xrm-table')[orders ? 1 : 0];
        if (table) view.insertBefore(form, table);
        form.hidden = false;
        refs.name.focus();
    }

    function orderButton(quoteButton) {
        var existing = document.getElementById('xrm-order-new-btn');
        if (existing) return existing;
        var button = document.createElement('button');
        button.type = 'button';
        button.id = 'xrm-order-new-btn';
        button.className = 'xrm-form-btn secondary';
        button.setAttribute('data-i18n', 'xrm-order-new');
        button.textContent = t('xrm-order-new', 'New order');
        quoteButton.insertAdjacentElement('afterend', button);
        return button;
    }

    function wire(options) {
        var quoteButton = document.getElementById('xrm-quote-new-btn');
        var view = document.getElementById('xrm-quotes-view');
        if (!quoteButton || !view || document.getElementById('xrm-document-form')) return;
        onCreated = (options && options.onCreated) || onCreated;
        var form = build();
        view.insertBefore(form, view.querySelector('.xrm-table'));
        var orders = orderButton(quoteButton);
        quoteButton.addEventListener('click', function () { show('quotes'); });
        if (orders) orders.addEventListener('click', function () { show('orders'); });
    }

    window.gbXrmDocForm = { wire: wire };
})();
