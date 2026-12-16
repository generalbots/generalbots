"use strict";
"use strict";
(function (window) {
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
    if (window.DocsAuthoringCss && typeof window.DocsAuthoringCss.ensureCss === "function") {
      window.DocsAuthoringCss.ensureCss();
    }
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

  // #3799 — the document, the inserted element and the reason a value is
  // refused belong on the first screen. These helpers describe the task, and
  // the shared Office shell supplies the labels, validation and 44px controls.
  function docsTaskShell() {
    return window.GBOfficeTaskDialog && typeof window.GBOfficeTaskDialog.open === "function"
      ? window.GBOfficeTaskDialog : null;
  }

  function docsTaskName() {
    var title = document.getElementById("docTitle");
    var name = title && typeof title.value === "string" ? title.value.trim() : "";
    var a = article();
    if (!name && a && a.dataset && a.dataset.title) name = String(a.dataset.title).trim();
    return name || docsT("docs-untitled", "Untitled Document");
  }

  function docsTaskSelection() {
    var selection = window.getSelection ? window.getSelection() : null;
    if (!selection) return "";
    return String(selection).replace(/\s+/g, " ").trim();
  }

  function docsTaskUrl(value, allowContact) {
    var text = String(value || "").trim();
    if (!text) return false;
    if (/^https?:\/\/[^\s]+$/i.test(text)) return true;
    return !!allowContact && /^(mailto|tel):[^\s]+$/i.test(text);
  }

  function openImageTask() {
    var shell = docsTaskShell();
    if (!shell) return null;
    var savedRange = tableSelectionRange();
    return shell.open({
      id: "docs-image",
      title: docsT("docs-image-title", "Insert image"),
      description: docsT(
        "docs-image-description",
        "The image is inserted at the cursor in “{ $name }”.",
        { name: docsTaskName() }
      ),
      fields: [
        {
          name: "url",
          label: docsT("docs-image-url-field", "Image address"),
          type: "url",
          placeholder: "https://…",
          inputmode: "url",
          required: true
        },
        {
          name: "alt",
          label: docsT("docs-image-alt-field", "Alt text"),
          required: true,
          hint: docsT("docs-image-alt-hint", "Describe the image for people who cannot see it.")
        }
      ],
      confirmLabel: docsT("docs-image-insert", "Insert image"),
      cancelLabel: docsT("modal-cancel", "Cancel"),
      validate: function (values) {
        var problems = {};
        if (!docsTaskUrl(values.url, false)) {
          problems.url = docsT("docs-image-invalid-url", "Enter an address starting with https:// or http://.");
        }
        if (!String(values.alt || "").trim()) {
          problems.alt = docsT("docs-image-alt-required", "Describe the image in a few words.");
        }
        return Object.keys(problems).length ? problems : null;
      }
    }).then(function (result) {
      if (!result) return false;
      restoreTableSelection(savedRange);
      insertImage(String(result.values.url).trim(), String(result.values.alt).trim());
      return true;
    });
  }

  function openImageModalLegacy() {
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

  function openImageModal() {
    var task = openImageTask();
    if (task) return task;
    return openImageModalLegacy();
  }

  function openLinkTask() {
    var shell = docsTaskShell();
    if (!shell) return null;
    var a = article();
    if (!a) return Promise.resolve(false);
    a.focus();
    var savedRange = tableSelectionRange();
    var selected = docsTaskSelection();
    return shell.open({
      id: "docs-link",
      title: docsT("docs-link-title", "Insert link"),
      description: selected
        ? docsT("docs-link-selected", "The link is applied to “{ $text }”.", { text: selected })
        : docsT("docs-link-description", "The link is inserted at the cursor."),
      fields: [
        {
          name: "url",
          label: docsT("docs-link-url-field", "Link address"),
          type: "url",
          placeholder: "https://…",
          inputmode: "url",
          required: true
        },
        {
          name: "text",
          label: docsT("docs-link-text-field", "Text to display"),
          value: selected,
          hint: docsT("docs-link-text-hint", "Leave empty to show the address itself.")
        }
      ],
      confirmLabel: docsT("docs-link-insert", "Insert link"),
      cancelLabel: docsT("modal-cancel", "Cancel"),
      validate: function (values) {
        if (!docsTaskUrl(values.url, true)) {
          return { url: docsT("docs-link-invalid", "Enter an address starting with https://, http://, mailto: or tel:.") };
        }
        return null;
      }
    }).then(function (result) {
      if (!result) return false;
      restoreTableSelection(savedRange);
      var url = String(result.values.url).trim();
      var label = String(result.values.text || "").trim() || selected || url;
      gbFormat("insertHTML", '<a href="' + esc(url) + '">' + esc(label) + "</a>");
      save();
      return true;
    });
  }

  ensureCss();
  function insertLink() {
    var task = openLinkTask();
    if (task) return task;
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
