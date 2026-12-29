"use strict";
/* #3709 — full-model search and replace for the virtualized Docs editor.
 * Matches are addressed by block index + text offset, so unmounted pages are
 * searchable and replaceable without materialising their DOM. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  if (!M) return;

  function styleAllows(block, style) {
    if (!style || style === "any") return true;
    var html = block.html || "";
    if (style === "bold") return /<(b|strong)\b/i.test(html);
    if (style === "italic") return /<(i|em)\b/i.test(html);
    if (style === "heading") return /^h[1-6]$/.test(block.kind);
    return true;
  }
  M.styleAllows = styleAllows;

  function patternFor(query, options) {
    var opts = options || {};
    try {
      if (opts.regex) return new RegExp(query, opts.matchCase ? "g" : "gi");
      var escaped = String(query).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      if (opts.wholeWord) escaped = "\\b" + escaped + "\\b";
      return new RegExp(escaped, opts.matchCase ? "g" : "gi");
    } catch (error) {
      return null;
    }
  }
  M.patternFor = patternFor;

  function search(model, query, options) {
    var opts = options || {};
    var pattern = patternFor(query, opts);
    var out = [];
    if (!query || !pattern) return out;
    (model.blocks || []).forEach(function (block, index) {
      if (opts.scope && opts.scope !== "all" && opts.scope !== "body") return;
      if (!styleAllows(block, opts.style)) return;
      var text = block.text || "";
      pattern.lastIndex = 0;
      var match;
      while ((match = pattern.exec(text)) !== null) {
        out.push({
          virtual: true,
          blockIndex: index,
          start: match.index,
          end: match.index + match[0].length,
          text: match[0],
          blockText: text,
          page: block.page,
          scope: "body",
          block: { textContent: text }
        });
        if (match[0].length === 0) pattern.lastIndex += 1;
      }
    });
    return out;
  }
  M.search = search;

  function replacementText(pattern, match, replacement) {
    if (typeof replacement === "function") return String(replacement(match.text));
    var flags = pattern.flags.replace(/g/g, "");
    try {
      return match.text.replace(new RegExp(pattern.source, flags), replacement);
    } catch (error) {
      return String(replacement);
    }
  }

  function escapeHtml(text) {
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function tokenize(html) {
    var text = String(html || "");
    var tokens = [];
    var i = 0;
    var plainStart = 0;
    while (i < text.length) {
      var lt = text.indexOf("<", i);
      if (lt < 0) break;
      if (lt > i) {
        var before = M.decode(text.slice(i, lt));
        tokens.push({ type: "text", raw: text.slice(i, lt), start: plainStart, end: plainStart + before.length });
        plainStart += before.length;
      }
      var end;
      if (text.substr(lt, 4) === "<!--") {
        end = text.indexOf("-->", lt + 4);
        end = end < 0 ? text.length - 1 : end + 2;
      } else {
        end = tagEnd(text, lt);
      }
      tokens.push({ type: "tag", raw: text.slice(lt, end + 1) });
      i = end + 1;
    }
    if (i < text.length) {
      var tail = M.decode(text.slice(i));
      tokens.push({ type: "text", raw: text.slice(i), start: plainStart, end: plainStart + tail.length });
    }
    return tokens;
  }

  function tagEnd(text, at) {
    var quote = "";
    for (var i = at + 1; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (quote) {
        if (ch === quote) quote = "";
      } else if (ch === "'" || ch === "\"") {
        quote = ch;
      } else if (ch === ">") {
        return i;
      }
    }
    return text.length - 1;
  }

  function applyMatches(html, matches) {
    var tokens = tokenize(html);
    var textTokens = tokens.filter(function (token) { return token.type === "text"; });
    var ordered = matches.slice().sort(function (a, b) { return a.start - b.start; });
    ordered.forEach(function (match) {
      /* The match may span several text nodes (an inline run boundary). The
       * replacement lands in the first touched node; the rest is removed. */
      textTokens.forEach(function (token) {
        var from = Math.max(match.start, token.start);
        var to = Math.min(match.end, token.end);
        if (from >= to) return;
        if (!token.edits) token.edits = [];
        token.edits.push({
          start: from - token.start,
          end: to - token.start,
          text: from === match.start ? String(match.replacement) : ""
        });
      });
    });
    return tokens.map(function (token) {
      if (token.type !== "text") return token.raw;
      var plain = M.decode(token.raw);
      (token.edits || []).sort(function (a, b) { return b.start - a.start; }).forEach(function (edit) {
        plain = plain.slice(0, edit.start) + edit.text + plain.slice(edit.end);
      });
      /* Re-escape: original entities were decoded for matching and the
       * replacement is plain user text, so both must go back as text. */
      return escapeHtml(plain);
    }).join("");
  }
  M.applyMatches = applyMatches;

  function replace(model, query, options, replacement, mode, target) {
    var opts = options || {};
    var pattern = patternFor(query, opts);
    if (!pattern) return { count: 0, changed: [] };
    var matches = search(model, query, opts);
    if (mode === "one" && target) {
      matches = matches.filter(function (candidate) {
        return candidate.blockIndex === target.blockIndex &&
          candidate.start === target.start && candidate.end === target.end;
      }).slice(0, 1);
    }
    var byBlock = {};
    matches.forEach(function (match) {
      if (!byBlock[match.blockIndex]) byBlock[match.blockIndex] = [];
      match.replacement = replacementText(pattern, match, replacement);
      byBlock[match.blockIndex].push(match);
    });
    var changed = [];
    Object.keys(byBlock).forEach(function (key) {
      var index = Number(key);
      var block = model.blocks[index];
      if (!block) return;
      var next = applyMatches(block.html, byBlock[key]);
      if (next === block.html) return;
      block.html = next;
      block.text = M.flatText(next);
      block.kind = M.kindOf(next);
      block.measuredHeight = 0;
      changed.push(index);
    });
    if (changed.length) {
      M.reindex(model);
      // #4833 — a replace edit is a model revision too; without this the first
      // patch after a find/replace still carried revision 1.
      if (typeof M.bump === "function") M.bump(model, "replace");
    }
    return { count: matches.length, changed: changed, first: matches[0] || null };
  }
  M.replace = replace;
})(typeof window !== "undefined" ? window : globalThis);
