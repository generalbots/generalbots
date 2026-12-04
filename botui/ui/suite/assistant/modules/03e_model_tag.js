"use strict";
(function () {
    var A = window.GBAssistant;
    var KEY = "gb-answer-models";
    var MAX = 400;

    function tr(pt, en) { return A.locale && A.locale.startsWith("pt") ? pt : en; }

    function esc(s) { return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }
    function hash(text) {
        var s = String(text || ""), h = 5381;
        for (var i = 0; i < s.length; i++) { h = ((h << 5) + h + s.charCodeAt(i)) | 0; }
        return (h >>> 0).toString(36) + ":" + s.length;
    }
    function load() {
        var map = typeof gbStoreGet === "function" ? gbStoreGet(KEY, {}) : {};
        return map && typeof map === "object" && !Array.isArray(map) ? map : {};
    }
    function save(map) {
        var keys = Object.keys(map);
        if (keys.length > MAX) {
            keys.sort(function (a, b) { return (map[a].t || 0) - (map[b].t || 0); });
            keys.slice(0, keys.length - MAX).forEach(function (k) { delete map[k]; });
        }
        try { localStorage.setItem(KEY, JSON.stringify(map)); } catch (e) {   }
    }

    A.turnModelNow = function () { return A.selectedModel || A.defaultModel || ""; };

    A.rememberAnswerModel = function (content, model) {
        if (!content || !model) { return; }
        var map = load();
        map[hash(content)] = { m: model, t: Date.now() };
        save(map);
    };

    A.answerModel = function (content) {
        var rec = load()[hash(content)];
        return rec ? rec.m : "";
    };

    function label(model) {
        var name = typeof A.shortModelName === "function" ? A.shortModelName(model) : model;
        return String(name || "").replace(/\.gguf$/i, "");
    }

    A.attachModelTag = function (el, model) {
        if (!el || !model) { return; }
        var old = el.querySelector(".gb-model-line") || el.querySelector(".gb-model-tag");
        if (old) { old.remove(); }
        var tag = document.createElement("span");
        tag.className = "gb-model-tag";
        tag.title = tr("Resposta gerada por ", "Answer written by ") + model;
        var mark = typeof A.engineLogo === "function" ? A.engineLogo(model) : "";
        tag.innerHTML = (mark || '<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" aria-hidden="true">' +
            '<rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 1v4M15 1v4M9 19v4M15 19v4M1 9h4M1 15h4M19 9h4M19 15h4"/></svg>') +
            '<span>' + esc(label(model)) + '</span>';
        var thinking = el.querySelectorAll(".gb-block-stack .gb-block-kind--thinking.gb-block--done .gb-block-header");
        var hdr = thinking.length ? thinking[thinking.length - 1] : null;
        var chip = hdr ? hdr.querySelector(".gb-block-chip") : null;
        if (chip) { hdr.insertBefore(tag, chip); return; }
        var tb = el.querySelector(".gb-msg-toolbar");
        if (tb) { tb.prepend(tag); return; }
        var line = document.createElement("div");
        line.className = "gb-model-line";
        line.appendChild(tag);
        el.appendChild(line);
    };

    A.tagAnswer = function (el, content, model) {
        var used = model || A.turnModelNow();
        A.rememberAnswerModel(content, used);
        A.attachModelTag(el, used);
        if (!A.engineMode && !A._engineSync && typeof A.syncEngine === "function") { A.syncEngine(); }
    };

    function lastAssistant() {
        var msgs = document.getElementById("gbMessages");
        if (!msgs) { return null; }
        var kids = msgs.children;
        for (var i = kids.length - 1; i >= 0; i--) {
            if (kids[i].classList && kids[i].classList.contains("gb-msg-assistant")) { return kids[i]; }
        }
        return null;
    }


    var origAssistant = A.renderAssistantMessage;
    if (typeof origAssistant === "function") {
        A.renderAssistantMessage = function (text, reasoning, opts) {
            var result = origAssistant.apply(this, arguments);
            var o = opts || {};
            var raw = text || "";
            if (!o.isError && raw && typeof A.tagAnswer === "function") {
                var el = lastAssistant();
                if (el) { A.tagAnswer(el, raw, o.model); }
            }
            return result;
        };
    }

    var origHistory = A.renderHistory;
    if (typeof origHistory === "function") {
        A.renderHistory = function (messages) {
            var result = origHistory.apply(this, arguments);
            var msgs = document.getElementById("gbMessages");
            if (!msgs || typeof A.attachModelTag !== "function") { return result; }
            var list = messages || [];
            var assistants = [];
            for (var i = 0; i < list.length; i++) {
                if (list[i] && list[i].role === "assistant") { assistants.push(list[i]); }
            }
            var els = [];
            var kids = msgs.children;
            for (var k = 0; k < kids.length; k++) {
                if (kids[k].classList && kids[k].classList.contains("gb-msg-assistant")) { els.push(kids[k]); }
            }
            for (var j = 0; j < assistants.length && j < els.length; j++) {
                A.attachModelTag(els[j], assistants[j].model || A.answerModel(assistants[j].content));
            }
            return result;
        };
    }
})();
