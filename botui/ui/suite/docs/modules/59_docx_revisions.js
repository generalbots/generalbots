"use strict";
/*
 * #4830 — Docs Review panel integration for pending DOCX text revisions.
 * DOM offsets are converted to UTF-8 byte offsets; accept/reject is an
 * explicit server write and preview results never claim a saved change.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory(root);
  else root.DocsTextRevisions = factory(root);
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  function tr(key, fallback, params) {
    var review = root.DocsReview;
    if (review && typeof review.tr === "function") return review.tr(key, fallback, params);
    if (root && typeof root.gbT === "function") return root.gbT(key, fallback, params);
    return fallback || key;
  }

  function codec() {
    return root.GBDocsRevisionsCodec ||
      (typeof require === "function" ? require("./docs-revisions-codec.js") : null);
  }

  function selectionOffsetsWithin(element) {
    if (!element) return { start: 0, end: 0, text: "", valid: false };
    var doc = element.ownerDocument || root.document;
    var win = doc && doc.defaultView;
    var sel = win && typeof win.getSelection === "function" ? win.getSelection() : null;
    if (!sel || sel.rangeCount === 0) return { start: 0, end: 0, text: "", valid: false };
    var range = sel.getRangeAt(0);
    if (!element.contains(range.startContainer) || !element.contains(range.endContainer)) {
      return { start: 0, end: 0, text: "", valid: false };
    }
    var pre = doc.createRange();
    pre.selectNodeContents(element);
    pre.setEnd(range.startContainer, range.startOffset);
    var jsStart = pre.toString().length;
    pre.setEnd(range.endContainer, range.endOffset);
    var jsEnd = pre.toString().length;
    var text = String(element.textContent || "");
    var c = codec();
    var start = c ? c.jsOffsetToUtf8ByteOffset(text, jsStart) : jsStart;
    var end = c ? c.jsOffsetToUtf8ByteOffset(text, jsEnd) : jsEnd;
    return { start: start, end: end, text: text.slice(jsStart, jsEnd), valid: end >= start };
  }

  function findRevisionSelection(article, revision) {
    if (!article || !article.querySelectorAll) return null;
    var paragraphs = article.querySelectorAll("p");
    var paragraph = paragraphs[revision.paragraph] || paragraphs[0];
    if (!paragraph) return null;
    var offsets = selectionOffsetsWithin(paragraph);
    if (!offsets.valid || !offsets.text) return null;
    if (offsets.text !== revision.text) return null;
    return offsets;
  }

  function renderPanel(host, controller) {
    if (!host) return null;
    var ctl = controller || controllerForCurrentDoc();
    if (!ctl) return null;
    var doc = host.ownerDocument || root.document;
    if (!doc) return null;
    var old = host.querySelector ? host.querySelector(".gb-review-docx-revisions") : null;
    if (old) {
      if (typeof old.__unsubscribe === "function") old.__unsubscribe();
      if (old.parentNode) old.parentNode.removeChild(old);
    }
    var wrap = doc.createElement("section");
    wrap.className = "gb-review-docx-revisions";
    wrap.setAttribute("aria-label", tr("docs-review-docx-revisions", "DOCX tracked changes"));
    var title = doc.createElement("h4");
    title.textContent = tr("docs-review-docx-revisions", "DOCX tracked changes");
    wrap.appendChild(title);
    var note = doc.createElement("p");
    note.className = "gb-review-preview-note";
    wrap.appendChild(note);
    var status = doc.createElement("div");
    status.className = "gb-review-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    wrap.appendChild(status);
    var preview = doc.createElement("div");
    preview.className = "gb-review-docx-previews";
    wrap.appendChild(preview);
    var list = doc.createElement("div");
    list.className = "gb-review-docx-list";
    wrap.appendChild(list);

    function render(snapshot) {
      var value = snapshot || ctl.state();
      var workerDown = value.workerState === "failed" || value.workerState === "unavailable" ||
        value.workerState === "disabled" || value.fallback;
      note.textContent = workerDown
        ? tr("docs-review-docx-worker-fallback", "Browser preview unavailable — showing the server calculation")
        : tr("docs-review-docx-not-saved", "Preview only — not saved");
      if (value.lastIgnoredLate) {
        status.textContent = tr("docs-review-docx-worker-late", "Ignored a late preview response");
      } else if (value.status === "unavailable" || value.status === "refused") {
        status.textContent = tr("docs-review-docx-unavailable", "Preview unavailable — your draft is unchanged");
      } else if (value.status === "saved") {
        status.textContent = tr("docs-review-docx-saved", "Revision saved");
      } else if (value.status === "preview-ready" || value.status === "preview-server") {
        status.textContent = tr("docs-review-docx-not-saved", "Preview only — not saved");
      } else {
        status.textContent = "";
      }
      preview.textContent = "";
      [["docs-review-docx-original", "Original", value.preview.originalText],
       ["docs-review-docx-final", "Final", value.preview.finalText]].forEach(function (spec) {
        var box = doc.createElement("div");
        box.className = "gb-review-docx-preview";
        var label = doc.createElement("span");
        label.className = "gb-review-docx-preview-label";
        label.textContent = tr(spec[0], spec[1]);
        var body = doc.createElement("div");
        body.className = "gb-review-docx-preview-text";
        body.textContent = spec[2];
        box.appendChild(label);
        box.appendChild(body);
        preview.appendChild(box);
      });
      list.textContent = "";
      var pending = value.document && Array.isArray(value.document.pending)
        ? value.document.pending : [];
      if (!pending.length) {
        var empty = doc.createElement("p");
        empty.className = "gb-review-empty";
        empty.textContent = tr("docs-review-docx-none", "No DOCX revisions pending");
        list.appendChild(empty);
        return;
      }
      pending.forEach(function (item) {
        var card = doc.createElement("div");
        card.className = "gb-review-change gb-review-docx-change-" + item.kind;
        card.setAttribute("data-docx-revision", item.revision_id);
        var head = doc.createElement("div");
        head.className = "gb-review-change-head";
        var author = doc.createElement("strong");
        author.textContent = item.author || "";
        var time = doc.createElement("time");
        time.className = "gb-review-time";
        time.textContent = item.date || "";
        var kind = doc.createElement("span");
        kind.className = "gb-review-kind";
        kind.textContent = item.kind === "delete"
          ? tr("docs-review-type-delete", "Delete")
          : tr("docs-review-type-insert", "Insert");
        head.appendChild(author);
        head.appendChild(time);
        head.appendChild(kind);
        card.appendChild(head);
        var text = doc.createElement("div");
        text.className = item.kind === "delete" ? "gb-review-del" : "gb-review-ins";
        if (item.bold) text.style.fontWeight = "700";
        text.textContent = item.text || "";
        card.appendChild(text);
        var actions = doc.createElement("div");
        actions.className = "gb-review-change-actions";
        [["accept", "docs-review-accept", "Accept"], ["reject", "docs-review-reject", "Reject"]]
          .forEach(function (spec) {
            var button = doc.createElement("button");
            button.type = "button";
            button.className = "gb-review-btn";
            button.setAttribute("data-docx-decision", spec[0]);
            button.textContent = tr(spec[1], spec[2]);
            button.addEventListener("click", function () {
              var article = root.DocsReview && root.DocsReview.getArticle
                ? root.DocsReview.getArticle() : null;
              var selection = article ? findRevisionSelection(article, item) : null;
              status.textContent = "";
              var action = typeof ctl.resolveDecision === "function"
                ? ctl.resolveDecision(item.revision_id, item.kind, spec[0], selection)
                : Promise.resolve(null);
              action.then(function () {
                return ctl.decide(item.revision_id, item.kind, spec[0], selection);
              }).then(function (result) {
                if (result && result.ok) ctl.load("markup");
              });
            });
            actions.appendChild(button);
          });
        card.appendChild(actions);
        list.appendChild(card);
      });
    }

    wrap.__unsubscribe = ctl.subscribe(render);
    host.appendChild(wrap);
    render();
    if (!ctl.state().document) ctl.load(ctl.state().view || "markup");
    return { element: wrap, controller: ctl, rerender: render };
  }

  var singleton = null;

  function currentDocId() {
    var review = root.DocsReview;
    return review && typeof review.serverDocId === "function" ? review.serverDocId() : "";
  }

  function controllerForCurrentDoc() {
    var id = currentDocId();
    if (!id) return null;
    if (!singleton || singleton.state().docId !== id) {
      var factory = root.GBDocsRevisionsController;
      if (!factory || typeof factory.createController !== "function") return null;
      if (singleton) singleton.dispose();
      singleton = factory.createController({ docId: id });
    }
    return singleton;
  }

  function attach() {
    var ctl = controllerForCurrentDoc();
    if (ctl && !ctl.state().document) ctl.load("markup");
    return ctl;
  }

  function applyView(mode) {
    var ctl = controllerForCurrentDoc();
    if (!ctl) return Promise.resolve(null);
    return ctl.resolveView(mode === "original" ? "original" : (mode === "final" ? "final" : "markup"));
  }

  return {
    selectionOffsetsWithin: selectionOffsetsWithin,
    renderPanel: renderPanel,
    attach: attach,
    applyView: applyView,
    get current() { return singleton; }
  };
});
