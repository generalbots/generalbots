/* #3530 — private handoff summary in the shared Chat handoff (#3464/#3487). */
(function (app) {
    'use strict';
    if (!app) return;

    function t(key, fallback, params) {
        return app.t(key, fallback, params);
    }

    function chatEntity() {
        return {
            type: 'app',
            id: 'handoff',
            name: app.state.current
                ? t('handoff-chat-context', 'Handoff conversation')
                : t('handoff-conversation', 'Conversation')
        };
    }

    function recheckChat() {
        var item = app.state.current;
        if (!item) {
            return Promise.resolve({
                allowed: false,
                message: t('handoff-no-conversation', 'No conversation selected')
            });
        }
        return fetch('/api/handoff/queue/' + encodeURIComponent(item.id) + '/messages', {
            credentials: 'same-origin'
        }).then(function (response) {
            if (response.ok) return true;
            if (response.status === 401) {
                return { allowed: false, message: t('handoff-auth-required', 'Sign in to open Handoff') };
            }
            return {
                allowed: false,
                message: t('handoff-no-control',
                    'Another agent owns this conversation. Controls stay read-only until it is transferred to you.')
            };
        }).catch(function () {
            return { allowed: false, message: t('app-service-unavailable', 'Service unavailable') };
        });
    }

    function addSuggestion(host, container, key, fallback) {
        var button = document.createElement('button');
        button.type = 'button';
        button.className = 'btn-sm handoff-chat-suggest';
        button.textContent = t(key, fallback);
        button.addEventListener('click', function () {
            var field = host.querySelector('.gb-entity-question');
            if (!field) return;
            field.value = button.textContent;
            field.dispatchEvent(new Event('input', { bubbles: true }));
            field.focus();
        });
        container.appendChild(button);
    }

    function appendChatGuidance(host) {
        var note = host.querySelector('[data-handoff-share-note]');
        if (!note) {
            note = document.createElement('p');
            note.className = 'handoff-chat-note';
            note.setAttribute('data-handoff-share-note', 'true');
            note.setAttribute('role', 'note');
            host.appendChild(note);
        }
        note.textContent = t('handoff-chat-note',
            'Only the handoff stage is shared. Internal remarks never go into customer-facing messages.');
        var suggestions = host.querySelector('[data-handoff-chat-suggestions]');
        if (!suggestions) {
            suggestions = document.createElement('div');
            suggestions.className = 'handoff-chat-suggestions';
            suggestions.setAttribute('data-handoff-chat-suggestions', 'true');
            addSuggestion(host, suggestions, 'handoff-chat-suggest-1', 'What should the next agent know first?');
            addSuggestion(host, suggestions, 'handoff-chat-suggest-2', 'Which internal remarks must stay private?');
            host.appendChild(suggestions);
        }
    }

    function bindChat() {
        var button = document.getElementById('handoff-ask-chat');
        var host = document.getElementById('handoff-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        if (typeof app.state.chatDraft !== 'string') app.state.chatDraft = '';
        button.addEventListener('click', function () {
            var entity = chatEntity();
            var context = app.state.current ? t('handoff-chat-context', 'Handoff conversation') : '';
            if (app.state.chatHandle && !host.querySelector('.gb-entity-question')) {
                app.state.chatHandle = null;
            }
            if (!app.state.chatHandle) {
                app.state.chatHandle = window.GBEntityChat.attach(host, {
                    id: 'handoff',
                    entity: entity,
                    context: context,
                    question: app.state.chatDraft || t('handoff-chat-question', 'Prepare a private handoff summary for review.'),
                    recheck: recheckChat
                });
                var field = host.querySelector('.gb-entity-question');
                if (field) field.addEventListener('input', function () { app.state.chatDraft = field.value; });
            } else {
                app.state.chatHandle.update({ entity: entity, context: context });
            }
            appendChatGuidance(host);
            var question = host.querySelector('.gb-entity-question');
            if (question) question.focus();
        });
    }

    function transferModalOpen() {
        var modal = document.getElementById('handoffTransferModal');
        return !!(modal && modal.style.display && modal.style.display !== 'none');
    }

    function trapTransferFocus(event) {
        if (event.key !== 'Tab') return;
        var modal = document.getElementById('handoffTransferModal');
        if (!modal) return;
        var nodes = Array.prototype.filter.call(
            modal.querySelectorAll('button,select,textarea,input,[href]'),
            function (node) { return !node.disabled && node.offsetParent !== null; });
        if (!nodes.length) return;
        var first = nodes[0];
        var last = nodes[nodes.length - 1];
        if (event.shiftKey && document.activeElement === first) {
            event.preventDefault();
            last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
            event.preventDefault();
            first.focus();
        }
    }

    function bindKeys() {
        if (app._handoffKeysBound) return;
        app._handoffKeysBound = true;
        document.addEventListener('keydown', function (event) {
            if (transferModalOpen()) {
                if (event.key === 'Escape') {
                    event.stopPropagation();
                    app.closeTransferModal();
                } else {
                    trapTransferFocus(event);
                }
                return;
            }
            var conversation = document.getElementById('handoffConversation');
            if (event.key === 'Escape' && conversation && !conversation.classList.contains('hidden')) {
                app.closeConversation();
            }
        });
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bindChat(); bindKeys(); });
    } else {
        bindChat();
        bindKeys();
    }
})(window.HandoffApp = window.HandoffApp || {});
