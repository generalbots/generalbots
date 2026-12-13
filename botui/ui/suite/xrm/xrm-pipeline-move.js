"use strict";
// #3473 — board side of the pipeline move: card enhancement, selection,
// keyboard equivalents and drag. The forecast preview panel lives in
// xrm-pipeline-move-panel.js and is reached through the shared
// window.XrmStageMove namespace, so both files stay small.
(function() {
    var X = window.XrmStageMove = window.XrmStageMove || {};
    var STAGE_KEYS = {
        new: 'xrm-stage-lead',
        qualified: 'xrm-stage-qualified',
        proposal: 'xrm-stage-proposal',
        negotiation: 'xrm-stage-negotiation',
        won: 'xrm-stage-won',
        lost: 'xrm-stage-lost'
    };
    var selectedId = '';
    var pendingSelect = null;
    var pendingFocus = false;
    var dragId = '';

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function esc(value) {
        return String(value == null ? '' : value)
            .split('&').join('&amp;')
            .split('<').join('&lt;')
            .split('>').join('&gt;')
            .split('"').join('&quot;')
            .split("'").join('&#39;');
    }

    function locale() {
        if (window.i18n && window.i18n.getLocale) return window.i18n.getLocale();
        try { return localStorage.getItem('gb-locale') || navigator.language || 'en'; }
        catch (e) { return 'en'; }
    }

    function money(amount, currency) {
        var code = currency || 'USD';
        try {
            return new Intl.NumberFormat(locale(), {
                style: 'currency', currency: code, maximumFractionDigits: 2
            }).format(Number(amount) || 0);
        } catch (e) {
            return code + ' ' + (Number(amount) || 0).toFixed(2);
        }
    }

    function signedMoney(delta, currency) {
        return (Number(delta) > 0 ? '+' : '') + money(delta, currency);
    }

    function dateLabel(iso) {
        if (!iso) return t('xrm-move-no-date', 'Not set');
        var date = new Date(iso + 'T00:00:00');
        if (isNaN(date.getTime())) return iso;
        try {
            return new Intl.DateTimeFormat(locale(), { dateStyle: 'medium' }).format(date);
        } catch (e) {
            return iso;
        }
    }

    function fieldLabel(key) {
        return t('xrm-field-' + key, String(key || '').replace(/_/g, ' '));
    }

    function root() {
        return document.getElementById('xrm-pipeline-view');
    }

    function stageLabel(stage) {
        var key = STAGE_KEYS[stage] || ('xrm-stage-' + stage);
        return t(key, String(stage || '').replace(/_/g, ' '));
    }

    function columns() {
        var view = root();
        if (!view) return [];
        return Array.prototype.slice.call(view.querySelectorAll('.pipeline-column')).map(function(column, index) {
            return {
                name: column.getAttribute('data-stage') || '',
                order: Number(column.getAttribute('data-stage-order') || index),
                probability: Number(column.getAttribute('data-probability') || 0),
                column: column
            };
        }).filter(function(item) { return item.name; });
    }

    function columnFor(stage) {
        var found = null;
        columns().forEach(function(item) { if (item.name === stage) found = item; });
        return found;
    }

    function dealId(card) {
        return card ? (card.getAttribute('data-deal-id') || card.getAttribute('data-id') || '') : '';
    }

    function dealTitle(card) {
        var node = card && card.querySelector('.lead-title, .deal-title, .pipeline-card-title');
        return node ? (node.textContent || '').trim() : '';
    }

    function selectCard(card) {
        var view = root();
        if (!view) return;
        view.querySelectorAll('.deal-card, .pipeline-card').forEach(function(item) {
            item.classList.remove('selected');
            item.removeAttribute('aria-current');
        });
        if (!card) return;
        card.classList.add('selected');
        card.setAttribute('aria-current', 'true');
        selectedId = dealId(card);
    }

    function updateCount(column, delta) {
        if (!column || !delta) return;
        var badge = column.querySelector('.pipeline-count');
        if (!badge || /[a-z]/i.test((badge.textContent || '').trim())) return;
        var current = parseInt(badge.textContent, 10);
        if (isNaN(current)) return;
        badge.textContent = String(Math.max(0, current + delta));
    }

    function announce(text, assertive) {
        var box = document.getElementById('stage-admin-result');
        if (!box) return;
        box.setAttribute('role', assertive ? 'alert' : 'status');
        box.setAttribute('aria-live', assertive ? 'assertive' : 'polite');
        box.textContent = text || '';
        setTimeout(function() { if (box.textContent === text) box.textContent = ''; }, 8000);
    }

    function queueSelection(id) {
        pendingSelect = { id: id };
        pendingFocus = true;
    }

    function enhanceCard(card) {
        if (!card || !dealId(card)) return;
        card.setAttribute('tabindex', '0');
        if (!card.hasAttribute('aria-label')) {
            var current = card.getAttribute('data-deal-stage') || '';
            card.setAttribute('aria-label', dealTitle(card) + (current ? ' — ' + stageLabel(current) : ''));
        }
        if (!card.getAttribute('data-deal-stage')) {
            var column = card.closest('.pipeline-column');
            var stage = column ? (column.getAttribute('data-stage') || '') : '';
            if (stage) card.setAttribute('data-deal-stage', stage);
        }
        var host = card.querySelector('.pipeline-card-actions') || card;
        if (!host.querySelector('[data-action="move-stage"]')) {
            var button = document.createElement('button');
            button.type = 'button';
            button.className = 'btn-sm xrm-move-btn';
            button.setAttribute('data-action', 'move-stage');
            button.innerHTML = (window.GBIcons ? window.GBIcons.html('arrowRight', 14) : '') +
                '<span>' + esc(t('xrm-move-stage', 'Move to stage')) + '</span>';
            host.appendChild(button);
        }
        if (selectedId && dealId(card) === selectedId) {
            card.classList.add('selected');
            card.setAttribute('aria-current', 'true');
        }
    }

    function enhanceAll(scope) {
        var view = scope || root();
        if (!view) return;
        view.querySelectorAll('.deal-card, .pipeline-card').forEach(enhanceCard);
    }

    function openForCard(card, preferred) {
        if (!card) return;
        var id = dealId(card);
        if (!id) return;
        selectCard(card);
        if (typeof X.openPanel === 'function') X.openPanel(card, preferred);
    }

    function openRecord(card) {
        var id = dealId(card);
        if (id && window.openXrmRecordDetail) window.openXrmRecordDetail('lead', id);
    }

    document.addEventListener('click', function(event) {
        var move = event.target.closest('[data-action="move-stage"]');
        if (move) {
            event.preventDefault();
            event.stopPropagation();
            openForCard(move.closest('.deal-card, .pipeline-card'));
            return;
        }
        var card = event.target.closest('.deal-card, .pipeline-card');
        if (card && !event.target.closest('button, a, [data-action]')) selectCard(card);
    }, true);

    document.addEventListener('keydown', function(event) {
        if (!event.target.closest) return;
        var card = event.target.closest('.deal-card, .pipeline-card');
        if (!card || event.target.closest('button, a, select, input, textarea')) return;
        var key = event.key;
        if (key === 'Enter' || key === ' ') {
            event.preventDefault();
            openRecord(card);
            return;
        }
        if (key === 'm' || key === 'M') {
            event.preventDefault();
            openForCard(card);
            return;
        }
        if (event.altKey && (key === 'ArrowLeft' || key === 'ArrowRight')) {
            var list = columns();
            var index = list.findIndex(function(item) {
                return item.name === (card.getAttribute('data-deal-stage') || '');
            });
            var next = list[index + (key === 'ArrowRight' ? 1 : -1)];
            if (next) {
                event.preventDefault();
                openForCard(card, next.name);
            }
        }
    });

    var view = root();
    if (view) {
        view.addEventListener('dragstart', function(event) {
            var card = event.target.closest('.deal-card, .pipeline-card');
            if (!card || event.target.closest('button')) return;
            dragId = dealId(card);
            if (!dragId) return;
            window.setXrmPipelineDragged(true);
            event.dataTransfer.setData('text/plain', dragId);
            event.dataTransfer.effectAllowed = 'move';
            card.classList.add('dragging');
        });
        view.addEventListener('dragend', function() {
            dragId = '';
            window.setXrmPipelineDragged(false);
            view.querySelectorAll('.dragging').forEach(function(card) { card.classList.remove('dragging'); });
            view.querySelectorAll('.drag-over').forEach(function(zone) { zone.classList.remove('drag-over'); });
        });
        view.addEventListener('dragover', function(event) {
            var zone = event.target.closest('.pipeline-cards');
            if (!zone) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = 'move';
            zone.classList.add('drag-over');
        });
        view.addEventListener('dragleave', function(event) {
            var zone = event.target.closest('.pipeline-cards');
            if (zone && !zone.contains(event.relatedTarget)) zone.classList.remove('drag-over');
        });
        view.addEventListener('drop', function(event) {
            var zone = event.target.closest('.pipeline-cards');
            if (!zone) return;
            event.preventDefault();
            zone.classList.remove('drag-over');
            var id = event.dataTransfer.getData('text/plain') || dragId;
            var target = zone.closest('.pipeline-column');
            var stage = target ? target.getAttribute('data-stage') : '';
            var card = id ? view.querySelector('.deal-card[data-deal-id="' + id + '"], .pipeline-card[data-deal-id="' + id + '"]') : null;
            if (!card || !stage) return;
            if ((card.getAttribute('data-deal-stage') || '') === stage) return;
            // Dropping opens the preview; the move only happens on confirm.
            openForCard(card, stage);
        });
    }

    document.body.addEventListener('htmx:afterSwap', function(event) {
        var target = event.target;
        if (!target || !target.classList || !target.classList.contains('pipeline-cards')) return;
        enhanceAll(target);
        if (!pendingSelect) return;
        var card = root().querySelector('.deal-card[data-deal-id="' + pendingSelect.id + '"], .pipeline-card[data-deal-id="' + pendingSelect.id + '"]');
        if (!card) return;
        selectCard(card);
        if (pendingFocus) {
            card.focus();
            pendingFocus = false;
        }
    });

    window.addEventListener('xrm:stages-rendered', function() { enhanceAll(); });
    window.addEventListener('localeChanged', function() {
        if (typeof X.isPanelOpen === 'function' && X.isPanelOpen() && typeof X.reopenForLocale === 'function') {
            X.reopenForLocale();
        } else {
            enhanceAll();
        }
    });

    X.t = t;
    X.esc = esc;
    X.money = money;
    X.signedMoney = signedMoney;
    X.dateLabel = dateLabel;
    X.fieldLabel = fieldLabel;
    X.stageLabel = stageLabel;
    X.columns = columns;
    X.columnFor = columnFor;
    X.dealId = dealId;
    X.dealTitle = dealTitle;
    X.selectCard = selectCard;
    X.updateCount = updateCount;
    X.announce = announce;
    X.queueSelection = queueSelection;
    X.enhanceAll = enhanceAll;
    X.openForCard = openForCard;

    enhanceAll();
})();
