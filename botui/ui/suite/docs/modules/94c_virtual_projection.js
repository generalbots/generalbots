"use strict";
/* #3709 — projections over the whole document model: copy payloads, statistics
 * and page segments. They never materialise the mounted DOM, so copy-all and
 * print keep working when most of the body is outside the virtual window. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  if (!M) return;

  function clamp(value, low, high) {
    return Math.max(low, Math.min(Number(value) || 0, high));
  }

  function escapeHtml(text) {
    return String(text == null ? "" : text)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  M.escapeHtml = escapeHtml;

  function fullText(model) {
    return (model.blocks || []).filter(function (block) {
      return block.text && block.text.length;
    }).map(function (block) { return block.text; }).join("\n");
  }
  M.fullText = fullText;

  function partialHtml(block, from, to) {
    var text = String(block.text || "").slice(from, to);
    var kind = block.kind;
    var tag = /^h[1-6]$/.test(kind) ? kind : (kind === "li" ? "li" : "p");
    return "<" + tag + ">" + escapeHtml(text) + "</" + tag + ">";
  }

  /* Copy payload for a global text range. A block fully covered by the range
   * keeps its original markup; a partial block is clipped to plain text in its
   * own tag. The whole-document range is byte-identical to save/export. */
  function copyRange(model, start, end) {
    var blocks = model.blocks || [];
    var length = model.textLength || 0;
    var from = clamp(start, 0, length);
    var to = clamp(end, 0, length);
    if (to < from) { var swap = from; from = to; to = swap; }
    if (from === 0 && to >= length) {
      return {
        text: fullText(model),
        html: M.serialize(model),
        blocks: blocks.length,
        start: 0,
        end: length,
        full: true
      };
    }
    var textParts = [];
    var htmlParts = [];
    var count = 0;
    blocks.forEach(function (block) {
      var bStart = block.textStart;
      var bEnd = bStart + block.text.length;
      if (bEnd < from || bStart > to) return;
      var localFrom = Math.max(0, from - bStart);
      var localTo = Math.min(block.text.length, to - bStart);
      var fullBlock = bStart >= from && bEnd <= to;
      if (block.text.length && localTo > localFrom) {
        textParts.push(block.text.slice(localFrom, localTo));
        count += 1;
      }
      if (fullBlock) htmlParts.push(block.html);
      else if (block.text.length && localTo > localFrom) {
        htmlParts.push(partialHtml(block, localFrom, localTo));
      }
    });
    return {
      text: textParts.join("\n"),
      html: htmlParts.join(""),
      blocks: count,
      start: from,
      end: to,
      full: false
    };
  }
  M.copyRange = copyRange;

  function collectStats(model) {
    var blocks = model.blocks || [];
    var textParts = [];
    var characters = 0;
    blocks.forEach(function (block) {
      if (!block.text) return;
      textParts.push(block.text);
      characters += block.text.length;
    });
    var joined = textParts.join(" ");
    var words = joined.trim() ? joined.trim().split(/\s+/).filter(Boolean).length : 0;
    return {
      words: words,
      characters: characters,
      charactersNoSpaces: joined.replace(/\s/g, "").length,
      blocks: blocks.length,
      pages: model.pageCount || 1
    };
  }

  /* Cached until the next reindex/commit so the stats panel can be refreshed on
   * every measurement tick without rescanning a 400-page model. */
  function stats(model) {
    if (!model.__stats) model.__stats = collectStats(model);
    return model.__stats;
  }
  M.stats = stats;

  /* Page segments in model order. Empty pages created by consecutive explicit
   * page breaks stay present so print pagination matches the page counter. */
  function pageSegments(model) {
    if (model.__pages) return model.__pages;
    var blocks = model.blocks || [];
    var pages = [];
    var current = null;
    blocks.forEach(function (block, index) {
      if (!current || current.page !== block.page) {
        while (pages.length < block.page) {
          pages.push({ page: pages.length, start: index, end: index,
            startY: 0, endY: 0, html: "" });
        }
        current = {
          page: block.page,
          start: index,
          end: index + 1,
          startY: block.startY,
          endY: block.endY,
          html: block.html
        };
        pages.push(current);
      } else {
        current.end = index + 1;
        current.endY = block.endY;
        current.html += block.html;
      }
    });
    while (pages.length < (model.pageCount || 1)) {
      pages.push({ page: pages.length, start: blocks.length, end: blocks.length,
        startY: 0, endY: 0, html: "" });
    }
    model.__pages = pages;
    return pages;
  }
  M.pageSegments = pageSegments;

  function printHtml(model) {
    var pages = pageSegments(model);
    return pages.map(function (page, index) {
      var last = index === pages.length - 1;
      var style = last ? "" : ' style="break-after:page;page-break-after:always;"';
      return '<div class="docs-print-page" data-print-page="' + (page.page + 1) +
        '"' + style + ">" + page.html + "</div>";
    }).join("");
  }
  M.printHtml = printHtml;
})(typeof window !== "undefined" ? window : globalThis);
