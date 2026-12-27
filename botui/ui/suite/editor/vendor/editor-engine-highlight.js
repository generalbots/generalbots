"use strict";
/* General Bots local code highlighter (in-house, MIT). */
(function (window) {
    if (window.GBEditorHighlight) return;
    var WORD_START = /[A-Za-z_$]/;
    var WORD_CHAR = /[A-Za-z0-9_$]/;
    var KEYWORDS = (
        "as async await break case catch class const continue default delete do else enum export extends " +
        "false finally fn for from function if impl import in instanceof interface let loop match mod move mut " +
        "namespace new nil null of package private protected pub public return self Self static struct super " +
        "switch this throw trait true try type typeof undefined unsafe use var void where while with yield " +
        "and assert def del elif except global is lambda nonlocal not or pass raise then end select insert " +
        "update create table alter drop where join order group by limit bool int float string char double " +
        "boolean byte long short number object any never unknown"
    );
    var KEYWORD_SET = Object.create(null);
    KEYWORDS.split(/\s+/).forEach(function (word) { if (word) KEYWORD_SET[word] = true; });

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function span(cls, text) {
        return '<span class="gb-hl-' + cls + '">' + esc(text) + "</span>";
    }

    function highlight(text, language) {
        var source = String(text == null ? "" : text);
        var lang = String(language || "plaintext").toLowerCase();
        if (lang === "plaintext") return esc(source);
        var markup = /^(html|htm|xml|svg|vue)$/.test(lang);
        var css = /^(css|scss|less)$/.test(lang);
        var hashComment = /^(python|py|shell|bash|sh|yaml|yml|toml|ini|ruby|rb|perl|r|dockerfile)$/.test(lang);
        var dashComment = /^(sql|lua)$/.test(lang);
        var slashComment = !markup && !hashComment && !dashComment && !css;
        var out = "";
        var i = 0;
        var n = source.length;
        function atBoundary(index) {
            return index <= 0 || !WORD_CHAR.test(source.charAt(index - 1));
        }
        while (i < n) {
            var ch = source.charAt(i);
            if (markup && ch === "<") {
                var tagEnd = source.indexOf(">", i + 1);
                tagEnd = tagEnd === -1 ? n - 1 : tagEnd;
                out += span("tag", source.slice(i, tagEnd + 1));
                i = tagEnd + 1;
                continue;
            }
            if ((slashComment && ch === "/" && source.charAt(i + 1) === "/") ||
                (hashComment && ch === "#") ||
                (dashComment && ch === "-" && source.charAt(i + 1) === "-")) {
                var lineEnd = source.indexOf("\n", i);
                lineEnd = lineEnd === -1 ? n : lineEnd;
                out += span("comment", source.slice(i, lineEnd));
                i = lineEnd;
                continue;
            }
            if (slashComment && ch === "/" && source.charAt(i + 1) === "*") {
                var blockEnd = source.indexOf("*/", i + 2);
                blockEnd = blockEnd === -1 ? n : blockEnd + 2;
                out += span("comment", source.slice(i, blockEnd));
                i = blockEnd;
                continue;
            }
            if (markup && source.slice(i, i + 4) === "<!--") {
                var htmlEnd = source.indexOf("-->", i + 4);
                htmlEnd = htmlEnd === -1 ? n : htmlEnd + 3;
                out += span("comment", source.slice(i, htmlEnd));
                i = htmlEnd;
                continue;
            }
            if (ch === '"' || ch === "'" || ch === "`") {
                var quote = ch;
                var j = i + 1;
                while (j < n) {
                    var current = source.charAt(j);
                    if (current === "\\") { j += 2; continue; }
                    if (current === quote) { j += 1; break; }
                    if (current === "\n" && quote !== "`") break;
                    j += 1;
                }
                out += span("string", source.slice(i, Math.min(j, n)));
                i = Math.min(j, n);
                continue;
            }
            if (ch >= "0" && ch <= "9" && atBoundary(i)) {
                var k = i + 1;
                if (ch === "0" && /[xX]/.test(source.charAt(i + 1))) {
                    k = i + 2;
                    while (k < n && /[0-9a-fA-F_]/.test(source.charAt(k))) k += 1;
                } else {
                    while (k < n && /[0-9._]/.test(source.charAt(k))) k += 1;
                }
                out += span("number", source.slice(i, k));
                i = k;
                continue;
            }
            if (WORD_START.test(ch)) {
                var end = i + 1;
                while (end < n && WORD_CHAR.test(source.charAt(end))) end += 1;
                var word = source.slice(i, end);
                var lower = word.toLowerCase();
                if (KEYWORD_SET[lower]) {
                    out += span("keyword", word);
                } else {
                    var look = end;
                    while (look < n && /[ \t]/.test(source.charAt(look))) look += 1;
                    if (source.charAt(look) === "(" || (css && source.charAt(look) === ":")) {
                        out += span(css ? "attr" : "function", word);
                    } else {
                        out += esc(word);
                    }
                }
                i = end;
                continue;
            }
            out += esc(ch);
            i += 1;
        }
        return out;
    }

    function languageForPath(path) {
        var lower = String(path || "").toLowerCase().split(".").pop();
        var map = {
            js: "javascript", mjs: "javascript", cjs: "javascript", jsx: "javascript",
            ts: "typescript", tsx: "typescript", html: "html", htm: "html",
            css: "css", scss: "scss", less: "less", rs: "rust", json: "json",
            md: "markdown", py: "python", yml: "yaml", yaml: "yaml", xml: "xml",
            svg: "xml", sh: "shell", bash: "shell", sql: "sql", java: "java",
            c: "c", h: "c", cpp: "cpp", hpp: "cpp", cs: "csharp", go: "go",
            rb: "ruby", php: "php", kt: "kotlin", toml: "ini", ini: "ini",
            bas: "basic", txt: "plaintext", csv: "plaintext"
        };
        return map[lower] || "plaintext";
    }

    window.GBEditorHighlight = {
        highlight: highlight,
        languageForPath: languageForPath,
        escapeHtml: esc
    };
})(window);
