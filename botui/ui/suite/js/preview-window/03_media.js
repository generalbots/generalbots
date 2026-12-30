"use strict";
/* Text/CSV preview bodies (#3492), split from the renderer. */
(function (window, document) {
  var N = document.__gb_mod_preview_window;
  if (!N) return;

  function csvPreview(text) {
    var rows = text.split(/\r?\n/).filter(function (line, i) {
      return i < 500 && line.length > 0;
    });
    var table = document.createElement("table");
    table.className = "gb-preview-table";
    rows.forEach(function (line, index) {
      var tr = document.createElement("tr");
      line.split(",").forEach(function (cell) {
        var node = document.createElement(index === 0 ? "th" : "td");
        node.textContent = cell.replace(/^"|"$/g, "");
        tr.appendChild(node);
      });
      table.appendChild(tr);
    });
    return table;
  }

  function textPreview(bytes, mime) {
    var limit = 256 * 1024;
    var slice = bytes.length > limit ? bytes.slice(0, limit) : bytes;
    var text = new TextDecoder("utf-8", { fatal: false }).decode(slice).replace(/\u0000/g, "");
    var suffix = bytes.length > limit ? "\n\n… (truncated)" : "";
    if (mime === "text/csv") return csvPreview(text);
    var pre = document.createElement("pre");
    pre.className = "gb-preview-text";
    pre.textContent = text + suffix;
    return pre;
  }

  function signatureOf(bytes) {
    // Hash every byte so same-size edits at different offsets do not cancel
    // each other as they can with a single weighted sum.
    var first = 2166136261;
    var second = 0x9e3779b9;
    for (var i = 0; i < bytes.length; i++) {
      first = Math.imul(first ^ bytes[i], 16777619) >>> 0;
      second = Math.imul(second ^ (bytes[i] + i), 2246822519) >>> 0;
      second ^= second >>> 13;
    }
    return bytes.length + ":" + first + ":" + second;
  }

  // Native PDF plugins can terminate a single-process browser. Render the
  // original bytes with the bundled PDF.js worker, without executing scripts.
  N.pdfPreview = function (body, bytes, label) {
    var pages = document.createElement("div");
    pages.className = "gb-preview-pages";
    body.appendChild(pages);
    var stopped = false;
    var task;
    var observer;
    var base = "/suite/vendor/pdfjs/";

    function failed() {
      if (stopped || !pages.isConnected) return;
      pages.setAttribute("role", "alert");
      pages.textContent = label("chat-preview-load-failed", "Could not load the preview.");
      if (observer) observer.disconnect();
    }

    async function draw(pdf, canvas) {
      var page = await pdf.getPage(Number(canvas.dataset.page));
      if (stopped || !canvas.isConnected) return;
      var size = page.getViewport({ scale: 1 });
      var viewport = page.getViewport({ scale: Math.min(2, 2048 / Math.max(size.width, size.height)) });
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      await page.render({ canvasContext: canvas.getContext("2d"), viewport: viewport }).promise;
      page.cleanup();
    }

    async function load() {
      var lib = await import(base + "pdf.min.js");
      if (stopped) return;
      lib.GlobalWorkerOptions.workerSrc = base + "pdf.worker.min.js";
      task = lib.getDocument({
        data: bytes.slice(), isEvalSupported: false, cMapPacked: true,
        cMapUrl: base + "cmaps/", standardFontDataUrl: base + "standard_fonts/",
        wasmUrl: base + "wasm/"
      });
      var pdf = await task.promise;
      if (stopped) return;
      observer = new IntersectionObserver(function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting || stopped) return;
          observer.unobserve(entry.target);
          draw(pdf, entry.target).catch(failed);
        });
      }, { root: body, rootMargin: "200px" });
      for (var i = 1; i <= pdf.numPages; i++) {
        var canvas = document.createElement("canvas");
        canvas.dataset.page = String(i);
        canvas.setAttribute("aria-label", label("label-page", "Page") + " " + i);
        pages.appendChild(canvas);
        observer.observe(canvas);
      }
    }
    load().catch(failed);
    return function () {
      stopped = true;
      if (observer) observer.disconnect();
      if (task) task.destroy().catch(function () { /* already closed */ });
    };
  };

  N.textPreview = textPreview;
  N.csvPreview = csvPreview;
  N.signatureOf = signatureOf;
})(window, document);
