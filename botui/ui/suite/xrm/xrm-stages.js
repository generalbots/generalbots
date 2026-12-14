"use strict";
(function() {
    function showStageResult(text) {
        var el = document.getElementById('stage-admin-result');
        if (el) {
            var lower = String(text || '').toLowerCase();
            var isAlert = /fail|error|blocked|required|must|unavailable/.test(lower);
            el.setAttribute('role', isAlert ? 'alert' : 'status');
            el.setAttribute('aria-live', isAlert ? 'assertive' : 'polite');
            el.setAttribute('aria-atomic', 'true');
            el.textContent = text;
        }
        setTimeout(function() { if (el) el.textContent = ''; }, 8000);
    }

    function api(url, opts) {
        return fetch(url, Object.assign({
            headers: window.authHeaders({ 'Content-Type': 'application/json' })
        }, opts || {})).catch(function() {
            showStageResult(typeof window.gbT === 'function'
                ? window.gbT('xrm-stage-request-failed', 'The request did not reach the server. Check your connection and try again.')
                : 'The request did not reach the server. Check your connection and try again.');
            return { ok: false, status: 0 };
        });
    }

    function reloadStages() {
        if (window.loadXrmStages) return window.loadXrmStages();
        fetch('/api/xrm/pipeline/stages', { headers: window.authHeaders() })
            .then(function(r) { return r.ok ? r.json() : Promise.reject(r.status); })
            .then(function(stages) { window.renderPipelineStages(stages); })
            .catch(function(status) { showStageResult('Stage refresh failed (' + status + ')'); });
    }

    function openAddStage() {
        var modal = document.getElementById('xrm-modal');
        var content = document.getElementById('xrm-modal-content');
        if (!modal || !content) return;
        content.innerHTML =
            '<h3>' + (window.gbT ? window.gbT('xrm-add-stage', 'Add stage') : 'Add stage') + '</h3>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">Name</label>' +
            '<input id="stage-name-input" class="xrm-form-input" maxlength="60" placeholder="e.g. Contract review"></div>' +
            '<div class="xrm-form-group"><label class="xrm-form-label">Probability %</label>' +
            '<input id="stage-prob-input" class="xrm-form-input" type="number" min="0" max="100" value="50"></div>' +
            '<div class="xrm-form-actions">' +
            '<button class="xrm-form-btn secondary" onclick="closeXrmModal()">Cancel</button>' +
            '<button class="xrm-form-btn primary" id="stage-create-btn">Create stage</button>' +
            '</div>';
        modal.classList.add('open');
        document.getElementById('stage-name-input').focus();
        document.getElementById('stage-create-btn').addEventListener('click', function() {
            var name = (document.getElementById('stage-name-input').value || '').trim();
            var probability = parseInt(document.getElementById('stage-prob-input').value, 10) || 0;
            if (!name) { showStageResult('Stage name required'); return; }
            api('/api/xrm/pipeline/stages', {
                method: 'POST', body: JSON.stringify({ name: name, probability: probability })
            }).then(function(resp) {
                if (!resp.ok) {
                    showStageResult('Create failed (' + resp.status + ')');
                    return;
                }
                window.closeXrmModal();
                showStageResult('Stage created');
                reloadStages();
            });
        });
    }

    document.addEventListener('click', function(e) {
        if (e.target.closest('#stage-add-btn')) {
            openAddStage();
            return;
        }
        var btn = e.target.closest('.stage-action');
        if (!btn) return;
        var col = btn.closest('.pipeline-column');
        var stageId = col && col.dataset.stageId;
        var stageName = (col && col.dataset.stage) || '';
        if (!stageId) { showStageResult('Static column — configure stages first'); return; }

        if (btn.dataset.action === 'rename') {
            if (window.GBModal && typeof window.GBModal.prompt === 'function') {
                window.GBModal.prompt('Rename stage "' + stageName + '" to:', stageName, 'Rename stage', function(name) {
                    if (!name || name.trim() === stageName) return;
                    api('/api/xrm/pipeline/stages/' + stageId, {
                        method: 'PUT', body: JSON.stringify({ name: name.trim() })
                    }).then(function(resp) {
                        showStageResult(resp.ok ? 'Stage renamed' : 'Rename failed (' + resp.status + ')');
                        if (resp.ok) reloadStages();
                    });
                });
            }
        } else if (btn.dataset.action === 'probability') {
            if (window.GBModal && typeof window.GBModal.prompt === 'function') {
                window.GBModal.prompt('Win probability % for "' + stageName + '":', '50', 'Win probability', function(raw) {
                    if (raw === null) return;
                    var probability = parseInt(raw, 10);
                    if (isNaN(probability) || probability < 0 || probability > 100) {
                        showStageResult('Probability must be 0-100');
                        return;
                    }
                    api('/api/xrm/pipeline/stages/' + stageId, {
                        method: 'PUT', body: JSON.stringify({ probability: probability })
                    }).then(function(resp) {
                        showStageResult(resp.ok ? 'Probability updated' : 'Update failed (' + resp.status + ')');
                        if (resp.ok) reloadStages();
                    });
                });
            }
        } else if (btn.dataset.action === 'delete') {
            if (window.GBModal && typeof window.GBModal.confirm === 'function') {
                window.GBModal.confirm(
                    window.gbT
                        ? window.gbT('xrm-delete-stage-confirm', 'Delete stage "{name}"? Blocked while leads still use it.', { name: stageName })
                        : 'Delete stage "' + stageName + '"? Blocked while leads still use it.',
                    'Confirm', function() {
                    api('/api/xrm/pipeline/stages/' + stageId, { method: 'DELETE' }).then(function(resp) {
                        if (resp.ok) {
                            showStageResult('Stage deleted');
                            reloadStages();
                        } else if (resp.status === 409) {
                            showStageResult('Stage still holds leads — move them first');
                        } else {
                            showStageResult('Delete failed (' + resp.status + ')');
                        }
                    });
                });
            }
        }
    });
})();
