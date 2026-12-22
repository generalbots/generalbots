"use strict";

window.GBPluginControls = function (el, t) {
    function bindChat() {
        var host = el('plugins-chat-host');
        if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        var header = document.querySelector('.container[data-gb-app="plugins"] .header');
        if (!header || header.querySelector('.gb-entity-chat-trigger')) return;
        var trigger = document.createElement('button');
        trigger.type = 'button';
        trigger.className = 'btn btn-outline gb-entity-chat-trigger';
        trigger.textContent = t('plugins-ask-chat', 'Explain these permissions');
        trigger.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'plugins',
                entity: { type: 'app', id: 'plugins', name: t('plugins-chat-context', 'Plugin capabilities') },
                context: t('plugins-chat-context', 'Plugin capabilities'),
                question: t('plugins-chat-question', 'Explain these permission categories.'),
                recheck: function () {
                    return fetch('/api/ui/plugins', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
        header.insertBefore(trigger, el('pluginUploadBtn'));
    }

    bindChat();
    var preview = el('plugin-preview');
    if (!preview || preview.dataset.keyboardBound) return;
    preview.dataset.keyboardBound = 'true';
    preview.addEventListener('keydown', function (event) {
        if (event.key !== 'Tab') return;
        var first = preview.querySelector('.plugin-preview-dialog');
        var actions = preview.querySelectorAll('button:enabled');
        var last = actions[actions.length - 1] || first;
        if (event.target !== (event.shiftKey ? first : last)) return;
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
    });
};
