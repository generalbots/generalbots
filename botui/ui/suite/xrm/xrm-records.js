"use strict";
(function() {
    const request = window.GBSession?.fetch?.bind(window.GBSession) || window.fetch.bind(window);
    if (window.__xrmRecordsBound) return;
    window.__xrmRecordsBound = true;
    var FORM_PARTIALS = {
        lead: '/suite/xrm/partials/lead-form.html',
        contact: '/suite/xrm/partials/contact-form.html',
        account: '/suite/xrm/partials/account-form.html',
        deal: '/suite/xrm/partials/deal-form.html',
        opportunity: '/suite/xrm/partials/deal-form.html'
    };
    var ENDPOINTS = {
        lead: '/api/xrm/leads',
        deal: '/api/xrm/deals',
        opportunity: '/api/xrm/opportunities',
        contact: '/api/xrm/contacts',
        account: '/api/xrm/accounts',
        campaign: '/api/xrm/campaigns'
    };
    var REFRESH = {
        lead: 'deals',
        deal: 'deals',
        opportunity: 'opportunities',
        contact: 'contacts',
        account: 'accounts',
        campaign: 'campaigns'
    };
    function t(key, fallback, params) {
        var text = typeof window.gbT === 'function' ? (window.gbT(key, fallback, params) || fallback) : fallback;
        if (!params) return text;
        return Object.keys(params).reduce(function(out, name) {
            return out.replace(new RegExp('\\{\\s*' + name + '\\s*\\}', 'g'), String(params[name]));
        }, text);
    }
    var formRequest = 0;
    var detailPane = window.XrmDetailPane;
    window.__xrmInvalidateForm = function() { formRequest++; };
    function headers(json) {
        return window.authHeaders(json ? { 'Content-Type': 'application/json' } : {});
    }
    function esc(value) {
        return String(value == null ? '' : value).replace(/[&<>"']/g, function(c) {
            return ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c];
        });
    }
    function notice(text) {
        var box = document.getElementById('xrm-bulk-result');
        if (!box) box = document.getElementById('campaign-result');
        if (!box) return;
        var lower = String(text || '').toLowerCase();
        var isAlert = /fail|error|unavailable|permission|denied|not saved/.test(lower);
        box.setAttribute('role', isAlert ? 'alert' : 'status');
        box.setAttribute('aria-live', isAlert ? 'assertive' : 'polite');
        box.setAttribute('aria-atomic', 'true');
        box.textContent = text;
        setTimeout(function() { box.textContent = ''; }, 8000);
    }
    var gridState = {};

    // #3604 — a new filter/search/sort produces a different result version.
    // Clear the previous selection instead of letting it silently carry over.
    function selectionChanged(grid) {
        if (window.GBBulkSelection) window.GBBulkSelection.filtersChanged(grid);
    }

    function gridBody(grid, root) {
        var map = {
            deals: 'deals-table-body',
            opportunities: 'opportunities-table-body',
            contacts: 'contacts-table-body',
            accounts: 'accounts-table-body'
        };
        var id = map[grid];
        if (!id) return null;
        var own = root && root.querySelector ? root.querySelector('#' + id) : null;
        return own || document.getElementById(id);
    }

    window.reloadXrmGrid = function(grid, root) {
        var body = gridBody(grid, root);
        if (!body || !window.htmx) return;
        var state = gridState[grid] || {};
        var qs = new URLSearchParams();
        if (state.stage) qs.set('stage', state.stage);
        if (state.category) qs.set('category', state.category);
        if (state.search) qs.set('search', state.search);
        if (state.sort) qs.set('sort', state.sort);
        if (state.dir) qs.set('dir', state.dir);
        var url = '/api/ui/xrm/' + grid + (qs.toString() ? '?' + qs.toString() : '');
        htmx.ajax('GET', url, { target: body, swap: 'innerHTML' });
    };

    function refreshEntity(entity) {
        var grid = REFRESH[entity];
        if (grid === 'campaigns') {
            var list = document.getElementById('xrmCampaignsList');
            if (list && window.htmx) htmx.trigger(list, 'load');
        } else if (entity === 'lead' || entity === 'deal' || entity === 'opportunity') {
            // Deals and Opportunities are two views over the same xrm_deals
            // rows. Refresh both so an edit from either view cannot leave the
            // other view showing an older title, value, stage, or owner.
            window.reloadXrmGrid('deals');
            window.reloadXrmGrid('opportunities');
        } else if (grid) {
            window.reloadXrmGrid(grid);
        }
        document.body.dispatchEvent(new CustomEvent('xrm:stage-changed'));
    }

    var searchTimer = null;
    document.addEventListener('input', function(e) {
        if (!e.target.classList || !e.target.classList.contains('grid-search')) return;
        var grid = e.target.dataset.grid;
        var root = e.target.closest('.xrm-container.gb-panes');
        var value = e.target.value.trim();
        clearTimeout(searchTimer);
        searchTimer = setTimeout(function() {
            gridState[grid] = gridState[grid] || {};
            gridState[grid].search = value;
            selectionChanged(grid);
            window.reloadXrmGrid(grid, root);
        }, 300);
    });

    document.addEventListener('change', function(e) {
        if (e.target.classList && e.target.classList.contains('grid-filter')) {
            var grid = e.target.dataset.grid;
            var root = e.target.closest('.xrm-container.gb-panes');
            gridState[grid] = gridState[grid] || {};
            if (e.target.dataset.filter === 'category') {
                gridState[grid].category = e.target.value === 'all' ? '' : e.target.value;
            } else {
                gridState[grid].stage = e.target.value;
            }
            selectionChanged(grid);
            window.reloadXrmGrid(grid, root);
        }
    });

    document.addEventListener('click', function(e) {
        var header = e.target.closest('th.sortable');
        if (!header) return;
        var grid = header.dataset.grid;
        var sort = header.dataset.sort;
        var root = header.closest('.xrm-container.gb-panes');
        gridState[grid] = gridState[grid] || {};
        gridState[grid].dir = (gridState[grid].sort === sort && gridState[grid].dir === 'asc') ? 'desc' : 'asc';
        gridState[grid].sort = sort;
        selectionChanged(grid);
        window.reloadXrmGrid(grid, root);
    });

    function fillStageOptions(current) {
        var select = document.getElementById('xrm-stage');
        if (!select || select.dataset.filled === '1') return;
        request('/api/xrm/pipeline/stages', { headers: headers() })
            .then(function(r) {
                if (!r.ok) throw new Error('HTTP ' + r.status);
                return r.json();
            })
            .then(function(stages) {
                if (!Array.isArray(stages)) throw new Error('Invalid pipeline stage response');
                var names = stages.filter(function(stage) {
                    return stage && typeof stage.name === 'string' && stage.name.trim();
                }).map(function(stage) { return stage.name.trim(); });
                if (!names.length) {
                    select.innerHTML = '<option value="">' +
                        esc(t('xrm-stages-empty', 'This pipeline has no stages yet')) + '</option>';
                    select.disabled = true;
                    select.dataset.filled = '1';
                    return;
                }
                select.innerHTML = names.map(function(n) {
                    return '<option value="' + esc(n) + '">' + esc(n) + '</option>';
                }).join('');
                select.dataset.filled = '1';
                if (current) select.value = current;
            })
            .catch(function() {
                select.innerHTML = '<option value="">' +
                    esc(t('xrm-stage-load-failed', 'Pipeline stages could not be loaded. Check your access or connection and try again.')) + '</option>';
                select.disabled = true;
                select.dataset.filled = '1';
            });
    }

    function setField(id, value) {
        var el = document.getElementById(id);
        if (el && value !== null && value !== undefined) el.value = value;
    }

    function loadIntoForm(entity, record) {
        setField('xrm-record-id', record.id);        setField('xrm-first-name', record.first_name);
        setField('xrm-last-name', record.last_name);
        setField('xrm-email', record.email);
        setField('xrm-phone', record.phone);
        setField('xrm-company', record.company);
        setField('xrm-job-title', record.job_title);
        setField('xrm-city', record.city);
        setField('xrm-country', record.country);
        setField('xrm-notes', record.notes);
        setField('xrm-description', record.description);
        setField('xrm-industry', record.industry);
        setField('xrm-website', record.website);
        setField('xrm-employees', record.employees_count);
        setField('xrm-revenue', record.annual_revenue);
        setField('xrm-name', record.title || record.name);
        setField('xrm-value', record.value);
        setField('xrm-currency', record.currency);
        setField('xrm-source', record.source);
        setField('xrm-lost-reason', record.lost_reason);
        setField('xrm-close-date', record.expected_close_date);
        setField('xrm-status', record.status);
        var consent = record.custom_fields || {};
        var consentCheckbox = document.getElementById('xrm-consent-email');
        if (consentCheckbox && entity === 'contact') {
            consentCheckbox.checked = consent.consent_email === true;
        }
        if (window.xrmCustomFields) window.xrmCustomFields.render(entity, consent);
        fillStageOptions(record.stage);
        if (record.contact_id) setField('xrm-contact-select', record.contact_id);
        if (record.account_id) setField('xrm-account-select', record.account_id);
    }

    function openForm(entity, record) {
        var partial = FORM_PARTIALS[entity];
        if (!partial) return;
        const formRevision = ++formRequest;
        request(partial, { headers: headers() })
            .then(function(r) { return r.text(); })
            .then(function(html) {
                // A slower response for an earlier click must not replace the
                // form the user is looking at now.
                if (formRevision !== formRequest) return;
                var content = document.getElementById('xrm-modal-content');
                if (!content) return;
                content.innerHTML = html;
                var form = document.getElementById('xrm-record-form');
                form.dataset.entity = entity;
                form.dataset.mode = record ? 'edit' : 'create';
                if (record) loadIntoForm(entity, record);
                else {
                    if (window.xrmCustomFields) window.xrmCustomFields.render(entity, {});
                    fillStageOptions(null);
                }
                if (window.htmx) htmx.process(content);
                window.openXrmModal();
            })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "openForm")
                                : console.error("openForm", fetchError);
          });
    }

    window.openXrmRecordForm = function(entity, record) {
        openForm(entity, record);
    };

    document.addEventListener('click', function(e) {
        var trigger = e.target.closest('[data-create]');
        if (!trigger) return;
        e.preventDefault();
        openForm(trigger.dataset.create, null);
    });

    function formPayload(form) {
        var data = {};
        var numeric = ['value', 'employees_count', 'annual_revenue'];
        var booleans = ['consent_email', 'consent_sms', 'consent_whatsapp'];
        form.querySelectorAll('input[name], select[name], textarea[name]').forEach(function(el) {
            if (!el.name || el.name === 'id') return;
            if (el.hasAttribute('data-custom-field')) return;
            if (el.type === 'checkbox' && !el.checked) return;
            var raw = (el.value || '').trim();
            if (raw === '') return;
            data[el.name] = numeric.indexOf(el.name) >= 0 ? parseFloat(raw)
                : booleans.indexOf(el.name) >= 0 ? (raw === 'true' || raw === '1')
                : raw;
        });
        return data;
    }

    document.addEventListener('submit', function(e) {
        var form = e.target;
        if (!form || form.getAttribute('id') !== 'xrm-record-form') return;
        e.preventDefault();
        var entity = form.dataset.entity;
        var id = (document.getElementById('xrm-record-id') || {}).value;
        var base = ENDPOINTS[entity] || ENDPOINTS.lead;
        var url = id ? base + '/' + id : base;
        var method = id ? 'PUT' : 'POST';
        var payload = formPayload(form);
        var custom = window.xrmCustomFields
            ? window.xrmCustomFields.collect(form)
            : { values: {}, invalid: [] };
        if (window.xrmCustomFields) window.xrmCustomFields.clearErrors(form);
        if (window.xrmFormError) window.xrmFormError(form, '');
        if (custom.invalid.length) {
            custom.invalid.forEach(function(problem) {
                window.xrmCustomFields.showError(form, problem.key, problem.code);
            });
            window.xrmFormError(form, window.xrmCustomFields.errorText(custom.invalid[0].code));
            return;
        }
        payload.custom_fields = custom.values;

        if (entity === 'opportunity') {
            payload.name = payload.title;
            delete payload.title;
        }
        if (entity === 'lead') {
            var title = (document.getElementById('leadTitle') || {}).value || '';
            var first = (document.getElementById('leadFirstName') || {}).value || '';
            var last = (document.getElementById('leadLastName') || {}).value || '';
            if (!title || title === 'New Lead') {
                title = (first + ' ' + last).trim() || 'New Lead';
            }
            payload.title = title;
        }

        request(url, {
            method: method,
            headers: headers(true),
            body: JSON.stringify(payload)
        }).then(function(resp) {
            if (!resp.ok) {
                return resp.text().then(function(text) {
                    var body = null;
                    try { body = JSON.parse(text); } catch { body = null; }
                    if (body && body.field_errors && window.xrmCustomFields) {
                        window.xrmCustomFields.clearErrors(form);
                        var keys = Object.keys(body.field_errors);
                        keys.forEach(function(key) {
                            window.xrmCustomFields.showError(form, key, body.field_errors[key]);
                        });
                        var first = keys.length ? body.field_errors[keys[0]] : 'invalid_value';
                        window.xrmFormError(form, window.xrmCustomFields.errorText(typeof first === 'string' ? first : 'invalid_value'));
                        return;
                    }
                    if (resp.status === 403 || resp.status === 401) {
                        window.xrmFormError(form, t('xrm-save-denied',
                            'You do not have permission to change this record. Ask an administrator.'));
                        return;
                    }
                    window.xrmFormError(form, t('xrm-save-failed', 'Save failed') + ' (' + resp.status + '): ' + text.substring(0, 120));
                });
            }
            window.closeXrmModal();
            notice(id ? t('xrm-record-updated', 'Updated {entity}', { entity: entity })
                : t('xrm-record-created', 'Created {entity}', { entity: entity }));
            refreshEntity(entity);
        })
          .catch(function (fetchError) {
            window.xrmFormError(form, t('xrm-save-failed', 'Save failed'));
            window.gbLogError ? gbLogError(fetchError, "formPayload")
                                : console.error("if", fetchError);
          });
    });

    function setDetailHtml(panel, html) {
        var back = panel.querySelector('.gb-pane-back');
        var hadFocus = back && document.activeElement === back;
        panel.innerHTML = html;
        if (back) {
            panel.insertBefore(back, panel.firstChild);
            if (hadFocus) back.focus();
        }
    }

    function openRecordDetail(entity, id, trigger) {
        if (!detailPane) return;
        var root = detailPane.resolveRoot(trigger);
        var panel = detailPane.panel(root);
        if (!panel) return;
        var requestId = detailPane.nextRequest(panel);
        var token = entity + ':' + id;
        if (root) {
            if (trigger && trigger !== panel) detailPane.rememberTrigger(root, trigger);
            if (window.GBPanes && typeof window.GBPanes.open === 'function') {
                window.GBPanes.open(root, trigger || null);
            }
        }
        panel.classList.add('open');
        panel.setAttribute('role', 'region');
        panel.setAttribute('aria-live', 'polite');
        panel.setAttribute('aria-busy', 'true');
        panel.dataset.entity = entity;
        panel.dataset.id = id;
        panel.dataset.requestKey = token;
        detailPane.fit(panel);
        setDetailHtml(panel, '<div class="xrm-detail-empty">' + esc(t('xrm-loading', 'Loading…')) + '</div>');
        request('/api/ui/xrm/records/' + entity + '/' + id, { headers: headers() })
            .then(function(r) { return r.ok ? r.text() : Promise.reject(r.status); })
            .then(function(html) {
                if (requestId !== detailPane.requestNumber(panel) || panel.dataset.requestKey !== token || !panel.isConnected) return;
                panel.setAttribute('aria-live', 'polite');
                panel.removeAttribute('aria-busy');
                setDetailHtml(panel, html);
                panel.scrollTop = 0;
                window.renderXrmRecordActions?.(panel, entity, String(id));
                if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
                document.dispatchEvent(new CustomEvent('xrm:record-opened', {
                    detail: { entity: entity, id: id, panel: panel }
                }));
            })
            .catch(function(status) {
                if (requestId !== detailPane.requestNumber(panel) || panel.dataset.requestKey !== token || !panel.isConnected) return;
                panel.removeAttribute('aria-busy');
                panel.setAttribute('role', 'alert');
                panel.setAttribute('aria-live', 'assertive');
                setDetailHtml(panel, '<div class="xrm-detail-empty">' +
                    esc(status === 403 || status === 401
                        ? t('xrm-record-denied', 'You do not have permission to view this record.')
                        : t('xrm-record-unavailable-detail', 'Record unavailable ({status})', { status: status })) +
                    '</div>');
            });
    }
    window.openXrmRecordDetail = openRecordDetail;

    function fetchRecord(entity, id) {
        var base = ENDPOINTS[entity];
        if (!base) return Promise.resolve(null);
        return request(base + '/' + id, { headers: headers() })
            .then(function(r) { return r.ok ? r.json() : null; })
            .catch(function() { return null; });
    }

    document.addEventListener('click', function(e) {
        var btn = e.target.closest('[data-action]');
        if (!btn?.closest('.xrm-container, #record-detail-panel')) return;
        if (!btn) return;
        var action = btn.dataset.action;
        var entity = btn.dataset.entity;
        var id = btn.dataset.id;
        if (!action || !entity || !id) return;

        if (action === 'view') {
            e.preventDefault();
            openRecordDetail(entity, id, btn);
        } else if (action === 'edit') {
            e.preventDefault();
            if (!FORM_PARTIALS[entity]) return;
            const formRevision = ++formRequest;
            fetchRecord(entity, id).then(function(record) {
                if (formRevision !== formRequest) return;
                if (record) {
                    if (btn.closest('.xrm-record-actions')) document.getElementById('record-detail-panel').classList.remove('open');
                    openForm(entity === 'lead' ? 'deal' : entity, record);
                }
                else notice(t('xrm-record-unavailable', 'Record unavailable'));
            });
        } else if (action === 'delete') {
            e.preventDefault();
            if (window.GBModal && typeof window.GBModal.confirm === 'function') {
                window.GBModal.confirm(t('xrm-delete-confirm', 'Delete this {entity}? The action is recorded in the audit trail.', { entity: entity }), t('admin-confirm', 'Confirm'), function() {
                    var base = ENDPOINTS[entity];
                    if (!base) return;
                    request(base + '/' + id, { method: 'DELETE', headers: headers() })
                        .then(function(resp) {
                            notice(resp.ok ? entity + ' deleted' : 'Delete failed (' + resp.status + ')');
                            if (resp.ok) refreshEntity(entity);
                        })
                      .catch(function (fetchError) {
                        window.gbLogError ? gbLogError(fetchError, "fetchRecord")
                                            : console.error("if", fetchError);
                      });
                });
            }
        }
    });
})();
