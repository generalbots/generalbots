"use strict";
/* #3709 — DOM helpers shared by the virtual editor controller. They read the
 * real article without forcing the whole body into the DOM. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  if (!M) return;
  var C = (V.Editor = V.Editor || {});
  var D = (C.Dom = C.Dom || {});

  function innerDescriptor(node) {
    var proto = node && Object.getPrototypeOf(node);
    while (proto) {
      var desc = Object.getOwnPropertyDescriptor(proto, "innerHTML");
      if (desc) return desc;
      proto = Object.getPrototypeOf(proto);
    }
    return null;
  }
  D.innerDescriptor = innerDescriptor;

  function readHtml(article) {
    if (!article) return "";
    if (article.__docsVirtualCtrl) return article.__docsVirtualCtrl.serialize();
    var desc = innerDescriptor(article);
    if (desc && typeof desc.get === "function") {
      try { return desc.get.call(article); } catch (error) { /* fall through */ }
    }
    if (typeof article.innerHTML === "string") return article.innerHTML;
    return String(article.__docsVirtualSource || "");
  }
  D.readHtml = readHtml;

  function pageHeight(article) {
    var h = article && article.dataset ? parseInt(article.dataset.pageH, 10) : 0;
    return h >= 200 ? h : M.PAGE_H;
  }
  D.pageHeight = pageHeight;

  function shouldVirtualize(model) {
    return !!model && (
      model.pageCount >= M.VIRTUAL_MIN_PAGES ||
      model.blocks.length >= M.VIRTUAL_MIN_BLOCKS ||
      model.sourceBytes >= M.VIRTUAL_MIN_BYTES
    );
  }
  D.shouldVirtualize = shouldVirtualize;

  function getHost(article, opts) {
    if (opts && opts.host) return opts.host;
    if (typeof document !== "undefined" && document.getElementById) {
      var found = document.getElementById("docs-content");
      if (found) return found;
    }
    return article.parentElement || null;
  }
  D.getHost = getHost;

  function htmlForNode(node) {
    if (!node) return "";
    if (node.__virtualSource != null && !node.__virtualDirty) return String(node.__virtualSource);
    if (node.getAttribute && node.getAttribute("data-vwrap") === "1") return node.textContent || "";
    var html = node.outerHTML;
    if (typeof html !== "string") {
      var tag = node.tagName ? String(node.tagName).toLowerCase() : "";
      html = tag ? "<" + tag + ">" + (node.textContent || "") + "</" + tag + ">" : (node.textContent || "");
    }
    return html.replace(/\sdata-v(?:block|page|id|wrap)="[^"]*"/g, "");
  }
  D.htmlForNode = htmlForNode;

  function spacer(doc, height, where) {
    var node = doc.createElement("div");
    node.className = "docs-virtual-spacer";
    node.setAttribute("data-docs-virtual-spacer", where);
    node.setAttribute("contenteditable", "false");
    node.setAttribute("aria-hidden", "true");
    node.style.height = Math.max(0, Math.round(height)) + "px";
    return node;
  }
  D.spacer = spacer;

  function defaultNode(doc, html) {
    var holder = doc.createElement("template");
    if (holder.content != null) {
      holder.innerHTML = html;
      var first = holder.content.firstElementChild;
      if (first) return first;
      var textWrap = doc.createElement("span");
      textWrap.setAttribute("data-vwrap", "1");
      textWrap.textContent = M.textOf(html);
      return textWrap;
    }
    holder = doc.createElement("div");
    try { holder.innerHTML = html; } catch (error) { holder.textContent = M.textOf(html); }
    var candidate = holder.firstElementChild;
    if (candidate) return candidate;
    var wrap = doc.createElement("span");
    wrap.setAttribute("data-vwrap", "1");
    wrap.textContent = holder.textContent || M.textOf(html);
    return wrap;
  }
  D.defaultNode = defaultNode;

  function articleOffset(article, host) {
    if (!article || !host) return 0;
    if (article.getBoundingClientRect && host.getBoundingClientRect) {
      return article.getBoundingClientRect().top - host.getBoundingClientRect().top + (host.scrollTop || 0);
    }
    if (typeof article.offsetTop === "number") return article.offsetTop;
    return 0;
  }
  D.articleOffset = articleOffset;

  function pointFor(model, doc, article, node, offset) {
    var el = node && node.nodeType === 1
      ? node : (node && (node.parentElement || node.parentNode));
    var blockEl = el && el.closest ? el.closest("[data-vblock]") : null;
    if (!blockEl || (article.contains && !article.contains(blockEl))) return null;
    var index = Number(blockEl.getAttribute("data-vblock"));
    var pre = doc.createRange();
    pre.selectNodeContents(blockEl);
    try { pre.setEnd(node, offset); } catch (error) { return null; }
    var local = pre.toString().length;
    return { index: index, local: local, global: M.globalOffset(model, index, local) };
  }
  D.pointFor = pointFor;

  /* Read the mounted window back out of the article. Element children without
   * data-vblock are blocks the browser created (Enter/paste) after mounting;
   * they are kept so a split paragraph is never dropped on the next remount. */
  function readMounted(article, model) {
    var children = article.children || article.childNodes || [];
    var entries = [];
    var tagged = 0;
    var start = -1;
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (!child || !child.getAttribute) continue;
      if (child.getAttribute("data-docs-virtual-spacer") != null) continue;
      var attr = child.getAttribute("data-vblock");
      if (attr != null) {
        var index = Number(attr);
        if (!isFinite(index) || index < 0 || index >= model.blocks.length) {
          return { start: -1, tagged: 0, entries: [] };
        }
        if (start < 0) start = index;
        tagged += 1;
        entries.push({ node: child, html: htmlForNode(child) });
      } else if (child.tagName) {
        entries.push({ node: child, html: htmlForNode(child) });
      }
    }
    return { start: start, tagged: tagged, entries: entries };
  }
  D.readMounted = readMounted;

  function replaceMounted(model, start, tagged, entries, htmls) {
    var replacement = htmls.map(function (html, offset) {
      var block = M.build(html).blocks[0];
      block.id = "vb-" + (start + offset);
      return block;
    });
    model.blocks.splice.apply(model.blocks, [start, tagged].concat(replacement));
    M.reindex(model);
    var cursor = start;
    entries.forEach(function (entry) {
      var block = model.blocks[cursor];
      entry.node.setAttribute("data-vblock", String(cursor));
      if (block) {
        entry.node.setAttribute("data-vid", block.id);
        entry.node.setAttribute("data-vpage", String(block.page));
        entry.node.__virtualSource = block.html;
      }
      cursor += 1;
    });
    return cursor;
  }
  D.replaceMounted = replaceMounted;

  function localPoint(model, doc, blockEl, local) {
    var text = String(blockEl.textContent || "");
    var target = Math.max(0, Math.min(Number(local) || 0, text.length));
    var walker = doc.createTreeWalker ? doc.createTreeWalker(blockEl, 3, null) : null;
    var seen = 0;
    var node = null;
    if (walker) {
      while (walker.nextNode()) {
        var value = walker.currentNode.textContent || "";
        if (seen + value.length >= target) { node = walker.currentNode; break; }
        seen += value.length;
      }
    }
    if (!node) return { node: blockEl, offset: blockEl.childNodes ? blockEl.childNodes.length : 0 };
    return { node: node, offset: target - seen };
  }
  D.localPoint = localPoint;
})(typeof window !== "undefined" ? window : globalThis);
