"use strict";
(function () {
  const DEFAULT_ROW_HEIGHT = 24;
  let layer = null;
  const cursors = new Map();
  const selections = new Map();
  const typing = new Map();
  let onlineUsers = [];

  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params) || fallback; } catch (_) { text = fallback; }
    } else if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key, params);
      if (value && value !== key) text = value;
    }
    if (params) Object.keys(params).forEach(function (name) {
      text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
    });
    return text;
  }

  function activeWorksheet() {
    try {
      var inst = window.SheetDefaults && typeof window.SheetDefaults.getActiveSheetInstance === "function"
        ? window.SheetDefaults.getActiveSheetInstance() : null;
      if (inst && typeof inst.worksheetIndex === "number") return Math.max(0, Math.floor(inst.worksheetIndex));
      if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") return window.SheetCore.wsIndex();
    } catch (_) { /* fall through to the default worksheet */ }
    return 0;
  }

  function grid() {
    if (window.SheetVirtualGrid) return window.SheetVirtualGrid;
    return null;
  }

  function rowHeight() {
    const g = grid();
    if (g && g.bodyInner) {
      const cell = g.bodyInner.querySelector(".vg-cell");
      if (cell) {
        const h = parseFloat(cell.style.height);
        if (!isNaN(h) && h > 0) return h;
      }
    }
    return DEFAULT_ROW_HEIGHT;
  }

  function colXOf(c) {
    const g = grid();
    if (g && g.colXOf) return g.colXOf(c);
    return 48 + c * 96;
  }

  function colWidthOf(c) {
    const g = grid();
    if (g && g.colWidthOf) return g.colWidthOf(c);
    return 96;
  }

  function ensureLayer() {
    const g = grid();
    if (!g || !g.bodyInner) return null;
    if (layer && layer.parentNode === g.bodyInner) return layer;
    cursors.clear();
    selections.clear();
    typing.clear();
    layer = document.createElement("div");
    layer.className = "cursor-indicators";
    layer.setAttribute("aria-hidden", "true");
    layer.style.cssText =
      "position:absolute;top:0;left:0;width:100%;height:100%;pointer-events:none;z-index:20;";
    g.bodyInner.appendChild(layer);
    return layer;
  }

  function placeCursor(userId, name, color, row, col) {
    const host = ensureLayer();
    if (!host) return;
    removeCursor(userId);

    const border = document.createElement("div");
    border.className = "ss-remote-cursor";
    border.dataset.userId = userId;
    border.setAttribute("aria-hidden", "true");
    border.style.cssText=
      "position:absolute;box-sizing:border-box;border:2px solid " + color + ";" +
      "border-radius:2px;pointer-events:none;";
    border.style.left = colXOf(col) + "px";
    border.style.top = (row * rowHeight()) + "px";
    border.style.width = colWidthOf(col) + "px";
    border.style.height = rowHeight() + "px";

    const tag = document.createElement("div");
    tag.className = "ss-remote-cursor-tag";
    tag.setAttribute("aria-hidden", "true");
    tag.textContent = name;
    tag.style.cssText =
      "position:absolute;left:0;top:-16px;padding:1px 6px;font-size: var(--id-text-xs);line-height:14px;" +
      "font-weight:600;color:var(--id-surface-solid);background:" + color + ";border-radius:3px 3px 3px 0;" +
      "white-space:nowrap;pointer-events:none;box-shadow:0 1px 2px color-mix(in srgb, var(--id-ink) 40%, transparent);";
    border.appendChild(tag);

    host.appendChild(border);
    cursors.set(userId, { el: border, row: row, col: col });
  }

  function removeCursor(userId) {
    const c = cursors.get(userId);
    if (c && c.el && c.el.parentNode) c.el.parentNode.removeChild(c.el);
    cursors.delete(userId);
  }

  function removeSelection(userId) {
    const s = selections.get(userId);
    if (s && s.el && s.el.parentNode) s.el.parentNode.removeChild(s.el);
    selections.delete(userId);
  }

  function placeSelection(userId, name, color, sel) {
    const host = ensureLayer();
    if (!host) return;
    removeSelection(userId);
    if (typeof sel.worksheet_index === "number" && sel.worksheet_index !== activeWorksheet()) return;
    const startRow = Math.min(sel.start_row, sel.end_row);
    const endRow = Math.max(sel.start_row, sel.end_row);
    const startCol = Math.min(sel.start_col, sel.end_col);
    const endCol = Math.max(sel.start_col, sel.end_col);
    if (startRow === endRow && startCol === endCol) {
      placeCursor(userId, name, color, startRow, startCol);
      return;
    }
    removeCursor(userId);
    const box = document.createElement("div");
    box.className = "ss-remote-selection";
    box.dataset.userId = userId;
    box.setAttribute("aria-hidden", "true");
    box.style.cssText =
      "position:absolute;box-sizing:border-box;border:1px solid " + color + ";" +
      "background:" + color + ";opacity:0.16;border-radius:2px;pointer-events:none;z-index:19;";
    box.style.left = colXOf(startCol) + "px";
    box.style.top = (startRow * rowHeight()) + "px";
    box.style.width = (colXOf(endCol) + colWidthOf(endCol) - colXOf(startCol)) + "px";
    box.style.height = ((endRow - startRow + 1) * rowHeight()) + "px";
    const tag = document.createElement("div");
    tag.className = "ss-remote-cursor-tag";
    tag.setAttribute("aria-hidden", "true");
    tag.textContent = name;
    tag.style.cssText =
      "position:absolute;left:0;top:-16px;padding:1px 6px;font-size: var(--id-text-xs);line-height:14px;" +
      "font-weight:600;color:var(--id-surface-solid);background:" + color + ";border-radius:3px 3px 3px 0;" +
      "white-space:nowrap;pointer-events:none;box-shadow:0 1px 2px color-mix(in srgb, var(--id-ink) 40%, transparent);";
    box.appendChild(tag);
    host.appendChild(box);
    const wsIndex = typeof sel.worksheet_index === "number" ? sel.worksheet_index : null;
    selections.set(userId, { el: box, startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol, worksheetIndex: wsIndex });
  }

  function showTyping(userId, name, color, row, col) {
    const host = ensureLayer();
    if (!host) return;
    clearTyping(userId);

    const pill = document.createElement("div");
    pill.className = "ss-remote-typing";
    pill.dataset.userId = userId;
    pill.setAttribute("aria-hidden", "true");
    pill.textContent = tr("collab-typing-one", "{ $name } is typing…", { name: name });
    pill.style.cssText =
      "position:absolute;padding:2px 8px;font-size: var(--id-text-xs);line-height:16px;font-style:italic;" +
      "color:var(--sheet-fg, var(--id-gray-100));background:" + color + ";border-radius: var(--id-radius-pill);white-space:nowrap;" +
      "pointer-events:none;box-shadow:0 2px 6px color-mix(in srgb, var(--id-ink) 45%, transparent);";
    pill.style.left = colXOf(col) + "px";
    pill.style.top = (row * rowHeight() + rowHeight() + 2) + "px";

    host.appendChild(pill);
    typing.set(userId, { el: pill });
  }

  function clearTyping(userId) {
    const t = typing.get(userId);
    if (t && t.el && t.el.parentNode) t.el.parentNode.removeChild(t.el);
    typing.delete(userId);
  }

  function resolveCell(msg) {
    if (msg.row !== undefined && msg.col !== undefined) {
      return { row: msg.row, col: msg.col };
    }
    if (msg.position !== undefined) {
      const g = grid();
      const cols = (g && g.totalCols) || 16384;
      return { row: Math.floor(msg.position / cols), col: msg.position % cols };
    }
    return null;
  }

  function cursorAtSelectionEnd(sel, cell, msg) {
    if (!sel) return false;
    if (typeof sel.worksheetIndex === "number" && typeof msg.worksheet_index === "number" &&
        sel.worksheetIndex !== msg.worksheet_index) return false;
    return cell.row === sel.endRow && cell.col === sel.endCol;
  }

  window.SheetPresence = {
    cursor: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.cursorAllowed(A.current())) { removeCursor(msg.user_id); return; }
      const cell = resolveCell(msg);
      if (!cell) {
        removeCursor(msg.user_id);
        removeSelection(msg.user_id);
        return;
      }
      if (cursorAtSelectionEnd(selections.get(msg.user_id), cell, msg)) return;
      const name = msg.user_name || msg.user_id || "User";
      const color = msg.user_color || "var(--id-accent)";
      removeSelection(msg.user_id);
      placeCursor(msg.user_id, name, color, cell.row, cell.col);
    },

    selection: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.selectionAllowed(A.current())) { removeSelection(msg.user_id); return; }
      let sel = msg.value !== undefined ? msg.value : msg.content;
      if (typeof sel === "string") {
        try { sel = JSON.parse(sel); } catch (_) { sel = null; }
      }
      if (!sel || typeof sel !== "object" ||
          typeof sel.start_row !== "number" || typeof sel.start_col !== "number" ||
          typeof sel.end_row !== "number" || typeof sel.end_col !== "number") {
        removeSelection(msg.user_id);
        return;
      }
      const name = msg.user_name || msg.user_id || "User";
      const color = msg.user_color || "var(--id-accent)";
      if (typeof sel.worksheet_index !== "number" && typeof msg.worksheet_index === "number") {
        sel = Object.assign({}, sel, { worksheet_index: msg.worksheet_index });
      }
      placeSelection(msg.user_id, name, color, sel);
    },

    typing: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.typingAllowed(A.current())) { clearTyping(msg.user_id); return; }
      const cell = resolveCell(msg);
      if (!cell) return;
      const name = msg.user_name || msg.user_id || "User";
      const color = msg.user_color || "var(--id-accent)";
      showTyping(msg.user_id, name, color, cell.row, cell.col);
    },

    clearTyping: clearTyping,

    sync: function (users) {
      const A = window.GBCollabAudience;
      const safe = A ? A.visibleUsers(A.current(), users || []) : (users || []);
      onlineUsers = safe;
      const active = new Set(safe.map(function (u) { return u.user_id; }));
      cursors.forEach(function (_, id) { if (!active.has(id)) removeCursor(id); });
      selections.forEach(function (_, id) { if (!active.has(id)) removeSelection(id); });
      typing.forEach(function (_, id) { if (!active.has(id)) clearTyping(id); });
    },

    list: function () {
      return onlineUsers.slice();
    },

    follow: function (userId) {
      const A = window.GBCollabAudience;
      if (A && !A.followAllowed(A.current())) return;
      const entry = cursors.get(userId) || selections.get(userId);
      if (!entry) return;
      const row = entry.row !== undefined ? entry.row : entry.startRow;
      const col = entry.col !== undefined ? entry.col : entry.startCol;
      if (typeof row !== "number" || typeof col !== "number") return;
      const g = grid();
      if (g && typeof g.ensureVisible === "function") g.ensureVisible(row, col);
      else if (g && typeof g.selectCell === "function") g.selectCell(row, col, true);
    },

    activeWorksheet: activeWorksheet,

    clearAll: function () {
      cursors.forEach(function (_, id) { removeCursor(id); });
      selections.forEach(function (_, id) { removeSelection(id); });
      typing.forEach(function (_, id) { clearTyping(id); });
      onlineUsers = [];
    }
  };

  if (document.addEventListener) {
    document.addEventListener("gb-sheet-selection", function (event) {
      var collab = window.GBCollab;
      var sel = event && event.detail;
      if (!collab || !sel || typeof collab.isConnected !== "function" || !collab.isConnected()) return;
      const ws = activeWorksheet();
      if (sel.startRow === sel.endRow && sel.startCol === sel.endCol) {
        collab.send("cursor", { row: sel.startRow, col: sel.startCol, worksheet_index: ws });
        return;
      }
      collab.send("selection", {
        row: sel.startRow,
        col: sel.startCol,
        worksheet_index: ws,
        value: JSON.stringify({
          start_row: sel.startRow,
          start_col: sel.startCol,
          end_row: sel.endRow,
          end_col: sel.endCol,
          worksheet_index: ws
        })
      });
    });
  }
})();
