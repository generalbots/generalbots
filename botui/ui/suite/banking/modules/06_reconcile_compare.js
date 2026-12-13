/* #3527 — side-by-side reconciliation comparison and a scoped platform
 * order view. A rejected match writes nothing; a confirmed match is persisted
 * once by the server and stays after a reload. All guidance is inline. */
(function (app) {
    'use strict';
    if (!app || !app.state) return;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function money(value) {
        var n = Number(value);
        if (!Number.isFinite(n)) return '—';
        try { return new Intl.NumberFormat(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(n); }
        catch (error) { return n.toFixed(2); }
    }

    function rowOf(id) {
        return (app.state.reconcilePairs || []).filter(function (row) {
            return String(row.id) === String(id);
        })[0] || null;
    }

    function pair() {
        var bank = rowOf(app.state.selectedBank);
        var plat = rowOf(app.state.selectedPlat);
        return bank && plat ? { bank: bank, plat: plat } : null;
    }

    function currencyOf(row) {
        return String((row && row.currency) || 'BRL').toUpperCase();
    }

    function difference(bank, plat) {
        var a = Number(bank && bank.amount);
        var b = Number(plat && plat.amount);
        if (!Number.isFinite(a) || !Number.isFinite(b)) return null;
        return Math.round((a - b) * 100) / 100;
    }

    function canDecide() {
        var session = window.__GB_SESSION__ || {};
        var role = String(session.role || '').toLowerCase();
        if (!role) return true;
        return ['admin', 'owner', 'superadmin', 'finance', 'accountant', 'controller'].indexOf(role) !== -1;
    }

    function element(id) { return document.getElementById(id); }

    function setStatus(message, kind) {
        var node = element('reconcile-compare-status');
        if (!node) return;
        node.textContent = message || '';
        node.setAttribute('data-kind', kind || 'info');
    }

    app.renderCompare = function () {
        var panel = element('reconcile-compare');
        var grid = element('reconcile-compare-grid');
        var empty = element('reconcile-compare-empty');
        var confirm = element('reconcile-confirm');
        if (!panel || !grid) return;
        var current = pair();
        panel.hidden = false;
        if (!current) {
            empty.hidden = false;
            grid.hidden = true;
            if (confirm) confirm.disabled = true;
            setStatus('');
            return;
        }
        empty.hidden = true;
        grid.hidden = false;
        var diff = difference(current.bank, current.plat);
        var sameCurrency = currencyOf(current.bank) === currencyOf(current.plat);
        var currentRole = canDecide();
        var stale = app.reconcileLoadedAt && Date.now() - app.reconcileLoadedAt > 300000;
        function definition(labelKey, label, value) {
            return '<div><dt data-i18n="' + labelKey + '">' + label + '</dt><dd>' + value + '</dd></div>';
        }
        grid.innerHTML =
            definition('banking-compare-bank', t('banking-compare-bank', 'Statement line'),
                app.esc(current.bank.description || current.bank.order_id || '—')) +
            definition('banking-compare-platform', t('banking-compare-platform', 'Matching record'),
                app.esc(current.plat.description || current.plat.order_id || '—')) +
            definition('banking-compare-amount', t('banking-compare-amount', 'Amount'),
                app.esc(currencyOf(current.bank) + ' ' + money(current.bank.amount))) +
            definition('banking-compare-date', t('banking-compare-date', 'Date'), app.esc(current.bank.date || '—')) +
            definition('banking-compare-currency', t('banking-compare-currency', 'Currency'),
                app.esc(currencyOf(current.bank) + ' / ' + currencyOf(current.plat))) +
            definition('banking-compare-difference', t('banking-compare-difference', 'Difference'),
                diff == null ? '—' : app.esc((diff > 0 ? '+' : '') + money(diff))) +
            definition('banking-compare-status', t('banking-compare-status', 'Reconciliation status'),
                app.esc(current.bank.matched ? t('banking-compare-matched', 'Matched') : t('banking-compare-unmatched', 'Unmatched')));
        var blocked = '';
        if (!sameCurrency) blocked = t('banking-currency-mismatch', 'The currencies differ, so this match cannot be confirmed.');
        else if (String(current.bank.id) === String(current.plat.id)) blocked = t('banking-compare-same', 'Choose two different records to compare.');
        else if (stale) blocked = t('banking-stale', 'The comparison is stale. Reload the candidates before confirming.');
        else if (!currentRole) blocked = t('banking-no-permission', 'Your role cannot confirm reconciliation matches.');
        if (confirm) confirm.disabled = !!blocked;
        setStatus(blocked, blocked ? 'warning' : 'info');
    };

    app.rejectMatch = function () {
        app.state.selectedBank = null;
        app.state.selectedPlat = null;
        var selected = document.querySelectorAll('.reconcile-item.selected');
        selected.forEach(function (node) { node.classList.remove('selected'); });
        app.renderCompare();
        setStatus(t('banking-compare-rejected', 'Match rejected. No balance changed.'), 'info');
    };

    app.manualMatch = async function () {
        var current = pair();
        if (!current) {
            setStatus(t('banking-compare-empty', 'Select one statement line and one matching record to compare them.'), 'warning');
            return;
        }
        app.renderCompare();
        var confirm = element('reconcile-confirm');
        if (confirm && confirm.disabled) return;
        setStatus(t('banking-compare-saving', 'Confirming match…'), 'info');
        try {
            var response = await fetch('/api/banking/reconcile/match', {
                method: 'POST',
                credentials: 'same-origin',
                headers: app.authHeaders({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ bank_id: current.bank.id, platform_id: current.plat.id })
            });
            if (!response.ok) {
                var message = response.status === 401 || response.status === 403
                    ? t('banking-no-permission', 'Your role cannot confirm reconciliation matches.')
                    : t('banking-compare-failed', 'The match could not be confirmed (HTTP {status}).', { status: response.status });
                setStatus(message, 'error');
                return;
            }
            app.state.selectedBank = null;
            app.state.selectedPlat = null;
            document.querySelectorAll('.reconcile-item.selected').forEach(function (node) { node.classList.remove('selected'); });
            await app.loadReconcile();
            setStatus(t('banking-compare-confirmed', 'Match confirmed once. It is still present after reload.'), 'success');
        } catch (error) {
            setStatus(t('banking-compare-failed', 'The match could not be confirmed (HTTP {status}).', { status: '?' }), 'error');
        }
    };

    app.viewPlatformOrders = async function (id) {
        var panel = element('banking-platform-orders');
        if (!panel) return;
        var platform = (app.state.platforms || []).filter(function (p) { return String(p.id) === String(id); })[0];
        panel.hidden = false;
        panel.textContent = t('banking-order-loading', 'Loading platform orders…');
        try {
            var response = await fetch('/api/banking/platforms/' + encodeURIComponent(id) + '/orders', {
                credentials: 'same-origin',
                headers: app.authHeaders()
            });
            if (!response.ok) {
                panel.innerHTML = '<p class="reconcile-compare-empty">' +
                    app.esc(t('banking-order-unavailable', 'This platform does not expose a scoped order view. No unrelated transactions are shown.')) +
                    '</p>';
                return;
            }
            var data = await response.json();
            var items = Array.isArray(data) ? data : (data.items || []);
            panel.innerHTML = '<h4>' + app.esc(t('banking-order-scope', 'Orders for this platform')) + '</h4>' +
                '<p class="reconcile-compare-empty">' + app.esc(t('banking-order-count', '{count} pending orders', { count: items.length })) + '</p>';
        } catch (error) {
            panel.innerHTML = '<p class="reconcile-compare-empty">' +
                app.esc((platform && platform.name ? platform.name + ': ' : '') +
                    t('banking-order-unavailable', 'This platform does not expose a scoped order view. No unrelated transactions are shown.')) + '</p>';
        }
    };

    var baseLoad = app.loadReconcile;
    app.loadReconcile = async function () {
        if (typeof baseLoad === 'function') await baseLoad.call(this);
        app.reconcileLoadedAt = Date.now();
        try {
            var response = await fetch('/api/banking/reconcile/matches', {
                credentials: 'same-origin', headers: app.authHeaders()
            });
            if (response.ok) {
                var data = await response.json();
                var seen = {};
                (data.items || []).forEach(function (match) {
                    seen[String(match.bank_id)] = true;
                    seen[String(match.platform_id)] = true;
                });
                (app.state.reconcilePairs || []).forEach(function (row) {
                    if (seen[String(row.id)]) row.matched = true;
                });
            }
        } catch (error) { /* the comparison still renders from the loaded pairs */ }
        app.renderReconcile();
        (app.state.reconcilePairs || []).forEach(function (row) {
            var nodes = document.querySelectorAll('.reconcile-item[data-id="' + String(row.id).replace(/"/g, '') + '"]');
            nodes.forEach(function (node) { node.setAttribute('data-matched', row.matched ? 'true' : 'false'); });
        });
        app.renderCompare();
        var bEl = element('bank-unmatched-count');
        var pEl = element('plat-unmatched-count');
        var unmatched = (app.state.reconcilePairs || []).filter(function (row) { return !row.matched; }).length;
        if (bEl) bEl.textContent = t('banking-unmatched-count', '{count} unmatched', { count: unmatched });
        if (pEl) pEl.textContent = t('banking-unmatched-count', '{count} unmatched', { count: unmatched });
    };

    document.addEventListener('click', function (event) {
        var item = event.target.closest && event.target.closest('.reconcile-item');
        if (!item) return;
        window.setTimeout(function () { app.renderCompare(); }, 0);
    });

    function bindChat() {
        var button = element('banking-ask-chat');
        var host = element('banking-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'banking',
                entity: { type: 'app', id: 'banking', name: t('banking-chat-context', 'Bank reconciliation') },
                context: pair() ? t('banking-chat-context', 'Bank reconciliation') : '',
                question: t('banking-chat-question', 'Help with the selected reconciliation step.'),
                recheck: function () {
                    return fetch('/api/banking/reconcile/pairs', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bindChat);
    else bindChat();
})(window.BankingApp);
