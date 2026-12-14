/* #3523 — setup guide: permission review, target, credential test and a
 * verified first sync. A granted sign-in is never presented as an import: the
 * server's dry run is a preview and only a finished import verifies the target. */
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
        var auth = provider.auth || {};
        var items = namespace.detailsHelpers.collectGuidance(auth.least_privilege, []);
        var scopes = Array.isArray(auth.scopes) ? auth.scopes : [];
        return items.concat(scopes.filter(function (scope) { return items.indexOf(scope) === -1; }));
    }

    function targetLabel(state) {
        var files = state && state.files ? state.files : {};
        var destination = files.destination || {};
        if (destination.bucket) {
            return destination.bucket + (destination.path ? ' / ' + destination.path : '');
        }
        return '';
    }

    function setupUrl(connection) {
        return connection ? namespace.connectionActionUrl(connection.id, '/setup') : '';
    }

    function setupCache() {
        namespace.setupStatus = namespace.setupStatus || {};
        namespace.setupRequests = namespace.setupRequests || {};
        return namespace.setupStatus;
    }

    function badge(label, tone) {
        return '<span class="integrations-pill' + (tone ? ' ' + tone : '') + '">' +
            namespace.escapeHtml(label) + '</span>';
    }

    function stepState(step) {
        if (step === 'done') return ' is-done';
        if (step === 'failed') return ' is-error';
        if (step === 'unavailable') return ' is-muted';
        return '';
    }

    function countText(counts) {
        return t('integrations-first-sync-counts', '{imported} imported · {skipped} skipped · {failed} failed', {
            imported: String(counts.imported || 0),
            skipped: String(counts.skipped || 0),
            failed: String(counts.failed || 0)
        });
    }

    function localPreview(state) {
        if (!state || !state.files || typeof namespace.filesSelection !== 'function') {
            return null;
        }
        var selection = namespace.filesSelection(state);
        if (!selection.count) {
            return null;
        }
        return {
            count: selection.count,
            size: typeof namespace.filesFormatBytes === 'function'
                ? namespace.filesFormatBytes(selection.totalSize) : ''
        };
    }

    function firstSyncText(status, state, target) {
        var sync = status && status.first_sync;
        if (!sync) {
            var preview = localPreview(state);
            if (preview) {
                return t('integrations-preview-selection', 'Preview: {count} items · {size}', {
                    count: String(preview.count), size: preview.size
                });
            }
            return t('integrations-preview-none', 'Select files in the Files tab to preview the first import.');
        }
        switch (sync.state) {
        case 'verified':
            return countText(sync) + ' · ' + t('integrations-first-sync-verified', 'First sync verified.');
        case 'partial':
            return t('integrations-first-sync-partial', 'Partial sync: {imported} imported, {failed} failed, {skipped} skipped.', {
                imported: String(sync.imported || 0),
                failed: String(sync.failed || 0),
                skipped: String(sync.skipped || 0)
            });
        case 'failed':
            return countText(sync) + ' · ' + t('integrations-first-sync-failed', 'The first sync failed.');
        case 'preview_ready':
            return t('integrations-first-sync-preview', 'Dry run planned {total} items. Nothing has been written yet.', {
                total: String(sync.total || 0)
            });
        case 'running':
            return t('integrations-first-sync-running', 'The first sync is running…');
        case 'paused':
            return t('integrations-first-sync-paused', 'The first sync is paused. Resume it in Jobs.');
        case 'not_applicable':
            return t('integrations-first-sync-unavailable', 'This connector has no file sync to verify. Test it, then run an action.');
        default:
            var previewLocal = localPreview(state);
            if (previewLocal) {
                return t('integrations-preview-selection', 'Preview: {count} items · {size}', {
                    count: String(previewLocal.count), size: previewLocal.size
                });
            }
            return target
                ? t('integrations-first-sync-none', 'The first sync has not run yet.')
                : t('integrations-target-empty', 'Choose a destination in the Files tab before the first import.');
        }
    }

    function renderConnectedGuide(provider, state, connection, status) {
        var permissions = permissionList(provider);
        var target = (status && status.target) || targetLabel(state);
        var reviewed = !!(status && status.permissions && status.permissions.reviewed);
        var granted = connection.granted_scopes || [];
        var tested = connection.last_test_status;
        var testPassed = status ? !!(status.test && status.test.passed)
            : String(tested || '').toLowerCase() === 'ready';
        var sync = status && status.first_sync ? status.first_sync : null;
        var syncVerified = !!(sync && sync.state === 'verified');
        var syncPartial = !!(sync && (sync.state === 'partial' || sync.state === 'failed'));
        var latestError = status && status.latest_error ? status.latest_error.message
            : (String(tested || '').toLowerCase() === 'failed' ? connection.last_test_detail || '' : '');
        var permissionsHtml = permissions.length
            ? '<ul class="integrations-guide-list">' + permissions.map(function (item) {
                return '<li>' + namespace.escapeHtml(item) + '</li>';
            }).join('') + '</ul>'
            : '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-permissions-empty',
                'This connector declares no required permissions.')) + '</p>';
        var grantedHtml = granted.length
            ? '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-scopes-granted',
                'Granted scopes: {scopes}', { scopes: granted.join(', ') })) + '</p>'
            : '';
        var targetHtml = target
            ? '<p class="integrations-readonly-note">' + namespace.escapeHtml(target) + '</p>'
            : '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-target-empty',
                'Choose a destination in the Files tab before the first import.')) + '</p>';
        var reviewAction = reviewed ? '' :
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="mark-permissions-reviewed" data-connection-id="' +
            namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-mark-reviewed',
                'Mark permissions reviewed')) + '</button>';
        var targetAction = target ? '' :
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="choose-destination">' +
            namespace.escapeHtml(t('integrations-target-choose', 'Choose a destination')) + '</button>';
        var testAction =
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="test-connection" data-connection-id="' +
            namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-setup-test',
                'Test connection')) + '</button>';
        var syncAction = '';
        if (syncPartial && sync.retry_url) {
            syncAction = '<button class="integrations-button integrations-button-subtle" type="button" data-action="retry-first-sync" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '" data-retry-url="' +
                namespace.escapeHtml(sync.retry_url) + '">' + namespace.escapeHtml(t('integrations-retry-unresolved',
                    'Retry unresolved items')) + '</button>';
        } else if (!syncVerified && sync && sync.state !== 'running' && sync.state !== 'not_applicable') {
            syncAction = '<button class="integrations-button integrations-button-subtle" type="button" data-action="preview-first-sync" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-setup-preview',
                    'Preview first sync')) + '</button>';
        }
        var openAction = syncVerified
            ? '<a class="integrations-button integrations-button-subtle" href="/drive" target="_blank" rel="noopener">' +
                namespace.escapeHtml(t('integrations-open-destination', 'Open destination in Drive')) + '</a>'
            : '';
        // #3523 — a connector with no file surface must not show a destination
        // or preview step. The server removes both from `steps`; the pane
        // follows the same shape and renumbers the credential test.
        var supportsSync = sync ? sync.state !== 'not_applicable'
            : namespace.providerSupportsFirstSync(provider.id);
        var testNumber = supportsSync ? 3 : 2;
        var permissionStep = '<li class="' + stepState(reviewed ? 'done' : 'action').trim() + '"><strong>1. ' +
            namespace.escapeHtml(t('integrations-setup-permissions', 'Required permissions')) + '</strong>' +
            '<p class="integrations-guide-badges">' + badge(reviewed
                ? t('integrations-permissions-reviewed', 'Permissions reviewed') : t('integrations-permissions-review',
                    'Review required'), reviewed ? 'is-must' : '') + '</p>' + permissionsHtml + grantedHtml + reviewAction + '</li>';
        var targetStep = supportsSync
            ? '<li class="' + stepState(target ? 'done' : 'action').trim() + '"><strong>2. ' +
                namespace.escapeHtml(t('integrations-setup-target', 'Target location')) + '</strong>' + targetHtml + targetAction + '</li>'
            : '';
        var testStep = '<li class="' + stepState(testPassed ? 'done' : (String(tested || '').toLowerCase() === 'failed' ? 'failed' : 'action')).trim() +
            '"><strong>' + testNumber + '. ' + namespace.escapeHtml(t('integrations-setup-test', 'Test connection')) + '</strong>' +
            '<p class="integrations-guide-badges">' + badge(testPassed
                ? t('integrations-test-signin', 'Credentials verified') : t('integrations-test-not-run', 'Not tested yet'),
                testPassed ? 'is-must' : '') + ' ' + badge(syncVerified
                ? t('integrations-test-import', 'Import verified') : t('integrations-import-not-run', 'Import has not run yet'),
                syncVerified ? 'is-must' : '') + '</p>' + testAction +
            '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-test-proves',
                'The test proves the credential envelope is usable. The first sync proves provider access and the target.')) +
            '</p></li>';
        var syncStep = supportsSync
            ? '<li class="' + stepState(syncVerified ? 'done' : (syncPartial ? 'failed' : 'action')).trim() +
                '"><strong>4. ' + namespace.escapeHtml(t('integrations-setup-preview', 'Preview first sync')) + '</strong>' +
                '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-preview-desc',
                    'This is a preview only. Nothing is written until you start the import.')) + '</p>' +
                '<p class="integrations-first-sync-preview" data-first-sync-preview role="status" aria-live="polite">' +
                namespace.escapeHtml(firstSyncText(status, state, target)) + '</p>' + syncAction + openAction + '</li>'
            : '';

        return '<section class="integrations-detail-section integrations-setup-guide" data-setup-guide>' +
            '<div class="integrations-detail-section-head"><h4>' + namespace.escapeHtml(t('integrations-setup-title',
                'Connection setup')) + '</h4><span>1 → ' + (supportsSync ? 4 : 2) + '</span></div>' +
            '<ol class="integrations-guide-steps">' +
            permissionStep + targetStep + testStep + syncStep +
            '</ol>' +
            (latestError ? '<div class="integrations-inline-warning" role="alert"><strong>' +
                namespace.escapeHtml(t('integrations-latest-error', 'Latest error')) + '</strong><p>' +
                namespace.escapeHtml(latestError) + '</p>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="test-connection" data-connection-id="' +
                namespace.escapeHtml(connection.id) + '">' + namespace.escapeHtml(t('integrations-retry-action',
                    'Retry the failed step')) + '</button></div>' : '') +
            '</section>';
    }

    function renderDisconnectedGuide(provider, state) {
        var permissions = permissionList(provider);
        var target = targetLabel(state);
        var supportsSync = namespace.providerSupportsFirstSync(provider.id);
        var testNumber = supportsSync ? 3 : 2;
        var permissionsHtml = permissions.length
            ? '<ul class="integrations-guide-list">' + permissions.map(function (item) {
                return '<li>' + namespace.escapeHtml(item) + '</li>';
            }).join('') + '</ul>'
            : '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-permissions-empty',
                'This connector declares no required permissions.')) + '</p>';
        var targetStep = supportsSync
            ? '<li><strong>2. ' + namespace.escapeHtml(t('integrations-setup-target', 'Target location')) + '</strong>' +
                '<p class="integrations-readonly-note">' + namespace.escapeHtml(target || t('integrations-target-empty',
                    'Choose a destination in the Files tab before the first import.')) + '</p></li>'
            : '';
        var syncStep = supportsSync
            ? '<li><strong>4. ' + namespace.escapeHtml(t('integrations-setup-preview', 'Preview first sync')) + '</strong>' +
                '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-first-sync-none',
                    'The first sync has not run yet.')) + '</p>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="resume-setup">' +
                namespace.escapeHtml(t('integrations-resume', 'Resume setup')) + '</button></li>'
            : '';
        return '<section class="integrations-detail-section integrations-setup-guide" data-setup-guide>' +
            '<div class="integrations-detail-section-head"><h4>' + namespace.escapeHtml(t('integrations-setup-title',
                'Connection setup')) + '</h4><span>1 → ' + (supportsSync ? 4 : 2) + '</span></div>' +
            '<ol class="integrations-guide-steps">' +
            '<li><strong>1. ' + namespace.escapeHtml(t('integrations-setup-permissions', 'Required permissions')) +
                '</strong>' + permissionsHtml + '</li>' + targetStep +
            '<li><strong>' + testNumber + '. ' + namespace.escapeHtml(t('integrations-setup-test', 'Test connection')) + '</strong>' +
                '<p class="integrations-readonly-note">' + namespace.escapeHtml(t('integrations-connect-first',
                    'Connect the account first; the sign-in is not an import.')) + '</p></li>' + syncStep +
            '</ol></section>';
    }

    namespace.detailsHelpers = namespace.detailsHelpers || {};
    namespace.detailsHelpers.renderSetupGuide = function (provider, state, root) {
        var rows = rowsFor(state, provider);
        var connection = rows[0] || null;
        if (!connection) {
            return renderDisconnectedGuide(provider, state);
        }
        var cache = setupCache();
        var status = cache[connection.id];
        if (!status && !namespace.setupRequests[connection.id]) {
            loadSetup(connection.id, root, false);
        }
        return renderConnectedGuide(provider, state, connection, status);
    };

    function loadSetup(connectionId, root, force) {
        var cache = setupCache();
        if (!force && (cache[connectionId] || namespace.setupRequests[connectionId])) {
            return;
        }
        var url = namespace.connectionActionUrl(connectionId, '/setup');
        if (!url) {
            return;
        }
        namespace.setupRequests[connectionId] = true;
        namespace.fetchJson(url).then(function (payload) {
            cache[connectionId] = payload;
            namespace.setupRequests[connectionId] = false;
            if (root && root.isConnected !== false) {
                namespace.renderDetails(root);
                if (typeof namespace.restoreSetupFocus === 'function') namespace.restoreSetupFocus(root);
            }
        }).catch(function (error) {
            namespace.setupRequests[connectionId] = false;
            cache[connectionId] = {
                error: error && error.message ? error.message
                    : t('integrations-setup-status-unavailable', 'Setup status is unavailable.')
            };
            if (root && root.isConnected !== false) namespace.renderDetails(root);
        });
    }

    function previewSync(button, root) {
        var host = button.closest('[data-setup-guide]');
        var target = host && host.querySelector('[data-first-sync-preview]');
        if (!target) return;
        var id = button.getAttribute('data-connection-id');
        var status = setupCache()[id];
        target.textContent = t('integrations-checking-preview', 'Checking the first sync…');
        if (status && status.first_sync) {
            target.textContent = firstSyncText(status, namespace.getState(root), status.target);
            return;
        }
        var state = namespace.getState(root);
        var preview = localPreview(state);
        if (preview) {
            target.textContent = t('integrations-preview-selection', 'Preview: {count} items · {size}', {
                count: String(preview.count), size: preview.size
            });
            return;
        }
        target.textContent = t('integrations-preview-none',
            'Select files in the Files tab to preview the first import.');
        if (typeof namespace.setTab === 'function') namespace.setTab(root, 'files', false);
    }

    async function reviewPermissions(button, root) {
        var id = button.getAttribute('data-connection-id');
        var url = namespace.connectionActionUrl(id, '/setup');
        if (!url) return;
        button.disabled = true;
        try {
            var payload = await namespace.fetchJson(url, { method: 'POST', body: {} });
            setupCache()[id] = payload;
            namespace.announce(root, t('integrations-permissions-reviewed',
                'Permissions reviewed. The next step is the credential test.'));
        } catch (error) {
            namespace.announce(root, error && error.message ? error.message
                : t('integrations-review-save-failed', 'Permission review could not be saved.'));
        } finally {
            button.disabled = false;
            namespace.renderDetails(root);
            namespace.restoreSetupFocus(root);
        }
    }

    async function retryFirstSync(button, root) {
        var url = button.getAttribute('data-retry-url');
        if (!url) return;
        button.disabled = true;
        try {
            await namespace.fetchJson(url, { method: 'POST', body: {} });
            namespace.announce(root, t('integrations-retry-started',
                'Retry started. Items already imported are skipped by the import ledger.'));
        } catch (error) {
            namespace.announce(root, error && error.message ? error.message
                : t('integrations-retry-start-failed', 'Retry could not be started.'));
        } finally {
            button.disabled = false;
            var id = button.getAttribute('data-connection-id');
            if (id) loadSetup(id, root, true);
            else namespace.renderDetails(root);
        }
    }

    // Focus returns to the setup pane after a server round trip: the clicked
    // button is replaced by the re-render, so the next logical control takes
    // focus instead of the document body.
    namespace.restoreSetupFocus = function (root) {
        var guide = root.querySelector('[data-setup-guide]');
        if (!guide) return;
        var next = guide.querySelector('button:not([disabled]), a[href]');
        if (next && typeof next.focus === 'function') next.focus();
    };

    document.addEventListener('click', function (event) {
        var root = document.querySelector('[data-integrations-app]');
        var button = event.target.closest && event.target.closest('button[data-action], a[data-action]');
        if (!button || !root) return;
        var action = button.getAttribute('data-action');
        if (action === 'preview-first-sync') { previewSync(button, root); return; }
        if (action === 'mark-permissions-reviewed') { reviewPermissions(button, root); return; }
        if (action === 'retry-first-sync') { retryFirstSync(button, root); return; }
        if (action === 'choose-destination' || action === 'open-files-preview') {
            if (typeof namespace.setTab === 'function') namespace.setTab(root, 'files', false);
            return;
        }
        if (action === 'resume-setup') {
            var form = document.querySelector('[data-connect-form]');
            if (form) {
                if (typeof form.scrollIntoView === 'function') form.scrollIntoView({ block: 'nearest' });
                var first = form.querySelector('input, select');
                if (first) first.focus();
            } else {
                namespace.announce(root, t('integrations-resume-hint', 'Choose a connection method below to continue.'));
            }
        }
    });

    function bindChat() {
        var button = document.getElementById('integrations-ask-chat');
        var host = document.getElementById('integrations-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            var state = namespace.getState(document.querySelector('[data-integrations-app]'));
            var provider = state && state.providerMap.get(state.selectedProviderId);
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
