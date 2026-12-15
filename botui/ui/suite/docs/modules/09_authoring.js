"use strict";
"use strict";
(function (window) {
  var CSS_ID = "gb-docs-authoring-css";
  var panel = null;

  function article() {
    return document.querySelector("article[contenteditable]");
  }
  function save() {
    var a = article();
    if (!a) return;
    if (typeof scheduleSave === "function") scheduleSave(a.dataset.docId, a.innerHTML);
    if (typeof updatePageCount === "function") updatePageCount();
  }
  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "article.docs-doc-view table.docs-table{border-collapse:collapse;margin:0.8em 0;width:100%;}",
      "article.docs-doc-view table.docs-table td,article.docs-doc-view table.docs-table th{",
      "border:1px solid var(--id-line);padding:6px 10px;min-width:60px;font-size: var(--id-text-sm);vertical-align:top;}",
      "article.docs-doc-view table.docs-table th{background:var(--id-fill);font-weight:600;}",
      "article.docs-doc-view img.docs-image{max-width:100%;height:auto;border-radius: var(--id-radius-sm);margin:0.5em 0;}",
      "article.docs-doc-view sup.docs-citation{cursor:pointer;color:var(--id-hl-function);font-weight:600;",
      "padding:0 2px;white-space:nowrap;}",
      "article.docs-doc-view .docs-references{margin-top:2em;border-top:1px solid var(--id-line);padding-top:1em;",
      "font-size: var(--id-text-xs);color:var(--id-text);}",
      "article.docs-doc-view .docs-references h4{margin:0 0 0.5em;color:var(--id-ink);font-size: var(--id-text-sm);}",
      "article.docs-doc-view .docs-references ol{margin:0 0 0 1.5em;padding:0;}",
      "article.docs-doc-view .docs-references li{margin:0.3em 0;}",
      "article.docs-doc-view .docs-equation{display:inline-flex;align-items:center;padding:2px 6px;",
      "margin:0 2px;background:var(--id-surface-solid);border-radius: var(--id-radius-sm);font-family:'Cambria Math',Georgia,serif;",
      "font-size:1.05em;color:var(--id-ink);}",
      "article.docs-doc-view .eq-frac{display:inline-flex;flex-direction:column;align-items:center;",
      "vertical-align:middle;margin:0 2px;}",
      "article.docs-doc-view .eq-frac-top{border-bottom:1px solid var(--id-line);padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-frac-bot{padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-sup{font-size:0.7em;vertical-align:super;}",
      "article.docs-doc-view .eq-sub{font-size:0.7em;vertical-align:sub;}",
      "article.docs-doc-view .eq-sqrt{display:inline-flex;align-items:center;margin:0 2px;}",
      "article.docs-doc-view .eq-sqrt-rad{border-top:1px solid var(--id-line);padding:0 2px;}",
      "#gb-refs-panel{position:fixed;top:0;right:0;bottom:0;width:380px;max-width:94vw;",
      "background:var(--id-paper);border-left:1px solid var(--id-line);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:-8px 0 24px color-mix(in srgb, var(--id-overlay) 40%, transparent);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;}",
      "#gb-refs-panel.gref-open{transform:translateX(0);}",
      "#gb-refs-panel .gref-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-line);background:var(--id-surface-solid);}",
      "#gb-refs-panel .gref-title{flex:1;color:var(--id-ink);font-size: var(--id-text-sm);font-weight:600;}",
      "#gb-refs-panel .gref-close{background:none;border:none;color:var(--id-muted);font-size: var(--id-text-2xl);",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-refs-panel .gref-close:hover{color:var(--id-ink);}",
      "#gb-refs-panel .gref-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:10px;}",
      "#gb-refs-panel .gref-empty{color:var(--id-muted);font-size: var(--id-text-xs);text-align:center;padding:24px 8px;}",
      "#gb-refs-panel .gref-item{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);padding:10px 12px;}",
      "#gb-refs-panel .gref-item-top{display:flex;align-items:center;gap:8px;margin-bottom:4px;}",
      "#gb-refs-panel .gref-num{background:var(--id-accent);color:var(--id-on-accent);font-size: var(--id-text-xs);font-weight:600;",
      "min-width:20px;height:20px;border-radius: var(--id-radius-pill);display:inline-flex;align-items:center;",
      "justify-content:center;padding:0 4px;}",
      "#gb-refs-panel .gref-cite{margin-left:auto;background:var(--id-paper);border:1px solid var(--id-line);",
      "color:var(--id-accent-text);border-radius: var(--id-radius-sm);padding:3px 10px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-cite:hover{background:var(--id-fill);}",
      "#gb-refs-panel .gref-meta{color:var(--id-muted);font-size: var(--id-text-xs);line-height:1.5;}",
      "#gb-refs-panel .gref-form{display:flex;flex-direction:column;gap:8px;padding:12px 14px;",
      "border-top:1px solid var(--id-line);}",
      "#gb-refs-panel .gref-form input{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);",
      "color:var(--id-ink);padding:8px 10px;font-size: var(--id-text-xs);}",
      "#gb-refs-panel .gref-form button{background:var(--id-accent);border:none;color:var(--id-on-accent);border-radius: var(--id-radius-sm);",
      "padding:8px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-form button:hover{background:var(--id-hl-function);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  function insertNodeAtCaret(node) {
    var a = article();
    if (!a) return false;
    a.focus();
    var sel = window.getSelection();
    if (sel && sel.rangeCount > 0) {
      var range = sel.getRangeAt(0);
      range.collapse(false);
      range.insertNode(node);
      range.setStartAfter(node);
      range.collapse(true);
      sel.removeAllRanges();
      sel.addRange(range);
    } else {
      a.appendChild(node);
    }
    save();
    return true;
  }

  function buildTable(rows, cols) {
    var table = document.createElement("table");
    table.className = "docs-table";
    table.contentEditable = "false";
    table.dataset.docsTable = "1";
    var thead = document.createElement("thead");
    var htr = document.createElement("tr");
    for (var c = 0; c < cols; c++) {
      var th = document.createElement("th");
      th.contentEditable = "true";
      th.textContent = docsT("docs-table-header-numbered", "Header { $number }", { number: c + 1 });
      htr.appendChild(th);
    }
    thead.appendChild(htr);
    table.appendChild(thead);
    var tbody = document.createElement("tbody");
    for (var r = 0; r < rows; r++) {
      var tr = document.createElement("tr");
      for (var c2 = 0; c2 < cols; c2++) {
        var td = document.createElement("td");
        td.contentEditable = "true";
        td.innerHTML = "&nbsp;";
        tr.appendChild(td);
      }
      tbody.appendChild(tr);
    }
    table.appendChild(tbody);
    return table;
  }

  var TABLE_ROWS_MIN = 1;
  var TABLE_ROWS_MAX = 12;
  var TABLE_COLS_MIN = 1;
  var TABLE_COLS_MAX = 8;

  function tableDimension(raw, min, max) {
    var text = String(raw == null ? "" : raw).trim();
    if (!/^\d+$/.test(text)) return null;
    var value = Number(text);
    if (!Number.isSafeInteger(value) || value < min || value > max) return null;
    return value;
  }

  function tableValidation(rawRows, rawCols) {
    var rows = tableDimension(rawRows, TABLE_ROWS_MIN, TABLE_ROWS_MAX);
    var cols = tableDimension(rawCols, TABLE_COLS_MIN, TABLE_COLS_MAX);
    if (rows !== null && cols !== null) return { field: null, message: "", rows: rows, cols: cols };
    var rowsBad = rows === null;
    var colsBad = cols === null;
    var rowsEmpty = String(rawRows == null ? "" : rawRows).trim() === "";
    var colsEmpty = String(rawCols == null ? "" : rawCols).trim() === "";
    var message;
    var field = rowsBad ? "rows" : "columns";
    if (rowsEmpty && colsEmpty) {
      message = docsT("docs-table-error-required", "Enter a whole number for both rows and columns.");
    } else if (rowsBad && colsBad) {
      message = docsT("docs-table-error-both", "Rows must be 1–12 and columns 1–8, as whole numbers.");
    } else if (rowsBad) {
      message = docsT("docs-table-error-rows", "Rows must be a whole number from 1 to 12.");
    } else {
      message = docsT("docs-table-error-columns", "Columns must be a whole number from 1 to 8.");
    }
    return { field: field, message: message, rows: rows, cols: cols };
  }

  function setTableError(result) {
    var box = document.getElementById("tbl-error");
    var rows = document.getElementById("tbl-rows");
    var cols = document.getElementById("tbl-cols");
    if (!box) return;
    if (result) {
      box.textContent = result.message;
      box.removeAttribute("hidden");
      if (rows) rows.setAttribute("aria-invalid", result.field === "rows" ? "true" : "false");
      if (cols) cols.setAttribute("aria-invalid", result.field === "columns" ? "true" : "false");
      var target = result.field === "columns" ? cols : rows;
      if (target && typeof target.focus === "function") target.focus();
      return;
    }
    box.textContent = "";
    box.setAttribute("hidden", "");
    if (rows) rows.setAttribute("aria-invalid", "false");
    if (cols) cols.setAttribute("aria-invalid", "false");
  }

  function insertTable(rows, cols) {
    var rowCount = tableDimension(rows, TABLE_ROWS_MIN, TABLE_ROWS_MAX);
    var colCount = tableDimension(cols, TABLE_COLS_MIN, TABLE_COLS_MAX);
    if (rowCount === null || colCount === null) return false;
    return insertNodeAtCaret(buildTable(rowCount, colCount));
  }

  function tableSelectionRange() {
    var selection = window.getSelection ? window.getSelection() : null;
    if (!selection || !selection.rangeCount || typeof selection.getRangeAt !== "function") return null;
    var range = selection.getRangeAt(0);
    return range && typeof range.cloneRange === "function" ? range.cloneRange() : null;
  }

  function restoreTableSelection(range) {
    if (!range) return;
    var selection = window.getSelection ? window.getSelection() : null;
    if (!selection) return;
    if (typeof selection.removeAllRanges === "function") selection.removeAllRanges();
    if (typeof selection.addRange === "function") selection.addRange(range);
  }

  function tableDialogFocusables(dialog) {
    return Array.prototype.slice.call(
      dialog.querySelectorAll("button,input,select,textarea")
    ).filter(function (node) { return !node.disabled; });
  }

  var tableDialogActive = null;

  function openTableModal() {
    if (typeof tableDialogActive === "function") tableDialogActive();
    var host = document.getElementById("docs-modal-container");
    if (!host) return;
    var returnFocus = document.activeElement || null;
    var savedRange = tableSelectionRange();
    host.innerHTML = [
      '<div class="docs-modal" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
      '<div id="tbl-dialog" role="dialog" aria-modal="true" aria-labelledby="tbl-dialog-title" style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:420px;max-width:90vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;">',
      '<h3 id="tbl-dialog-title" style="margin:0;font-size: var(--id-text-base);">' + esc(docsT("docs-table-insert-title", "Insert table")) + '</h3>',
      '<div style="display:flex;gap:14px;">',
      '<label style="flex:1;font-size: var(--id-text-xs);color:var(--id-muted);">' + esc(docsT("docs-table-rows", "Rows")) + '<input id="tbl-rows" type="number" step="1" inputmode="numeric" min="1" max="12" value="3" aria-describedby="tbl-bounds tbl-error" aria-invalid="false" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<label style="flex:1;font-size: var(--id-text-xs);color:var(--id-muted);">' + esc(docsT("docs-table-columns", "Columns")) + '<input id="tbl-cols" type="number" step="1" inputmode="numeric" min="1" max="8" value="3" aria-describedby="tbl-bounds tbl-error" aria-invalid="false" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '</div>',
      '<p id="tbl-bounds" style="margin:0;font-size: var(--id-text-xs);color:var(--id-muted);">' + esc(docsT("docs-table-bounds", "Body rows 1–12 (a header row is added automatically) · Columns 1–8")) + '</p>',
      '<p id="tbl-error" role="status" aria-live="polite" hidden style="margin:0;font-size: var(--id-text-xs);color:var(--id-danger-text);"></p>',
      '<div style="display:flex;gap:8px;justify-content:flex-end;">',
      '<button type="button" id="tbl-cancel" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">' + esc(docsT("docs-tables-cancel", "Cancel")) + '</button>',
      '<button type="button" id="tbl-apply" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">' + esc(docsT("docs-table-insert", "Insert")) + '</button>',
      '</div></div></div>'
    ].join("");
    var dialog = document.getElementById("tbl-dialog");

    function closeTableDialog() {
      if (typeof document.removeEventListener === "function") {
        document.removeEventListener("keydown", onTableDialogKey, true);
      }
      if (tableDialogActive === closeTableDialog) tableDialogActive = null;
      host.innerHTML = "";
      restoreTableSelection(savedRange);
      savedRange = null;
      if (returnFocus && typeof returnFocus.focus === "function") returnFocus.focus();
      returnFocus = null;
    }

    function onTableDialogKey(event) {
      if (!event) return;
      var key = String(event.key || "");
      if (key === "Escape") {
        if (typeof event.preventDefault === "function") event.preventDefault();
        if (typeof event.stopPropagation === "function") event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") event.stopImmediatePropagation();
        closeTableDialog();
        return;
      }
      if (key !== "Tab" || !dialog) return;
      var list = tableDialogFocusables(dialog);
      if (!list.length) return;
      var index = list.indexOf(document.activeElement);
      var next = event.shiftKey
        ? (index <= 0 ? list.length - 1 : index - 1)
        : (index < 0 || index === list.length - 1 ? 0 : index + 1);
      if (typeof event.preventDefault === "function") event.preventDefault();
      list[next].focus();
    }

    if (typeof document.addEventListener === "function") {
      document.addEventListener("keydown", onTableDialogKey, true);
    }
    tableDialogActive = closeTableDialog;
    document.getElementById("tbl-cancel").onclick = closeTableDialog;
    document.getElementById("tbl-apply").onclick = function () {
      var rowsInput = document.getElementById("tbl-rows");
      var colsInput = document.getElementById("tbl-cols");
      if (!rowsInput || !colsInput) return;
      var result = tableValidation(rowsInput.value, colsInput.value);
      if (result.message) {
        setTableError(result);
        return;
      }
      setTableError(null);
      closeTableDialog();
      insertTable(result.rows, result.cols);
    };
    var firstFocus = dialog ? tableDialogFocusables(dialog)[0] : null;
    if (firstFocus && typeof firstFocus.focus === "function") firstFocus.focus();
  }

  function insertImage(url, alt) {
    if (!url) return;
    var img = document.createElement("img");
    img.className = "docs-image";
    img.src = url;
    img.alt = alt || "";
    img.contentEditable = "false";
    insertNodeAtCaret(img);
  }

  function openImageModal() {
    var host = document.getElementById("docs-modal-container");
    if (!host) return;
    host.innerHTML = [
      '<div class="docs-modal" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
      '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:460px;max-width:90vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;">',
      '<h3 style="margin:0;font-size: var(--id-text-base);">Insert image</h3>',
      '<label style="font-size: var(--id-text-xs);color:var(--id-muted);">Image URL<input id="img-url" type="text" placeholder="https://…" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<label style="font-size: var(--id-text-xs);color:var(--id-muted);">Alt text<input id="img-alt" type="text" placeholder="Describe the image" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<div style="display:flex;gap:8px;justify-content:flex-end;">',
      '<button type="button" id="img-cancel" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">Cancel</button>',
      '<button type="button" id="img-apply" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">Insert</button>',
      '</div></div></div>'
    ].join("");
    document.getElementById("img-cancel").onclick = function () { host.innerHTML = ""; };
    document.getElementById("img-apply").onclick = function () {
      var url = document.getElementById("img-url").value.trim();
      var alt = document.getElementById("img-alt").value.trim();
      host.innerHTML = "";
      insertImage(url, alt);
    };
  }


  ensureCss();
  function insertLink() {
    var a = article();
    if (!a) return;
    a.focus();
    var question = window.gbT ? window.gbT("docs-link-url-prompt", "Link address (URL):") : "Link address (URL):";
    var asked = (window.GBModal && typeof window.GBModal.prompt === "function")
      ? window.GBModal.prompt(question, "https://")
      : Promise.resolve(null);
    asked.then(function (url) {
      if (!url || url === "https://") return;
      var selection = window.getSelection ? String(window.getSelection()) : "";
      if (selection.trim()) {
        gbFormat("createLink", url);
      } else {
        gbFormat("insertHTML", '<a href="' + esc(url) + '">' + esc(url) + "</a>");
      }
      save();
    });
  }

  window.DocsAuthoringCore = { ensureCss: ensureCss, insertNodeAtCaret: insertNodeAtCaret, insertTable: insertTable, openTableModal: openTableModal, insertImage: insertImage, openImageModal: openImageModal, insertLink: insertLink };
})(window);
