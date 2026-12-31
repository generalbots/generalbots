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

  function isTextNode(node) {
    return !!node && (node.nodeType === 3 || node.tagName === "#TEXT");
  }
  D.isTextNode = isTextNode;

  function isSpacerNode(node) {
    return !!node && !!node.getAttribute && node.getAttribute("data-docs-virtual-spacer") != null;
  }
  D.isSpacerNode = isSpacerNode;

  function isMountedBlock(node) {
    return !!node && !!node.getAttribute && node.getAttribute("data-vblock") != null;
  }
  D.isMountedBlock = isMountedBlock;

  function childNodes(article) {
    return (article && (article.childNodes || article.children)) || [];
  }
  D.childNodes = childNodes;

  function blockElement(article, index) {
    if (!article || !article.querySelector) return null;
    return article.querySelector('[data-vblock="' + index + '"]');
  }
  D.blockElement = blockElement;

  function htmlForNode(node, force) {
    if (!node) return "";
    /* A browser-created text node (typing at a window/document edge) is always
     * re-read: it has no stable source and is never tagged in the DOM. */
    if (isTextNode(node)) return node.textContent || "";
    if (!force && node.__virtualSource != null && !node.__virtualDirty) return String(node.__virtualSource);
    if (node.getAttribute && node.getAttribute("data-vwrap") === "1") return node.textContent || "";
    var html = node.outerHTML;
    if (typeof html !== "string") {
      var tag = node.tagName ? String(node.tagName).toLowerCase() : "";
      html = tag ? "<" + tag + ">" + (node.textContent || "") + "</" + tag + ">" : (node.textContent || "");
    }
    // #4828 — strip virtual bookkeeping plus transient review/TOC attributes:
    // review anchors are painted onto mounted nodes and TOC anchors are derived
    // navigation state; neither belongs in a saved block diff.
    return html.replace(
      /\sdata-(?:v(?:block|page|id|wrap)|review-anchor|gb-toc-anchor)="[^"]*"/g,
      ""
    );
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

  function pointAt(model, index, local) {
    var blocks = model.blocks || [];
    var i = Math.max(0, Math.min(Number(index) || 0, blocks.length - 1));
    var block = blocks[i];
    var value = block ? Math.max(0, Math.min(Number(local) || 0, block.text.length)) : 0;
    return { index: i, local: value, global: M.globalOffset(model, i, value) };
  }
  D.pointAt = pointAt;

  /* Model index of a direct child of the article. Tagged blocks carry their
   * index; browser-created text/elements (typing at the edge) sit after the
   * preceding block, exactly where readMounted splices them. */
  function childIndex(model, article, child) {
    var children = childNodes(article);
    var cursor = -1;
    for (var i = 0; i < children.length; i += 1) {
      var node = children[i];
      if (!node || isSpacerNode(node)) continue;
      if (isMountedBlock(node)) cursor = Number(node.getAttribute("data-vblock"));
      else if (isTextNode(node) ? String(node.textContent || "") !== "" : !!node.tagName) {
        cursor = cursor < 0 ? 0 : cursor + 1;
      }
      if (node === child) return cursor;
    }
    return -1;
  }

  /* A caret can live on the editing host itself (clicking the blank area at the
   * end of a page/window) or in a text node the browser created there. Map it to
   * the nearest model block instead of returning null and losing the selection. */
  function articlePoint(model, article, node, offset) {
    var children = childNodes(article);
    var at = -1;
    if (node === article) {
      at = Math.max(0, Math.min(Number(offset) || 0, children.length));
    } else {
      for (var i = 0; i < children.length; i += 1) {
        if (children[i] === node) { at = i; break; }
      }
    }
    if (at < 0) return null;
    var back = node === article ? at - 1 : at;
    for (; back >= 0; back -= 1) {
      var child = children[back];
      if (!child || isSpacerNode(child)) continue;
      var index = childIndex(model, article, child);
      if (index < 0) continue;
      var block = model.blocks[index];
      if (!block) return null;
      if (child === node && isTextNode(child)) return pointAt(model, index, Number(offset) || 0);
      return pointAt(model, index, block.text.length);
    }
    for (var forward = node === article ? at : at + 1; forward < children.length; forward += 1) {
      var next = children[forward];
      if (!next || isSpacerNode(next)) continue;
      var found = childIndex(model, article, next);
      if (found >= 0) return pointAt(model, found, 0);
    }
    return pointAt(model, 0, 0);
  }
  D.articlePoint = articlePoint;

  function pointFor(model, doc, article, node, offset) {
    var el = node && node.nodeType === 1
      ? node : (node && (node.parentElement || node.parentNode));
    var blockEl = el && el.closest ? el.closest("[data-vblock]") : null;
    if (blockEl && (!article.contains || article.contains(blockEl))) {
      var pre = doc.createRange();
      pre.selectNodeContents(blockEl);
      try { pre.setEnd(node, offset); } catch (error) {
        return articlePoint(model, article, node, offset);
      }
      return pointAt(model, Number(blockEl.getAttribute("data-vblock")), pre.toString().length);
    }
    return articlePoint(model, article, node, offset);
  }
  D.pointFor = pointFor;

  /* Read the mounted window back out of the article. Element children without
   * data-vblock and text nodes are blocks the browser created (Enter/paste/
   * typing at the edge); they are kept so the content is never dropped on the
   * next remount. */
  function readMounted(article, model) {
    var children = childNodes(article);
    var entries = [];
    var tagged = 0;
    var start = -1;
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (!child || isSpacerNode(child)) continue;
      var attr = child.getAttribute && isMountedBlock(child)
        ? child.getAttribute("data-vblock") : null;
      if (attr != null) {
        var index = Number(attr);
        if (!isFinite(index) || index < 0 || index >= model.blocks.length) {
          return { start: -1, tagged: 0, entries: [] };
        }
        if (start < 0) start = index;
        tagged += 1;
        entries.push({ node: child, html: htmlForNode(child) });
      } else if (isTextNode(child)) {
        if (child.textContent) entries.push({ node: child, html: String(child.textContent) });
      } else if (child.tagName) {
        entries.push({ node: child, html: htmlForNode(child, true) });
      }
    }
    return { start: start, tagged: tagged, entries: entries };
  }
  D.readMounted = readMounted;

  function replaceMounted(model, start, removeCount, entries, htmls) {
    var count = Math.max(0, Number(removeCount) || 0);
    var oldBlocks = (model.blocks || []).slice(start, start + count);
    var oldBySave = Object.create(null);
    var oldByAnchor = Object.create(null);
    oldBlocks.forEach(function (block) {
      if (!block) return;
      if (block.saveId) oldBySave[block.saveId] = block;
      if (block.anchorId) oldByAnchor[block.anchorId] = block;
    });
    // #4828 — a mounted-window sync must keep stable block identity. The old
    // rebuild created fresh blocks without saveId/anchorId, so one paragraph
    // edit made the whole ~65-block window look dirty and emitted a
    // delete-window prefix patch.
    var previousForOffset = new Array(htmls.length);
    var claimed = typeof Set === "function" ? new Set() : null;
    function claim(offset, previous) {
      if (!previous) return;
      if (claimed) {
        if (claimed.has(previous)) return;
        claimed.add(previous);
      }
      previousForOffset[offset] = previous;
    }
    htmls.forEach(function (_, offset) {
      var entry = entries && entries[offset];
      var node = entry && entry.node;
      if (node && node.__virtualSaveId && oldBySave[node.__virtualSaveId]) {
        claim(offset, oldBySave[node.__virtualSaveId]);
      } else if (node && node.__virtualAnchorId && oldByAnchor[node.__virtualAnchorId]) {
        claim(offset, oldByAnchor[node.__virtualAnchorId]);
      }
    });
    htmls.forEach(function (_, offset) {
      if (previousForOffset[offset]) return;
      claim(offset, oldBlocks[offset]);
    });
    var replacement = htmls.map(function (html, offset) {
      var block = M.build(html).blocks[0];
      block.id = "vb-" + (start + offset);
      var previous = previousForOffset[offset];
      if (previous) {
        if (previous.saveId) block.saveId = previous.saveId;
        if (previous.anchorId) block.anchorId = previous.anchorId;
        if (previous.measuredHeight > 0) block.measuredHeight = previous.measuredHeight;
      }
      return block;
    });
    model.blocks.splice.apply(model.blocks, [start, count].concat(replacement));
    M.reindex(model);
    var cursor = start;
    entries.forEach(function (entry) {
      var block = model.blocks[cursor];
      if (entry.node && entry.node.setAttribute) {
        entry.node.setAttribute("data-vblock", String(cursor));
        if (block) {
          entry.node.setAttribute("data-vid", block.id);
          entry.node.setAttribute("data-vpage", String(block.page));
        }
      }
      if (block && entry.node) {
        entry.node.__virtualSource = block.html;
        entry.node.__virtualSaveId = block.saveId || null;
        entry.node.__virtualAnchorId = block.anchorId || null;
        entry.node.__virtualDirty = false;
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
