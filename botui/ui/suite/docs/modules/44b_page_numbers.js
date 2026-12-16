"use strict";

// Page numbering for Docs (#3433).
//
// The editor has no native pagination, so page numbers are computed from the
// real article: every top-level block is measured, the existing DocsLayout
// engine flows those blocks into pages, and each heading/caption gets the page
// it actually landed on. The numbering itself is written to the document as a
// header/footer zone using `{page}`/`{pages}` tokens, which the PDF renderer
// substitutes and the DOCX writer turns into PAGE/NUMPAGES fields.
(function (window) {
  var NS = window.DocsStructure;
  if (!NS) return;

  var DEFAULT_CONFIG = { enabled: false, placement: "footer", start: 1, format: "n" };
  var STORE_KEY = "pageNumbering";

  function tr(key, fallback, params) { return NS.tr(key, fallback, params); }
  function statusKey(key, fallback, params) { NS.statusKey(key, fallback, params); }

  function pageConfig() {
    var stored = null;
    try {
      var nav = window.DocsNav || {};
      stored = typeof nav.readStore === "function" ? nav.readStore(STORE_KEY, null) : null;
    } catch (error) { stored = null; }
    var cfg = { enabled: false, placement: "footer", start: 1, format: "n" };
    if (stored && typeof stored === "object") {
      cfg.enabled = stored.enabled === true;
      cfg.placement = stored.placement === "header" ? "header"
        : stored.placement === "none" ? "none" : "footer";
      cfg.start = Math.max(1, Math.min(9999, parseInt(stored.start, 10) || 1));
      cfg.format = stored.format === "page-n" || stored.format === "page-n-of-total"
        ? stored.format : "n";
    }
    // The applied footer/header travels with the document, so another browser
    // can read the chosen placement, start and format from it.
    var article = NS.getArticle ? NS.getArticle() : null;
    var zone = article && article.querySelector ? article.querySelector("[data-gb-page-numbering='1']") : null;
    if (zone) {
      cfg.enabled = true;
      if (!stored) {
        cfg.placement = String(zone.className || "").indexOf("docs-header-zone") !== -1 ? "header" : "footer";
        cfg.start = Math.max(1, Math.min(9999, parseInt(zone.getAttribute("data-gb-page-start"), 10) || 1));
        var text = String(zone.textContent || "");
        if (text.indexOf("{pages}") !== -1) cfg.format = "page-n-of-total";
        else if (text.trim() !== "{page}") cfg.format = "page-n";
        else cfg.format = "n";
      }
    }
    return cfg;
  }
  NS.pageConfig = pageConfig;

  NS.setPageConfig = function (next) {
    var nav = window.DocsNav || {};
    if (typeof nav.writeStore !== "function") return false;
    return nav.writeStore(STORE_KEY, next);
  };

  function word(key, fallback) { return tr(key, fallback); }

  // Tokens stay literal: the PDF substitution and the DOCX field builder both
  // read `{page}`/`{pages}`. Only the surrounding words are translated.
  function tokens(template) {
    return String(template || "")
      .replace(/\{\s*\$?page\s*\}/gi, "{page}")
      .replace(/\{\s*\$?pages\s*\}/gi, "{pages}");
  }

  NS.pageTemplate = function (cfg) {
    var use = cfg || pageConfig();
    if (use.format === "page-n-of-total") {
      return tokens(tr("docs-page-numbers-template-page-of", "Page { $page } of { $pages }"));
    }
    if (use.format === "page-n") {
      return tokens(tr("docs-page-numbers-template-page", "Page { $page }"));
    }
    return "{page}";
  };

  function zoneSelector(placement) {
    return placement === "header" ? ".docs-header-zone" : ".docs-footer-zone";
  }
  function findZone(article, placement) {
    if (!article || !article.querySelector) return null;
    return article.querySelector(zoneSelector(placement));
  }
  function markedZone(article) {
    if (!article || !article.querySelector) return null;
    return article.querySelector("[data-gb-page-numbering='1']");
  }

  NS.applyPageNumbering = function (cfg) {
    var article = NS.getArticle();
    if (!article) {
      statusKey("docs-structure-status-no-article", "Open a document first");
      return false;
    }
    var use = cfg || pageConfig();
    var existingMarked = markedZone(article);
    var zone = use.placement === "none" ? null : findZone(article, use.placement);
    if (use.placement === "none") {
      if (existingMarked && existingMarked.parentNode) existingMarked.parentNode.removeChild(existingMarked);
      NS.save();
      statusKey("docs-page-numbers-status-off", "Page numbering removed");
      return true;
    }
    if (existingMarked && existingMarked !== zone && existingMarked.parentNode) {
      existingMarked.parentNode.removeChild(existingMarked);
    }
    if (zone && !zone.getAttribute("data-gb-page-numbering") &&
        String(zone.textContent || "").trim() !== "") {
      statusKey("docs-page-numbers-status-custom-zone",
        "This {placement} already has custom text; clear it before applying page numbers.",
        { placement: use.placement === "header" ? word("docs-page-numbers-header", "header") : word("docs-page-numbers-footer", "footer") });
      return false;
    }
    if (!zone) {
      zone = article.ownerDocument.createElement("div");
      zone.className = use.placement === "header" ? "docs-header-zone" : "docs-footer-zone";
      zone.setAttribute("contenteditable", "true");
      if (use.placement === "header") article.insertBefore(zone, article.firstChild);
      else article.appendChild(zone);
    }
    zone.setAttribute("data-gb-page-numbering", "1");
    zone.setAttribute("data-gb-page-start", String(Math.max(1, Number(use.start) || 1)));
    zone.textContent = NS.pageTemplate(use);
    NS.save();
    statusKey("docs-page-numbers-status-applied", "Page numbers applied ({placement}, start {start})", {
      placement: use.placement, start: Math.max(1, Number(use.start) || 1)
    });
    return true;
  };

  function skipped(node) {
    if (!node || !node.classList) return true;
    return node.classList.contains("docs-header-zone") ||
      node.classList.contains("docs-footer-zone") ||
      node.classList.contains("gb-page-marker") ||
      node.tagName === "SCRIPT" || node.tagName === "STYLE";
  }

  function blockId(node, index) {
    return (node.getAttribute && node.getAttribute("data-vid")) || node.id ||
      node.getAttribute("data-gb-caption-id") || node.getAttribute("data-gb-bookmark") ||
      ("gb-block-" + index);
  }

  // #3709 — a virtualized article only holds the mounted window. Page-number
  // fields must flow the canonical model, not the visible fragment, so the
  // pagination map covers every page in the document.
  function modelLines(article) {
    var ctrl = article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model || !ctrl.model.blocks) return null;
    if (ctrl.syncMounted) ctrl.syncMounted();
    var lines = [];
    ctrl.model.blocks.forEach(function (block) {
      var html = String(block.html || "");
      if (/docs-header-zone|docs-footer-zone|gb-page-marker|<script\b|<style\b/i.test(html)) return;
      var isBreak = block.kind === "page-break";
      var heading = /^h[1-6]$/.test(block.kind);
      lines.push({
        id: block.id,
        text: String(block.text || "").trim().slice(0, 120),
        kind: isBreak ? "page-break" : (heading ? "heading1" : "paragraph"),
        height: isBreak ? 0 : block.height,
        paraId: block.id,
        forceBreak: isBreak,
        keepWithNext: heading,
        node: null
      });
    });
    return lines.length ? lines : null;
  }

  function measureArticle(article) {
    if (!article) return null;
    var virtualLines = modelLines(article);
    if (virtualLines) return virtualLines;
    if (!article.children) return null;
    var lines = [];
    var highest = 0;
    for (var i = 0; i < article.children.length; i++) {
      var node = article.children[i];
      if (skipped(node)) continue;
      var isBreak = node.classList.contains("gb-doc-page-break") ||
        (node.tagName === "HR" && node.classList.contains("gb-page-break"));
      var rect = node.getBoundingClientRect ? node.getBoundingClientRect() : null;
      var height = isBreak ? 0 : Math.max(0, rect ? rect.height : (node.offsetHeight || 0));
      highest = Math.max(highest, height);
      var heading = /^H[1-6]$/.test(node.tagName);
      var id = blockId(node, i);
      lines.push({
        id: id,
        text: String(node.textContent || "").trim().slice(0, 120),
        kind: isBreak ? "page-break" : (heading ? "heading1" : "paragraph"),
        height: height,
        paraId: id,
        forceBreak: isBreak,
        keepWithNext: heading,
        node: node
      });
    }
    if (!lines.length || highest <= 0) return null;
    return lines;
  }
  NS.measureArticle = measureArticle;

  function templateFor(placement) {
    var template = NS.pageTemplate(pageConfig());
    var buckets = { first: template, odd: template, even: template };
    return placement === "header" ? { header: buckets, footer: null } : { header: null, footer: buckets };
  }

  NS.paginateArticle = function () {
    var article = NS.getArticle();
    var layout = window.DocsLayout;
    if (!article || !layout || typeof layout.paginate !== "function") return null;
    var lines = measureArticle(article);
    if (!lines) return null;
    var cfg = pageConfig();
    var setup = layout.state && layout.state.setup ? layout.state.setup : layout.defaultSetup();
    var sections = layout.state && layout.state.sections && layout.state.sections.length
      ? JSON.parse(JSON.stringify(layout.state.sections)) : layout.defaultSections();
    var first = sections[0] || layout.defaultSections()[0];
    first.startNumber = Math.max(1, Number(cfg.start) || 1);
    first.restartNumbering = true;
    if (cfg.enabled && cfg.placement !== "none") {
      var chrome = templateFor(cfg.placement);
      if (chrome.header) first.header = chrome.header;
      if (chrome.footer) first.footer = chrome.footer;
    }
    var title = document.getElementById("docTitle");
    var fields = {
      title: title && title.value ? title.value : "",
      author: "",
      date: new Date().toLocaleDateString()
    };
    var result = layout.paginate({ lines: lines, setup: setup, sections: sections, fields: fields });
    NS.pageResult = result;
    NS.pageMap = {};
    result.pages.forEach(function (page) {
      (page.boxes || []).forEach(function (box) {
        if (box.id && NS.pageMap[box.id] == null) NS.pageMap[box.id] = page.number;
      });
    });
    return result;
  };

  function topBlock(article, node) {
    var current = node;
    while (current && current.parentNode && current.parentNode !== article) current = current.parentNode;
    return current && current.parentNode === article ? current : null;
  }

  function assignPages(article, result) {
    if (!article || !result || !NS.pageMap) return 0;
    var assigned = 0;
    var targets = article.querySelectorAll("h1,h2,h3,h4,h5,h6,[data-gb-caption],[data-gb-bookmark]");
    Array.prototype.forEach.call(targets, function (node) {
      var block = topBlock(article, node);
      if (!block) return;
      var index = Array.prototype.indexOf.call(article.children, block);
      var page = NS.pageMap[blockId(block, index)];
      if (page == null) {
        var parent = block;
        if (parent && parent.querySelectorAll) {
          var inner = parent.querySelectorAll("h1,h2,h3,h4,h5,h6,[data-gb-caption],[data-gb-bookmark]");
          Array.prototype.forEach.call(inner, function (child) {
            var childId = blockId(child, index);
            if (NS.pageMap[childId] != null) { node.setAttribute("data-gb-page", String(NS.pageMap[childId])); assigned += 1; }
          });
        }
        return;
      }
      node.setAttribute("data-gb-page", String(page));
      assigned += 1;
    });
    return assigned;
  }

  NS.pageOf = function (id) {
    return NS.pageMap && NS.pageMap[id] != null ? String(NS.pageMap[id]) : "";
  };

  function needsPagination(article) {
    if (!article || !article.querySelector) return false;
    return !!article.querySelector("[data-gb-field-format='page'], [data-gb-page-numbering='1']");
  }
  NS.needsPagination = needsPagination;

  NS.refreshPagination = function (options) {
    var article = NS.getArticle();
    if (!article) return null;
    var result = NS.paginateArticle();
    if (!result) {
      statusKey("docs-page-numbers-status-no-layout",
        "Page numbers need a visible document; open the document in the editor first.");
      return null;
    }
    assignPages(article, result);
    if (!options || options.updateFields !== false) {
      NS.commitArticle(function (clone) { NS.updateIn(clone); });
    } else {
      NS.save();
    }
    if (!options || options.silent !== true) {
      statusKey("docs-page-numbers-status-recalculated",
        "Page numbers recalculated: {count} pages", { count: result.totalPages });
    }
    return result;
  };

  // Called by the export path before the file is requested. Numbering the
  // document is a user decision, so only re-apply it when it was enabled.
  NS.prepareExport = function (format) {
    var cfg = pageConfig();
    var article = NS.getArticle();
    if (!article) return null;
    // Measure only. Mutating the document here would race the export request
    // against the debounced autosave and export the previous revision.
    NS.paginateArticle();
    var hasPageRefs = !!article.querySelector("[data-gb-field-format='page']");
    if (cfg.enabled && cfg.placement !== "none" && !markedZone(article)) {
      return tr("docs-page-numbers-export-not-applied",
        "Page numbering is configured but not applied to the document yet; apply it before exporting.");
    }
    if (format === "pdf" || format === "docx") {
      if (hasPageRefs) return tr("docs-page-numbers-export-refs",
        "Page cross-references use the editor pagination; the exported file may paginate differently.");
      return null;
    }
    if (cfg.enabled || hasPageRefs) {
      return tr("docs-page-numbers-export-unpaged",
        "This format does not paginate; page numbers and page cross-references are exported as the editor text.");
    }
    return null;
  };
})(window);
