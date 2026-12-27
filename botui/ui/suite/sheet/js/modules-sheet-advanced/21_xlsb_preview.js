"use strict";

(function () {
  var stopPrevious;
  function text(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function validBands(bands, maxBands, maxIndex) {
    return Array.isArray(bands) && bands.length <= maxBands && bands.every(function (band, index) {
      return Array.isArray(band) && band.length === 2 &&
        Number.isInteger(band[0]) && band[0] >= 0 && band[0] < maxIndex &&
        (!index || band[0] > bands[index - 1][0]) &&
        Number.isInteger(band[1]) && band[1] > 0 && band[1] <= 8192;
    });
  }

  function paint(canvas, preview) {
    var context = canvas.getContext("2d");
    context.clearRect(0, 0, canvas.width, canvas.height);
    var style = getComputedStyle(canvas);
    context.strokeStyle = style.borderColor;
    context.fillStyle = style.color;
    context.font = style.font;
    context.textAlign = "center";
    context.textBaseline = "middle";
    var top = 24, left = 40;
    preview.rows.forEach(function (row) {
      context.fillText(String(row[0] + 1), 20, top + row[1] / 2);
      context.strokeRect(0, top, canvas.width, row[1]);
      top += row[1];
    });
    preview.cols.forEach(function (col) {
      var name = "", n = col[0] + 1;
      while (n > 0) {
        name = String.fromCharCode(65 + (n - 1) % 26) + name;
        n = Math.floor((n - 1) / 26);
      }
      context.fillText(name, left + col[1] / 2, 12);
      context.strokeRect(left, 0, col[1], canvas.height);
      left += col[1];
    });
  }

  // The server import runs independently. A slow, missing or stale worker
  // cannot modify the editor, resolve an upload, or clear its file input.
  window.GBSheetPreviewLocalImport = function (file) {
    if (stopPrevious) stopPrevious();
    if (!/\.xlsb$/i.test(file.name) || file.size > 1048576 || !window.Worker) return;
    var worker, panel, select, canvas, request = 0, stopped = false;
    function stop() {
      if (stopped) return;
      stopped = true;
      if (worker) worker.terminate();
      if (panel) panel.remove();
      if (stopPrevious === stop) stopPrevious = null;
    }
    function show(preview) {
      if (!panel) {
        panel = document.createElement("aside");
        panel.className = "sheet-xlsb-preview";
        panel.textContent = text("sheet-ingest-preview-grid-title", "Local sheet preview (not saved)");
        select = document.createElement("select");
        select.setAttribute("aria-label", text("sheet-ctrl-prot-scope-sheet", "Sheet"));
        for (var i = 0; i < preview.count; i++) select.add(new Option(String(i + 1), String(i)));
        select.onchange = function () {
          canvas.hidden = true;
          worker.postMessage({request: ++request, sheet: select.selectedIndex});
        };
        canvas = document.createElement("canvas");
        canvas.width = 460;
        canvas.height = 224;
        panel.append(select, canvas);
        document.body.appendChild(panel);
      }
      paint(canvas, preview);
      canvas.hidden = false;
    }
    try {
      worker = new Worker("/suite/js/office-xlsb-preview-worker.js");
      stopPrevious = stop;
      worker.onerror = stop;
      worker.onmessage = function (event) {
        if (stopped || !event.data || event.data.request !== request) return;
        var preview = event.data.preview;
        if (event.data.saved !== false || !preview ||
            !Number.isInteger(preview.count) || preview.count < 1 || preview.count > 4096 ||
            preview.sheet !== (select ? select.selectedIndex : 0) || preview.sheet >= preview.count ||
            !validBands(preview.rows, 200, 1048576) || !validBands(preview.cols, 128, 16384)) {
          stop();
          return;
        }
        try { show(preview); } catch (_) { stop(); }
      };
      worker.postMessage({request: ++request, sheet: 0, file: file});
    } catch (_) { stop(); }
    return stop;
  };
})();
