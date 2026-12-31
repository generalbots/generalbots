"use strict";
(function () {
    var dealsById = {};
    var productsById = {};
    var formKind = 'quotes';
    var refs = {};
    var onCreated = function () {};
    var draftSeq = 0;
    var activeDraftId = 0;
    var pendingDraftId = 0;
    var edits = {};
    var editSources = {};
    var conflicts = {};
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
        return res.text().then(function (text) { throw new Error((text && text.trim()) || 'HTTP ' + res.status); });
    }
    function hasValue(value) {
        return value !== null && value !== undefined && value !== '';
    }
    function field(labelText, control) {
        var group = document.createElement('div');
        group.className = 'xrm-form-group';
        var name = document.createElement('label');
        name.className = 'xrm-form-label'; name.textContent = labelText;
        group.appendChild(name); group.appendChild(control);
        return group;
    }
    function input(type, name) {
        var el = document.createElement('input');
        el.type = type; el.name = name; el.className = 'xrm-form-input';
        return el;
    }
    function select(name) {
        var el = document.createElement('select');
        el.name = name; el.className = 'xrm-form-select';
        return el;
    }
    function option(value, label) {
        var el = document.createElement('option');
        el.value = value; el.textContent = label;
        return el;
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
    function productOptions(product) {
        product.appendChild(option('', t('xrm-quote-no-product', 'No catalog product')));
        fetch('/api/products/items?limit=100&is_active=true', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : []; })
            .then(function (data) {
                items(data).forEach(function (p) {
                    if (!p || !p.id || p.is_active === false) return;
                    productsById[p.id] = p;
                    product.appendChild(option(p.id, (p.name || p.sku || p.id) +
                        (p.price != null ? ' — ' + p.price : '')));
                });
            })
            .catch(function () {   });
    }
    function selectedDeal() {
        return dealsById[refs.deal.value] || null;
    }
    function selectedProduct() {
        return productsById[refs.product.value] || null;
    }
    function productPrice(product) {
        return product && hasValue(product.price) ? String(product.price) : '';
    }
    function dealValue(deal) {
        return deal && hasValue(deal.value) ? String(deal.value) : '';
    }
    function dealTitle(deal) {
        return deal ? (deal.name || deal.title || '') : '';
    }
    function fieldInput(fieldName) {
        if (fieldName === 'customer') return refs.customer;
        if (fieldName === 'title') return refs.title;
        return formKind === 'orders' ? refs.total : refs.amount;
    }
    function inheritedValue(fieldName) {
        var deal = selectedDeal();
        var product = selectedProduct();
        if (fieldName === 'amount') {
            var price = productPrice(product);
            return price !== '' ? price : dealValue(deal);
        }
        if (fieldName === 'customer') {
            return deal && deal.contact_id ? String(deal.contact_id) : '';
        }
        if (fieldName === 'title' && formKind === 'quotes') {
            if (product && hasValue(product.name)) return String(product.name);
            return dealTitle(deal);
        }
        return '';
    }
    function fieldSourceKey(fieldName) {
        var deal = selectedDeal();
        var product = selectedProduct();
        if (fieldName === 'amount') {
            if (productPrice(product) !== '') return 'product:' + refs.product.value;
            if (dealValue(deal) !== '') return 'deal:' + refs.deal.value;
            return 'none';
        }
        if (fieldName === 'customer') {
            return deal ? 'deal:' + refs.deal.value : 'none';
        }
        if (fieldName === 'title' && formKind === 'quotes') {
            if (product && hasValue(product.name)) return 'product:' + refs.product.value;
            if (dealTitle(deal) !== '') return 'deal:' + refs.deal.value;
            return 'none';
        }
        return 'none';
    }
    function effectiveCurrency() {
        var product = selectedProduct();
        var deal = selectedDeal();
        var raw = product && hasValue(product.currency)
            ? product.currency
            : (deal && hasValue(deal.currency) ? deal.currency : 'USD');
        var code = String(raw == null ? '' : raw).trim().toUpperCase();
        return /^[A-Z]{3}$/.test(code) ? code : 'USD';
    }
    function hasConflicts() {
        return Boolean(conflicts.customer || conflicts.title || conflicts.amount);
    }
    function clearConflictStatus() {
        if (refs.error && refs.error.getAttribute('data-kind') === 'conflict') {
            refs.error.hidden = true;
            refs.error.removeAttribute('data-kind');
        }
    }
    function showConflictError() {
        if (!refs.error) return;
        refs.error.textContent = t(
            'xrm-document-conflict',
            'Review or clear the fields changed by the previous selection before saving.'
        );
        refs.error.setAttribute('data-kind', 'conflict');
        refs.error.hidden = false;
    }
    function refreshConflictStatus() {
        if (!hasConflicts()) {
            clearConflictStatus();
            return;
        }
        if (!refs.error || refs.error.getAttribute('data-kind') !== 'server') {
            showConflictError();
        }
    }
    function syncInherited() {
        if (!refs.form) return;
        var fields = ['amount', 'customer'];
        if (formKind === 'quotes') fields.push('title');
        fields.forEach(function (name) {
            var control = fieldInput(name);
            if (!control) return;
            var key = fieldSourceKey(name);
            if (!edits[name]) control.value = inheritedValue(name);
            if (edits[name] && key !== editSources[name]) {
                conflicts[name] = true;
                control.setAttribute('aria-invalid', 'true');
            } else {
                conflicts[name] = false;
                control.removeAttribute('aria-invalid');
            }
        });
        refs.currency.value = effectiveCurrency();
        refreshConflictStatus();
    }
    function markEdited(name, value) {
        var control = fieldInput(name);
        if (!control) return;
        var blank = String(value || '').trim() === '';
        edits[name] = !blank;
        editSources[name] = blank ? '' : fieldSourceKey(name);
        conflicts[name] = false;
        control.removeAttribute('aria-invalid');
        refreshConflictStatus();
    }
    function setCreatePending(pending) {
        if (!refs.create) return;
        refs.create.disabled = pending;
        refs.create.textContent = pending
            ? t('xrm-document-saving', 'Saving…')
            : t('action-create', 'Create');
        if (pending) refs.create.setAttribute('aria-busy', 'true');
        else refs.create.removeAttribute('aria-busy');
    }
    function resetDraft() {
        if (!refs.form) return;
        refs.form.reset();
        edits = {};
        editSources = {};
        conflicts = {};
        [refs.customer, refs.title, refs.amount, refs.total, refs.delivery].forEach(function (control) {
            if (control) control.removeAttribute('aria-invalid');
        });
        refs.error.hidden = true;
        refs.error.removeAttribute('data-kind');
        refs.currency.value = 'USD';
        pendingDraftId = 0;
        activeDraftId = ++draftSeq;
        setCreatePending(false);
        syncInherited();
    }
    function focusFirstConflict() {
        var controls = [refs.customer, refs.title, refs.amount, refs.total];
        for (var i = 0; i < controls.length; i += 1) {
            if (controls[i] && controls[i].getAttribute('aria-invalid') === 'true') {
                controls[i].focus();
                return;
            }
        }
    }
    function payload(ref) {
        var picked = dealsById[ref.deal.value] || {};
        var body = {
            deal_id: ref.deal.value || null,
            product_id: ref.product.value || null,
            contact_id: picked.contact_id || null,
            account_id: picked.account_id || null,
            customer: ref.customer.value || '',
            currency: effectiveCurrency(),
        };
        if (formKind === 'quotes') {
            body.title = ref.title.value || '';
            body.amount = ref.amount.value;
            body.valid_until = ref.valid.value || null;
        } else {
            body.delivery = ref.delivery.value || '';
            body.total = ref.total.value;
            body.items = parseInt(ref.quantity.value, 10) || 1;
        }
        return body;
    }
    function submit(body, draft) {
        var error = refs.error;
        error.hidden = true;
        error.removeAttribute('data-kind');
        pendingDraftId = draft.id;
        setCreatePending(true);
        fetch('/api/xrm/' + draft.kind, {
            method: 'POST',
            headers: headers(true),
            body: JSON.stringify(body),
        })
            .then(function (res) {
                if (!res.ok) return failure(res);
                if (pendingDraftId === draft.id) {
                    pendingDraftId = 0;
                    setCreatePending(false);
                }
                if (activeDraftId === draft.id && formKind === draft.kind) {
                    resetDraft();
                    refs.form.hidden = true;
                }
                onCreated(draft.kind);
            })
            .catch(function (failed) {
                if (pendingDraftId === draft.id) {
                    pendingDraftId = 0;
                    setCreatePending(false);
                }
                if (activeDraftId !== draft.id || formKind !== draft.kind) return;
                console.error('document create failed', failed);
                error.textContent = t(
                    'xrm-order-create-failed',
                    'Could not create the document.'
                ) + (failed && failed.message ? ' ' + failed.message : '');
                error.setAttribute('data-kind', 'server');
                error.hidden = false;
            });
    }
    function build() {
        var form = document.createElement('form');
        form.id = 'xrm-document-form';
        form.className = 'xrm-form';
        form.hidden = true;
        var deal = select('deal_id');
        dealOptions(deal);
        var product = select('product_id');
        productOptions(product);
        var customer = input('text', 'customer');
        var title = input('text', 'title');
        var delivery = input('text', 'delivery');
        var amount = input('number', 'amount');
        amount.step = '0.01'; amount.min = '0';
        var total = input('number', 'total');
        total.step = '0.01'; total.min = '0';
        var quantity = input('number', 'items');
        quantity.min = '1';
        quantity.value = '1';
        quantity.defaultValue = '1';
        var valid = input('date', 'valid_until');
        var currency = input('text', 'currency');
        currency.readOnly = true;
        currency.setAttribute('aria-readonly', 'true');
        currency.value = 'USD';

        product.addEventListener('change', function () {
            syncInherited();
        });
        deal.addEventListener('change', function () {
            syncInherited();
        });
        customer.addEventListener('input', function () {
            markEdited('customer', customer.value);
        });
        title.addEventListener('input', function () {
            if (formKind === 'quotes') markEdited('title', title.value);
        });
        amount.addEventListener('input', function () {
            markEdited('amount', amount.value);
        });
        total.addEventListener('input', function () {
            markEdited('amount', total.value);
        });

        var titleGroup = field(t('xrm-col-title', 'Title'), title);
        var deliveryGroup = field(t('xrm-col-delivery', 'Delivery'), delivery);
        var itemsGroup = field(t('xrm-col-items', 'Items'), quantity);
        var amountGroup = field(t('xrm-col-value', 'Value'), amount);
        var totalGroup = field(t('xrm-col-total', 'Total'), total);
        var currencyGroup = field(t('xrm-currency', 'Currency'), currency);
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
            resetDraft();
            form.hidden = true;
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
        form.appendChild(titleGroup);
        form.appendChild(deliveryGroup);
        form.appendChild(itemsGroup);
        form.appendChild(amountGroup);
        form.appendChild(totalGroup);
        form.appendChild(currencyGroup);
        form.appendChild(validGroup);
        form.appendChild(error);
        form.appendChild(actions);

        refs = {
            form: form, deal: deal, product: product, customer: customer,
            title: title, titleGroup: titleGroup, delivery: delivery,
            deliveryGroup: deliveryGroup, itemsGroup: itemsGroup,
            amount: amount, amountGroup: amountGroup, total: total,
            totalGroup: totalGroup, currency: currency, currencyGroup: currencyGroup,
            quantity: quantity, valid: valid, validGroup: validGroup,
            error: error, create: create, cancel: cancel,
        };
        form.addEventListener('submit', function (event) {
            event.preventDefault();
            if (refs.create.disabled || pendingDraftId === activeDraftId) return;
            if (hasConflicts()) {
                showConflictError();
                focusFirstConflict();
                return;
            }
            submit(payload(refs), { id: activeDraftId, kind: formKind });
        });
        return form;
    }
    function show(kind) {
        var view = document.getElementById('xrm-quotes-view');
        var form = refs.form;
        if (!view || !form) return;
        formKind = kind;
        var orders = kind === 'orders';
        refs.titleGroup.hidden = orders;
        refs.deliveryGroup.hidden = !orders;
        refs.amountGroup.hidden = orders;
        refs.totalGroup.hidden = !orders;
        refs.itemsGroup.hidden = !orders;
        refs.validGroup.hidden = orders;
        resetDraft();
        var table = view.querySelectorAll('.xrm-table')[orders ? 1 : 0];
        if (table) view.insertBefore(form, table);
        form.hidden = false;
        if (orders) refs.delivery.focus();
        else refs.title.focus();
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
