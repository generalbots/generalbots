"use strict";
// #3473 — moving a deal through the pipeline with a visible forecast preview.
//
// One path for every input: dragging a card, using its visible "Move to stage"
// button (keyboard/touch) or Alt+Arrow on a focused card all open the same
// side panel. The panel previews value, win probability, expected close and
// the weighted forecast delta, lists the required fields, keeps the
// originating account and eligible contact visible, and confirms the move.
// The confirmed move is optimistic: the card and the column counts change at
// once, then the PUT either persists or restores the column, selection and
// counts on rejection.
(function() {
    var STAGE_KEYS = {
        new: 'xrm-stage-lead',
        qualified: 'xrm-stage-qualified',
        proposal: 'xrm-stage-proposal',
        negotiation: 'xrm-stage-negotiation',
        won: 'xrm-stage-won',
        lost: 'xrm-stage-lost'
    };
    var activeCard = null;
    var preview = null;
    var previewRequest = 0;
    var focusBefore = null;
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
        var prefix = Number(delta) > 0 ? '+' : '';
        return prefix + money(delta, currency);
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

    // ------------------------------------------------------------------
    // Panel
    // ------------------------------------------------------------------
    function ensurePanel() {
        var panel = document.getElementById('xrm-stage-panel');
        if (panel) return panel;
        panel = document.createElement('aside');
        panel.id = 'xrm-stage-panel';
        panel.className = 'xrm-stage-panel';
        panel.hidden = true;
        panel.setAttribute('role', 'dialog');
        panel.setAttribute('aria-modal', 'false');
        panel.setAttribute('aria-labelledby', 'xrm-stage-panel-title');
        panel.innerHTML =
            '<header class="xrm-stage-panel-head">' +
            '<div class="xrm-stage-panel-heading">' +
            '<h2 class="xrm-stage-panel-title" id="xrm-stage-panel-title" data-i18n="xrm-move-stage">' + esc(t('xrm-move-stage', 'Move to stage')) + '</h2>' +
            '<p class="xrm-stage-panel-deal" id="xrm-stage-panel-deal"></p>' +
            '</div>' +
            '<button type="button" class="xrm-stage-panel-close" data-stage-close data-i18n-aria-label="action-close" aria-label="' + esc(t('action-close', 'Close')) + '">×</button>' +
            '</header>' +
            '<div class="xrm-stage-panel-body">' +
            '<div class="xrm-stage-panel-route">' +
            '<span class="xrm-stage-panel-label" data-i18n="xrm-move-from">' + esc(t('xrm-move-from', 'From')) + '</span>' +
            '<strong class="xrm-stage-panel-from" id="xrm-stage-panel-from"></strong>' +
            '<label class="xrm-stage-panel-label" for="xrm-stage-select" data-i18n="xrm-move-to">' + esc(t('xrm-move-to', 'To')) + '</label>' +
            '<select class="xrm-stage-select" id="xrm-stage-select"></select>' +
            '</div>' +
            '<div class="xrm-stage-panel-preview" id="xrm-stage-panel-preview" role="status" aria-live="polite" aria-atomic="true"></div>' +
            '<div class="xrm-stage-panel-required" id="xrm-stage-panel-required"></div>' +
            '<div class="xrm-stage-panel-context" id="xrm-stage-panel-context"></div>' +
            '</div>' +
            '<footer class="xrm-stage-panel-foot">' +
            '<span class="xrm-stage-panel-status" id="xrm-stage-panel-status" role="status" aria-live="polite" aria-atomic="true"></span>' +
            '<div class="xrm-stage-panel-actions">' +
            '<button type="button" class="btn-secondary" data-stage-close data-i18n="xrm-move-cancel">' + esc(t('xrm-move-cancel', 'Cancel')) + '</button>' +
            '<button type="button" class="btn-primary" id="xrm-stage-confirm">' + esc(t('xrm-move-confirm', 'Move deal')) + '</button>' +
            '</div>' +
            '</footer>';
        document.body.appendChild(panel);
        panel.addEventListener('change', function(event) {
            if (event.target && event.target.id === 'xrm-stage-select') loadPreview(event.target.value);
        });
        panel.addEventListener('click', function(event) {
            if (event.target.closest('[data-stage-close]')) { closePanel(true); return; }
            if (event.target.closest('#xrm-stage-confirm')) confirmMove();
        });
        return panel;
    }

    function setStatus(text, assertive) {
        var node = document.getElementById('xrm-stage-panel-status');
        if (!node) return;
        node.setAttribute('role', assertive ? 'alert' : 'status');
        node.setAttribute('aria-live', assertive ? 'assertive' : 'polite');
        node.textContent = text || '';
    }

    function announce(text, assertive) {
        var box = document.getElementById('stage-admin-result');
        if (!box) return;
        box.setAttribute('role', assertive ? 'alert' : 'status');
        box.setAttribute('aria-live', assertive ? 'assertive' : 'polite');
        box.textContent = text || '';
        setTimeout(function() { if (box.textContent === text) box.textContent = ''; }, 8000);
    }

    function selectOptions(currentStage, preferred) {
        var select = document.getElementById('xrm-stage-select');
        if (!select) return;
        var options = columns().filter(function(item) { return item.name !== currentStage; });
        select.innerHTML = options.map(function(item) {
            return '<option value="' + esc(item.name) + '">' + esc(stageLabel(item.name)) + '</option>';
        }).join('');
        var target = preferred && options.some(function(item) { return item.name === preferred; })
            ? preferred : (options[0] ? options[0].name : '');
        select.value = target;
        return target;
    }

    function openPanel(card, preferred) {
        if (!card) return;
        activeCard = card;
        preview = null;
        focusBefore = document.activeElement;
        var panel = ensurePanel();
        panel.hidden = false;
        panel.classList.add('open');
        var from = (card.getAttribute('data-deal-stage') || '').trim();
        var heading = document.getElementById('xrm-stage-panel-deal');
        if (heading) heading.textContent = dealTitle(card);
        var fromNode = document.getElementById('xrm-stage-panel-from');
        if (fromNode) fromNode.textContent = stageLabel(from);
        var target = selectOptions(from, preferred);
        var confirm = document.getElementById('xrm-stage-confirm');
        if (confirm) {
            confirm.disabled = true;
            confirm.textContent = t('xrm-move-confirm', 'Move deal');
        }
        var context = document.getElementById('xrm-stage-panel-context');
        if (context) context.innerHTML = '';
        var required = document.getElementById('xrm-stage-panel-required');
        if (required) required.innerHTML = '';
        setStatus('');
        var previewNode = document.getElementById('xrm-stage-panel-preview');
        if (previewNode) previewNode.innerHTML = '<div class="xrm-stage-panel-loading">' + esc(t('xrm-loading', 'Loading…')) + '</div>';
        if (target) loadPreview(target);
        if (window.i18n && window.i18n.translatePage) window.i18n.translatePage(panel);
        var select = document.getElementById('xrm-stage-select');
        if (select) select.focus();
    }

    function closePanel(restoreFocus) {
        var panel = document.getElementById('xrm-stage-panel');
        if (panel) {
            panel.classList.remove('open');
            panel.hidden = true;
        }
        activeCard = null;
        preview = null;
        var target = restoreFocus ? (focusBefore && focusBefore.isConnected ? focusBefore : null) : null;
        focusBefore = null;
        if (target && typeof target.focus === 'function') target.focus();
    }

    // ------------------------------------------------------------------
    // Preview
    // ------------------------------------------------------------------
    function loadPreview(stage) {
        var card = activeCard;
        var id = dealId(card);
        if (!id || !stage) return;
        var request = ++previewRequest;
        var panel = ensurePanel();
        panel.classList.add('open');
        var confirm = document.getElementById('xrm-stage-confirm');
        if (confirm) confirm.disabled = true;
        setStatus('');
        fetch('/api/xrm/leads/' + encodeURIComponent(id) + '/stage-preview?stage=' + encodeURIComponent(stage), {
            headers: window.authHeaders()
        }).then(function(response) {
            if (!response.ok) throw new Error('HTTP ' + response.status);
            return response.json();
        }).then(function(data) {
            if (request !== previewRequest || !activeCard) return;
            preview = data;
            renderPreview(data);
        }).catch(function(error) {
            if (request !== previewRequest) return;
            preview = null;
            var node = document.getElementById('xrm-stage-panel-preview');
            if (node) node.innerHTML = '<div class="xrm-stage-panel-error" role="alert">' +
                esc(t('xrm-move-preview-failed', 'Preview unavailable. Try again.')) + '</div>';
            setStatus(t('xrm-move-preview-failed', 'Preview unavailable. Try again.'), true);
            if (window.gbLogError) gbLogError(error, 'xrm-pipeline preview');
            else console.error('xrm-pipeline preview', error);
        });
    }

    function renderPreview(data) {
        var node = document.getElementById('xrm-stage-panel-preview');
        var delta = Number(data.weighted_delta) || 0;
        var deltaClass = delta > 0 ? 'up' : (delta < 0 ? 'down' : 'flat');
        if (node) {
            node.innerHTML =
                '<div class="xrm-stage-facts">' +
                fact('xrm-move-value', 'Deal value', money(data.value, data.currency)) +
                fact('xrm-move-probability', 'Win probability', (Number(data.probability_before) || 0) + '% → ' + (Number(data.probability_after) || 0) + '%') +
                fact('xrm-move-expected-close', 'Expected close', dateLabel(data.expected_close)) +
                '<div class="xrm-stage-fact"><dt>' + esc(t('xrm-move-forecast-change', 'Forecast change')) + '</dt>' +
                '<dd class="xrm-stage-delta ' + deltaClass + '">' + esc(signedMoney(delta, data.currency)) + '</dd></div>' +
                '</div>';
        }
        renderRequired(data);
        renderContext(data);
        var confirm = document.getElementById('xrm-stage-confirm');
        if (confirm) {
            confirm.disabled = !data.can_move;
            confirm.textContent = data.same_stage
                ? t('xrm-move-same-stage', 'Already in this stage')
                : t('xrm-move-confirm', 'Move deal');
        }
    }

    function fact(key, fallback, value) {
        return '<div class="xrm-stage-fact"><dt>' + esc(t(key, fallback)) + '</dt><dd>' + esc(value) + '</dd></div>';
    }

    function renderRequired(data) {
        var node = document.getElementById('xrm-stage-panel-required');
        if (!node) return;
        var required = data.required_fields || [];
        var missing = data.missing_fields || [];
        if (!required.length) { node.innerHTML = ''; return; }
        var rows = required.map(function(key) {
            var isMissing = missing.indexOf(key) >= 0;
            return '<li class="' + (isMissing ? 'missing' : 'ready') + '">' +
                '<span aria-hidden="true">' + (isMissing ? '○' : '✓') + '</span>' + esc(fieldLabel(key)) + '</li>';
        }).join('');
        node.innerHTML = '<h3 class="xrm-stage-panel-subtitle">' + esc(t('xrm-move-required', 'Required fields')) + '</h3>' +
            '<ul class="xrm-stage-required-list">' + rows + '</ul>' +
            (missing.length
                ? '<p class="xrm-stage-panel-hint" role="alert">' +
                    esc(t('xrm-move-missing', 'Missing required fields: {fields}', {
                        fields: missing.map(fieldLabel).join(', ')
                    })) + '</p>'
                : '');
    }

    function renderContext(data) {
        var node = document.getElementById('xrm-stage-panel-context');
        if (!node) return;
        var rows = '';
        if (data.account) {
            rows += '<div class="xrm-stage-context-row"><span class="xrm-stage-panel-label">' +
                esc(t('xrm-move-account', 'Account')) + '</span><span>' + esc(data.account) + '</span></div>';
        }
        if (data.contact && data.contact.name) {
            rows += '<div class="xrm-stage-context-row"><span class="xrm-stage-panel-label">' +
                esc(t('xrm-move-contact', 'Contact')) + '</span><span>' + esc(data.contact.name) + '</span></div>';
        }
        if (data.contact && data.contact.email) {
            var subject = t('xrm-move-email-subject', 'Following up on {deal}', { deal: data.title });
            rows += '<div class="xrm-stage-context-row"><a class="btn-sm xrm-stage-email" href="mailto:' +
                esc(data.contact.email) + '?subject=' + encodeURIComponent(subject) + '">' +
                (window.GBIcons ? window.GBIcons.html('message', 14) : '') +
                '<span>' + esc(t('xrm-move-email', 'Email')) + '</span></a>' +
                '<span class="xrm-stage-panel-hint-inline">' + esc(data.contact.email) + '</span></div>';
        }
        node.innerHTML = rows;
    }

    // ------------------------------------------------------------------
    // Move (optimistic, with rollback)
    // ------------------------------------------------------------------
    function updateCount(column, delta) {
        if (!column || !delta) return;
        var badge = column.querySelector('.pipeline-count');
        if (!badge || /[a-z]/i.test((badge.textContent || '').trim())) return;
        var current = parseInt(badge.textContent, 10);
        if (isNaN(current)) return;
        badge.textContent = String(Math.max(0, current + delta));
    }

    function setCardStage(card, stage) {
        if (!card) return;
        card.setAttribute('data-deal-stage', stage);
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

    function confirmMove() {
        var select = document.getElementById('xrm-stage-select');
        var stage = select ? select.value : '';
        if (!activeCard || !stage || !preview || !preview.can_move) return;
        performMove(activeCard, stage);
    }

    function performMove(card, stage) {
        var sourceCards = card.closest('.pipeline-cards');
        var sourceColumn = card.closest('.pipeline-column');
        var targetColumn = columnFor(stage) ? columnFor(stage).column : null;
        var targetCards = targetColumn ? targetColumn.querySelector('.pipeline-cards') : null;
        if (!sourceCards || !targetCards) {
            setStatus(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            return;
        }
        var id = dealId(card);
        var fromStage = card.getAttribute('data-deal-stage') || '';
        var nextSibling = card.nextElementSibling;
        var confirm = document.getElementById('xrm-stage-confirm');
        var select = document.getElementById('xrm-stage-select');
        if (confirm) confirm.disabled = true;
        if (select) select.disabled = true;
        setStatus(t('xrm-move-moving', 'Moving…'));

        // Optimistic: the card and both column counts move before the server
        // answers. Every reference needed for rollback is captured above.
        targetCards.appendChild(card);
        setCardStage(card, stage);
        selectCard(card);
        updateCount(sourceColumn, -1);
        updateCount(targetColumn, 1);

        fetch('/api/xrm/leads/' + encodeURIComponent(id) + '/stage?stage=' + encodeURIComponent(stage), {
            method: 'PUT', headers: window.authHeaders()
        }).then(function(response) {
            if (!response.ok) throw new Error('HTTP ' + response.status);
            return response;
        }).then(function() {
            pendingSelect = { id: id, stage: stage };
            pendingFocus = true;
            announce(t('xrm-move-saved', 'Moved to {stage}', { stage: stageLabel(stage) }));
            closePanel(false);
            // One dispatch updates the column counts, the cards, the summary
            // and the forecast exactly once.
            document.body.dispatchEvent(new CustomEvent('xrm:stage-changed'));
        }).catch(function(error) {
            if (card.parentNode) card.parentNode.removeChild(card);
            if (nextSibling && nextSibling.parentNode === sourceCards) {
                sourceCards.insertBefore(card, nextSibling);
            } else {
                sourceCards.appendChild(card);
            }
            setCardStage(card, fromStage);
            selectCard(card);
            updateCount(sourceColumn, 1);
            updateCount(targetColumn, -1);
            if (confirm) confirm.disabled = !(preview && preview.can_move);
            if (select) select.disabled = false;
            setStatus(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            announce(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            if (window.gbLogError) gbLogError(error, 'xrm-pipeline move');
            else console.error('xrm-pipeline move', error);
        });
    }

    // ------------------------------------------------------------------
    // Card enhancement, keyboard and drag
    // ------------------------------------------------------------------
    function enhanceCard(card) {
        if (!card || !dealId(card)) return;
        card.setAttribute('tabindex', '0');
        if (!card.hasAttribute('aria-label')) {
            var stage = card.getAttribute('data-deal-stage') || '';
            card.setAttribute('aria-label', dealTitle(card) + (stage ? ' — ' + stageLabel(stage) : ''));
        }
        var stage = card.getAttribute('data-deal-stage');
        if (!stage) {
            var column = card.closest('.pipeline-column');
            stage = column ? (column.getAttribute('data-stage') || '') : '';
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
        openPanel(card, preferred);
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
        var card = event.target.closest && event.target.closest('.deal-card, .pipeline-card');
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
            var current = card.getAttribute('data-deal-stage') || '';
            var index = list.findIndex(function(item) { return item.name === current; });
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

    document.body.addEventListener('xrm:stages-rendered', function() { enhanceAll(); });
    window.addEventListener('localeChanged', function() {
        if (activeCard) openPanel(activeCard, (document.getElementById('xrm-stage-select') || {}).value);
        else enhanceAll();
    });

    enhanceAll();
})();
