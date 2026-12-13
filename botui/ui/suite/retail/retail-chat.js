/* #3529 — contextual Chat for a permitted stock warning. */
(function () {
    'use strict';
    function t(key, fallback) {
        try { return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback; }
        catch (error) { return fallback; }
    }
    function selectedLabel(id) {
        var select = document.getElementById('retail-branch-filter');
        if (!select || !id || id === 'all') return '';
        var option = select.querySelector('option[value="' + String(id).replace(/"/g, '') + '"]');
        return option ? option.textContent : '';
    }
    window.GBRetailChat = {
        open: function () {
            var host = document.getElementById('retail-chat-host');
            if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
            var state = window._retail && window._retail.state ? window._retail.state : {};
            window.GBEntityChat.attach(host, {
                id: 'retail',
                entity: { type: 'app', id: 'retail', name: t('retail-ask-chat', 'Retail stock') },
                context: selectedLabel(state.currentBranch),
                question: t('retail-chat-question', 'Explain this stock warning.'),
                recheck: function () {
                    return fetch('/api/retail/branches', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            host.scrollIntoView({ block: 'nearest' });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        }
    };
})();
