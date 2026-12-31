"use strict";
/*
 * #3710 — block merge engine for the Docs conflict guard.
 *
 * Top-level blocks are the durable unit: a paragraph, a table, a comment node.
 * The engine diffs each side against the last agreed body, combines independent
 * changes and keeps both revisions when the same block moved on. It is pure so
 * the five-editor harness can exercise it without a browser or a server.
 */
(function (window) {
  var NS = (window.DocsConflictMerge = window.DocsConflictMerge || {});
  NS.VERSION = 1;

  function tagTokens(html) {
    return String(html == null ? "" : html).match(/<!--[\s\S]*?-->|<\/?[a-zA-Z][^>]*>|[^<]+/g) || [];
  }

  var VOID = { br: 1, hr: 1, img: 1, input: 1, meta: 1, link: 1, source: 1, wbr: 1 };
  var PAGE_SETUP_ALL = /<div\b[^>]*\bclass\s*=\s*["'][^"']*\bdocs-page-setup\b[^"']*["'][^>]*>\s*<\/div>/gi;
  var PAGE_SETUP_ONE = /<div\b[^>]*\bclass\s*=\s*["'][^"']*\bdocs-page-setup\b[^"']*["'][^>]*>\s*<\/div>/i;

  function setupAttr(markup, name) {
    var match = new RegExp("\\b" + name + "\\s*=\\s*[\"']([^\"']*)[\"']", "i").exec(markup);
    return match ? match[1].trim() : "";
  }

  /* The page setup marker is hidden document metadata, not a paragraph. The
     saved body adds it on every save even when the loaded fixture/import had
     none, and DOM serialization differs from the save markup (`display: none;`
     vs `display:none`). Treat all markers as one canonical prefix so the body
     blocks align for three-way merge. */
  function canonicalPageSetup(markup) {
    if (!markup) return "";
    var size = setupAttr(markup, "data-page-size").toLowerCase();
    var orient = setupAttr(markup, "data-page-orient").toLowerCase();
    var margin = setupAttr(markup, "data-page-margin");
    if ((size === "a4" || size === "letter") &&
        (orient === "portrait" || orient === "landscape") &&
        /^\d{1,3}$/.test(margin)) {
      return '<div class="docs-page-setup" contenteditable="false" aria-hidden="true"' +
        ' data-page-size="' + size + '" data-page-orient="' + orient +
        '" data-page-margin="' + margin + '" style="display:none"></div>';
    }
    return markup.replace(/\s+/g, " ").replace(/>\s+</g, "><").trim();
  }

  function takePageSetup(html) {
    var text = String(html == null ? "" : html);
    var match = PAGE_SETUP_ONE.exec(text);
    var setup = match ? canonicalPageSetup(match[0]) : "";
    return { body: text.replace(PAGE_SETUP_ALL, ""), setup: setup };
  }
  NS.takePageSetup = takePageSetup;

  /* Top-level blocks, in document order. Nested markup stays inside its block;
     a table, a paragraph and a comment are each one durable unit. */
  function splitHtml(html) {
    var text = String(html == null ? "" : html);
    if (!text) return [];
    var tokens = tagTokens(text);
    var blocks = [];
    var depth = 0;
    var start = 0;
    for (var i = 0; i < tokens.length; i += 1) {
      var token = tokens[i];
      var isTag = token.charAt(0) === "<";
      if (!isTag) {
        if (depth === 0 && token.trim()) blocks.push(token);
        continue;
      }
      if (token.indexOf("<!--") === 0) {
        if (depth === 0) blocks.push(token);
        continue;
      }
      var closing = token.charAt(1) === "/";
      var nameMatch = /^<\/?([a-zA-Z][a-zA-Z0-9-]*)/.exec(token);
      var name = nameMatch ? nameMatch[1].toLowerCase() : "";
      var selfClosing = /\/>$/.test(token) || VOID[name] === 1;
      if (closing) {
        if (depth === 0) continue;
        depth -= 1;
        if (depth === 0) {
          blocks.push(text.slice(start, tokenLength(tokens, i)));
        }
        continue;
      }
      if (selfClosing) {
        if (depth === 0) blocks.push(token);
        continue;
      }
      if (depth === 0) start = tokenStart(tokens, i);
      depth += 1;
    }
    if (!blocks.length) return text.trim() ? [text] : [];
    return blocks;
  }
  NS.splitHtml = splitHtml;

  function tokenLength(tokens, index) {
    var total = 0;
    for (var i = 0; i <= index; i += 1) total += tokens[i].length;
    return total;
  }
  function tokenStart(tokens, index) {
    return tokenLength(tokens, index) - tokens[index].length;
  }

  function diff(base, changed) {
    var n = base.length;
    var m = changed.length;
    var byBase = new Array(n);
    var gaps = new Array(n + 1);
    var i;
    for (i = 0; i <= n; i += 1) gaps[i] = [];
    for (i = 0; i < n; i += 1) byBase[i] = { kind: "unchanged", html: base[i] };

    var pairs = [];
    if (n * m <= 2000000) {
      var dp = [];
      for (i = 0; i <= n; i += 1) dp.push(new Int32Array(m + 1));
      for (i = n - 1; i >= 0; i -= 1) {
        for (var j = m - 1; j >= 0; j -= 1) {
          dp[i][j] = base[i] === changed[j]
            ? dp[i + 1][j + 1] + 1
            : Math.max(dp[i + 1][j], dp[i][j + 1]);
        }
      }
      var a = 0;
      var b = 0;
      while (a < n && b < m) {
        if (base[a] === changed[b]) { pairs.push({ base: a, changed: b }); a += 1; b += 1; }
        else if (dp[a + 1][b] >= dp[a][b + 1]) a += 1;
        else b += 1;
      }
    } else {
      var limit = Math.min(n, m);
      for (i = 0; i < limit; i += 1) {
        if (base[i] === changed[i]) pairs.push({ base: i, changed: i });
      }
    }

    var basePrev = -1;
    var changedPrev = -1;
    pairs.push({ base: n, changed: m });
    pairs.forEach(function (pair) {
      var baseRun = base.slice(basePrev + 1, pair.base);
      var changedRun = changed.slice(changedPrev + 1, pair.changed);
      var length = Math.max(baseRun.length, changedRun.length);
      for (var k = 0; k < length; k += 1) {
        if (k < baseRun.length && k < changedRun.length) {
          byBase[basePrev + 1 + k] = {
            kind: baseRun[k] === changedRun[k] ? "unchanged" : "modified",
            html: changedRun[k]
          };
        } else if (k < changedRun.length) {
          gaps[basePrev + 1].push({ kind: "insert", html: changedRun[k] });
        } else {
          byBase[basePrev + 1 + k] = { kind: "deleted", html: baseRun[k] };
        }
      }
      basePrev = pair.base;
      changedPrev = pair.changed;
      if (pair.base < n) byBase[pair.base] = { kind: "unchanged", html: base[pair.base] };
    });
    return { byBase: byBase, gaps: gaps };
  }
  NS.diff = diff;

  function conflictBlock(local, remote, conflict) {
    return '<div data-gb-conflict="both" data-gb-conflict-id="' + conflict.id + '">' +
      '<div data-gb-conflict-side="local">' + local + "</div>" +
      '<div data-gb-conflict-side="remote">' + remote + "</div></div>";
  }

  function tableCells(html) {
    var cells = [];
    var pattern = /<t[dh]\b[^>]*>[\s\S]*?<\/t[dh]>/gi;
    var match;
    while ((match = pattern.exec(html)) !== null) {
      var full = match[0];
      var openEnd = full.indexOf(">") + 1;
      var closeAt = full.lastIndexOf("</");
      cells.push({
        full: full,
        open: full.slice(0, openEnd),
        close: full.slice(closeAt),
        inner: full.slice(openEnd, closeAt)
      });
    }
    return cells;
  }

  /* Two editors touching different cells of the same table should not clone
     the whole table. Merge cell-by-cell when all three sides share the same
     row/column shape; a cell both sides changed keeps both revisions. */
  function mergeTable(baseHtml, localHtml, remoteHtml, record) {
    if (baseHtml.indexOf("<table") !== 0 || localHtml.indexOf("<table") !== 0 ||
        remoteHtml.indexOf("<table") !== 0) return null;
    var base = tableCells(baseHtml);
    var local = tableCells(localHtml);
    var remote = tableCells(remoteHtml);
    if (!base.length || base.length !== local.length || base.length !== remote.length) return null;
    var conflicts = [];
    var merged = [];
    for (var i = 0; i < base.length; i += 1) {
      var baseInner = base[i].inner;
      var localInner = local[i].inner;
      var remoteInner = remote[i].inner;
      if (localInner === remoteInner) merged.push(localInner);
      else if (localInner === baseInner) merged.push(remoteInner);
      else if (remoteInner === baseInner) merged.push(localInner);
      else {
        var cellConflict = record("table-cell", baseInner, localInner, remoteInner);
        conflicts.push(cellConflict);
        merged.push('<span data-gb-conflict="both" data-gb-conflict-id="' +
          cellConflict.id + '"><span data-gb-conflict-side="local">' +
          localInner + '</span><span data-gb-conflict-side="remote">' +
          remoteInner + "</span></span>");
      }
    }
    var out = "";
    var last = 0;
    var index = 0;
    var pattern = /<t[dh]\b[^>]*>[\s\S]*?<\/t[dh]>/gi;
    var match;
    while ((match = pattern.exec(localHtml)) !== null) {
      out += localHtml.slice(last, match.index) + local[index].open + merged[index] + local[index].close;
      last = match.index + match[0].length;
      index += 1;
    }
    out += localHtml.slice(last);
    return { html: out, conflicts: conflicts };
  }

  function merge(baseHtml, localHtml, remoteHtml, record) {
    var baseParts = takePageSetup(baseHtml);
    var localParts = takePageSetup(localHtml);
    var remoteParts = takePageSetup(remoteHtml);
    var conflicts = [];

    function addConflict(kind, baseBlock, localBlock, remoteBlock) {
      var conflict = record(kind, baseBlock || "", localBlock || "", remoteBlock || "");
      conflicts.push(conflict);
      return conflict;
    }

    var setup = baseParts.setup;
    if (localParts.setup === remoteParts.setup) setup = localParts.setup;
    else if (localParts.setup === baseParts.setup) setup = remoteParts.setup;
    else if (remoteParts.setup === baseParts.setup) setup = localParts.setup;
    else if (!baseParts.setup) setup = localParts.setup || remoteParts.setup;
    else {
      addConflict("page-setup", baseParts.setup, localParts.setup, remoteParts.setup);
      setup = localParts.setup || remoteParts.setup || baseParts.setup;
    }
    function finish(html, merged) {
      return {
        ok: true,
        html: setup ? setup + html : html,
        conflicts: conflicts,
        merged: merged
      };
    }

    if (localParts.body === remoteParts.body) return finish(localParts.body, false);
    if (baseParts.body === localParts.body) return finish(remoteParts.body, true);
    if (baseParts.body === remoteParts.body) return finish(localParts.body, false);

    var base = splitHtml(baseParts.body);
    var local = splitHtml(localParts.body);
    var remote = splitHtml(remoteParts.body);
    var L = diff(base, local);
    var R = diff(base, remote);
    var out = [];

    function push(html) {
      if (html !== "" && html != null) out.push(html);
    }
    function pushGap(localGap, remoteGap) {
      var seen = Object.create(null);
      localGap.concat(remoteGap).forEach(function (item) {
        var key = String(item.html);
        if (seen[key]) return;
        seen[key] = true;
        push(item.html);
      });
    }

    for (var i = 0; i < base.length; i += 1) {
      pushGap(L.gaps[i], R.gaps[i]);
      var left = L.byBase[i];
      var right = R.byBase[i];
      if (left.kind === "deleted" && right.kind === "deleted") continue;
      if (left.kind === "deleted") {
        if (right.kind === "unchanged") continue;
        push(right.html);
        addConflict("delete-local", base[i], "", right.html);
        continue;
      }
      if (right.kind === "deleted") {
        if (left.kind === "unchanged") continue;
        push(left.html);
        addConflict("delete-remote", base[i], left.html, "");
        continue;
      }
      if (left.kind === "unchanged" && right.kind === "unchanged") { push(base[i]); continue; }
      if (left.kind === "unchanged") { push(right.html); continue; }
      if (right.kind === "unchanged") { push(left.html); continue; }
      if (left.html === right.html) { push(left.html); continue; }
      var table = mergeTable(base[i], left.html, right.html, record);
      if (table) {
        table.conflicts.forEach(function (item) { conflicts.push(item); });
        push(table.html);
        continue;
      }
      var overlap = addConflict("overlap", base[i], left.html, right.html);
      push(conflictBlock(left.html, right.html, overlap));
    }
    pushGap(L.gaps[base.length], R.gaps[base.length]);
    return finish(out.join(""), true);
  }
  NS.merge = merge;
})(typeof window !== "undefined" ? window : globalThis);
