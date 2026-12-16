"use strict";
// #3473 — forecast preview side panel for a pipeline stage move.
//
// Shows the deal value, the win probability before → after, the expected
// close, the weighted forecast delta, the fields the target stage requires,
// the originating account and an eligible contact. The confirmed move is
// optimistic and rolled back on rejection.
(function() {
    var X = window.XrmStageMove = window.XrmStageMove || {};
    var activeCard = null;
    var preview = null;
    var previewRequest = 0;
    var focusBefore = null;
    var fitFrame = 0;

    function t(key, fallback, params) {
        return X.t ? X.t(key, fallback, params) : fallback;
    }

    function esc(value) {
        return X.esc ? X.esc(value) : String(value == null ? '' : value);
    }

    // #3740 — the panel is a single vertical scroll owner on short screens.
    // Its max-height follows visualViewport so the header and the action
    // buttons are never clipped by a fixed 88vh box, and the sheet moves up
    // with the on-screen keyboard instead of hiding its footer behind it.
    function viewportMetrics() {
        var vv = window.visualViewport;
        var height = vv && vv.height ? vv.height : (window.innerHeight || 0);
        var bottom = 0;
        if (vv && window.innerHeight) {
            bottom = Math.max(0, window.innerHeight - (vv.height + (vv.offsetTop || 0)));
        }
        return {
            height: Math.round(height),
            bottom: Math.round(bottom)
        };
    }

    function fitPanel() {
        var panel = document.getElementById('xrm-stage-panel');
        if (!panel || panel.hidden) return;
        var metrics = viewportMetrics();
        var maxHeight = Math.max(160, metrics.height - 8);
        panel.style.setProperty('--xrm-stage-panel-max-h', maxHeight + 'px');
        panel.style.setProperty('--xrm-stage-panel-bottom', metrics.bottom + 'px');
        panel.classList.toggle('xrm-stage-panel-short', metrics.height < 480);
    }

    function scheduleFit() {
        if (fitFrame) return;
        if (!window.requestAnimationFrame) { fitPanel(); return; }
        fitFrame = window.requestAnimationFrame(function() {
            fitFrame = 0;
            fitPanel();
        });
    }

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
            '<button type="button" class="btn-secondary" data-stage-close data-i18n="action-cancel">' + esc(t('action-cancel', 'Cancel')) + '</button>' +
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
            if (event.target.closest('#xrm-stage-ask')) askInChat();
        });
        panel.addEventListener('keydown', function(event) {
            if (event.key === 'Escape') {
                event.preventDefault();
                closePanel(true);
            }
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

    function selectOptions(currentStage, preferred) {
        var select = document.getElementById('xrm-stage-select');
        if (!select) return '';
        var options = X.columns().filter(function(item) { return item.name !== currentStage; });
        select.innerHTML = options.map(function(item) {
            return '<option value="' + esc(item.name) + '">' + esc(X.stageLabel(item.name)) + '</option>';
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
        fitPanel();
        var from = (card.getAttribute('data-deal-stage') || '').trim();
        var heading = document.getElementById('xrm-stage-panel-deal');
        if (heading) heading.textContent = X.dealTitle(card);
        var fromNode = document.getElementById('xrm-stage-panel-from');
        if (fromNode) fromNode.textContent = X.stageLabel(from);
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
        var card = activeCard;
        var panel = document.getElementById('xrm-stage-panel');
        var inside = panel && focusBefore && panel.contains(focusBefore);
        if (panel) {
            panel.classList.remove('open');
            panel.classList.remove('xrm-stage-panel-short');
            panel.hidden = true;
        }
        activeCard = null;
        preview = null;
        // Cancel returns focus to the card itself, so keyboard and screen
        // reader users land back on the row they were reviewing.
        var target = null;
        if (restoreFocus) {
            if (card && card.isConnected) target = card;
            else if (focusBefore && focusBefore !== document.body && focusBefore.isConnected && !inside) target = focusBefore;
        }
        focusBefore = null;
        if (target && typeof target.focus === 'function') target.focus();
    }

    function isPanelOpen() {
        var panel = document.getElementById('xrm-stage-panel');
        return Boolean(panel && !panel.hidden);
    }

    function reopenForLocale() {
        if (!activeCard) return;
        var select = document.getElementById('xrm-stage-select');
        openPanel(activeCard, select ? select.value : '');
    }

    function loadPreview(stage) {
        var card = activeCard;
        var id = X.dealId(card);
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

    function fact(key, fallback, value) {
        return '<div class="xrm-stage-fact"><dt>' + esc(t(key, fallback)) + '</dt><dd>' + esc(value) + '</dd></div>';
    }

    function renderPreview(data) {
        var node = document.getElementById('xrm-stage-panel-preview');
        var delta = Number(data.weighted_delta) || 0;
        var deltaClass = delta > 0 ? 'up' : (delta < 0 ? 'down' : 'flat');
        if (node) {
            node.innerHTML =
                '<div class="xrm-stage-facts">' +
                fact('xrm-move-value', 'Deal value', X.money(data.value, data.currency)) +
                fact('xrm-move-probability', 'Win probability', (Number(data.probability_before) || 0) + '% → ' + (Number(data.probability_after) || 0) + '%') +
                fact('xrm-move-expected-close', 'Expected close', X.dateLabel(data.expected_close)) +
                '<div class="xrm-stage-fact"><dt>' + esc(t('xrm-move-forecast-change', 'Forecast change')) + '</dt>' +
                '<dd class="xrm-stage-delta ' + deltaClass + '">' + esc(X.signedMoney(delta, data.currency)) + '</dd></div>' +
                '</div>';
        }
        renderRequired(data);
        renderContext(data);
        var confirm = document.getElementById('xrm-stage-confirm');
        if (confirm) {
            var blocked = !data.can_move || data.same_stage ||
                (Array.isArray(data.missing_fields) && data.missing_fields.length > 0);
            confirm.disabled = blocked;
            confirm.textContent = data.same_stage
                ? t('xrm-move-same-stage', 'Already in this stage')
                : t('xrm-move-confirm', 'Move deal');
        }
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
                '<span aria-hidden="true">' + (isMissing ? '○' : '✓') + '</span>' + esc(X.fieldLabel(key)) + '</li>';
        }).join('');
        node.innerHTML = '<h3 class="xrm-stage-panel-subtitle">' + esc(t('xrm-move-required', 'Required fields')) + '</h3>' +
            '<ul class="xrm-stage-required-list">' + rows + '</ul>' +
            (missing.length
                ? '<p class="xrm-stage-panel-hint" role="alert">' +
                    esc(t('xrm-move-missing', 'Missing required fields: {fields}', {
                        fields: missing.map(X.fieldLabel).join(', ')
                    })) + '</p>'
                : '');
    }

    function renderContext(data) {
        var node = document.getElementById('xrm-stage-panel-context');
        if (!node) return;
        var rows = '';
        if (data.account) {
            rows += '<div class="xrm-stage-context-row"><span class="xrm-stage-panel-label">' +
                esc(t('xrm-account', 'Account')) + '</span><span>' + esc(data.account) + '</span></div>';
        }
        if (data.contact && data.contact.name) {
            rows += '<div class="xrm-stage-context-row"><span class="xrm-stage-panel-label">' +
                esc(t('xrm-contact', 'Contact')) + '</span><span>' + esc(data.contact.name) + '</span></div>';
        }
        if (data.contact && data.contact.email) {
            var subject = t('xrm-move-email-subject', 'Following up on {deal}', { deal: data.title });
            // #3487 — the suite's one Send email action replaces the bare
            // mailto: link, so the draft is reviewed and sent inside Mail.
            rows += '<div class="xrm-stage-context-row"><button type="button" class="btn-sm xrm-stage-email"' +
                ' data-gb-send-email data-to="' + esc(data.contact.email) + '"' +
                ' data-subject="' + esc(subject) + '" data-app="xrm" data-entity="deal"' +
                ' data-record-id="' + esc(data.deal_id || data.id || '') + '"' +
                ' data-record-label="' + esc(data.title || '') + '">' +
                (window.GBIcons ? window.GBIcons.html('message', 14) : '') +
                '<span>' + esc(t('xrm-move-email', 'Email')) + '</span></button>' +
                '<span class="xrm-stage-panel-hint-inline">' + esc(data.contact.email) + '</span></div>';
        }
        if (window.GBEntityChat && typeof window.GBEntityChat.mount === 'function') {
            rows += '<div class="xrm-stage-context-row"><button type="button" class="btn-sm xrm-stage-ask" id="xrm-stage-ask">' +
                (window.GBIcons ? window.GBIcons.html('chat', 14) : '') +
                '<span>' + esc(t('xrm-move-chat', 'Summarize recent activity and suggest the next follow-up.')) + '</span>' +
                '</button></div>';
        }
        node.innerHTML = rows;
    }

    function askInChat() {
        var card = activeCard;
        var data = preview;
        var id = X.dealId(card);
        var helper = window.GBEntityChat;
        if (!card || !data || !id || !helper || typeof helper.mount !== 'function') return;
        var context = [
            X.stageLabel(data.from_stage) + ' → ' + X.stageLabel(data.to_stage),
            data.account ? t('xrm-account', 'Account') + ': ' + data.account : '',
            X.money(data.value, data.currency) + ' · ' + (Number(data.probability_after) || 0) + '%',
            data.expected_close ? t('xrm-move-expected-close', 'Expected close') + ': ' + X.dateLabel(data.expected_close) : ''
        ].filter(Boolean).join(' · ');
        helper.mount({
            title: t('xrm-move-chat', 'Summarize recent activity and suggest the next follow-up.'),
            entity: { type: 'deal', id: id, name: data.title },
            context: context,
            question: t('xrm-move-chat', 'Summarize recent activity and suggest the next follow-up.'),
            recheck: function() {
                return {
                    allowed: Boolean(preview && preview.deal_id === id && card.isConnected)
                };
            }
        });
    }

    function performMove(card, stage) {
        var sourceCards = card.closest('.pipeline-cards');
        var sourceColumn = card.closest('.pipeline-column');
        var target = X.columnFor(stage);
        var targetColumn = target ? target.column : null;
        var targetCards = targetColumn ? targetColumn.querySelector('.pipeline-cards') : null;
        if (!sourceCards || !targetCards) {
            setStatus(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            return;
        }
        var id = X.dealId(card);
        var fromStage = card.getAttribute('data-deal-stage') || '';
        var nextSibling = card.nextElementSibling;
        var confirm = document.getElementById('xrm-stage-confirm');
        var select = document.getElementById('xrm-stage-select');
        if (confirm) confirm.disabled = true;
        if (select) select.disabled = true;
        setStatus(t('xrm-move-moving', 'Moving…'));

        // Optimistic: the card and both column counts move before the server
        // answers. Everything needed for rollback was captured above.
        targetCards.appendChild(card);
        card.setAttribute('data-deal-stage', stage);
        X.selectCard(card);
        X.updateCount(sourceColumn, -1);
        X.updateCount(targetColumn, 1);

        fetch('/api/xrm/leads/' + encodeURIComponent(id) + '/stage?stage=' + encodeURIComponent(stage), {
            method: 'PUT', headers: window.authHeaders()
        }).then(function(response) {
            if (!response.ok) throw new Error('HTTP ' + response.status);
            return response;
        }).then(function() {
            X.queueSelection(id);
            X.announce(t('xrm-move-saved', 'Moved to {stage}', { stage: X.stageLabel(stage) }));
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
            card.setAttribute('data-deal-stage', fromStage);
            X.selectCard(card);
            X.updateCount(sourceColumn, 1);
            X.updateCount(targetColumn, -1);
            if (confirm) confirm.disabled = !(preview && preview.can_move);
            if (select) select.disabled = false;
            setStatus(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            X.announce(t('xrm-move-failed', 'The move was not saved. Check your access and try again.'), true);
            if (window.gbLogError) gbLogError(error, 'xrm-pipeline move');
            else console.error('xrm-pipeline move', error);
        });
    }

    function confirmMove() {
        var select = document.getElementById('xrm-stage-select');
        var stage = select ? select.value : '';
        if (!activeCard || !stage || !preview || !preview.can_move) return;
        performMove(activeCard, stage);
    }

    // Recompute the sheet height on rotation, resize and keyboard open/close;
    // selection and the rendered preview stay untouched.
    if (window.visualViewport) {
        window.visualViewport.addEventListener('resize', scheduleFit);
        window.visualViewport.addEventListener('scroll', scheduleFit);
    }
    window.addEventListener('resize', scheduleFit);
    window.addEventListener('orientationchange', function() {
        scheduleFit();
        window.setTimeout(fitPanel, 180);
    });

    X.openPanel = openPanel;
    X.closePanel = closePanel;
    X.isPanelOpen = isPanelOpen;
    X.reopenForLocale = reopenForLocale;
    X.fitPanel = fitPanel;
})();
