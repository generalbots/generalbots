"use strict";
/**
 * 05g_engine_logo.js - One place that turns a provider, an engine value or a
 * model name into the provider's mark.
 *
 * The marks are the ones Settings > Modelo shows (10f_provider_logos.js).
 * Every surface that names an engine (model menu, engine panel, status line,
 * the tag on answers and activity cards) asks here; when no mark is known the
 * generic chip icon stays.
 */
(function () {
    var A = window.GBAssistant;

    function svgPath(d) {
        return '<svg aria-hidden="true" focusable="false" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + d + '</svg>';
    }

    /* Generic marks: the engine types as Settings > Modelo draws them. */
    var ICONS = {
        chip: svgPath('<rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 1v4M15 1v4M9 19v4M15 19v4M1 9h4M1 15h4M19 9h4M19 15h4"/>'),
        free: svgPath('<path d="M13 2 3 14h9l-1 8 10-12h-9z"/>'),
        key: svgPath('<circle cx="7.5" cy="15.5" r="4.5"/><path d="m10.7 12.3 9.3-9.3M16 7l3 3M18 5l2 2"/>'),
        plan: svgPath('<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M2 10h20"/>'),
        local: svgPath('<path d="M3 4h18v12H3zM8 20h8M12 16v4"/>'),
        gear: svgPath('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 0 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 0 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 0 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 0 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
        chevron: '<svg aria-hidden="true" focusable="false" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>'
    };
    A.engineIcon = function (name) { return ICONS[name] || ""; };

    /* A model name names its maker often enough to pick the mark. */
    var BY_NAME = [
        [/claude|anthropic/i, "anthropic"], [/gpt|codex|openai|\bo[134]\b|chatgpt/i, "openai"],
        [/gemini|gemma|antigravity/i, "gemini"], [/grok|xai/i, "xai"], [/llama|meta/i, "meta"],
        [/mistral|mixtral|codestral|magistral|devstral|ministral/i, "mistral"], [/deepseek/i, "deepseek"],
        [/qwen|qwq/i, "qwen"], [/kimi|moonshot/i, "kimi"], [/glm|zhipu|z\.ai/i, "zhipu"],
        [/hunyuan/i, "hunyuan"], [/minimax/i, "minimax"], [/nemotron|nvidia/i, "nvidia"], [/openrouter/i, "openrouter"], [/groq/i, "groq"]
    ];
    function logos() { return A._providerLogos || {}; }

    /** The provider id whose mark fits `value` (an engine value, a provider id or a model name), or "". */
    A.engineProvider = function (value) {
        var v = String(value || "");
        if (!v) { return ""; }
        if (/^sub:/.test(v)) {
            var agent = v.slice(4).split("/")[0];
            var meta = A._agentMeta ? A._agentMeta(agent) : null;
            if (meta && meta.logo) { return meta.logo; }
            v = agent;
        }
        var acct = /^acct:([^/]+)\/(.*)$/.exec(v);
        if (acct) {
            var hit = (A.accounts || []).filter(function (a) { return a.id === acct[1]; })[0];
            var id = (hit && hit.logo) || acct[1];
            if (logos()[id]) { return id; }
            v = acct[2] + " " + acct[1];
        }
        if (logos()[v]) { return v; }
        for (var i = 0; i < BY_NAME.length; i++) { if (BY_NAME[i][0].test(v)) { return BY_NAME[i][1]; } }
        return "";
    };

    /** True when `value` is the engine in use and that engine is the free model. */
    function isFree(value) {
        var v = String(value || "");
        return A.engineMode === "free" && !/^(sub|acct):/.test(v) &&
            (v === (A.defaultModel || "") || v === (A.engineModel || ""));
    }

    /**
     * Markup for the mark of `value`: the provider's logo, the free model's
     * bolt, or `fallback` (a name from ICONS, "chip" by default; "" for none).
     */
    A.engineLogo = function (value, cls, fallback) {
        var id = A.engineProvider(value);
        var svg = id ? logos()[id] : (isFree(value) ? ICONS.free : ICONS[fallback === undefined ? "chip" : fallback] || "");
        if (!svg) { return ""; }
        return '<span class="gb-elogo' + (cls ? " " + cls : "") + (id ? " is-brand" : "") + '" aria-hidden="true">' + svg + '</span>';
    };
})();
