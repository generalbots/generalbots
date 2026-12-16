"use strict";
(function () {
  var chip = null;
  var pending = null;  
  var debounceTimer = null;

  function article() {
    return document.querySelector("article[contenteditable]");
  }

  function docId() {
    var a = article();
    if (a && a.dataset && a.dataset.docId) return a.dataset.docId;
    var t = document.getElementById("docTitle");
    if (t && t.value) return t.value;
    return "current";
  }

  function hideChip() {
    if (chip) { chip.remove(); chip = null; }
    pending = null;
  }

  /* #3709 — a virtualized article only mounts a bounded page window, so a
   * document-wide DOM offset is not stable across a scroll. Capture the
   * block-scoped anchor (model block id + offset) instead and key the comment
   * resource by it. */
  function selectionRange(a) {
    var anchors = window.DocsLarge && window.DocsLarge.Virtual &&
      window.DocsLarge.Virtual.Anchors;
    var saved = anchors && a && a.__docsVirtualCtrl ? anchors.capture(a) : null;
    if (saved) {
      return { start: saved.startGlobal, end: saved.endGlobal, anchor: saved };
    }
    return getSelectionCharacterOffsets(a);
  }

  function showChip(rect, range) {
    hideChip();
    pending = {
      start: range.start,
      end: range.end,
      anchor: range.anchor || null
    };
    chip = document.createElement("button");
    chip.type = "button";
    chip.innerHTML = (window.GBIcons ? window.GBIcons.html("message", 13) : "") + " " + docsT("docs-comment", "Comment");
    chip.className = "docs-comment-chip";
    chip.style.cssText =
      "position:fixed;z-index:var(--z-blocker);background:var(--id-accent);color:var(--id-on-accent);border:none;border-radius: var(--id-radius-pill);" +
      "padding:6px 12px;font-size: var(--id-text-xs);font-weight:600;cursor:pointer;box-shadow:0 4px 12px color-mix(in srgb, var(--id-overlay) 35%, transparent);";
    chip.style.left = rect.left + "px";
    chip.style.top = Math.max(8, rect.bottom + 6) + "px";
    chip.addEventListener("pointerdown", function (e) { e.preventDefault(); });
    chip.addEventListener("click", function () {
      var sel = pending || { start: 0, end: 0, anchor: null };
      hideChip();
      openRangeComments(sel);
    });
    document.body.appendChild(chip);
  }

  function resourceKey(selection) {
    var anchor = selection.anchor;
    if (anchor && anchor.anchorId) {
      return anchor.anchorId + "~" + anchor.offset + "-" + anchor.endOffset;
    }
    var s = Math.min(selection.start, selection.end);
    var e = Math.max(selection.start, selection.end);
    return s + "-" + e;
  }

  function openRangeComments(selection) {
    if (!window.GBCollabComments) return;
    var s = Math.min(selection.start, selection.end);
    var e = Math.max(selection.start, selection.end);
    window.GBCollabComments.open({
      resourceType: "docs:range",
      resourceId: docId() + ":" + resourceKey(selection),
      title: "Comment on selection (" + s + "\u2013" + e + ")",
      anchor: selection.anchor || null,
    });
  }

  function refresh() {
    var a = article();
    if (!a) { hideChip(); return; }
    var sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || sel.isCollapsed) { hideChip(); return; }
    var range = sel.getRangeAt(0);
    if (!a.contains(range.commonAncestorContainer)) { hideChip(); return; }
    var offs = selectionRange(a);
    if (!offs || offs.start === offs.end) { hideChip(); return; }
    var rects = range.getClientRects();
    if (!rects || !rects.length) { hideChip(); return; }
    showChip(rects[rects.length - 1], offs);
  }

  function schedule() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(refresh, 120);
  }

  document.addEventListener("selectionchange", schedule);
  document.addEventListener("scroll", function () { if (chip) refresh(); }, true);
})();
