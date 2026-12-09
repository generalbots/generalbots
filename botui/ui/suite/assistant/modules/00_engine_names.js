"use strict";
(function () {
    window.GBAssistant = window.GBAssistant || {};
    var A = window.GBAssistant;

    /* [pt-BR, English fallback, catalogue id]. The catalogue carries all ten
       locales, so a de/ja/… shell reads its own word instead of English
       (#3293); pt-BR keeps the hand-authored Portuguese it was measured with. */
    var NAMES = {
        local: {
            short:  ["Local", "Local", "chat-vm-engine-local-short"],
            group:  ["Modelos locais", "Local models", "chat-vm-engine-local-group"],
            detail: ["Neste computador", "On this computer", "chat-vm-engine-local-detail"]
        },
        free: {
            short:  ["Gratuito", "Free", "chat-vm-engine-free-short"],
            group:  ["Modelo gratuito", "Free model", "chat-vm-engine-free-group"],
            detail: ["Modelo gratuito", "Free model", "chat-vm-engine-free-detail"]
        },
        own_key: {
            short:  ["Chave própria", "Own key", "chat-vm-engine-own-short"],
            group:  ["Chaves próprias", "Own keys", "chat-vm-engine-own-group"],
            detail: ["Servidor ou chave própria", "Own server or key", "chat-vm-engine-own-detail"]
        },
        acp: {
            short:  ["Assinatura", "Subscription", "chat-vm-engine-sub-short"],
            group:  ["Assinaturas", "Subscriptions", "chat-vm-engine-sub-group"],
            detail: ["Agente por assinatura", "Subscription agent", "chat-vm-engine-sub-detail"]
        }
    };

    var LIMIT_KEYS = {
        subscription: "acp",
        api_key: "own_key",
        local: "local",
        free: "free"
    };

    function pt() { return !!(A.locale && A.locale.startsWith("pt")); }

    A.engineName = function (type, tier) {
        var entry = NAMES[type];
        if (!entry) { return type || ""; }
        var pair = entry[tier || "short"];
        if (!pair) { return type; }
        if (pt()) { return pair[0]; }
        var translated = A.t ? A.t(pair[2], null) : null;
        if (typeof translated === "string" && translated && translated !== pair[2]) {
            return translated;
        }
        return pair[1];
    };

    A.engineNameByLimitKind = function (kind, tier) {
        var mapped = LIMIT_KEYS[kind];
        return mapped ? A.engineName(mapped, tier) : (kind || "");
    };

    A.ENGINE_NAMES = NAMES;
})();
