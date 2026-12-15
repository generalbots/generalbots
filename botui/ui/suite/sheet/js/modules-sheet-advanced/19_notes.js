"use strict";

(function () {
  let menu = null;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function currentSheetId() {
    if (window.SheetCore && window.SheetCore.currentSheetId) return window.SheetCore.currentSheetId();
    return window.__SHEET_INITIAL_ID || "current";
  }

  function wsIndex() {
    if (window.SheetCore && window.SheetCore.wsIndex) return window.SheetCore.wsIndex();
    try {
      const v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function colName(idx) {
    let n = idx + 1;
    let s = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

  function t(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    let text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (p) {
        text = text.replace(new RegExp("\\{" + p + "\\}", "g"), params[p]);
      });
    }
    return text;
  }

  function saveNote(target, note) {
    let request;
    try {
      request = fetch("/api/sheet/note", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: target.id,
          worksheet_index: target.index,
          row: target.row,
          col: target.col,
          note: note,
        }),
      });
    } catch (error) {
      return Promise.resolve({ ok: false, offline: true, status: 0, error: String(error && error.message || "") });
    }
    return Promise.resolve(request).then(function (r) {
      if (!r || r.ok === false) {
        return readError(r).then(function (error) {
          return { ok: false, status: r && r.status ? r.status : 0, error: error };
        });
      }
      return { ok: true, status: r.status || 200 };
    }).catch(function (error) {
      return { ok: false, offline: true, status: 0, error: String(error && error.message || "") };
    });
  }

  // An HTTP error body is still JSON; a rejected write must never be mistaken
  // for success (#3794). Failures keep the previous note in place.
  function readError(response) {
    if (!response || typeof response.json !== "function") return Promise.resolve("");
    return Promise.resolve(response.json()).then(function (body) {
      return body && typeof body.error === "string" ? body.error : "";
    }).catch(function () { return ""; });
  }

  function showMessage(message, title) {
    try {
      if (window.GBModal && typeof window.GBModal.alert === "function") {
        window.GBModal.alert(message, title);
        return;
      }
    } catch (_) { /* fall through to the native alert */ }
    try {
      if (typeof window.alert === "function") window.alert(message);
    } catch (_) { /* nothing else can report the failure */ }
  }

  async function askNote(message, value, options) {
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
      try {
        return await window.GBModal.prompt(message, value, options);
      } catch (_) { /* fall back to the browser prompt below */ }
    }
    if (typeof window.prompt === "function") return window.prompt(message, value);
    return null;
  }

  // Capture the originating workbook, worksheet and cell before the dialog
  // opens so a switch during entry or save cannot write to another window.
  function noteTarget(row, col) {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets) return null;
    const index = wsIndex();
    const worksheet = sheet.worksheets[index];
    if (!worksheet) return null;
    return {
      instance: sheet,
      id: sheet.id || currentSheetId(),
      index: index,
      worksheet: worksheet,
      row: row,
      col: col,
      ref: cellRef(row, col),
    };
  }

  function isCurrentTarget(target) {
    const sheet = window.__LOADED_SHEET;
    return !!target && sheet === target.instance &&
      !!sheet.worksheets &&
      sheet.worksheets[target.index] === target.worksheet &&
      wsIndex() === target.index;
  }

  function openNoteTask(target, existing) {
    if (!window.GBOfficeTaskDialog || typeof window.GBOfficeTaskDialog.open !== "function") return null;
    return window.GBOfficeTaskDialog.open({
      id: "sheet-note-" + target.row + "-" + target.col,
      title: t("sheet-note-dialog-title", "Note on {ref}", { ref: target.ref }),
      description: t(
        "sheet-note-description",
        "The note is attached to {ref} and is visible to everyone who can open this spreadsheet.",
        { ref: target.ref },
      ),
      fields: [{
        name: "note",
        label: t("sheet-note-field", "Note"),
        type: "textarea",
        value: existing,
        hint: t("sheet-note-hint", "Keep it short. Use Clear note from the cell menu to remove it."),
      }],
      confirmLabel: t("sheet-note-save", "Save note"),
      cancelLabel: t("modal-cancel", "Cancel"),
      validate: function (values) {
        if (String(values.note == null ? "" : values.note).trim()) return null;
        return { note: t("sheet-note-required", "Enter a note, or use Clear note to remove it.") };
      },
      onConfirm: function (values, notice) {
        const next = String(values.note == null ? "" : values.note).trim();
        if (!isCurrentTarget(target)) return true;
        return saveNote(target, next).then(function (result) {
          if (!result || result.ok !== true) {
            notice.setError(
              result && result.offline
                ? t("sheet-note-offline", "You are offline. The note was not saved.")
                : t("sheet-note-error", "The note could not be saved. Try again."),
            );
            return false;
          }
          applyLocalNote(target, next);
          return true;
        }, function () {
          notice.setError(t("sheet-note-error", "The note could not be saved. Try again."));
          return false;
        });
      },
    });
  }

  function applyLocalNote(target, note) {
    const stored = note ? note : "";
    const g = grid();
    const isCurrent = !!g && window.__LOADED_SHEET === target.instance && wsIndex() === target.index;
    if (target.worksheet) {
      if (!target.worksheet.data || typeof target.worksheet.data !== "object") {
        target.worksheet.data = {};
      }
      const dataKey = target.row + "," + target.col;
      const base = target.worksheet.data[dataKey] || (isCurrent ? g.cells.get(dataKey) : null) || {};
      const data = Object.assign({}, base);
      data.note = stored;
      data.has_comment = !!note;
      target.worksheet.data[dataKey] = data;
    }
    if (!isCurrent) return;
    const key = target.row + "," + target.col;
    const d = g.cells.get(key) || {};
    d.note = stored;
    d.has_comment = !!note;
    g.cells.set(key, d);
    if (window.SheetCore && window.SheetCore.conditionalRender) window.SheetCore.conditionalRender();
  }

  let noteInFlight = null;

  async function addNote(row, col) {
    const target = noteTarget(row, col);
    if (!target || noteInFlight) return;
    noteInFlight = target;
    try {
      const g = grid();
      const cell = g && g.cells ? g.cells.get(row + "," + col) : null;
      const existing = cell && cell.note ? String(cell.note) : "";
      const task = openNoteTask(target, existing);
      if (task) {
        await task;
        return;
      }
      const raw = await askNote(
        t("sheet-note-prompt", "Add or edit the note for {ref}.", { ref: target.ref }),
        existing,
        {
          title: t("sheet-note-dialog-title", "Note on {ref}", { ref: target.ref }),
          confirmLabel: t("sheet-note-save", "Save note"),
          cancelLabel: t("modal-cancel", "Cancel"),
        },
      );
      if (raw == null) return;
      const next = String(raw).trim();
      if (!next) {
        showMessage(
          t("sheet-note-required", "Enter a note, or use Clear note to remove it."),
          t("sheet-note-dialog-title", "Note on {ref}", { ref: target.ref }),
        );
        return;
      }
      if (!isCurrentTarget(target)) return;
      const result = await saveNote(target, next);
      if (!result || result.ok !== true) {
        showMessage(
          result && result.offline
            ? t("sheet-note-offline", "You are offline. The note was not saved.")
            : t("sheet-note-error", "The note could not be saved. Try again."),
          t("sheet-note-dialog-title", "Note on {ref}", { ref: target.ref }),
        );
        return;
      }
      applyLocalNote(target, next);
    } catch (_) {
      showMessage(
        t("sheet-note-error", "The note could not be saved. Try again."),
        t("sheet-note-dialog-title", "Note on {ref}", { ref: cellRef(row, col) }),
      );
    } finally {
      if (noteInFlight === target) noteInFlight = null;
    }
  }

  async function clearNote(row, col) {
    const target = noteTarget(row, col);
    if (!target || noteInFlight) return;
    noteInFlight = target;
    try {
      const result = await saveNote(target, "");
      if (!result || result.ok !== true) {
        showMessage(
          result && result.offline
            ? t("sheet-note-offline", "You are offline. The note was not removed.")
            : t("sheet-note-clear-error", "The note could not be removed. Try again."),
          t("sheet-note-dialog-title", "Note on {ref}", { ref: target.ref }),
        );
        return;
      }
      applyLocalNote(target, "");
    } catch (_) {
      showMessage(
        t("sheet-note-clear-error", "The note could not be removed. Try again."),
        t("sheet-note-dialog-title", "Note on {ref}", { ref: cellRef(row, col) }),
      );
    } finally {
      if (noteInFlight === target) noteInFlight = null;
    }
  }

  function cellRef(row, col) {
    return colName(col) + (row + 1);
  }

  function resolveSheetId(cb) {
    var inst = window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance
      ? window.SheetDefaults.getActiveSheetInstance() : null;
    var bound = (inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || "";
    cb(bound && bound !== "current" && bound !== "loading" ? bound : null);
  }

  function openCellComments(row, col) {
    if (!window.GBCollabComments) return;
    var ref = cellRef(row, col);
    resolveSheetId(function (id) {
      if (!id || id === "current") {
        if (window.GBModal && window.GBModal.alert) {
          window.GBModal.alert(window.gbT ? window.gbT("sheet-cell-comment-needs-save", "Save the spreadsheet first, then comment on a cell.") : "Save the spreadsheet first, then comment on a cell.");
        }
        return;
      }
      window.GBCollabComments.open({
        resourceType: "sheet:cell",
        resourceId: id + ":" + wsIndex() + ":" + ref,
        title: "Comments on " + ref,
      });
    });
  }

  function openMenu(row, col, e) {
    closeMenu();
    const g = grid();
    if (!g || !g.bodyInner) return;
    const d = g.cells.get(row + "," + col);
    const hasNote = !!(d && (d.note || d.has_comment));
    menu = document.createElement("div");
    menu.className = "ss-cell-menu";
    menu.style.cssText =
      "position:absolute;z-index:70;background:var(--sheet-bg-elevated, var(--id-ink));border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);" +
      "box-shadow:0 8px 24px color-mix(in srgb, var(--id-ink) 40%, transparent);min-width:180px;overflow:hidden;";
    const item = function (label, fn) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.style.cssText =
        "display:block;width:100%;padding:8px 14px;background:none;border:none;color:var(--sheet-fg, var(--id-gray-100));" +
        "text-align:left;font-size: var(--id-text-xs);cursor:pointer;";
      b.addEventListener("mouseover", function () { b.style.background = "var(--sheet-border, #334155)"; });
      b.addEventListener("mouseout", function () { b.style.background = "none"; });
      b.addEventListener("click", function () { closeMenu(); fn(); });
      return b;
    };
    menu.appendChild(item(hasNote ? t("sheet-note-edit", "Edit note…") : t("sheet-note-add", "Add note…"), function () { addNote(row, col); }));
    if (hasNote) menu.appendChild(item(t("sheet-note-clear", "Clear note"), function () { clearNote(row, col); }));
    menu.appendChild(item(t("sheet-note-comment", "Comment…"), function () { openCellComments(row, col); }));
    document.body.appendChild(menu);
    let left = e.clientX;
    let top = e.clientY;
    if (left + 190 > window.innerWidth) left = window.innerWidth - 200;
    if (top + 120 > window.innerHeight) top = window.innerHeight - 130;
    menu.style.left = left + "px";
    menu.style.top = top + "px";
  }

  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }

  function onContextMenu(e) {
    const t = e.target;
    if (!t || !t.classList || !t.classList.contains("vg-cell")) return;
    const r = parseInt(t.dataset.row, 10);
    const c = parseInt(t.dataset.col, 10);
    if (isNaN(r) || isNaN(c)) return;
    e.preventDefault();
    openMenu(r, c, e);
  }

  function onClick(e) {
    const t = e.target;
    if (!t || !t.classList || !t.classList.contains("ss-comment-marker")) return;
    const r = parseInt(t.dataset.row, 10);
    const c = parseInt(t.dataset.col, 10);
    if (isNaN(r) || isNaN(c)) return;
    openCellComments(r, c);
  }

  function wire() {
    const g = grid();
    if (!g || !g.bodyInner) {
      setTimeout(wire, 100);
      return;
    }
    if (g.bodyInner.__notesBound) return;
    g.bodyInner.__notesBound = true;
    g.bodyInner.addEventListener("contextmenu", onContextMenu, true);
    g.bodyInner.addEventListener("click", onClick, true);
    document.addEventListener("pointerdown", function (e) {
      if (menu && !menu.contains(e.target)) closeMenu();
    }, true);
  }

  window.SheetNotes = {
    addNote: addNote,
    clearNote: clearNote,
    wire: wire,
  };

  setTimeout(wire, 0);
})();