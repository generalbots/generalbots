/* #3067 — CRM pipeline board (Pipeline tab).
 *
 * The tab renders a real kanban: one column per stage from
 * /api/crm/pipeline/stages, and each column's deal cards from
 * /api/crm/pipeline?stage=<stage>. The server cards arrive as
 * `.pipeline-card[data-id]` fragments and are normalized here to the board
 * contract the deep links and the pipeline UAT rely on: every card becomes a
 * `.deal-card[data-deal-id]` carrying `data-deal-stage` / `data-deal-contact`,
 * the amount and the contact.
 *
 * This module also owns the Board/Analytics switch, the drag-and-drop stage
 * change and the refresh hooks consumed by crm-stages.js and crm-records.js
 * (`window.renderPipelineStages` / `window.loadCrmStages` /
 * `crm:stage-changed`). Record CRUD lives in crm-records.js. */
"use strict";
window.__CRM_PIPELINE_BUILD = "20261201-unconditional-capture";
(function() {
    // Offline fallback: the six default stages, used when the stage API is
    // unreachable (#1455). Matches DEFAULT_STAGES in botcontacts/src/stages.rs.
    var FALLBACK_STAGES = ['new', 'qualified', 'proposal', 'negotiation', 'won', 'lost'];
    var STAGE_KEYS = {
        new: 'crm-stage-lead',
        qualified: 'crm-stage-qualified',
        proposal: 'crm-stage-proposal',
        negotiation: 'crm-stage-negotiation',
        won: 'crm-stage-won',
        lost: 'crm-stage-lost'
    };

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function esc(value) {
        var amp = '&' + 'amp;';
        var lt = '&' + 'lt;';
        var gt = '&' + 'gt;';
        var quot = '&' + 'quot;';
        var apos = '&' + '#39;';
        var out = String(value == null ? '' : value);
        out = out.split('&').join(amp);
        out = out.split('<').join(lt);
        out = out.split('>').join(gt);
        out = out.split('"').join(quot);
        out = out.split("'").join(apos);
        return out;
    }

    function translate() {
        if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
    }

    function pipelineRoot() {
        return document.getElementById('crm-pipeline-view');
    }

    // ── Board / Analytics switch ───────────────────────────────────────────
    function setPipelineMode(mode) {
        var root = pipelineRoot();
        if (!root) return;
        var board = mode !== 'analytics';
        root.classList.toggle('pipeline-mode-board', board);
        root.classList.toggle('pipeline-mode-analytics', !board);
        root.querySelectorAll('.pipeline-view-btn').forEach(function(btn) {
            var active = btn.getAttribute('data-pipeline-view') === (board ? 'board' : 'analytics');
            btn.classList.toggle('active', active);
            btn.setAttribute('aria-pressed', String(active));
        });
    }
    window.setCrmPipelineMode = setPipelineMode;

    document.addEventListener('click', function(e) {
        var btn = e.target.closest('.pipeline-view-btn');
        if (btn) setPipelineMode(btn.getAttribute('data-pipeline-view'));
    });

    // ── Columns ────────────────────────────────────────────────────────────
    function stageToolbar() {
        return '<div class="stage-toolbar">' +
            '<button id="stage-add-btn" class="btn-secondary" type="button">' +
            esc('+ ' + t('action-add', 'Add') + ' ' + t('crm-stage', 'Stage')) +
            '</button>' +
            '<span id="stage-admin-result" class="stage-admin-result" role="status" aria-live="polite" aria-atomic="true"></span>' +
            '</div>';
    }

    function stageActions() {
        var edit = esc(t('action-edit', 'Edit'));
        var probability = esc(t('crm-probability', 'Probability'));
        var del = esc(t('action-delete', 'Delete'));
        return '<span class="stage-actions">' +
            '<button class="stage-action" type="button" data-action="rename" data-i18n-title="action-edit" data-i18n-aria-label="action-edit" title="' + edit + '" aria-label="' + edit + '">✎</button>' +
            '<button class="stage-action" type="button" data-action="probability" data-i18n-title="crm-probability" data-i18n-aria-label="crm-probability" title="' + probability + '" aria-label="' + probability + '">%</button>' +
            '<button class="stage-action" type="button" data-action="delete" data-i18n-title="action-delete" data-i18n-aria-label="action-delete" title="' + del + '" aria-label="' + del + '">✕</button>' +
            '</span>';
    }

    function addLeadButton() {
        return '<button class="pipeline-add" type="button" data-create="lead">' +
            '<span data-i18n="crm-add-lead">' + esc(t('crm-add-lead', 'Add Lead')) + '</span></button>';
    }

    function cardsContainer(stage) {
        return '<div class="pipeline-cards" hx-get="/api/crm/pipeline?stage=' + encodeURIComponent(stage) +
            '" hx-trigger="load" hx-swap="innerHTML"></div>';
    }

    function countBadge(stage) {
        return '<span class="pipeline-count" hx-get="/api/crm/count?stage=' + encodeURIComponent(stage) +
            '" hx-trigger="load">0</span>';
    }

    function columnClasses(stage) {
        var classes = 'pipeline-column kanban-column';
        if (stage === 'won') classes += ' won';
        if (stage === 'lost') classes += ' lost';
        return classes;
    }

    // API stage rows are data: the header keeps the raw stage name so the board
    // always matches /api/crm/pipeline/stages one-to-one.
    function stageName(stage) {
        var raw = stage && typeof stage === 'object' ? stage.name : stage;
        return raw == null ? '' : String(raw);
    }

    function stageColumn(stage, index) {
        var name = stageName(stage);
        if (!name) return '';
        var stageId = stage && stage.id ? String(stage.id) : '';
        return '<div class="' + columnClasses(name) + '" data-stage="' + esc(name) + '"' +
            (stageId ? ' data-stage-id="' + esc(stageId) + '"' : '') + '>' +
            '<div class="pipeline-header">' +
            '<span class="pipeline-title">' + esc(name) + '</span>' +
            stageActions() +
            countBadge(name) +
            '</div>' +
            cardsContainer(name) +
            (index === 0 ? addLeadButton() : '') +
            '</div>';
    }

    function fallbackColumn(stage) {
        var key = STAGE_KEYS[stage];
        return '<div class="' + columnClasses(stage) + '" data-stage="' + stage + '">' +
            '<div class="pipeline-header">' +
            '<span class="pipeline-title">' + esc(t(key, stage)) + '</span>' +
            countBadge(stage) +
            '</div>' +
            cardsContainer(stage) +
            (stage === 'new' ? addLeadButton() : '') +
            '</div>';
    }

    function renderColumns(html) {
        var container = document.querySelector('.pipeline-container');
        if (!container) return;
        container.innerHTML = html;
        if (window.htmx) htmx.process(container);
        normalizeDealCards(container);
        translate();
        window.dispatchEvent(new CustomEvent('crm:stages-rendered'));
    }

    window.renderPipelineStages = function(stages) {
        var sorted = [];
        if (Array.isArray(stages) && stages.length) {
            sorted = stages.slice().sort(function(a, b) {
                return ((a && a.stage_order) || 0) - ((b && b.stage_order) || 0);
            });
        }
        var columns = sorted.map(function(s, i) { return stageColumn(s, i); }).join('');
        renderColumns(stageToolbar() + (columns || FALLBACK_STAGES.map(fallbackColumn).join('')));
    };

    function renderFallbackColumns() {
        renderColumns(stageToolbar() + FALLBACK_STAGES.map(fallbackColumn).join(''));
    }

    window.loadCrmStages = function() {
        return fetch('/api/crm/pipeline/stages', { headers: window.authHeaders() })
            .then(function(r) { return r.ok ? r.json() : Promise.reject(r.status); })
            .then(function(stages) { window.renderPipelineStages(stages); })
            .catch(function() {
                var container = document.querySelector('.pipeline-container');
                if (!container || !container.querySelector('.pipeline-column')) renderFallbackColumns();
            });
    };

    // ── Deal cards ─────────────────────────────────────────────────────────
    // The server fragment only ships `.pipeline-card[data-id]`; the board
    // contract adds the deal id, stage and contact attributes the deep links
    // and the pipeline UAT query.
    function normalizeDealCards(scope) {
        var root = scope || pipelineRoot();
        if (!root) return;
        root.querySelectorAll('.pipeline-card').forEach(function(card) {
            var id = card.getAttribute('data-id') || '';
            if (id && !card.getAttribute('data-deal-id')) card.setAttribute('data-deal-id', id);
            card.classList.add('deal-card');
            var column = card.closest('.pipeline-column');
            var stage = column ? column.getAttribute('data-stage') : '';
            if (stage) card.setAttribute('data-deal-stage', stage);
            var contact = card.querySelector('.lead-contact');
            if (contact) {
                card.setAttribute('data-deal-contact', (contact.textContent || '').trim());
                contact.classList.add('deal-contact');
            }
            var amount = card.querySelector('.lead-value');
            if (amount) amount.classList.add('deal-amount');
            var title = card.querySelector('.lead-title');
            if (title) title.classList.add('deal-title');
        });
    }
    window.normalizeCrmDealCards = normalizeDealCards;

    document.body.addEventListener('htmx:afterSwap', function(e) {
        var target = e.target;
        if (target && target.classList && target.classList.contains('pipeline-cards')) {
            normalizeDealCards(target);
        }
    });

    // ── Board interactions ─────────────────────────────────────────────────
    var pipelineDragged = false;
    var root = pipelineRoot();
    if (root) {
        root.addEventListener('dragstart', function(e) {
            var card = e.target.closest('.deal-card, .pipeline-card');
            if (!card) return;
            pipelineDragged = true;
            e.dataTransfer.setData('text/plain', card.getAttribute('data-deal-id') || card.getAttribute('data-id') || '');
            e.dataTransfer.effectAllowed = 'move';
            card.classList.add('dragging');
        });
        root.addEventListener('dragend', function() {
            pipelineDragged = false;
            root.querySelectorAll('.pipeline-card.dragging').forEach(function(c) {
                c.classList.remove('dragging');
            });
        });
        root.addEventListener('dragover', function(e) {
            var column = e.target.closest('.pipeline-cards');
            if (!column) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = 'move';
            column.classList.add('drag-over');
        });
        root.addEventListener('dragleave', function(e) {
            var column = e.target.closest('.pipeline-cards');
            if (column && !column.contains(e.relatedTarget)) column.classList.remove('drag-over');
        });
        root.addEventListener('drop', function(e) {
            var column = e.target.closest('.pipeline-cards');
            if (!column) return;
            e.preventDefault();
            column.classList.remove('drag-over');
            var cardId = e.dataTransfer.getData('text/plain');
            var card = cardId ? root.querySelector('.deal-card[data-deal-id="' + cardId + '"]') : null;
            var target = column.closest('.pipeline-column');
            var newStage = target ? target.getAttribute('data-stage') : '';
            if (!cardId || !newStage) return;
            if (card && card.closest('.pipeline-column') === target) return;

            if (card) column.appendChild(card);
            fetch('/api/crm/leads/' + encodeURIComponent(cardId) + '/stage?stage=' + encodeURIComponent(newStage), {
                method: 'PUT', headers: window.authHeaders()
            }).then(function() {
                document.body.dispatchEvent(new CustomEvent('crm:stage-changed'));
            }).catch(function(fetchError) {
                if (window.gbLogError) gbLogError(fetchError, 'crm-pipeline drop');
                else console.error('crm-pipeline drop', fetchError);
            });
        });

        // A card click opens the record panel (amount, stage and contact live
        // in the fragment). Buttons inside the card keep their own handlers.
        // The listener is attached unconditionally below: the shell can create
        // the pipeline root after this module runs, and a root-only listener
        // would be bound to a pane that no longer exists.
    }

    document.addEventListener('dragend', function() { pipelineDragged = false; }, true);

    window.addEventListener('click', function(e) {
        window.__CRM_PIPELINE_CLICK_CALLS = (window.__CRM_PIPELINE_CLICK_CALLS || 0) + 1;
        window.__CRM_PIPELINE_CLICK_TRACE = {
            dragged: pipelineDragged,
            target: e.target ? e.target.className : null,
            blocked: !!(e.target && e.target.closest('button, a, [hx-get], [hx-post], [hx-put], [hx-delete], [data-action]')),
            card: !!(e.target && e.target.closest('.deal-card, .pipeline-card')),
            id: e.target && e.target.closest('.deal-card, .pipeline-card') ? e.target.closest('.deal-card, .pipeline-card').getAttribute('data-deal-id') : null
        };
        if (pipelineDragged) { pipelineDragged = false; return; }
        if (e.target.closest('button, a, [hx-get], [hx-post], [hx-put], [hx-delete], [data-action]')) return;
        var card = e.target.closest('.deal-card, .pipeline-card');
        if (!card) return;
        var id = card.getAttribute('data-deal-id') || card.getAttribute('data-id');
        if (id && window.openCrmRecordDetail) window.openCrmRecordDetail('lead', id);
    }, true);

    // Any successful stage write (kanban card button, or a drag that already
    // dispatched the event itself) refreshes the column counts and the cards.
    document.body.addEventListener('htmx:afterRequest', function(e) {
        var path = (e.detail && e.detail.pathInfo && e.detail.pathInfo.requestPath) || '';
        if (path.indexOf('/stage?stage=') >= 0) {
            document.body.dispatchEvent(new CustomEvent('crm:stage-changed'));
        }
    });

    document.body.addEventListener('crm:stage-changed', function() {
        document.querySelectorAll('.pipeline-count').forEach(function(el) {
            if (window.htmx) htmx.trigger(el, 'load');
        });
        document.querySelectorAll('.pipeline-cards').forEach(function(el) {
            if (window.htmx) htmx.trigger(el, 'load');
        });
    });

    setPipelineMode('board');
    normalizeDealCards();
    window.loadCrmStages();
})();