/* #3527 — side-by-side reconciliation comparison and a scoped platform
 * order view. A rejected match writes nothing; a confirmed match is persisted
 * once by the server and stays after a reload. All guidance is inline. */
(function (app) {
    'use strict';
    if (!app || !app.state) return;
    var STALE_MS = 300000;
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
    function esc(value) {
        if (app && typeof app.esc === 'function') return app.esc(value);
        return String(value === null || value === undefined ? '' : value)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }
    function headers(extra) {
        var base = typeof app.authHeaders === 'function' ? app.authHeaders(extra) : Object.assign({}, extra || {});
        return Object.assign({}, base || {});
    }
    function rowOf(id) { return (app.state.reconcilePairs || []).filter(function (row) { return String(row.id) === String(id); })[0] || null; }
    function platformOf(id) { return (app.state.platforms || []).filter(function (row) { return String(row.id) === String(id); })[0] || null; }
    function pair() { var bank = rowOf(app.state.selectedBank); var plat = rowOf(app.state.selectedPlat); return bank && plat ? { bank: bank, plat: plat } : null; }
    function currencyOf(row) { return String((row && row.currency) || 'BRL').toUpperCase(); }
    function amountOf(row) {
        if (!row || row.amount === null || row.amount === undefined || row.amount === '') return null;
        var n = Number(row.amount);
        return Number.isFinite(n) ? n : null;
    }
    function difference(bank, plat) { var a = amountOf(bank); var b = amountOf(plat); return a === null || b === null ? null : Math.round((a - b) * 100) / 100; }
    function displayAmount(row) { var value = amountOf(row); return value === null ? '—' : money(value); }
    var profileRoles = [];
    function rememberProfile(user) {
        if (!user || typeof user !== 'object') return;
        var roles = [];
        if (Array.isArray(user.roles)) roles = roles.concat(user.roles);
        if (user.role) roles.push(user.role);
        profileRoles = roles.map(function (role) { return String(role || '').toLowerCase(); }).filter(Boolean);
        if (typeof app.renderCompare === 'function' && pair()) app.renderCompare();
    }
    if (typeof window !== 'undefined' && window.addEventListener) {
        window.addEventListener('gb:user-profile', function (event) {
            rememberProfile(event && event.detail && event.detail.user);
        });
    }
    if (typeof fetch === 'function') {
        fetch('/api/auth/me', { credentials: 'same-origin' }).then(function (response) {
            return response && response.ok ? response.json() : null;
        }).then(rememberProfile).catch(function () { /* keep session role fallback */ });
    }
    function canDecide() {
        var session = window.__GB_SESSION__ || (window.GBSession && window.GBSession.auth) || {};
        var roles = profileRoles.slice();
        if (Array.isArray(session.roles)) roles = roles.concat(session.roles);
        if (session.role) roles.push(String(session.role));
        roles = roles.map(function (role) { return String(role || '').toLowerCase(); }).filter(Boolean);
        if (!roles.length) return true;
        return roles.some(function (role) {
            return ['admin', 'owner', 'superadmin', 'super_admin', 'finance', 'accountant', 'controller'].indexOf(role) !== -1;
        });
    }
    function element(id) { return document.getElementById(id); }
    function setStatus(message, kind) {
        var node = element('reconcile-compare-status');
        if (!node) return;
        node.textContent = message || '';
        node.setAttribute('data-kind', kind || 'info');
    }
    function focusAgain(node) {
        if (!node || typeof node.focus !== 'function') return;
        try { node.focus({ preventScroll: true }); } catch (error) { try { node.focus(); } catch (ignored) { void ignored; } }
    }
    function matchedLabel(row) {
        if (row && row.matched) return t('banking-compare-matched', 'Matched');
        if (row && (row.suggested || row.review_required)) return t('banking-review-required', 'Review required');
        return t('banking-compare-unmatched', 'Unmatched');
    }
    function reasonLabel(code) {
        var known = {
            exact_reference: ['banking-reason-exact-reference', 'Exact reference match'],
            review_equal_amount: ['banking-reason-review-equal-amount', 'Equal amount — review required'],
            multiple_candidates: ['banking-reason-multiple-candidates', 'Multiple candidates — review required'],
            manual_confirmation: ['banking-compare-confirmed-state', 'Confirmed']
        };
        return !code ? '—' : (known[code] ? t(known[code][0], known[code][1]) : String(code));
    }
    function referenceOf(row) { return row ? (row.external_reference || row.reference || '') : ''; }
    function reasonOf(row) { return row ? (row.match_reason || row.reason || '') : ''; }
    function blockReason(current) {
        if (!current) return t('banking-compare-empty', 'Select one statement line and one matching record to compare them.');
        if (currencyOf(current.bank) !== currencyOf(current.plat)) return t('banking-currency-mismatch', 'The currencies differ, so this match cannot be confirmed.');
        if (String(current.bank.id) === String(current.plat.id)) return t('banking-compare-same', 'Choose two different records to compare.');
        if (app.reconcileLoadedAt && Date.now() - app.reconcileLoadedAt > STALE_MS) return t('banking-stale', 'The comparison is stale. Reload the candidates before confirming.');
        if (!canDecide()) return t('banking-no-permission', 'Your role cannot confirm reconciliation matches.');
        return '';
    }
    app.renderCompare = function () {
        var panel = element('reconcile-compare');
        var grid = element('reconcile-compare-grid');
        var empty = element('reconcile-compare-empty');
        var confirm = element('reconcile-confirm');
        var reject = element('reconcile-reject');
        if (!panel || !grid) return;
        var current = pair();
        panel.hidden = false;
        if (!current) {
            empty.hidden = false;
            grid.hidden = true;
            if (confirm) confirm.disabled = true;
            if (reject) reject.disabled = true;
            setStatus('');
            return;
        }
        empty.hidden = true;
        grid.hidden = false;
        var diff = difference(current.bank, current.plat);
        function definition(labelKey, label, value) {
            return '<div><dt data-i18n="' + labelKey + '">' + label + '</dt><dd>' + value + '</dd></div>';
        }
        grid.innerHTML =
            definition('banking-compare-bank', t('banking-compare-bank', 'Statement line'),
                esc(current.bank.description || current.bank.order_id || '—')) +
            definition('banking-compare-platform', t('banking-compare-platform', 'Matching record'),
                esc(current.plat.description || current.plat.order_id || '—')) +
            definition('banking-compare-amount', t('banking-compare-amount', 'Amount'),
                esc(currencyOf(current.bank) + ' ' + displayAmount(current.bank) + ' / ' +
                    currencyOf(current.plat) + ' ' + displayAmount(current.plat))) +
            definition('banking-compare-date', t('banking-compare-date', 'Date'),
                esc((current.bank.date || '—') + ' / ' + (current.plat.date || '—'))) +
            definition('banking-compare-currency', t('banking-compare-currency', 'Currency'),
                esc(currencyOf(current.bank) + ' / ' + currencyOf(current.plat))) +
            definition('banking-compare-difference', t('banking-compare-difference', 'Difference'),
                diff === null ? '—' : esc((diff > 0 ? '+' : '') + money(diff))) +
            definition('banking-compare-reference', t('banking-compare-reference', 'Source reference'),
                esc((referenceOf(current.bank) || '—') + ' / ' + (referenceOf(current.plat) || '—'))) +
            definition('banking-compare-reason', t('banking-compare-reason', 'Review reason'),
                esc(reasonLabel(reasonOf(current.bank) || reasonOf(current.plat)))) +
            definition('banking-compare-status', t('banking-compare-status', 'Reconciliation status'),
                esc(matchedLabel(current.bank) + ' / ' + matchedLabel(current.plat)));
        var blocked = blockReason(current);
        if (confirm) confirm.disabled = !!blocked || !!app._matchSaving;
        if (reject) reject.disabled = false;
        setStatus(blocked, blocked ? 'warning' : 'info');
    };
    app.rejectMatch = function () {
        var previous = app._reconcileFocus || document.activeElement;
        app.state.selectedBank = null;
        app.state.selectedPlat = null;
        document.querySelectorAll('.reconcile-item.selected').forEach(function (node) {
            node.classList.remove('selected');
        });
        app.renderCompare();
        setStatus(t('banking-compare-rejected', 'Match rejected. No balance changed.'), 'info');
        focusAgain(previous && previous.isConnected ? previous : element('bank-list'));
    };
    app.manualMatch = async function () {
        if (app._matchSaving) return;
        var current = pair();
        if (!current) {
            app.renderCompare();
            setStatus(t('banking-compare-empty', 'Select one statement line and one matching record to compare them.'), 'warning');
            return;
        }
        var blocked = blockReason(current);
        if (blocked) {
            app.renderCompare();
            setStatus(blocked, 'warning');
            return;
        }
        app._matchSaving = true;
        var confirm = element('reconcile-confirm');
        if (confirm) confirm.disabled = true;
        setStatus(t('banking-compare-saving', 'Confirming match…'), 'info');
        try {
            var response = await fetch('/api/banking/reconcile/match', {
                method: 'POST',
                credentials: 'same-origin',
                headers: headers({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ bank_id: current.bank.id, platform_id: current.plat.id })
            });
            if (!response.ok) {
                var message = response.status === 401 || response.status === 403
                    ? t('banking-no-permission', 'Your role cannot confirm reconciliation matches.')
                    : response.status === 409
                        ? t('banking-compare-already-matched', 'This pair was already matched or one record is already in use.')
                        : response.status === 404
                            ? t('banking-compare-missing', 'One of the records no longer exists. Reload the candidates.')
                            : response.status === 400
                                ? t('banking-compare-same', 'Choose two different records to compare.')
                                : t('banking-compare-failed', 'The match could not be confirmed (HTTP {status}).', { status: response.status });
                setStatus(message, 'error');
                return;
            }
            app.state.selectedBank = null;
            app.state.selectedPlat = null;
            document.querySelectorAll('.reconcile-item.selected').forEach(function (node) {
                node.classList.remove('selected');
            });
            if (typeof app.loadReconcile === 'function') await app.loadReconcile();
            setStatus(t('banking-compare-confirmed', 'Match confirmed once. It is still present after reload.'), 'success');
        } catch (error) {
            setStatus(t('banking-compare-failed', 'The match could not be confirmed (HTTP {status}).', { status: '?' }), 'error');
        } finally {
            app._matchSaving = false;
            if (confirm) confirm.disabled = !!blockReason(pair());
            if (!pair()) { var first = document.querySelector('.reconcile-item'); if (first) focusAgain(first); }
        }
    };
    function orderBelongs(order, platform, id, trustMissing) {
        if (!order) return false;
        var platformId = order.platform_id !== undefined ? order.platform_id
            : order.platformId !== undefined ? order.platformId : null;
        if (platformId !== null && platformId !== undefined && String(platformId) !== '') {
            return String(platformId) === String(id);
        }
        var label = order.platform || order.platform_name || order.source_name;
        if (label !== null && label !== undefined && String(label) !== '') {
            return String(label) === String(id) ||
                !!(platform && platform.name && String(label) === String(platform.name));
        }
        return trustMissing === true;
    }
    function localOrders(platform, id) {
        var out = [];
        var seen = {};
        function push(order, trustMissing) {
            if (!orderBelongs(order, platform, id, trustMissing)) return;
            var key = String(order.id !== undefined ? order.id
                : order.order_id !== undefined ? order.order_id : out.length);
            if (seen[key]) return;
            seen[key] = true;
            out.push(order);
        }
        [
            platform && platform.orders,
            platform && platform.delivery_orders,
            app.state.platformOrders && app.state.platformOrders[id]
        ].forEach(function (list) {
            if (Array.isArray(list)) list.forEach(function (order) { push(order, true); });
        });
        if (Array.isArray(app.state.transactions)) {
            app.state.transactions.forEach(function (order) { push(order, false); });
        }
        return out;
    }
    function ordersSupported(platform) {
        if (!platform) return false;
        return platform.orders_supported === true || platform.supports_orders === true ||
            !!platform.orders_endpoint || !!(platform.capabilities && platform.capabilities.orders === true) ||
            Array.isArray(platform.orders) || Array.isArray(platform.delivery_orders);
    }
    function orderAmount(order) {
        var value = order && (order.amount !== undefined ? order.amount
            : order.net_value !== undefined ? order.net_value
            : order.total !== undefined ? order.total : null);
        return value === null || value === '' ? null : value;
    }
    function orderRow(order) {
        var orderId = order.order_id || order.orderId || order.id || order.description || '—';
        var amount = orderAmount(order);
        var currency = currencyOf(order);
        var date = order.date || order.order_date || order.created_at || '—';
        var status = order.status ? '<span class="badge pending">' + esc(order.status) + '</span>' : '';
        return '<li class="banking-orders-item">' +
            '<span class="banking-orders-id">' + esc(orderId) + '</span>' +
            '<span class="banking-orders-amount">' + esc(currency + ' ' + (amount === null ? '—' : money(amount))) + '</span>' +
            '<span class="banking-orders-date">' + esc(date) + '</span>' + status + '</li>';
    }
    function renderOrders(panel, platform, items, state) {
        var name = platform && platform.name ? platform.name + ' · ' : '';
        var message = state === 'unavailable'
            ? name + t('banking-order-unavailable', 'This platform does not expose a scoped order view. No unrelated transactions are shown.')
            : t('banking-order-count', '{count} pending orders', { count: items.length });
        panel.setAttribute('data-state', state);
        panel.setAttribute('aria-busy', 'false');
        panel.innerHTML =
            '<div class="banking-platform-orders-head">' +
                '<h4>' + esc(name + t('banking-order-scope', 'Orders for this platform')) + '</h4>' +
                '<button type="button" class="banking-orders-close" data-orders-close aria-label="' +
                    esc(t('action-close', 'Close')) + '">×</button>' +
            '</div>' +
            '<p class="reconcile-compare-empty">' + esc(message) + '</p>' +
            (items.length ? '<ul class="banking-orders-list">' +
                items.slice(0, 50).map(orderRow).join('') + '</ul>' : '');
    }
    app.openPlatformOrders = async function (id) {
        var panel = element('banking-platform-orders');
        if (!panel) return;
        var platform = platformOf(id);
        var trigger = document.activeElement;
        if (trigger && trigger.closest && trigger.closest('.platform-actions')) app._ordersTrigger = trigger;
        panel.hidden = false;
        panel.setAttribute('data-platform-id', String(id));
        panel.setAttribute('aria-busy', 'true');
        panel.textContent = t('banking-order-loading', 'Loading platform orders…');
        var items = localOrders(platform, id);
        var hasLocalSource = !!(platform && (Array.isArray(platform.orders) ||
            Array.isArray(platform.delivery_orders) ||
            (app.state.platformOrders && Array.isArray(app.state.platformOrders[id]))));
        if (!items.length && !hasLocalSource && ordersSupported(platform)) {
            try {
                var endpoint = platform && platform.orders_endpoint ? platform.orders_endpoint : '/api/banking/platforms/' + encodeURIComponent(id) + '/orders';
                var response = await fetch(endpoint, {
                    credentials: 'same-origin',
                    headers: headers()
                });
                if (!response.ok) {
                    renderOrders(panel, platform, [], 'unavailable');
                    return;
                }
                var data = await response.json();
                var remote = Array.isArray(data) ? data : (data.items || data.orders || []);
                items = remote.filter(function (order) {
                    return orderBelongs(order, platform, id, true);
                });
            } catch (error) {
                renderOrders(panel, platform, [], 'unavailable');
                return;
            }
        }
        var ready = items.length > 0 || hasLocalSource || ordersSupported(platform);
        renderOrders(panel, platform, items, ready ? 'ready' : 'unavailable');
    };
    app.viewPlatformOrders = function (id) { return app.openPlatformOrders(id); };
    app.closePlatformOrders = function () {
        var panel = element('banking-platform-orders');
        if (panel) {
            panel.hidden = true;
            panel.textContent = '';
            panel.removeAttribute('data-state');
            panel.removeAttribute('aria-busy');
            panel.removeAttribute('data-platform-id');
        }
        var trigger = app._ordersTrigger;
        app._ordersTrigger = null;
        focusAgain(trigger);
    };
    if (!app._reconcileLoadWrapped) {
        var baseLoad = app.loadReconcile;
        app.loadReconcile = async function () {
            if (typeof baseLoad === 'function') await baseLoad.call(this);
            app.reconcileLoadedAt = Date.now();
            try {
                var response = await fetch('/api/banking/reconcile/matches', {
                    credentials: 'same-origin', headers: headers()
                });
                if (response.ok) {
                    var data = await response.json();
                    var matches = data.items || data.matches || [];
                    var seen = {};
                    app.state.reconcileMatches = matches;
                    matches.forEach(function (match) {
                        seen[String(match.bank_id)] = true;
                        seen[String(match.platform_id)] = true;
                    });
                    (app.state.reconcilePairs || []).forEach(function (row) {
                        if (seen[String(row.id)]) row.matched = true;
                    });
                }
            } catch (error) { /* the comparison still renders from the loaded pairs */ }
            if (!rowOf(app.state.selectedBank)) app.state.selectedBank = null;
            if (!rowOf(app.state.selectedPlat)) app.state.selectedPlat = null;
            if (typeof app.renderReconcile === 'function') app.renderReconcile();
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
        app._reconcileLoadWrapped = true;
    }
    document.addEventListener('click', function (event) {
        if (event.target.closest && event.target.closest('[data-orders-close]')) {
            event.preventDefault();
            app.closePlatformOrders();
            return;
        }
        var item = event.target.closest && event.target.closest('.reconcile-item');
        if (!item) return;
        app._reconcileFocus = item;
        window.setTimeout(function () { app.renderCompare(); }, 0);
    });
    document.addEventListener('keydown', function (event) {
        var orders = element('banking-platform-orders');
        if (event.key === 'Escape' && orders && !orders.hidden) {
            app.closePlatformOrders();
            return;
        }
        var item = event.target.closest && event.target.closest('.reconcile-item');
        if (item && (event.key === 'Enter' || event.key === ' ')) {
            event.preventDefault();
            item.click();
            return;
        }
        var panel = element('reconcile-compare');
        if (!panel || panel.hidden) return;
        var typing = /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName || '');
        if (typing) return;
        if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
            event.preventDefault();
            app.manualMatch();
        } else if (event.key === 'Escape' && pair()) {
            app.rejectMatch();
        }
    });
    function chatContext() {
        var current = pair();
        if (!current) return '';
        var kind = t('banking-compare-difference', 'Difference');
        if (currencyOf(current.bank) !== currencyOf(current.plat)) kind = t('banking-compare-currency', 'Currency');
        else if (difference(current.bank, current.plat) === 0) kind = t('banking-compare-matched', 'Matched');
        return t('banking-chat-context', 'Bank reconciliation') + ' · ' + kind;
    }
    function bindChat() {
        var button = element('banking-ask-chat');
        var host = element('banking-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            if (!pair()) {
                app.renderCompare();
                setStatus(t('banking-compare-empty', 'Select one statement line and one matching record to compare them.'), 'warning');
                return;
            }
            var entity = { type: 'app', id: 'banking', name: t('banking-chat-context', 'Bank reconciliation') };
            var context = chatContext();
            var question = t('banking-chat-question', 'Help with the selected reconciliation step.');
            if (!app._chatPanel) {
                app._chatPanel = window.GBEntityChat.attach(host, {
                    id: 'banking',
                    entity: entity,
                    context: context,
                    question: question,
                    recheck: function () {
                        if (!pair()) return Promise.resolve({
                            allowed: false,
                            message: t('banking-compare-empty', 'Select one statement line and one matching record to compare them.')
                        });
                        return fetch('/api/banking/reconcile/pairs', {
                            credentials: 'same-origin', headers: headers()
                        }).then(function (response) {
                            if (response.ok) return { allowed: true };
                            if (response.status === 401 || response.status === 403) {
                                return { allowed: false, message: t('banking-no-permission', 'Your role cannot confirm reconciliation matches.') };
                            }
                            return { allowed: false, message: t('entity-chat-context-unavailable', 'This selection is no longer available. Choose it again to ask about it.') };
                        }).catch(function () { return false; });
                    }
                });
            } else {
                app._chatPanel.update({ entity: entity, context: context, question: question });
            }
            var field = host.querySelector('.gb-entity-question');
            if (field) focusAgain(field);
        });
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bindChat);
    else bindChat();
})(window.BankingApp);
