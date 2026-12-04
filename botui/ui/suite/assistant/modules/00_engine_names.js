"use strict";
(function () {
    window.GBAssistant = window.GBAssistant || {};
    var A = window.GBAssistant;

    var NAMES = {
        local: {
            short:  ["Local", "Local"],
            group:  ["Modelos locais", "Local models"],
            detail: ["Neste computador", "On this computer"]
        },
        free: {
            short:  ["Gratuito", "Free"],
            group:  ["Modelo gratuito", "Free model"],
            detail: ["Modelo gratuito", "Free model"]
        },
        own_key: {
            short:  ["Chave própria", "Own key"],
            group:  ["Chaves próprias", "Own keys"],
            detail: ["Servidor ou chave própria", "Own server or key"]
        },
        acp: {
            short:  ["Assinatura", "Subscription"],
            group:  ["Assinaturas", "Subscriptions"],
            detail: ["Agente por assinatura", "Subscription agent"]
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
        return pt() ? pair[0] : pair[1];
    };

    A.engineNameByLimitKind = function (kind, tier) {
        var mapped = LIMIT_KEYS[kind];
        return mapped ? A.engineName(mapped, tier) : (kind || "");
    };

    A.ENGINE_NAMES = NAMES;
})();
