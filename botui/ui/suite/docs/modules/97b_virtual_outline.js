"use strict";
/* #3709 — outline and heading navigation from the canonical model. The mounted
 * window only holds a bounded page range, so headings on the other 399 pages do
 * not exist in the DOM. This provider returns every heading block from the
 * model, tracks the active heading from the reader's model anchor and jumps by
 * mounting the target page instead of scrolling to a DOM node that is absent. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  if (!M || !C) return;
  var D = C.Dom || {};

  function controller(article) {
    return article && article.__docsVirtualCtrl ? article.__docsVirtualCtrl : null;
  }

  function sections(article) {
    var ctrl = controller(article);
    if (!ctrl || !ctrl.model) return null;
    var model = ctrl.model;
    if (M.ensureAnchors) M.ensureAnchors(model);
    var out = [];
    model.blocks.forEach(function (block, index) {
      if (!/^h[1-6]$/.test(block.kind)) return;
      var text = String(block.text || "").replace(/\s+/g, " ").trim();
      out.push({
        id: block.anchorId,
        level: parseInt(block.kind.charAt(1), 10) || 1,
        text: text || block.anchorId,
        page: block.page,
        blockIndex: index
      });
    });
    return out;
  }

  function sectionAt(article, index) {
    var list = sections(article) || [];
    var found = null;
    for (var i = 0; i < list.length; i += 1) {
      if (list[i].blockIndex <= index) found = list[i];
      else break;
    }
    return found || list[0] || null;
  }

  function active(article) {
    var ctrl = controller(article);
    if (!ctrl || !ctrl.model) return null;
    var host = ctrl.host;
    var offset = D.articleOffset ? D.articleOffset(article, host) : 0;
    var contentTop = Math.max(0, (host ? host.scrollTop || 0 : 0) - offset);
    var index = M.blockAtY(ctrl.model, contentTop);
    var section = sectionAt(article, index);
    return section ? section.id : null;
  }

  function mounted(article, index) {
    return D.blockElement ? D.blockElement(article, index) : null;
  }

  function goTo(article, id) {
    var ctrl = controller(article);
    if (!ctrl || !ctrl.model) return false;
    var list = sections(article) || [];
    var section = null;
    for (var i = 0; i < list.length; i += 1) {
      if (list[i].id === id) { section = list[i]; break; }
    }
    if (!section) return false;
    var block = ctrl.model.blocks[section.blockIndex];
    if (!block) return false;
    var host = ctrl.host;
    var offset = D.articleOffset ? D.articleOffset(article, host) : 0;
    var viewport = host && host.clientHeight ? host.clientHeight : ctrl.model.pageH;
    if (!mounted(article, section.blockIndex) && ctrl.mountWindow) {
      ctrl.mountWindow(M.windowFor(ctrl.model, block.startY, viewport, {}));
    }
    if (host) {
      var target = Math.max(0, block.startY + offset);
      if (host.scrollTo) host.scrollTo({ top: target, behavior: "auto" });
      else host.scrollTop = target;
      ctrl.lastScrollTop = host.scrollTop || 0;
    }
    return true;
  }

  /* Signature lets the outline panel skip a re-render when a remount produced a
   * different window but the same 400-page heading list. */
  function signature(article) {
    var list = sections(article) || [];
    return list.map(function (item) {
      return item.id + ":" + item.level + ":" + item.page;
    }).join("|");
  }

  V.Outline = {
    sections: sections,
    active: active,
    goTo: goTo,
    signature: signature
  };
  C.outlineSections = sections;
  C.outlineActive = active;
  C.outlineGoTo = goTo;
})(typeof window !== "undefined" ? window : globalThis);
