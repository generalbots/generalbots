/* #3357 — contextual Chat for a candidate. The card only hands the authorized
   person reference to Chat; the question stays editable and nothing is sent. */
(function (app) {
    'use strict';

    function t(key, fallback) {
        try {
            return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback;
        } catch (error) {
            return fallback;
        }
    }

    function openCandidateChat(button) {
        const card = button.closest('.hr-candidate-card');
        const id = button.getAttribute('data-hr-chat');
        if (!card || !id) return;
        // The card is the permission evidence: it is only rendered for rows the
        // current caller may read, and a stale card is discarded on every load.
        if (!document.querySelector('.hr-candidate-card[data-contact="' + id + '"]')) return;
        if (!window.GBEntityChat || typeof window.GBEntityChat.open !== 'function') {
            app.showFeedback(t('entity-chat-chat-unavailable', 'Chat is not available here.'), 'error');
            return;
        }
        const title = card.querySelector('.job-title');
        window.GBEntityChat.open({
            type: 'person',
            id: id,
            name: title ? title.textContent.trim() : ''
        });
    }

    document.addEventListener('click', function (event) {
        const button = event.target.closest('[data-hr-chat]');
        if (!button) return;
        event.preventDefault();
        openCandidateChat(button);
    });

    app.openCandidateChat = openCandidateChat;
})(window.__gbHr = window.__gbHr || {});
