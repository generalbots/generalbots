"use strict";
(function () {
  var panel = document.getElementById("visionCompare");
  if (!panel) return;
  var before = panel.querySelector('[name="before"]');
  var after = panel.querySelector('[name="after"]');
  var output = panel.querySelector("[data-compare-output]");
  var status = panel.querySelector("[role=status]");
  var previous = panel.querySelector("[data-compare-prev]");
  var next = panel.querySelector("[data-compare-next]");
  var start = document.getElementById("visionCompareOpen");
  var choices = [], index = 0, differences = [];
  var t = function (key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; };

  function lines(text) { return text.replace(/\r\n?/g, "\n").split("\n"); }
  function changes(left, right) {
    var a = lines(left), b = lines(right);
    var head = 0, tail = 0;
    while (head < a.length && head < b.length && a[head] === b[head]) head++;
    while (tail < a.length - head && tail < b.length - head &&
      a[a.length - tail - 1] === b[b.length - tail - 1]) tail++;
    a = a.slice(head, a.length - tail);
    b = b.slice(head, b.length - tail);
    if (!a.length && !b.length) return [];
    if ((a.length + 1) * (b.length + 1) > 250000) {
      return [{ before: a.join("\n"), after: b.join("\n") }];
    }
    var table = Array.from({ length: a.length + 1 }, function () { return new Uint32Array(b.length + 1); });
    for (var i = a.length - 1; i >= 0; i--) {
      for (var j = b.length - 1; j >= 0; j--) {
        table[i][j] = a[i] === b[j] ? 1 + table[i + 1][j + 1] : Math.max(table[i + 1][j], table[i][j + 1]);
      }
    }
    var result = [], removed = [], added = [], x = 0, y = 0;
    function flush() {
      if (removed.length || added.length) result.push({ before: removed.join("\n"), after: added.join("\n") });
      removed = [];
      added = [];
    }
    while (x < a.length || y < b.length) {
      if (x < a.length && y < b.length && a[x] === b[y]) {
        flush(); x++; y++;
      } else if (x < a.length && (y === b.length || table[x + 1][y] >= table[x][y + 1])) {
        removed.push(a[x++]);
      } else {
        added.push(b[y++]);
      }
    }
    flush();
    return result;
  }

  function show() {
    var item = differences[index];
    output.hidden = !item;
    previous.disabled = !item || index === 0;
    next.disabled = !item || index + 1 >= differences.length;
    if (!item) return;
    output.querySelector("[data-compare-before]").textContent = item.before || "—";
    output.querySelector("[data-compare-after]").textContent = item.after || "—";
    status.textContent = (index + 1) + " / " + differences.length;
  }

  function read(id) {
    var record = choices.find(function (row) { return String(row.id) === id; });
    if (!record) throw new Error("record unavailable");
    var text = record.text || (record.evidence && record.evidence.ocr_text);
    if (record.kind !== "ocr" || typeof text !== "string" || !text.trim()) throw new Error("OCR text unavailable");
    return text;
  }

  function compare() {
    differences = [];
    index = 0;
    show();
    if (!before.value || !after.value || before.value === after.value) {
      status.textContent = t("vision-compare-distinct", "Choose two different OCR runs.");
      return;
    }
    status.textContent = t("status-loading", "Loading");
    try {
      differences = changes(read(before.value), read(after.value));
      status.textContent = t("vision-compare-equal", "No differences in the recorded text.");
      show();
    } catch (_) {
      status.textContent = t("vision-compare-unavailable", "Recorded OCR text is unavailable.");
    }
  }

  window.GBVisionCompare = {
    update: function (records, selected) {
      choices = records.filter(function (row) { return row.kind === "ocr" && row.id != null; });
      start.disabled = choices.length < 2;
      start.dataset.baseline = selected == null ? "" : String(selected);
    }
  };
  start.addEventListener("click", function () {
    [before, after].forEach(function (select) {
      select.replaceChildren();
      choices.forEach(function (row) {
        var option = document.createElement("option");
        option.value = String(row.id);
        var filename = row.parameters && row.parameters.filename;
        var date = new Date(row.created_at);
        option.textContent = [filename || row.filename || row.name, Number.isNaN(date.getTime()) ? "" : date.toLocaleString(),
          row.engine, row.parameters && row.parameters.language, String(row.id).slice(0, 8)].filter(Boolean).join(" · ");
        select.appendChild(option);
      });
    });
    var selected = choices.findIndex(function (row) { return String(row.id) === start.dataset.baseline; });
    before.selectedIndex = Math.max(0, selected);
    after.selectedIndex = before.selectedIndex === 0 ? 1 : 0;
    panel.hidden = false;
    start.setAttribute("aria-expanded", "true");
    before.focus();
    compare();
  });
  before.addEventListener("change", compare);
  after.addEventListener("change", compare);
  panel.querySelector("[data-compare-swap]").addEventListener("click", function () {
    var first = before.value;
    before.value = after.value;
    after.value = first;
    compare();
  });
  panel.querySelector("[data-compare-close]").addEventListener("click", function () {
    panel.hidden = true;
    start.setAttribute("aria-expanded", "false");
    start.focus();
  });
  previous.addEventListener("click", function () { if (index > 0) { index--; show(); } });
  next.addEventListener("click", function () { if (index + 1 < differences.length) { index++; show(); } });
})();
