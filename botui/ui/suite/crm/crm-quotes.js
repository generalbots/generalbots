/* #2015 — Quotes & Orders tab.
 *
 * These two read-only lists were the only capability of the standalone "Sales"
 * app, which duplicated the CRM surface (same tabs, same title "Sales CRM").
 * The app is gone; canonical `/api/crm/*` now serves this data (#2540).
 *
 * #3077 — approval is what raises the billing invoice for a won deal, so this
 * file also owns the status cell and the Approve action. Creating the
 * documents lives in `crm-document-form.js`. */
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

    /* HTTP failures carry the server's explanation (a 409 names the invoice
       that already covers the deal), so surface the body, not just the code. */
    function failure(res) {
        return res.text().then(function (text) {
            throw new Error((text && text.trim()) || 'HTTP ' + res.status);
        });
    }

    /* #3077 — approval raises the invoice for the linked deal, so the status
       cell carries the action until the document is approved. */
    function statusCell(status, kind, id) {
        var value = esc(status || 'draft');
        if (status === 'approved') {
            return '<span class="crm-status">' + t('crm-approved', 'Approved') + '</span>';
        }
        return value + ' <button type="button" class="crm-form-btn secondary crm-approve"' +
            ' data-kind="' + kind + '" data-id="' + esc(id) + '">' +
            t('crm-approve', 'Approve') + '</button>';
    }

    /* #3077 — a refusal must stay readable: the server rolls the approval back,
       so the list is reloaded from the real status and the reason is shown above
       it, instead of a row pretending to be approved with no invoice. */
    function messageSlot() {
        var view = document.getElementById('crm-quotes-view');
        if (!view) return null;
        var slot = document.getElementById('crm-quotes-message');
        if (!slot) {
            slot = document.createElement('p');
            slot.id = 'crm-quotes-message';
            slot.className = 'crm-form-error';
            slot.setAttribute('role', 'status');
            slot.setAttribute('aria-live', 'polite');
            slot.hidden = true;
            view.insertBefore(slot, view.firstChild);
        }
        return slot;
    }

    function report(text) {
        var slot = messageSlot();
        if (!slot) return;
        slot.textContent = String(text == null ? '' : text).slice(0, 240);
        slot.hidden = !slot.textContent;
    }

    function approve(kind, id, button) {
        if (!kind || !id) return;
        report('');
        button.disabled = true;
        fetch('/api/crm/' + kind + '/' + encodeURIComponent(id) + '/approve', {
            method: 'POST',
            headers: headers(true),
        })
            .then(function (res) {
                if (!res.ok) return failure(res);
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
                report(error && error.message
                    ? error.message
                    : t('crm-approve-failed', 'Approve failed'));
                // The server kept (or released) the document, so read the
                // stored status back instead of trusting this render.
                loaded = false;
                load();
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

    /* Creating a quote or an order lives in `crm-document-form.js`; the form
       asks this list to reload once the API accepted the document. */
    function wireCreate() {
        if (!window.gbCrmDocForm) return;
        window.gbCrmDocForm.wire({
            onCreated: function () {
                loaded = false;
                load();
            },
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
