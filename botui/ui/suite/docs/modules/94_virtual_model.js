"use strict";
/* #3709 — model + index for the real Docs editor.
 * The fixture panel (84..91) stays a test aid. This module indexes the actual
 * document body by top-level block, estimates a height/offset index and keeps
 * all search/replace work in the model instead of the mounted DOM. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = (V.Model = V.Model || {});

  M.VERSION = 1;
  M.PAGE_H = 1123;
  M.LINE_H = 24;
  M.LINE_CHARS = 92;
  M.OVERSCAN_PAGES = 1;
  M.MAX_MOUNTED_BLOCKS = 80;
  M.MAX_MOUNTED_NODES = 220;
  M.VIRTUAL_MIN_PAGES = 40;
  M.VIRTUAL_MIN_BLOCKS = 1500;
  M.VIRTUAL_MIN_BYTES = 400000;

  var VOID = {
    area: 1, base: 1, br: 1, col: 1, embed: 1, hr: 1, img: 1, input: 1,
    link: 1, meta: 1, param: 1, source: 1, track: 1, wbr: 1
  };
  var RAW = { script: 1, style: 1, textarea: 1, title: 1 };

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

  function tagName(tag) {
    var match = /^<\/?\s*([a-zA-Z][\w:-]*)/.exec(tag);
    return match ? match[1].toLowerCase() : "";
  }

  /* Split the sanitized body into top-level blocks. This is deliberately a
   * string scanner: a 400-page body is parsed once and never materialised. */
  function splitTopLevel(html) {
    var text = String(html == null ? "" : html);
    var out = [];
    var depth = 0;
    var start = 0;
    var i = 0;
    while (i < text.length) {
      var lt = text.indexOf("<", i);
      if (lt < 0) break;
      if (depth === 0 && lt > start) {
        out.push(text.slice(start, lt));
        start = lt;
      }
      if (text.substr(lt, 4) === "<!--") {
        var commentEnd = text.indexOf("-->", lt + 4);
        i = commentEnd < 0 ? text.length : commentEnd + 3;
        if (depth === 0) { out.push(text.slice(start, i)); start = i; }
        continue;
      }
      var end = tagEnd(text, lt);
      var tag = text.slice(lt, end + 1);
      var name = tagName(tag);
      var closing = /^<\//.test(tag);
      var selfClose = /\/\s*>$/.test(tag);
      if (depth === 0) {
        if (closing) {
          out.push(tag);
          start = end + 1;
          i = end + 1;
        } else if (!name || VOID[name] || selfClose) {
          out.push(tag);
          start = end + 1;
          i = end + 1;
        } else {
          depth = 1;
          start = lt;
          i = end + 1;
          if (RAW[name]) {
            var close = text.toLowerCase().indexOf("</" + name, i);
            if (close >= 0) i = close;
          }
        }
      } else if (!closing && name && !VOID[name] && !selfClose) {
        depth += 1;
        i = end + 1;
        if (RAW[name]) {
          var rawClose = text.toLowerCase().indexOf("</" + name, i);
          if (rawClose >= 0) i = rawClose;
        }
      } else if (closing) {
        depth -= 1;
        i = end + 1;
        if (depth === 0) {
          out.push(text.slice(start, i));
          start = i;
        }
      } else {
        i = end + 1;
      }
    }
    if (depth === 0 && start < text.length) out.push(text.slice(start));
    else if (depth > 0) out.push(text.slice(start));
    return out;
  }
  M.splitTopLevel = splitTopLevel;

  function decode(text) {
    return String(text == null ? "" : text)
      .replace(/&nbsp;/gi, " ")
      .replace(/&lt;/gi, "<")
      .replace(/&gt;/gi, ">")
      .replace(/&quot;/gi, "\"")
      .replace(/&#39;|&apos;/gi, "'")
      .replace(/&#(\d+);/g, function (_, n) {
        var code = Number(n);
        return code > 0 && code < 1114112 ? String.fromCodePoint(code) : "";
      })
      .replace(/&amp;/gi, "&");
  }
  M.decode = decode;

  function textOf(html) {
    var text = String(html == null ? "" : html);
    if (text.indexOf("<") < 0) return decode(text).replace(/\s+/g, " ");
    var spaced = text
      .replace(/<br\s*\/?>/gi, "\n")
      .replace(/<\/(p|div|li|h[1-6]|tr|td|th|blockquote|pre|figcaption|section|article)>/gi, " ")
      .replace(/<[^>]*>/g, "");
    return decode(spaced).replace(/\s+/g, " ").replace(/^ | $/g, "");
  }
  M.textOf = textOf;

  /* The editable text coordinate space, identical to DOM textContent: only
   * text nodes, decoded, no whitespace normalisation. Search matches, caret
   * offsets and replace edits all share this space so they stay interchangeable. */
  function flatText(html) {
    var text = String(html == null ? "" : html);
    if (text.indexOf("<") < 0) return decode(text);
    var out = [];
    var i = 0;
    while (i < text.length) {
      var lt = text.indexOf("<", i);
      if (lt < 0) { out.push(decode(text.slice(i))); break; }
      if (lt > i) out.push(decode(text.slice(i, lt)));
      if (text.substr(lt, 4) === "<!--") {
        var commentEnd = text.indexOf("-->", lt + 4);
        i = commentEnd < 0 ? text.length : commentEnd + 3;
      } else {
        i = tagEnd(text, lt) + 1;
      }
    }
    return out.join("");
  }
  M.flatText = flatText;

  function kindOf(html) {
    var text = String(html == null ? "" : html).replace(/^\s+/, "");
    if (!text) return "empty";
    if (text.charAt(0) !== "<") return textOf(text) ? "text" : "empty";
    var name = tagName(text.slice(0, tagEnd(text, 0) + 1));
    if (name === "hr") return "page-break";
    return name || "text";
  }
  M.kindOf = kindOf;

  function isPageBreak(html) {
    return /docs-page-break|gb-doc-page-break|data-page-break\s*=\s*["']?true|data-gb-page-break/i
      .test(String(html || ""));
  }
  M.isPageBreak = isPageBreak;

  function count(text, pattern) {
    var match = String(text || "").match(pattern);
    return match ? match.length : 0;
  }

  function estimateHeight(html, kind) {
    var tag = kind || kindOf(html);
    if (tag === "empty") return 0;
    if (tag === "page-break") return 0;
    var text = textOf(html);
    if (tag === "table") return 16 + count(html, /<tr\b/gi) * 30;
    if (tag === "ul" || tag === "ol") return 12 + count(html, /<li\b/gi) * 26;
    if (tag === "img" || tag === "figure") return 190;
    if (/^h[1-6]$/.test(tag)) return 32 + Number(tag.charAt(1)) * -2;
    if (tag === "blockquote" || tag === "pre") {
      return Math.max(1, Math.ceil(text.length / M.LINE_CHARS)) * M.LINE_H + 18;
    }
    if (tag === "li") return Math.max(1, Math.ceil(text.length / (M.LINE_CHARS - 8))) * M.LINE_H + 8;
    return Math.max(1, Math.ceil(text.length / M.LINE_CHARS)) * M.LINE_H + 10;
  }
  M.estimateHeight = estimateHeight;

  function nodeCost(html) {
    var text = String(html || "");
    var tags = count(text, /<[a-zA-Z!/]/g);
    return tags + (textOf(text) ? 1 : 0);
  }
  M.nodeCost = nodeCost;

  function makeBlock(html, index) {
    var kind = kindOf(html);
    return {
      id: "vb-" + index,
      index: index,
      html: String(html == null ? "" : html),
      kind: kind,
      text: flatText(html),
      height: estimateHeight(html, kind),
      measuredHeight: 0,
      nodeCost: nodeCost(html),
      textStart: 0,
      startY: 0,
      endY: 0,
      page: 0
    };
  }

  function reindex(model) {
    var blocks = model.blocks || [];
    var pageH = Math.max(200, Number(model.pageH) || M.PAGE_H);
    var textStart = 0;
    var y = 0;
    var page = 0;
    var pageTop = 0;
    var maxPage = 0;
    blocks.forEach(function (block, index) {
      block.index = index;
      block.id = block.id || "vb-" + index;
      block.text = block.text == null ? flatText(block.html) : block.text;
      block.height = block.measuredHeight > 0
        ? block.measuredHeight : estimateHeight(block.html, block.kind);
      block.nodeCost = nodeCost(block.html);
      block.textStart = textStart;
      textStart += block.text.length;
      if (block.kind === "page-break" || isPageBreak(block.html)) {
        block.kind = "page-break";
        block.height = 0;
        block.page = page;
        block.startY = y;
        block.endY = y;
        page += 1;
        pageTop = page * pageH;
        y = Math.max(y, pageTop);
      } else {
        if (block.height > 0 && y > pageTop && y - pageTop + block.height > pageH) {
          page += 1;
          pageTop = page * pageH;
          y = Math.max(y, pageTop);
        }
        block.page = page;
        block.startY = y;
        y += block.height;
        block.endY = y;
      }
      if (block.page > maxPage) maxPage = block.page;
    });
    model.pageH = pageH;
    model.textLength = textStart;
    model.pageCount = Math.max(1, maxPage + 1);
    model.indexedHeight = y;
    model.totalHeight = Math.max(y, model.pageCount * pageH);
    model.__stats = null;
    model.__pages = null;
    return model;
  }
  M.reindex = reindex;

  function build(html, options) {
    var opts = options || {};
    var segments = splitTopLevel(html);
    var model = {
      version: M.VERSION,
      pageH: Math.max(200, Number(opts.pageH) || M.PAGE_H),
      blocks: [],
      sourceBytes: String(html == null ? "" : html).length,
      measured: false
    };
    segments.forEach(function (segment, index) {
      model.blocks.push(makeBlock(segment, index));
    });
    return reindex(model);
  }
  M.build = build;

  function serialize(model) {
    return (model.blocks || []).map(function (block) { return block.html; }).join("");
  }
  M.serialize = serialize;

  function blockAtY(model, y) {
    var blocks = model.blocks || [];
    if (!blocks.length) return 0;
    var target = Math.max(0, Number(y) || 0);
    var low = 0;
    var high = blocks.length - 1;
    while (low < high) {
      var mid = Math.floor((low + high + 1) / 2);
      if (blocks[mid].startY <= target) low = mid;
      else high = mid - 1;
    }
    return low;
  }
  M.blockAtY = blockAtY;

  function offsetToBlock(model, offset) {
    var blocks = model.blocks || [];
    if (!blocks.length) return { index: 0, offset: 0 };
    var target = Math.max(0, Math.min(Number(offset) || 0, model.textLength || 0));
    var low = 0;
    var high = blocks.length - 1;
    while (low < high) {
      var mid = Math.floor((low + high + 1) / 2);
      if (blocks[mid].textStart <= target) low = mid;
      else high = mid - 1;
    }
    return { index: low, offset: target - blocks[low].textStart };
  }
  M.offsetToBlock = offsetToBlock;

  function globalOffset(model, index, local) {
    var block = (model.blocks || [])[index];
    if (!block) return 0;
    return block.textStart + Math.max(0, Math.min(Number(local) || 0, block.text.length));
  }
  M.globalOffset = globalOffset;

  function blockAtTextOffset(model, offset) {
    var found = offsetToBlock(model, offset);
    return (model.blocks || [])[found.index] || null;
  }
  M.blockAtTextOffset = blockAtTextOffset;

  /* Bounded page + node window. Overscan is measured in pages, the hard cap in
   * top-level nodes (a giant table is still mounted as one block). */
  function windowFor(model, scrollTop, viewportHeight, options) {
    var opts = options || {};
    var pageH = Math.max(200, Number(model.pageH) || M.PAGE_H);
    var total = (model.blocks || []).length;
    var over = opts.overscan != null ? Math.max(0, Number(opts.overscan) || 0) : M.OVERSCAN_PAGES;
    var maxBlocks = Math.max(1, Number(opts.maxBlocks) || M.MAX_MOUNTED_BLOCKS);
    var maxNodes = Math.max(1, Number(opts.maxNodes) || M.MAX_MOUNTED_NODES);
    var top = Math.max(0, Number(scrollTop) || 0);
    var height = Math.max(120, Number(viewportHeight) || pageH);
    if (!total) {
      return { start: 0, end: 0, startY: 0, endY: 0, nodes: 0,
        pages: [0, 0], pageCount: model.pageCount || 1, empty: true };
    }
    var firstPage = Math.max(0, Math.floor(top / pageH) - over);
    var lastPage = Math.min((model.pageCount || 1) - 1,
      Math.floor((top + height) / pageH) + over);
    var start = 0;
    while (start < total - 1 && model.blocks[start].page < firstPage) start += 1;
    var end = total;
    while (end > start + 1 && model.blocks[end - 1].page > lastPage) end -= 1;
    while (end > start + 1 && end - start > maxBlocks) end -= 1;
    var nodes = 0;
    var i;
    for (i = start; i < end; i += 1) nodes += model.blocks[i].nodeCost;
    while (end > start + 1 && nodes > maxNodes) {
      end -= 1;
      nodes = 0;
      for (i = start; i < end; i += 1) nodes += model.blocks[i].nodeCost;
    }
    var startY = model.blocks[start].startY;
    var endY = model.blocks[end - 1].endY;
    return {
      start: start,
      end: end,
      startY: startY,
      endY: endY,
      nodes: nodes,
      pages: [model.blocks[start].page, model.blocks[end - 1].page],
      pageCount: model.pageCount || 1,
      empty: false
    };
  }
  M.windowFor = windowFor;

  function anchorFor(model, scrollTop) {
    var index = blockAtY(model, scrollTop);
    var block = (model.blocks || [])[index];
    if (!block) return { index: 0, delta: 0 };
    return { index: index, delta: Math.max(0, Number(scrollTop) || 0) - block.startY };
  }
  M.anchorFor = anchorFor;

  function scrollForAnchor(model, anchor) {
    var block = model.blocks && model.blocks[anchor && anchor.index];
    if (!block) return 0;
    return Math.max(0, block.startY + (Number(anchor.delta) || 0));
  }
  M.scrollForAnchor = scrollForAnchor;

})(typeof window !== "undefined" ? window : globalThis);
