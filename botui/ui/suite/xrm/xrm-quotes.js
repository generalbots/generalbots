"use strict";
(function () {
    var loaded = false;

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

    function failure(res) {
        return res.text().then(function (text) {
            throw new Error((text && text.trim()) || 'HTTP ' + res.status);
        });
    }

    function statusCell(doc, kind) {
        var status = doc.status || 'draft';
        var invoiceId = doc.invoice_id || '';
        var invoiceNumber = doc.invoice_number || '';
        if (status !== 'approved') {
            return {
                html: esc(status) + ' <button type="button" class="xrm-form-btn secondary xrm-approve"' +
                    ' data-kind="' + kind + '" data-id="' + esc(doc.id) + '">' +
                    t('xrm-approve', 'Approve') + '</button>',
                invoiceId: '',
            };
        }
        var html = '<span class="xrm-status">' + t('xrm-approved', 'Approved') +
            (invoiceNumber ? ' · ' + esc(invoiceNumber) : '') + '</span>';
        if (!invoiceNumber) {
            html += ' <button type="button" class="xrm-form-btn secondary xrm-approve"' +
                ' data-kind="' + kind + '" data-id="' + esc(doc.id) + '"' +
                ' title="' + esc(t('xrm-recheck-title',
                    'Approved without an invoice. Re-check the invoice.')) + '">' +
                t('xrm-recheck', 'Re-check') + '</button>';
        }
        return { html: html, invoiceId: invoiceId };
    }

    function statusTd(doc, kind) {
        var cell = statusCell(doc, kind);
        return '<td' + (cell.invoiceId ? ' data-invoice-id="' + esc(cell.invoiceId) + '"' : '') + '>' +
            cell.html + '</td>';
    }

    function messageSlot() {
        var view = document.getElementById('xrm-quotes-view');
        if (!view) return null;
        var slot = document.getElementById('xrm-quotes-message');
        if (!slot) {
            slot = document.createElement('p');
            slot.id = 'xrm-quotes-message';
            slot.className = 'xrm-form-error';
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
        fetch('/api/xrm/' + kind + '/' + encodeURIComponent(id) + '/approve', {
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
                var rendered = statusCell({
                    id: item.id || id,
                    status: 'approved',
                    invoice_id: item.invoice_id || '',
                    invoice_number: item.invoice_number || '',
                }, kind);
                cell.innerHTML = rendered.html;
                if (rendered.invoiceId) {
                    cell.setAttribute('data-invoice-id', rendered.invoiceId);
                } else {
                    cell.removeAttribute('data-invoice-id');
                }
                loaded = false;
            })
            .catch(function (error) {
                console.error('approve failed', error);
                report(error && error.message
                    ? error.message
                    : t('xrm-approve-failed', 'Approve failed'));
                loaded = false;
                load();
            });
    }

    if (!window.__gbXrmApproveWired) {
        window.__gbXrmApproveWired = true;
        document.addEventListener('click', function (event) {
            var target = event.target;
            var button = target && target.closest ? target.closest('.xrm-approve') : null;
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
                loaded = false;
            });
    }

    function wireCreate() {
        if (!window.gbXrmDocForm) return;
        window.gbXrmDocForm.wire({
            onCreated: function (kind) {
                loaded = false;
                if (kind === 'orders') {
                    loadOrders();
                } else {
                    loadQuotes();
                }
            },
        });
    }

    function loadQuotes() {
        return loadOne('/api/xrm/quotes', 'xrm-quotes-body', t('xrm-quotes-empty', 'No quotes yet'), t('xrm-quotes-error', 'Could not load quotes.'), 6, function (q) {
            return '<tr' + (q.deal_id ? ' data-deal-id="' + esc(q.deal_id) + '"' : '') + '>' +
                '<td>' + esc(q.quote_number || q.id) + '</td>' +
                '<td>' + esc(q.title || '-') + (q.product_name ? ' · ' + esc(q.product_name) : '') + '</td>' +
                '<td>' + esc(q.customer || '-') + '</td>' +
                '<td>' + money(q.amount, q.currency) + '</td>' +
                '<td>' + day(q.valid_until) + '</td>' +
                statusTd(q, 'quotes') +
                '</tr>';
        });
    }

    function loadOrders() {
        return loadOne('/api/xrm/orders', 'xrm-orders-body', t('xrm-orders-empty', 'No orders yet'), t('xrm-orders-error', 'Could not load orders.'), 6, function (o) {
            return '<tr>' +
                '<td>' + esc(o.order_number || o.id) + '</td>' +
                '<td>' + esc(o.customer || '-') + (o.product_name ? ' · ' + esc(o.product_name) : '') + '</td>' +
                '<td>' + esc(o.items != null ? o.items : '-') + '</td>' +
                '<td>' + money(o.total, o.currency) + '</td>' +
                statusTd(o, 'orders') +
                '<td>' + day(o.delivery) + '</td>' +
                '</tr>';
        });
    }

    function load() {
        if (loaded) return;
        loaded = true;
        loadQuotes();
        wireCreate();
        loadOrders();
    }

    function activate() {
        var tab = document.querySelector('.xrm-tab[data-view="quotes"]');
        if (!tab) return;
        tab.click();
        load();
    }

    window.gbXrmQuotes = { load: load, activate: activate };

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

    var tab = document.querySelector('.xrm-tab[data-view="quotes"]');
    if (tab) tab.addEventListener('click', load);
    if (wantedView() === 'quotes') activate();

    document.addEventListener('gb:deep-link', function (event) {
        var params = (event && event.detail && event.detail.params) || {};
        if (params.view === 'quotes' || params.record === 'quote' || params.record === 'order') {
            activate();
        }
    });
})();
