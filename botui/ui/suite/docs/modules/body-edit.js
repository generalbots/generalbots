// #4829. The explicit operation travels with the draft, independently of WASM.
(function () {
  "use strict";
  if (window.gbDocsBodyEdits) return;
  window.gbDocsBodyEdits = true;
  let serial = 0;

  function preview(article, paragraph, operation, revision, rows) {
    const request = ++serial;
    article.dataset.bodyPreview = "server";
    if (!window.Worker || article.__docsVirtualCtrl) return;
    let worker;
    try {
      worker = new Worker("/suite/js/office-body-edit-worker.js");
    } catch { return; }
    let active = true;
    const stop = () => {
      active = false;
      worker.terminate();
      clearTimeout(timer);
    };
    const timer = setTimeout(stop, 3000);
    worker.onerror = stop;
    worker.onmessage = ({data}) => {
      if (!active || request !== serial || data.request !== request ||
          !article.isConnected || !article.contains(paragraph) ||
          paragraph.dataset.gbEdit !== operation) return;
      stop();
      if (Number.isInteger(data.preview)) {
        article.dataset.bodyPreview = String(data.preview);
      }
    };
    worker.postMessage({request, revision, operation, rows});
  }

  document.addEventListener("beforeinput", event => {
    const insert = event.inputType === "insertParagraph";
    if (!insert && event.inputType !== "deleteContentForward") return;
    const article = event.target.closest?.("article[contenteditable]");
    if (!article || event.isComposing || !event.cancelable || event.defaultPrevented ||
        article.querySelector("[data-gb-edit]")) return;
    const selection = window.getSelection();
    if (!selection?.rangeCount) return;
    const range = selection.getRangeAt(0);
    const start = range.startContainer;
    const p = (start.nodeType === 1 ? start : start.parentElement)?.closest("p[data-gb-body]");
    if (!p || !article.contains(p) || !p.contains(range.endContainer) ||
        p.closest("td,th") || !p.textContent.trim()) return;
    const tail = range.cloneRange();
    tail.selectNodeContents(p);
    tail.setStart(range.endContainer, range.endOffset);
    if (tail.toString() || (insert ? !range.collapsed : range.toString() !== p.textContent)) return;
    const [revision, id] = p.dataset.gbBody.split(":");
    const operation = [insert ? "insert" : "delete", revision, id].join(":");
    const source = Array.from(article.querySelectorAll("p[data-gb-body]"));
    const consistent = source.every(node => node.dataset.gbBody.startsWith(revision + ":"));
    const rows = source.map(node => node.dataset.gbBody.split(":").slice(1).join(":"));
    const next = insert ? document.createElement("p") : p.nextElementSibling || p.previousElementSibling;
    if (!next || next.tagName !== "P") return;
    event.preventDefault();
    if (insert) {
      next.append(document.createElement("br"));
      p.after(next);
    } else {
      p.remove();
    }
    next.dataset.gbEdit = operation;
    selection.collapse(next, 0);
    // The DOCX model omits empty blocks. Wait for the first actual input
    // instead of submitting a blank insertion during a typing pause.
    if (!insert) {
      article.dispatchEvent(new InputEvent("input", {bubbles: true, inputType: event.inputType}));
    }
    if (consistent) preview(article, next, operation, revision, rows);
    else article.dataset.bodyPreview = "server";
  }, true);
})();
