"use strict";
(function() {
    function headers(json) {
        return window.authHeaders(json ? { 'Content-Type': 'application/json' } : {});
    }

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    var auditDrawer = document.getElementById('xrm-audit-drawer');
    var auditBtn = document.getElementById('xrm-audit-btn');
    function escAudit(value) {
        return String(value == null ? '' : value).replace(/[&<>"']/g, function(c) {
            return ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c];
        });
    }
    if (auditBtn && auditDrawer) {
        auditBtn.addEventListener('click', function() {
            var body = document.getElementById('xrm-audit-body');
            body.setAttribute('role', 'status');
            body.setAttribute('aria-live', 'polite');
            body.innerHTML = '<div class="xrm-audit-empty">' + t('xrm-loading', 'Loading…') + '</div>';
            auditDrawer.classList.add('open');
            fetch('/api/xrm/audit?limit=60', { headers: headers() })
                .then(function(r) { return r.ok ? r.json() : Promise.reject(r.status); })
                .then(function(rows) {
                    body.setAttribute('role', 'status');
                    body.setAttribute('aria-live', 'polite');
                    if (!rows.length) { body.innerHTML = '<div class="xrm-audit-empty">' + t('xrm-audit-empty', 'No audit entries yet') + '</div>'; return; }
                    body.innerHTML = rows.map(function(r) {
                        var when = (r.created_at || '').replace('T', ' ').slice(0, 16);
                        var target = r.entity_id ? ' · ' + r.entity_id.slice(0, 8) : '';
                        return '<div class="xrm-audit-row">' +
                            '<span class="xrm-audit-when">' + escAudit(when) + '</span>' +
                            '<span class="xrm-audit-action">' + escAudit(r.entity + '/' + r.action + target) + '</span>' +
                            '<span class="xrm-audit-actor">' + escAudit(r.actor_email || 'anonymous') + '</span>' +
                            '</div>';
                    }).join('');
                })
                .catch(function(status) {
                    body.setAttribute('role', 'alert');
                    body.setAttribute('aria-live', 'assertive');
                    body.innerHTML = '<div class="xrm-audit-empty">' +
                        t('xrm-audit-unavailable', 'Audit unavailable (' + status + ')', { status: status }) +
                        '</div>';
                });
        });
        document.getElementById('xrm-audit-close').addEventListener('click', function() {
            auditDrawer.classList.remove('open');
        });
    }
})();
