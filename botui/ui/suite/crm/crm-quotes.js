/* #2015 — Quotes & Orders tab.
 *
 * These two read-only lists were the only capability of the standalone "Sales"
 * app, which duplicated the CRM surface (same tabs, same title "Sales CRM").
 * The app is gone; canonical `/api/crm/*` now serves this data (#2540). */
"use strict";
(function () {
    var loaded = false;

    // POSTs need `Content-Type: application/json`; `authHeaders` merges an
    // object, so requesting JSON must pass one (#3077 — a bare true sent no
    // header, the create dialog answered 415 and the failure was silent).
    function headers(json) {
        var extra = json ? { 'Content-Type': 'application/json' } : {};
        return window.authHeaders ? window.authHeaders(extra) : extra;
    }

    function esc(value) {
        return String(value == null ? '' : value).replace(/[&<>"']/g, function (c) {
            return ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c];
        });
    }

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    // #2092 — money and dates follow the active locale; the currency comes
    // from the record (ISO payloads stay untouched).
    function money(value, currency) {
        var n = parseFloat(value);
        if (!isFinite(n)) return '-';
        if (window.i18n && window.i18n.formatCurrency) {
            return esc(window.i18n.formatCurrency(n, currency || 'USD'));
        }
        return esc(n.toFixed(2));
    }

    function day(value) {
        if (value == null || value === '') return '-';
        if (window.i18n && window.i18n.formatDate) {
            return esc(
                window.i18n.formatDate(value, {
                    year: 'numeric',
                    month: 'short',
                    day: 'numeric',
                }),
            );
        }
        return esc(String(value).slice(0, 10));
    }

    function items(data) {
        if (Array.isArray(data)) return data;
        if (data && Array.isArray(data.items)) return data.items;
        return [];
    }

    function fill(tbodyId, rows, emptyText, cols, render) {
        var tbody = document.getElementById(tbodyId);
        if (!tbody) return;
        if (!rows.length) {
            tbody.innerHTML = '<tr><td colspan="' + cols + '">' + emptyText + '</td></tr>';
            return;
        }
        tbody.innerHTML = rows.map(render).join('');
    }

    /* #3077 — approval is what raises the billing invoice for the linked deal,
       so the status cell carries the action until the document is approved. */
    function statusCell(status, kind, id) {
        var value = esc(status || 'draft');
        if (status === 'approved') {
            return '<span class="crm-status">' + t('crm-approved', 'Approved') + '</span>';
        }
        return value + ' <button type="button" class="crm-form-btn secondary crm-approve"' +
            ' data-kind="' + kind + '" data-id="' + esc(id) + '">' +
            t('crm-approve', 'Approve') + '</button>';
    }

    function approve(kind, id, button) {
        if (!kind || !id) return;
        button.disabled = true;
        fetch('/api/crm/' + kind + '/' + encodeURIComponent(id) + '/approve', {
            method: 'POST',
            headers: headers(true),
        })
            .then(function (res) {
                if (!res.ok) throw new Error('HTTP ' + res.status);
                return res.json();
            })
            .then(function (data) {
                var item = (data && data.item) || {};
                var cell = button.parentNode;
                // Show the invoice number: it is the reconciliation evidence
                // both users compare against the Billing dashboard.
                cell.textContent = t('crm-approved', 'Approved') +
                    (item.invoice_number ? ' · ' + item.invoice_number : '');
                cell.setAttribute('data-invoice-id', item.invoice_id || '');
                loaded = false;
            })
            .catch(function (error) {
                console.error('approve failed', error);
                button.disabled = false;
                button.textContent = t('crm-approve-failed', 'Approve failed');
            });
    }

    if (!window.__gbCrmApproveWired) {
        window.__gbCrmApproveWired = true;
        document.addEventListener('click', function (event) {
            var target = event.target;
            var button = target && target.closest ? target.closest('.crm-approve') : null;
            if (!button) return;
            event.preventDefault();
            approve(button.getAttribute('data-kind'), button.getAttribute('data-id'), button);
        });
    }

    function loadOne(url, tbodyId, emptyText, errorText, cols, render) {
        return fetch(url, { headers: headers() })
            .then(function (res) {
                if (!res.ok) throw new Error('HTTP ' + res.status);
                return res.json();
            })
            .then(function (data) {
                fill(tbodyId, items(data), emptyText, cols, render);
            })
            .catch(function () {
                fill(tbodyId, [], errorText, cols, render);
                // Allow the next tab click to retry (the request may have
                // failed before the session was ready).
                loaded = false;
            });
    }

    /* #3077 — a quote is raised from a deal, so the form offers the pipeline
       and carries the deal/contact/account ids into the created document. */
    var dealsById = {};

    function field(label, input) {
        var group = document.createElement('div');
        group.className = 'crm-form-group';
        var name = document.createElement('label');
        name.className = 'crm-form-label';
        name.textContent = label;
        group.appendChild(name);
        group.appendChild(input);
        return group;
    }

    function input(type, name) {
        var el = document.createElement('input');
        el.type = type;
        el.name = name;
        el.className = 'crm-form-input';
        return el;
    }

    function buildForm() {
        var form = document.createElement('form');
        form.id = 'crm-quote-form';
        form.className = 'crm-form';
        form.hidden = true;

        var deal = document.createElement('select');
        deal.className = 'crm-form-select';
        deal.name = 'deal_id';
        var none = document.createElement('option');
        none.value = '';
        none.textContent = t('crm-quote-no-deal', 'No deal');
        deal.appendChild(none);
        fetch('/api/crm/opportunities', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : { items: [] }; })
            .then(function (data) {
                items(data).forEach(function (d) {
                    if (!d || !d.id) return;
                    dealsById[d.id] = d;
                    var option = document.createElement('option');
                    option.value = d.id;
                    option.textContent = d.name || d.title || d.id;
                    deal.appendChild(option);
                });
            })
            .catch(function () { /* the select keeps "No deal" */ });

        var customer = input('text', 'customer');
        var title = input('text', 'title');
        var amount = input('number', 'amount');
        amount.step = '0.01';
        amount.min = '0';
        var valid = input('date', 'valid_until');

        /* #3077 — a quote line comes from the Products catalog when one is
           picked; the API resolves unit price, currency and tax server-side. */
        var product = document.createElement('select');
        product.className = 'crm-form-select';
        product.name = 'product_id';
        var noProduct = document.createElement('option');
        noProduct.value = '';
        noProduct.textContent = t('crm-quote-no-product', 'No catalog product');
        product.appendChild(noProduct);
        var unitPrices = {};
        fetch('/api/products/items?limit=100', { headers: headers() })
            .then(function (res) { return res.ok ? res.json() : []; })
            .then(function (data) {
                items(data).forEach(function (p) {
                    if (!p || !p.id) return;
                    unitPrices[p.id] = p.price;
                    var option = document.createElement('option');
                    option.value = p.id;
                    option.textContent = (p.name || p.sku || p.id) +
                        (p.price != null ? ' — ' + p.price : '');
                    product.appendChild(option);
                });
            })
            .catch(function () { /* the select keeps "No catalog product" */ });

        product.addEventListener('change', function () {
            var price = unitPrices[product.value];
            if (price != null && price !== '') amount.value = price;
        });

        deal.addEventListener('change', function () {
            var picked = dealsById[deal.value];
            if (!picked) return;
            title.value = title.value || picked.name || picked.title || '';
            amount.value = amount.value || (picked.value != null ? picked.value : '');
            customer.value = customer.value || picked.contact_id || '';
        });

        var actions = document.createElement('div');
        actions.className = 'crm-form-actions';
        var cancel = document.createElement('button');
        cancel.type = 'button';
        cancel.className = 'crm-form-btn secondary';
        cancel.textContent = t('action-cancel', 'Cancel');
        cancel.addEventListener('click', function () {
            form.hidden = true;
            form.reset();
        });
        var submit = document.createElement('button');
        submit.type = 'submit';
        submit.className = 'crm-form-btn primary';
        submit.textContent = t('action-create', 'Create');
        actions.appendChild(cancel);
        actions.appendChild(submit);

        form.appendChild(field(t('crm-quote-product', 'Product'), product));
        form.appendChild(field(t('crm-quote-from-deal', 'Deal'), deal));
        form.appendChild(field(t('crm-col-customer', 'Customer'), customer));
        form.appendChild(field(t('label-name', 'Name'), title));
        form.appendChild(field(t('crm-col-value', 'Value'), amount));
        form.appendChild(field(t('crm-col-valid-until', 'Valid until'), valid));
        form.appendChild(actions);

        form.addEventListener('submit', function (event) {
            event.preventDefault();
            var picked = dealsById[deal.value] || {};
            fetch('/api/crm/quotes', {
                method: 'POST',
                headers: headers(true),
                body: JSON.stringify({
                    deal_id: deal.value || null,
                    product_id: product.value || null,
                    contact_id: picked.contact_id || null,
                    account_id: picked.account_id || null,
                    customer: customer.value || picked.contact_id || '',
                    title: title.value || '',
                    amount: amount.value || '0',
                    valid_until: valid.value || null,
                }),
            })
                .then(function (res) {
                    if (!res.ok) throw new Error('HTTP ' + res.status);
                    form.reset();
                    form.hidden = true;
                    loaded = false;
                    load();
                })
                .catch(function (error) {
                    console.error('quote create failed', error);
                });
        });
        return form;
    }

    function wireCreate() {
        var button = document.getElementById('crm-quote-new-btn');
        var view = document.getElementById('crm-quotes-view');
        if (!button || !view || document.getElementById('crm-quote-form')) return;
        var form = buildForm();
        view.insertBefore(form, view.querySelector('.crm-table'));
        button.addEventListener('click', function () {
            form.hidden = !form.hidden;
            if (!form.hidden) form.querySelector('input[name="title"]').focus();
        });
    }

    function load() {
        if (loaded) return;
        loaded = true;
        loadOne('/api/crm/quotes', 'crm-quotes-body', t('crm-quotes-empty', 'No quotes yet'), t('crm-quotes-error', 'Could not load quotes.'), 6, function (q) {
            return '<tr' + (q.deal_id ? ' data-deal-id="' + esc(q.deal_id) + '"' : '') + '>' +
                '<td>' + esc(q.quote_number || q.id) + '</td>' +
                '<td>' + esc(q.title || '-') + (q.product_name ? ' · ' + esc(q.product_name) : '') + '</td>' +
                '<td>' + esc(q.customer || '-') + '</td>' +
                '<td>' + money(q.amount, q.currency) + '</td>' +
                '<td>' + day(q.valid_until) + '</td>' +
                '<td>' + statusCell(q.status, 'quotes', q.id) + '</td>' +
                '</tr>';
        });
        wireCreate();
        loadOne('/api/crm/orders', 'crm-orders-body', t('crm-orders-empty', 'No orders yet'), t('crm-orders-error', 'Could not load orders.'), 6, function (o) {
            return '<tr>' +
                '<td>' + esc(o.order_number || o.id) + '</td>' +
                '<td>' + esc(o.customer || '-') + (o.product_name ? ' · ' + esc(o.product_name) : '') + '</td>' +
                '<td>' + esc(o.items != null ? o.items : '-') + '</td>' +
                '<td>' + money(o.total, o.currency) + '</td>' +
                '<td>' + statusCell(o.status, 'orders', o.id) + '</td>' +
                '<td>' + day(o.delivery) + '</td>' +
                '</tr>';
        });
    }

    /* #2015 — deep-link entry (`openDeepLink("sales")` and old
       `/suite/sales/sales.html` bookmarks land on the CRM quotes tab). */
    function activate() {
        var tab = document.querySelector('.crm-tab[data-view="quotes"]');
        if (!tab) return;
        tab.click();
        load();
    }

    window.gbCrmQuotes = { load: load, activate: activate };

    // CRM is injected as an HTMX fragment, so DOMContentLoaded has already
    // fired by the time this module runs — wire up immediately.
    function wantedView() {
        var params = window.__gbAppParams__ || {};
        var view = params.view;
        if (!view) {
            try {
                view = new URLSearchParams(window.location.search).get('view');
            } catch (e) { view = null; }
        }
        if (!view && (params.record === 'quote' || params.record === 'order')) {
            view = 'quotes';
        }
        return view;
    }

    var tab = document.querySelector('.crm-tab[data-view="quotes"]');
    if (tab) tab.addEventListener('click', load);
    if (wantedView() === 'quotes') activate();

    document.addEventListener('gb:deep-link', function (event) {
        var params = (event && event.detail && event.detail.params) || {};
        if (params.view === 'quotes' || params.record === 'quote' || params.record === 'order') {
            activate();
        }
    });
})();
