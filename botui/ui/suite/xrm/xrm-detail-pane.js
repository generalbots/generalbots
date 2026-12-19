"use strict";
(function() {
    if (window.XrmDetailPane) return;
    var detailRequests = new WeakMap();
    var detailTriggers = new WeakMap();

    function t(key, fallback, params) {
        var text = typeof window.gbT === 'function' ? (window.gbT(key, fallback, params) || fallback) : fallback;
        if (!params) return text;
        return Object.keys(params).reduce(function(out, name) {
            return out.replace(new RegExp('\\{\\s*' + name + '\\s*\\}', 'g'), String(params[name]));
        }, text);
    }

    function headers(json) {
        var extra = json ? { 'Content-Type': 'application/json' } : {};
        if (typeof window.authHeaders === 'function') return window.authHeaders(extra);
        return extra;
    }

    function xrmRoot(node) {
        return node && node.closest ? node.closest('.xrm-container.gb-panes') : null;
    }

    function detailPanel(root) {
        if (root) {
            var own = root.querySelector('#record-detail-panel');
            if (own) return own;
        }
        return document.getElementById('record-detail-panel');
    }

    function resolveRoot(node) {
        var direct = xrmRoot(node);
        if (direct) return direct;
        var active = xrmRoot(document.activeElement);
        if (active) return active;
        var roots = Array.prototype.slice.call(document.querySelectorAll('.xrm-container.gb-panes'));
        for (var i = 0; i < roots.length; i += 1) {
            if (roots[i].classList.contains('is-detail-open') || roots[i].querySelector('.xrm-detail-panel.open')) return roots[i];
        }
        return roots[0] || null;
    }

    function nextRequest(panel) {
        var value = (detailRequests.get(panel) || 0) + 1;
        detailRequests.set(panel, value);
        return value;
    }

    function requestNumber(panel) {
        return detailRequests.get(panel) || 0;
    }

    function rememberTrigger(root, trigger) {
        if (root && trigger) detailTriggers.set(root, trigger);
    }

    function triggerOf(root) {
        return root ? detailTriggers.get(root) : null;
    }

    function fit(panel) {
        if (!panel || !panel.style) return;
        var viewport = window.visualViewport;
        var viewportHeight = viewport && viewport.height ? viewport.height : window.innerHeight;
        var viewportTop = viewport && typeof viewport.offsetTop === 'number' ? viewport.offsetTop : 0;
        if (!(viewportHeight > 0)) return;
        var visibleTop = viewportTop;
        var visibleBottom = viewportTop + viewportHeight;
        var root = xrmRoot(panel);
        if (root && root.getBoundingClientRect) {
            var rootRect = root.getBoundingClientRect();
            var host = root.closest ? root.closest('.window-element-glass, .window-element') : null;
            if (host && host.getBoundingClientRect) {
                visibleBottom = Math.min(visibleBottom, host.getBoundingClientRect().bottom);
            }
            visibleTop = Math.max(visibleTop, rootRect.top);
            var rootIsContainingBlock = false;
            try {
                var containerType = window.getComputedStyle(root).containerType;
                rootIsContainingBlock = !!containerType && containerType !== 'normal';
            } catch (e) {
                rootIsContainingBlock = false;
            }
            var containingTop = rootIsContainingBlock ? rootRect.top : viewportTop;
            var top = Math.max(0, Math.round(visibleTop - containingTop));
            var height = Math.max(0, Math.round(visibleBottom - visibleTop));
            if (height > 0) panel.style.setProperty('--xrm-detail-height', height + 'px');
            panel.style.setProperty('--xrm-detail-top', top + 'px');
            observeFit(root);
            return;
        }
        panel.style.setProperty('--xrm-detail-height', Math.round(viewportHeight) + 'px');
        panel.style.setProperty('--xrm-detail-top', Math.max(0, Math.round(viewportTop)) + 'px');
    }

    var fitObserver = null;
    var observedRoots = typeof WeakSet === 'function' ? new WeakSet() : null;

    function observeFit(root) {
        if (!root || typeof window.ResizeObserver !== 'function' || !observedRoots) return;
        if (observedRoots.has(root)) return;
        observedRoots.add(root);
        if (!fitObserver) {
            fitObserver = new window.ResizeObserver(function () { fitOpenPanels(); });
        }
        fitObserver.observe(root);
        var host = root.closest ? root.closest('.window-element-glass, .window-element') : null;
        if (host && !observedRoots.has(host)) {
            observedRoots.add(host);
            fitObserver.observe(host);
        }
    }

    function fitOpenPanels() {
        var panels = document.querySelectorAll('.xrm-container.gb-panes .xrm-detail-panel.open');
        Array.prototype.forEach.call(panels, fit);
    }

    function showActivityError(status, message) {
        if (!status) return;
        status.textContent = message;
        status.classList.add('is-error');
        status.hidden = false;
    }

    function clearActivityError(status) {
        if (!status) return;
        status.textContent = '';
        status.classList.remove('is-error');
        status.hidden = true;
    }

    function clearPanel(root, panel) {
        nextRequest(panel);
        panel.classList.remove('open', 'active', 'show', 'visible');
        panel.removeAttribute('aria-busy');
        var trigger = triggerOf(root);
        if (trigger && trigger.isConnected && typeof trigger.focus === 'function') trigger.focus();
    }

    function closePanel(panel) {
        var root = xrmRoot(panel);
        if (root && root.classList.contains('is-detail-open') && window.GBPanes && typeof window.GBPanes.close === 'function') {
            window.GBPanes.close(root);
            return;
        }
        if (root) root.classList.remove('is-detail-open');
        clearPanel(root, panel);
    }

    document.addEventListener('click', function(e) {
        var close = e.target.closest('.record-detail-close');
        if (!close) return;
        var panel = close.closest('.xrm-detail-panel') || close.closest('#record-detail-panel');
        if (!panel) return;
        e.preventDefault();
        closePanel(panel);
    });

    document.addEventListener('gbpane:close', function(e) {
        var root = xrmRoot(e.target && e.target.closest ? e.target : null);
        if (!root) return;
        var panel = detailPanel(root);
        if (panel) clearPanel(root, panel);
    });

    document.addEventListener('submit', function(e) {
        var form = e.target;
        if (!form.classList || !form.classList.contains('activity-form')) return;
        e.preventDefault();
        if (form.dataset.submitting === '1') return;
        var entity = form.dataset.entity;
        var id = form.dataset.id;
        var panel = form.closest('.xrm-detail-panel');
        var root = panel ? xrmRoot(panel) : null;
        var trigger = triggerOf(root);
        var status = form.querySelector('.xrm-activity-status');
        var submit = form.querySelector('button[type="submit"]');
        var payload = {
            activity_type: form.activity_type.value,
            subject: form.subject.value
        };
        if (entity === 'contact') payload.contact_id = id;
        else if (entity === 'account') payload.account_id = id;
        else if (entity === 'opportunity') payload.opportunity_id = id;
        else payload.lead_id = id;

        form.dataset.submitting = '1';
        if (submit) submit.disabled = true;
        clearActivityError(status);
        fetch('/api/xrm/activities', {
            method: 'POST', headers: headers(true), body: JSON.stringify(payload)
        }).then(function(resp) {
            if (!resp.ok) {
                form.dataset.submitting = '';
                if (submit) submit.disabled = false;
                showActivityError(status, t('xrm-activity-failed', 'Activity failed ({status})', { status: resp.status }));
                return;
            }
            form.reset();
            form.dataset.submitting = '';
            if (submit) submit.disabled = false;
            if (typeof window.openXrmRecordDetail === 'function') {
                window.openXrmRecordDetail(entity, id, trigger || null);
            }
        }).catch(function(fetchError) {
            form.dataset.submitting = '';
            if (submit) submit.disabled = false;
            if (window.gbLogError) gbLogError(fetchError, "activityForm");
            showActivityError(status, t('xrm-stage-request-failed',
                'The request did not reach the server. Check your connection and try again.'));
        });
    });

    document.addEventListener('click', function(e) {
        if (e.target.closest('button, a, input, select, textarea, label')) return;
        var row = e.target.closest('.xrm-table tbody tr[data-id][data-entity]');
        if (!row) return;
        var root = xrmRoot(row);
        if (!root || !root.classList.contains('gb-panes-compact')) return;
        var trigger = row.querySelector('[data-action="view"]') || row;
        if (typeof window.openXrmRecordDetail === 'function') {
            window.openXrmRecordDetail(row.dataset.entity, row.dataset.id, trigger);
        }
    });

    window.addEventListener('resize', fitOpenPanels);
    window.addEventListener('orientationchange', fitOpenPanels);
    if (window.visualViewport) {
        window.visualViewport.addEventListener('resize', fitOpenPanels);
        window.visualViewport.addEventListener('scroll', fitOpenPanels);
    }
    document.addEventListener('focusin', function(e) {
        var control = e.target && e.target.closest ? e.target.closest('.activity-form input, .activity-form select') : null;
        if (!control) return;
        var panel = control.closest('.xrm-detail-panel');
        if (!panel) return;
        fit(panel);
        setTimeout(function() {
            if (control.isConnected && typeof control.scrollIntoView === 'function') {
                control.scrollIntoView({ block: 'nearest', inline: 'nearest' });
            }
        }, 50);
    });

    window.XrmDetailPane = {
        root: xrmRoot,
        panel: detailPanel,
        resolveRoot: resolveRoot,
        nextRequest: nextRequest,
        requestNumber: requestNumber,
        rememberTrigger: rememberTrigger,
        triggerOf: triggerOf,
        fit: fit,
        showActivityError: showActivityError,
        clearActivityError: clearActivityError,
        close: closePanel
    };
})();
