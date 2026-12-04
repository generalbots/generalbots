"use strict";

(function () {
    var A = window.GBAssistant;

    var TOOL_NAMES = "propose_plan|show_app|ask_user|show_surface|classify_media|vm_exec|execute_code|run_terminal|web_search|web_fetch|research";
    var TOOL_RE = new RegExp('"tool_call"\\s*:\\s*true|"__tool_call__"\\s*:|"name"\\s*:\\s*"(' + TOOL_NAMES + ')"');

    function stripToolCallJson(text) {
        var raw = String(text || "");
        for (var guard = 0; guard < 5; guard++) {
            var match = TOOL_RE.exec(raw);
            if (!match) { break; }
            var start = raw.lastIndexOf("{", match.index);
            if (start === -1) { break; }
            var depth = 0, inStr = false, esc = false, end = -1;
            for (var i = start; i < raw.length; i++) {
                var c = raw[i];
                if (inStr) {
                    if (esc) { esc = false; }
                    else if (c === "\\") { esc = true; }
                    else if (c === '"') { inStr = false; }
                    continue;
                }
                if (c === '"') { inStr = true; }
                else if (c === "{") { depth++; }
                else if (c === "}") { depth--; if (depth === 0) { end = i + 1; break; } }
            }
            if (end === -1) { raw = raw.slice(0, start).trim(); break; }
            raw = (raw.slice(0, start) + raw.slice(end)).replace(/\n{3,}/g, "\n\n");
        }
        return raw.trim();
    }

    function stripClientPlan(text) {
        var raw = String(text || "");
        var marker = raw.search(/"_{0,2}ui_plan_{0,2}"\s*:/);
        if (marker === -1) { return raw; }
        var start = raw.lastIndexOf("{", marker);
        if (start === -1) { return raw; }
        var depth = 0, inStr = false, esc = false, end = -1;
        for (var i = start; i < raw.length; i++) {
            var c = raw[i];
            if (inStr) {
                if (esc) { esc = false; }
                else if (c === "\\") { esc = true; }
                else if (c === '"') { inStr = false; }
                continue;
            }
            if (c === '"') { inStr = true; }
            else if (c === "{") { depth++; }
            else if (c === "}") { depth--; if (depth === 0) { end = i + 1; break; } }
        }
        if (end === -1) { return raw.slice(0, start).trim(); }
        return (raw.slice(0, start) + raw.slice(end)).replace(/\n{3,}/g, "\n\n").trim();
    }

    var TAG_RE = /<\/?(vm_exec|execute_code|terminal|run_terminal|web_search|research|tool_call|function_call|mcp_call)\b[^>]*>/gi;
    var PARTIAL_TAG_RE = /<(vm_exec|execute_code|terminal|run_terminal|web_search|research|tool_call|function_call|mcp_call)\b[^>]*$/i;

    function stripLeakedTags(text) {
        var raw = String(text || "");
        raw = raw.replace(TAG_RE, "");
        raw = raw.replace(PARTIAL_TAG_RE, "");
        return raw;
    }

    var API_CALL_RE = /"?__api_call__"?\s*:\s*\{[^}]*\}/g;

    var CONSENT_RE = /GB-CONSENT-REQUEST:[A-Za-z0-9+/=_-]+/g;

    function stripThinkTags(text) {
        return String(text || "").replace(/<think>[\s\S]*?(?:<\/think>|$)/gi, "");
    }

    A.cleanProtocol = function (text) {
        if (!text) { return ""; }
        var cleaned = text;
        cleaned = stripThinkTags(cleaned);
        cleaned = stripToolCallJson(cleaned);
        cleaned = stripClientPlan(cleaned);
        cleaned = stripLeakedTags(cleaned);
        cleaned = cleaned.replace(API_CALL_RE, "");
        cleaned = cleaned.replace(CONSENT_RE, "");
        cleaned = cleaned.replace(/^\s*Copiar\s*$/gm, "");
        return cleaned.replace(/\n{3,}/g, "\n\n").trim();
    };

    A.detectLeakedProtocol = function (raw) {
        if (!raw) { return null; }
        if (TOOL_RE.test(raw)) { TOOL_RE.lastIndex = 0; return { leaked: true, kind: "tool" }; }
        if (TAG_RE.test(raw)) { TAG_RE.lastIndex = 0; return { leaked: true, kind: "tag" }; }
        if (API_CALL_RE.test(raw)) { API_CALL_RE.lastIndex = 0; return { leaked: true, kind: "api" }; }
        if (PARTIAL_TAG_RE.test(raw)) { PARTIAL_TAG_RE.lastIndex = 0; return { leaked: true, kind: "tag" }; }
        return null;
    };
})();
