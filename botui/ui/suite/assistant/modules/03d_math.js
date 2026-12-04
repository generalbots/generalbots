"use strict";

(function () {
    var A = window.GBAssistant;

    if (typeof katex === "undefined") {
        A.renderMath = function () {};
        return;
    }


    var mathSlots = [];
    var slotPrefix = "GBMATH";

    function slotTag(id) {
        return slotPrefix + id + "END";
    }

    function extractMath(text) {
        if (!text) { return text; }
        mathSlots = [];
        var id = 0;

        var parts = text.split(/(```[\s\S]*?```)/);
        for (var p = 0; p < parts.length; p++) {
            if (p % 2 === 1) { continue; }
            var seg = parts[p];

            seg = seg.replace(
                /\$\$([\s\S]+?)\$\$/g,
                function (match, tex) {
                    var tag = slotTag(id);
                    mathSlots.push({ id: id, tex: tex, display: true });
                    id++;
                    return tag;
                }
            );

            seg = seg.replace(
                /\\\[([\s\S]+?)\\\]/g,
                function (match, tex) {
                    var tag = slotTag(id);
                    mathSlots.push({ id: id, tex: tex, display: true });
                    id++;
                    return tag;
                }
            );

            seg = seg.replace(
                /\\\(([\s\S]+?)\\\)/g,
                function (match, tex) {
                    var tag = slotTag(id);
                    mathSlots.push({ id: id, tex: tex, display: false });
                    id++;
                    return tag;
                }
            );

            seg = seg.replace(
                /(^|[^a-zA-Z0-9$])\$(?!\d)([^$\n]+?)\$(?=[^a-zA-Z0-9$]|$)/gm,
                function (match, before, tex) {
                    if (!tex || !tex.trim()) { return match; }
                    var tag = slotTag(id);
                    mathSlots.push({ id: id, tex: tex, display: false });
                    id++;
                    return before + tag;
                }
            );

            parts[p] = seg;
        }
        return parts.join("");
    }

    function renderOne(tex, displayMode) {
        try {
            return katex.renderToString(tex.trim(), {
                displayMode: displayMode,
                throwOnError: false,
                strict: false,
                trust: false,
                output: "htmlAndMathml"
            });
        } catch (e) {
            var esc = A.escapeHtml ? A.escapeHtml(tex) : tex;
            return '<span class="gb-math-error" title="LaTeX error">' +
                esc + '</span>';
        }
    }


    var origMdToHtml = A.mdToHtml;
    A.mdToHtml = function (text) {
        if (!text) { return origMdToHtml(text); }

        if (text.indexOf("$") === -1 &&
            text.indexOf("\\(") === -1 &&
            text.indexOf("\\[") === -1) {
            return origMdToHtml(text);
        }

        var protected_ = extractMath(text);
        var html = origMdToHtml(protected_);

        for (var i = 0; i < mathSlots.length; i++) {
            var slot = mathSlots[i];
            var tag = slotTag(slot.id);
            var cls = slot.display
                ? "gb-math-display" : "gb-math-inline";
            var rendered = '<span class="' + cls + '">' +
                renderOne(slot.tex, slot.display) + '</span>';
            html = html.replace(tag, rendered);
        }
        mathSlots = [];
        return html;
    };

    A.renderMath = function (container) {
    };
})();
