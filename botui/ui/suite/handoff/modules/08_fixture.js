/* #4745 — browser fixture: load the deterministic Handoff sample data on
 * demand (button or `?fixture=1`). The server enforces admin access and scopes
 * the fixture to the dedicated sample branch; reruns are idempotent. */
(function (app) {
    'use strict';
    if (!app || typeof app.api !== 'function') return;

    function t(key, fallback, params) {
        return app.t(key, fallback, params);
    }

    function wantsFixture() {
        try {
            if (/[?&]fixture=1(?:[&#]|$)/.test(String(window.location?.search || ''))) return true;
            var params = window.__gbAppParams__;
            return !!(params && String(params.fixture) === '1');
        } catch (error) {
            return false;
        }
    }

    var pending = false;

    async function loadFixture() {
        if (pending) return;
        pending = true;
        var trigger = document.querySelector('[data-handoff-fixture]');
        if (trigger) trigger.disabled = true;
        try {
            await app.api('/api/handoff/fixture', { method: 'POST', body: '{}' });
            app.showFeedback(t('handoff-fixture-ready', 'Sample handoff data is ready.'), 'success');
            await app.loadAll();
        } catch (error) {
            if (error && error.status === 401) {
                app.showFeedback(t('handoff-auth-required', 'Sign in to open Handoff'), 'error');
            } else if (error && error.status === 403) {
                app.showFeedback(t('handoff-fixture-forbidden',
                    'Only administrators in the sample workspace can load this fixture.'), 'error');
            } else {
                app.showFeedback(t('handoff-fixture-failed',
                    'Could not load the sample fixture: {error}',
                    { error: error && error.message ? error.message : '' }), 'error');
            }
        } finally {
            pending = false;
            var current = document.querySelector('[data-handoff-fixture]');
            if (current) current.disabled = false;
        }
    }

    app.loadFixture = loadFixture;

    document.addEventListener('click', function (event) {
        var target = event.target;
        if (!target || !target.closest) return;
        if (target.closest('[data-handoff-fixture]')) {
            event.preventDefault();
            loadFixture();
        }
    });

    function boot() {
        if (wantsFixture()) loadFixture();
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', boot);
    } else {
        boot();
    }
})(window.HandoffApp = window.HandoffApp || {});
