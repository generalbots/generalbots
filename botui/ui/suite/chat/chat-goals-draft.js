"use strict";

/* AutoTask draft marker parsing extracted from chat-goals.js. */
(function (window) {
    var DRAFT_MARKER = "GB-AUTOTASK-DRAFT:";
    var DRAFT_RE = /GB-AUTOTASK-DRAFT:[A-Za-z0-9+/=_-]+/g;
    var HEADER_START = "' AUTOTASK PROGRAM (generated)";
    function decodeBase64Utf8(raw) {
        var std = String(raw).replace(/-/g, "+").replace(/_/g, "/");
        while (std.length % 4 !== 0) std += "=";
        var bin = atob(std);
        return decodeURIComponent(Array.prototype.map.call(bin, function (c) {
            return "%" + ("00" + c.charCodeAt(0).toString(16)).slice(-2);
        }).join(""));
    }

    function decodeDraft(content) {
        if (typeof content !== "string") return null;
        var idx = content.indexOf(DRAFT_MARKER);
        if (idx === -1) return null;
        try {
            var b64 = (content.slice(idx + DRAFT_MARKER.length).match(/^[A-Za-z0-9+/=_-]+/) || [""])[0];
            var draft = JSON.parse(decodeBase64Utf8(b64));
            if (!draft || typeof draft !== "object") return null;
            if (!draft.objective_id || typeof draft.code !== "string" || typeof draft.hash !== "string") {
                return null;
            }
            return draft;
        } catch (error) {
            return null;
        }
    }

    function stripDraft(content) {
        if (typeof content !== "string") return content;
        return content.replace(DRAFT_RE, "").replace(/[ \t]+$/gm, "").replace(/\n{3,}/g, "\n\n").trim();
    }

    /* The server re-renders the generated header from the current titles, so
       an edited program must travel without it (mirrors `header::strip`). */
    function stripGeneratedHeader(code) {
        var lines = String(code == null ? "" : code).split("\n");
        if (lines.length === 0 || lines[0].indexOf(HEADER_START) !== 0) return String(code || "");
        var kept = [];
        var inside = true;
        for (var i = 1; i < lines.length; i += 1) {
            if (inside) {
                if (/^' (objective|key-result): /.test(lines[i]) || lines[i].trim() === "'") continue;
                inside = false;
            }
            kept.push(lines[i]);
        }
        return kept.join("\n");
    }

    function goalText(draft) {
        var parts = [];
        if (draft.objective) parts.push(String(draft.objective));
        if (draft.key_result) parts.push(String(draft.key_result));
        return parts.join(" \u203a ");
    }

    function runsHref(draft) {
        var parts = [];
        if (draft.objective_id) parts.push("okr_id=" + encodeURIComponent(String(draft.objective_id)));
        if (draft.key_result_id) parts.push("kr_id=" + encodeURIComponent(String(draft.key_result_id)));
        parts.push("tab=runs");
        return "/goals?" + parts.join("&");
    }

    window.GBChatGoalsDraft = {
        DRAFT_MARKER: DRAFT_MARKER,
        decodeDraft: decodeDraft,
        stripDraft: stripDraft,
        stripGeneratedHeader: stripGeneratedHeader,
        goalText: goalText,
        runsHref: runsHref
    };
})(window);
