"use strict";
(function() {
    function headers(json) {
        return window.authHeaders(json ? { 'Content-Type': 'application/json' } : {});
    }

    var GRIDS = {
        opportunities: { body: 'opportunities-table-body', all: 'opps-check-all', count: 'opps-bulk-count', result: 'opps-bulk-result', bar: 'opps-bulk-bar' },
        deals: { body: 'deals-table-body', all: 'deals-check-all', count: 'deals-bulk-count', result: 'deals-bulk-result', bar: 'deals-bulk-bar' },
        contacts: { body: 'contacts-table-body', all: 'contacts-check-all', count: 'contacts-bulk-count', result: 'contacts-bulk-result', bar: 'contacts-bulk-bar' }
    };

    var selections = {};

    function config(grid) { return GRIDS[grid]; }

    function selection(grid) {
        return selections[grid] || (window.GBBulkSelection ? window.GBBulkSelection.get(grid) : null);
    }

    function selectedIds(grid) {
        var sel = selection(grid);
        if (sel) return sel.ids();
        var cfg = config(grid);
        var body = document.getElementById(cfg.body);
        if (!body) return [];
        return Array.prototype.slice
            .call(body.querySelectorAll('input.opp-select:checked'))
            .map(function(cb) { return cb.closest('tr').dataset.id; })
            .filter(Boolean);
    }

    function previewDelete(grid) {
        var sel = selection(grid);
        return sel ? sel.previewDelete() : 'Delete the selected records? This cannot be undone.';
    }

    function registerSelections() {
        if (!window.GBBulkSelection) return;
        Object.keys(GRIDS).forEach(function(grid) {
            var cfg = config(grid);
            selections[grid] = window.GBBulkSelection.register(grid, {
                body: cfg.body,
                bar: cfg.bar,
                count: cfg.count,
                selectAll: cfg.all,
                notice: function(text) { notice(grid, text); }
            });
        });
    }

    function notice(grid, text) {
        var cfg = config(grid);
        var elId = cfg && cfg.result ? cfg.result : (grid === 'campaigns' ? 'campaign-result' : null);
        var el = elId ? document.getElementById(elId) : null;
        if (el) {
            var lower = String(text || '').toLower();
            var isAlert = /fail|error|unavailable|blocked|required|first|denied/.test(lower);
            el.setAttribute('role', isAlert ? 'alert' : 'status');
            el.setAttribute('aria-live', isAlert ? 'assertive' : 'polite');
            el.setAttribute('aria-atomic', 'true');
            el.textContent = text;
        }
        setTimeout(function() { if (el) el.textContent = ''; }, 8000);
    }

    document.addEventListener('change', function(e) {
        var grid = gridForCheckbox(e.target);
        if (!grid) return;
        var cfg = config(grid);
        if (e.target.getAttribute('id') === cfg.all) {
            var body = document.getElementById(cfg.body);
            if (body) {
                Array.prototype.slice.call(body.querySelectorAll('input.opp-select')).forEach(function(cb) {
                    cb.checked = e.target.checked;
                });
            }
        }
        refreshCount(grid);
    });

    function gridForCheckbox(el) {
        if (!el || el.type !== 'checkbox') return null;
        var elId = el.getAttribute ? el.getAttribute('id') : null;
        var headerMatch = Object.keys(GRIDS).filter(function(g) { return GRIDS[g].all === elId; });
        if (headerMatch[0]) return headerMatch[0];
        var body = el.closest('tbody');
        if (!body) return null;
        var match = Object.keys(GRIDS).filter(function(g) { return GRIDS[g].body === body.id; });
        return match[0] || null;
    }

    function bulk(grid, action, extra) {
        var ids = selectedIds(grid);
        if (!ids.length) { notice(grid, 'Select rows first'); return; }
        fetch('/api/xrm/leads/bulk', {
            method: 'POST',
            headers: headers(true),
            body: JSON.stringify(Object.assign({ ids: ids, action: action }, extra || {}))
        }).then(function(resp) {
            if (!resp.ok) { notice(grid, 'Bulk action failed (' + resp.status + ')'); return; }
            return resp.json().then(function(r) {
                notice(grid, 'Updated ' + (r.updated || 0) + ', deleted ' + (r.deleted || 0) +
                    (r.failed && r.failed.length ? ', failed ' + r.failed.length : ''));
                window.reloadXrmGrid(grid);
            });
        })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "bulk")
                                : console.error("if", fetchError);
          });
    }

    var LOST_REASONS = [
        { value: 'price', label: 'Price / budget' },
        { value: 'competitor', label: 'Lost to a competitor' },
        { value: 'timing', label: 'Bad timing' },
        { value: 'no_decision', label: 'No decision' },
        { value: 'feature_gap', label: 'Missing feature' },
        { value: 'other', label: 'Other' }
    ];

    function lostReasonLabel(value) {
        for (var i = 0; i < LOST_REASONS.length; i++) {
            if (LOST_REASONS[i].value === value) return LOST_REASONS[i].label;
        }
        return value;
    }

    function askLostReason(onPick) {
        var modal = document.getElementById('xrm-modal');
        var content = document.getElementById('xrm-modal-content');
        if (!modal || !content) {
            notice('opportunities', 'Lost-reason dialog unavailable — open XRM in the suite');
            return;
        }
        var options = LOST_REASONS.map(function(r) {
            return '<option value="' + r.value + '">' + r.label + '</option>';
        }).join('');
        content.innerHTML =
            '<div class="xrm-form">' +
            '<h3 data-i18n="xrm-lost-reason-title">Why was the deal lost?</h3>' +
            '<p class="xrm-form-hint">The reason is saved with every selected opportunity ' +
            'and drives loss reporting.</p>' +
            '<label class="xrm-form-label" for="xrm-lost-reason-pick">Lost reason</label>' +
            '<select class="xrm-form-input" id="xrm-lost-reason-pick">' +
            '<option value="">Choose a reason…</option>' + options + '</select>' +
            '<div class="xrm-form-actions">' +
            '<button type="button" class="btn-secondary" id="xrm-lost-cancel">Cancel</button>' +
            '<button type="button" class="btn-danger" id="xrm-lost-confirm" disabled>Mark lost</button>' +
            '</div></div>';
        var pick = document.getElementById('xrm-lost-reason-pick');
        var confirmBtn = document.getElementById('xrm-lost-confirm');
        var cancelBtn = document.getElementById('xrm-lost-cancel');
        function close() { window.closeXrmModal(); }
        if (pick) {
            pick.addEventListener('change', function () {
                confirmBtn.disabled = !pick.value;
            });
            pick.focus();
        }
        if (cancelBtn) cancelBtn.addEventListener('click', close);
        if (confirmBtn) {
            confirmBtn.addEventListener('click', function () {
                if (!pick || !pick.value) return;
                var reason = pick.value;
                close();
                onPick(reason);
            });
        }
        if (typeof window.openXrmModal === 'function') window.openXrmModal();
        else modal.classList.add('open');
    }

    function closeOpportunities(won, lostReason) {
        var ids = selectedIds('opportunities');
        if (!ids.length) { notice('opportunities', 'Select rows first'); return; }
        if (won === false && !lostReason) {
            askLostReason(function (reason) {
                if (!reason) return;  
                closeOpportunities(false, reason);
            });
            return;
        }
        var done = 0;
        var failed = 0;
        ids.forEach(function(id) {
            fetch('/api/xrm/opportunities/' + id + '/close', {
                method: 'POST',
                headers: headers(true),
                body: JSON.stringify({ won: won, lost_reason: won ? null : lostReason })
            }).then(function(resp) {
                if (resp.ok) done++; else failed++;
                if (done + failed === ids.length) {
                    notice('opportunities', 'Closed ' + done + (failed ? ', failed ' + failed : ''));
                    window.reloadXrmGrid('opportunities');
                }
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "askLostReason")
                                    : console.error("askLostReason", fetchError);
              });
        });
    }

    function refreshCampaigns() {
        var list = document.getElementById('xrmCampaignsList');
        if (list && window.htmx) htmx.trigger(list, 'load');
    }

    function onClick(id, handler) {
        var el = document.getElementById(id);
        if (el) el.addEventListener('click', handler);
    }

    function gbConfirm(message, onYes) {
        if (window.GBModal && typeof window.GBModal.confirm === 'function') {
            window.GBModal.confirm(message, 'Confirm', onYes);
        }
    }

    onClick('opps-bulk-stage-btn', function() {
        var stage = document.getElementById('opps-bulk-stage').value;
        bulk('opportunities', 'stage', { stage: stage });
    });
    onClick('opps-close-won-btn', function() { closeOpportunities(true); });
    onClick('opps-close-lost-btn', function() { closeOpportunities(false); });
    onClick('opps-bulk-delete-btn', function() {
        gbConfirm('Delete the selected records? This is recorded in the audit trail.', function() {
            bulk('opportunities', 'delete');
        });
    });

    onClick('deals-bulk-stage-btn', function() { bulk('deals', 'stage', { stage: 'won' }); });
    onClick('deals-bulk-delete-btn', function() {
        gbConfirm('Delete the selected deals? This is recorded in the audit trail.', function() {
            bulk('deals', 'delete');
        });
    });

    onClick('contacts-bulk-delete-btn', function() {
        var ids = selectedIds('contacts');
        if (!ids.length) { notice('contacts', 'Select rows first'); return; }
        gbConfirm('Delete the selected contacts? This is recorded in the audit trail.', function() {
            fetch('/api/xrm/contacts/bulk', {
                method: 'POST',
                headers: headers(true),
                body: JSON.stringify({ ids: ids, action: 'delete' })
            }).then(function(resp) {
                if (!resp.ok) { notice('contacts', 'Delete failed (' + resp.status + ')'); return; }
                return resp.json().then(function(r) {
                    notice('contacts', 'Deleted ' + (r.deleted || 0) +
                        (r.failed && r.failed.length ? ', failed ' + r.failed.length : ''));
                    window.reloadXrmGrid('contacts');
                });
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "gbConfirm")
                                    : console.error("gbConfirm", fetchError);
              });
        });
    });

    function exportCsv(grid, endpoint, filename) {
        fetch(endpoint, { headers: headers() })
            .then(function(resp) {
                if (!resp.ok) { notice(grid, 'Export failed (' + resp.status + ')'); return; }
                var total = resp.headers.get('X-Total-Count');
                return resp.blob().then(function(blob) {
                    var url = URL.createObjectURL(blob);
                    var a = document.createElement('a');
                    a.href = url;
                    a.download = filename;
                    a.click();
                    URL.revokeObjectURL(url);
                    notice(grid, total ? ('Exported ' + total + ' rows') : 'Export downloaded');
                });
            })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "exportCsv")
                                : console.error("exportCsv", fetchError);
          });
    }

    function importCsv(grid, endpoint, input) {
        var file = input.files && input.files[0];
        if (!file) return;
        file.text().then(function(text) {
            fetch(endpoint + '?dry_run=true', {
                method: 'POST', headers: headers({ 'Content-Type': 'text/csv' }), body: text
            }).then(function(dry) {
                if (!dry.ok) { notice(grid, 'Validation failed (' + dry.status + ')'); return; }
                return dry.json().then(function(report) {
                    var summary = 'Validated: ' + report.imported + ' rows, ' +
                        report.skipped_duplicates + ' duplicates, ' + report.errors.length + ' errors';
                    gbConfirm(summary + '. Commit this import?', function() {
                        fetch(endpoint, {
                            method: 'POST', headers: headers({ 'Content-Type': 'text/csv' }), body: text
                        }).then(function(resp) {
                            if (!resp.ok) { notice(grid, 'Import failed (' + resp.status + ')'); return; }
                            return resp.json().then(function(result) {
                                notice(grid, 'Imported ' + result.imported +
                                    (result.skipped_duplicates ? ', duplicates ' + result.skipped_duplicates : '') +
                                    (result.errors && result.errors.length ? ', errors ' + result.errors.length : ''));
                                window.reloadXrmGrid(grid);
                            });
                        }).catch(function (fetchError) {
                            window.gbLogError ? gbLogError(fetchError, "importCsv")
                                              : console.error("importCsv", fetchError);
                        });
                    });
                });
            }).catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "importCsv")
                                  : console.error("importCsv", fetchError);
            });
        }).catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "importCsv")
                              : console.error("importCsv", fetchError);
        });
        input.value = '';
    }

    onClick('opps-export-btn', function() { exportCsv('opportunities', '/api/xrm/leads/export', 'leads-export.csv'); });
    onClick('contacts-export-btn', function() { exportCsv('contacts', '/api/xrm/contacts/export', 'contacts-export.csv'); });

    var oppsImport = document.getElementById('opps-import-file');
    onClick('opps-import-btn', function() { if (oppsImport) oppsImport.click(); });
    if (oppsImport) {
        oppsImport.addEventListener('change', function() { importCsv('opportunities', '/api/xrm/leads/import', oppsImport); });
    }
    var contactsImport = document.getElementById('contacts-import-file');
    onClick('contacts-import-btn', function() { if (contactsImport) contactsImport.click(); });
    if (contactsImport) {
        contactsImport.addEventListener('change', function() { importCsv('contacts', '/api/xrm/contacts/import', contactsImport); });
    }

})();
