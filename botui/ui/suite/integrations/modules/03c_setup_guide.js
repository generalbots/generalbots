/* #3523 — setup guide: permissions, target, test and a first-sync preview.
 * A granted sign-in is never presented as a successful import. */
(function (namespace) {
    'use strict';

    function t(key, fallback, params) {
        return typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback;
    }

    function rowsFor(state, provider) {
        return (state.connectors || []).filter(function (row) {
            return row.provider_slug === provider.id;
        });
    }

    function permissionList(provider) {
        var items = namespace.detailsHelpers.collectGuidance(provider.auth.least_privilege, []);
        var scopes = Array.isArray(provider.auth.scopes) ? provider.auth.scopes : [];
        return items.concat(scopes.filter(function (scope) { return items.indexOf(scope) === -1; }));
    }

    function targetLabel(state) {
        var files = state.files || {};
        var destination = files.destination || {};
        if (destination.bucket) return destination.bucket + (destination.path ? ' / ' + destination.path : '');
        return '';
    }

    namespace.detailsHelpers.renderSetupGuide = function (provider, state, root) {
        var rows = rowsFor(state, provider);
        var connection = rows[0] || null;
        var permissions = permissionList(provider);
        var target = targetLabel(state);
        var tested = connection && connection.last_test_status;
        var granted = !!(connection && connection.granted_scopes && connection.granted_scopes.length) || !!connection;
        var importVerified = String(tested || '').toLowerCase() === 'ok' || String(tested || '').toLowerCase() === 'success';
        var latestError = connection && String(connection.last_test_status || '').toLowerCase() === 'failed'
            ? connection.last_test_detail || '' : '';

        var permissionsHtml = permissions.length
            ? '<ul class="integrations-guide-list">' + permissions.map(function (item) {
                return '<li>' + namespace.escapeHtml(item) + '</li>';
            }).join('') + '</ul>'
            : '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-permissions-empty',
                'This connector declares no required permissions.')) + '</p>';

        var targetHtml = target
            ? '<p class="integrations-readonly-note">' + namespace.escapeHtml(target) + '</p>'
            : '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-target-empty',
                'Choose a destination in the Files tab before the first import.')) + '</p>';

        var testBadge = granted
            ? '<span class="integrations-pill is-must">' + namespace.escapeHtml(t('integrations-test-signin',
                'Sign-in granted')) + '</span>'
            : '<span class="integrations-pill">' + namespace.escapeHtml(t('integrations-test-not-run',
                'Not tested yet')) + '</span>';
        var importBadge = importVerified
            ? '<span class="integrations-pill is-must">' + namespace.escapeHtml(t('integrations-test-import',
                'Import verified')) + '</span>'
            : '<span class="integrations-pill">' + namespace.escapeHtml(t('integrations-import-not-run',
                'Import has not run yet')) + '</span>';

        var testAction = connection
            ? '<button class="integrations-button integrations-button-subtle" type="button" data-action="test-connection" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-setup-test',
                    'Test connection')) + '</button>'
            : '';
        var previewAction = connection
            ? '<button class="integrations-button integrations-button-subtle" type="button" data-action="preview-first-sync" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-setup-preview',
                    'Preview first sync')) + '</button>'
            : '<button class="integrations-button integrations-button-subtle" type="button" data-action="resume-setup">' +
                namespace.escapeHtml(t('integrations-resume', 'Resume setup')) + '</button>';

        return '<section class="integrations-detail-section integrations-setup-guide" data-setup-guide>' +
            '<div class="integrations-detail-section-head"><h4>' + namespace.escapeHtml(t('integrations-setup-title',
                'Connection setup')) + '</h4><span>1 → 4</span></div>' +
            '<ol class="integrations-guide-steps">' +
            '<li><strong>1. ' + namespace.escapeHtml(t('integrations-setup-permissions', 'Required permissions')) +
                '</strong>' + permissionsHtml + '</li>' +
            '<li><strong>2. ' + namespace.escapeHtml(t('integrations-setup-target', 'Target location')) +
                '</strong>' + targetHtml + '</li>' +
            '<li><strong>3. ' + namespace.escapeHtml(t('integrations-setup-test', 'Test connection')) +
                '</strong><p class="integrations-guide-badges">' + testBadge + ' ' + importBadge + '</p>' + testAction + '</li>' +
            '<li><strong>4. ' + namespace.escapeHtml(t('integrations-setup-preview', 'Preview first sync')) +
                '</strong><p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-preview-desc',
                    'This is a preview only. Nothing is written until you start the import.')) + '</p>' + previewAction +
                '<div class="integrations-first-sync-preview" data-first-sync-preview role="status" aria-live="polite"></div></li>' +
            '</ol>' +
            (latestError ? '<div class="integrations-inline-warning" role="alert"><strong>' +
                namespace.escapeHtml(t('integrations-latest-error', 'Latest error')) + '</strong><p>' +
                namespace.escapeHtml(latestError) + '</p>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="test-connection" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-retry-action',
                    'Retry the failed step')) + '</button></div>' : '') +
            '</section>';
    };

    function previewSync(button) {
        var host = button.closest('[data-setup-guide]');
        var target = host && host.querySelector('[data-first-sync-preview]');
        if (!target) return;
        var id = button.getAttribute('data-connection-id');
        target.textContent = t('integrations-checking-preview', 'Checking the first sync…');
        var state = namespace.getState(document.querySelector('[data-integrations-app]'));
        var detail = namespace.testDetails && namespace.testDetails[id];
        if (detail && detail.detail) {
            target.textContent = t('integrations-preview-result', 'Preview: {detail}', { detail: detail.detail });
            return;
        }
        window.setTimeout(function () {
            target.textContent = t('integrations-preview-ready',
                'Sign-in is ready. Start the import in the Files tab to write the first items.');
        }, 120);
    }

    document.addEventListener('click', function (event) {
        var button = event.target.closest && event.target.closest('[data-action="preview-first-sync"]');
        if (button) { previewSync(button); return; }
        var resume = event.target.closest && event.target.closest('[data-action="resume-setup"]');
        if (resume) {
            var form = document.querySelector('[data-connect-form]');
            if (form) {
                if (typeof form.scrollIntoView === 'function') form.scrollIntoView({ block: 'nearest' });
                var first = form.querySelector('input, select');
                if (first) first.focus();
            }
        }
    });

    function bindChat() {
        var button = document.getElementById('integrations-ask-chat');
        var host = document.getElementById('integrations-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            var state = namespace.getState(document.querySelector('[data-integrations-app]'));
            var provider = state.providerMap.get(state.selectedProviderId);
            window.GBEntityChat.attach(host, {
                id: 'integrations',
                entity: { type: 'app', id: 'integrations', name: t('integrations-chat-context', 'Integration setup') },
                context: provider ? t('integrations-chat-context', 'Integration setup') : '',
                question: t('integrations-chat-question', 'What does this connector need?'),
                recheck: function () {
                    return namespace.fetchJson(namespace.catalogUrl)
                        .then(function () { return true; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bindChat);
    else bindChat();
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
