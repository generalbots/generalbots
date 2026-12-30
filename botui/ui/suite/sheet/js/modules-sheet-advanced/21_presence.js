"use strict";
(function () {
  const DEFAULT_ROW_HEIGHT = 24, DEFAULT_COL_WIDTH = 96, DEFAULT_HEADER_WIDTH = 48;
  const TAG_STYLE = "position:absolute;left:0;top:-16px;padding:1px 6px;font-size: var(--id-text-xs);line-height:14px;font-weight:600;color:var(--id-surface-solid);background:COLOR;border-radius:3px 3px 3px 0;white-space:nowrap;pointer-events:none;box-shadow:0 1px 2px color-mix(in srgb, var(--id-ink) 40%, transparent);";
  let layer = null;
  const cursors = new Map(), selections = new Map(), typing = new Map();
  const remoteCursors = new Map(), remoteSelections = new Map();
  let onlineUsers = [], followedUserId = null;

  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params) || fallback; } catch (_) { text = fallback; }
    } else if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key, params);
      if (value && value !== key) text = value;
    }
    if (!params) return text;
    Object.keys(params).forEach(function (name) {
      text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
    });
    return text;
  }
  function finiteNumber(value, fallback) {
    var n = typeof value === "number" ? value : Number(value);
    return isFinite(n) ? n : fallback;
  }
  function nonNegativeInt(value, fallback) {
    var n = finiteNumber(value, null);
    return n === null || n < 0 ? fallback : Math.floor(n);
  }
  function helper(owner, name) { return owner && typeof owner[name] === "function" ? owner[name] : null; }
  function callNumber(fn, ctx, arg) { return fn ? finiteNumber(fn.call(ctx, arg), null) : null; }
  function eventWorksheet(event) {
    return event && event.detail && typeof event.detail.index === "number" && isFinite(event.detail.index)
      ? Math.max(0, Math.floor(event.detail.index)) : null;
  }
  function activeWorksheet(event) {
    var fromEvent = eventWorksheet(event), D = window.SheetDefaults;
    if (fromEvent !== null) return fromEvent;
    try {
      var inst = D && typeof D.getActiveSheetInstance === "function" ? D.getActiveSheetInstance() : null;
      if (inst && typeof inst.worksheetIndex === "number") return Math.max(0, Math.floor(inst.worksheetIndex));
      if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") return window.SheetCore.wsIndex();
    } catch (_) { /* fall through to the default worksheet */ }
    return 0;
  }
  function worksheetOf(msg, fallback) {
    return msg && typeof msg.worksheet_index === "number" && isFinite(msg.worksheet_index) &&
      msg.worksheet_index >= 0 ? Math.floor(msg.worksheet_index) : fallback;
  }
  function grid() {
    try {
      var active = window.SheetCore && helper(window.SheetCore, "getGrid") ? window.SheetCore.getGrid() : null;
      if (active) return active;
    } catch (_) { /* fall back to the global grid */ }
    return window.SheetVirtualGrid || null;
  }
  function measuredRowHeight() {
    const g = grid(), cell = g && g.bodyInner && typeof g.bodyInner.querySelector === "function"
      ? g.bodyInner.querySelector(".vg-cell") : null;
    const h = cell && cell.style ? parseFloat(cell.style.height) : NaN;
    return !isNaN(h) && h > 0 ? h : DEFAULT_ROW_HEIGHT;
  }
  function rowHeightOf(r) {
    const g = grid(), D = window.SheetDefaults, C = window.SheetCore;
    var h = callNumber(helper(g, "rowHeightOf") || helper(g, "rowHeight"), g, r);
    if (h === null) h = callNumber(helper(C, "rowHeight"), C, r);
    if (h === null) h = callNumber(helper(D, "rH"), D, r);
    return h === null || h < 0 ? measuredRowHeight() : h;
  }
  function rowTopOf(r) {
    const g = grid(), D = window.SheetDefaults, C = window.SheetCore;
    var top = callNumber(helper(g, "rowTopOf") || helper(g, "rowTop"), g, r);
    if (top === null) top = callNumber(helper(C, "rowTop"), C, r) ?? callNumber(helper(D, "rTop"), D, r);
    return top === null ? r * rowHeightOf(r) : top;
  }
  function colWidthOf(c) {
    const g = grid(), D = window.SheetDefaults, C = window.SheetCore;
    var w = callNumber(helper(g, "colWidthOf") || helper(g, "colWidth"), g, c);
    if (w === null) w = callNumber(helper(C, "colWidth"), C, c) ?? callNumber(helper(D, "colWidth"), D, c);
    return w === null || w < 0 ? DEFAULT_COL_WIDTH : w;
  }
  function headerWidth() {
    const g = grid(), D = window.SheetDefaults;
    var raw = g && typeof g.headerWidth === "number" ? g.headerWidth
      : (D && typeof D.HEADER_WIDTH === "number" ? D.HEADER_WIDTH : null);
    var value = finiteNumber(raw, DEFAULT_HEADER_WIDTH);
    return value >= 0 ? value : DEFAULT_HEADER_WIDTH;
  }
  function colXOf(c) {
    const g = grid(), C = window.SheetCore;
    var x = callNumber(helper(g, "colXOf") || helper(g, "colX"), g, c);
    if (x === null) x = callNumber(helper(C, "colX"), C, c);
    return x === null ? headerWidth() + c * colWidthOf(c) : x;
  }
  function clampCell(row, col) {
    var r = nonNegativeInt(row, null), c = nonNegativeInt(col, null);
    if (r === null || c === null) return null;
    const g = grid();
    if (g && typeof g.totalRows === "number" && g.totalRows > 0) r = Math.min(r, Math.max(0, Math.floor(g.totalRows) - 1));
    if (g && typeof g.totalCols === "number" && g.totalCols > 0) c = Math.min(c, Math.max(0, Math.floor(g.totalCols) - 1));
    return { row: r, col: c };
  }
  function cellRect(row, col) {
    const cell = clampCell(row, col);
    if (!cell) return null;
    const left = colXOf(cell.col), top = rowTopOf(cell.row);
    const width = Math.max(0, colWidthOf(cell.col)), height = Math.max(0, rowHeightOf(cell.row));
    if (!isFinite(left) || !isFinite(top) || !isFinite(width) || !isFinite(height)) return null;
    return { row: cell.row, col: cell.col, left: left, top: top, width: width, height: height };
  }
  function rangeRect(sel) {
    const start = clampCell(sel.startRow, sel.startCol), end = clampCell(sel.endRow, sel.endCol);
    if (!start || !end) return null;
    const startRow = Math.min(start.row, end.row), endRow = Math.max(start.row, end.row);
    const startCol = Math.min(start.col, end.col), endCol = Math.max(start.col, end.col);
    const left = colXOf(startCol), top = rowTopOf(startRow);
    const right = colXOf(endCol) + Math.max(0, colWidthOf(endCol));
    const bottom = rowTopOf(endRow) + Math.max(0, rowHeightOf(endRow));
    const width = Math.max(0, right - left), height = Math.max(0, bottom - top);
    if (!isFinite(left) || !isFinite(top) || !isFinite(width) || !isFinite(height)) return null;
    return { startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol,
      left: left, top: top, width: width, height: height };
  }
  function ensureLayer() {
    const g = grid();
    if (!g || !g.bodyInner) return null;
    if (layer && layer.parentNode === g.bodyInner) return layer;
    cursors.clear(); selections.clear(); typing.clear();
    layer = document.createElement("div");
    layer.className = "cursor-indicators";
    layer.setAttribute("aria-hidden", "true");
    layer.style.cssText =
      "position:absolute;top:0;left:0;width:100%;height:100%;pointer-events:none;z-index:20;";
    g.bodyInner.appendChild(layer);
    return layer;
  }
  function makeTag(name, color) {
    const tag = document.createElement("div");
    tag.className = "ss-remote-cursor-tag";
    tag.setAttribute("aria-hidden", "true");
    tag.textContent = name;
    tag.style.cssText = TAG_STYLE.replace("COLOR", color);
    return tag;
  }
  function placeCursor(userId, name, color, row, col, worksheetIndex) {
    const host = ensureLayer(), rect = host ? cellRect(row, col) : null;
    if (!host) return;
    if (!rect || rect.width <= 0 || rect.height <= 0) { removeCursor(userId); return; }
    removeCursor(userId);
    const border = document.createElement("div");
    border.className = "ss-remote-cursor";
    border.dataset.userId = userId;
    if (typeof worksheetIndex === "number") border.dataset.worksheetIndex = String(worksheetIndex);
    border.setAttribute("aria-hidden", "true");
    border.style.cssText = "position:absolute;box-sizing:border-box;border:2px solid " + color +
      ";border-radius:2px;pointer-events:none;";
    border.style.left = rect.left + "px"; border.style.top = rect.top + "px";
    border.style.width = rect.width + "px"; border.style.height = rect.height + "px";
    border.appendChild(makeTag(name, color));
    host.appendChild(border);
    cursors.set(userId, { el: border, row: rect.row, col: rect.col,
      worksheetIndex: typeof worksheetIndex === "number" ? worksheetIndex : null });
  }
  function removeCursor(userId) {
    const c = cursors.get(userId);
    if (c && c.el && c.el.parentNode) c.el.parentNode.removeChild(c.el); cursors.delete(userId);
  }
  function removeSelection(userId) {
    const s = selections.get(userId);
    if (s && s.el && s.el.parentNode) s.el.parentNode.removeChild(s.el); selections.delete(userId);
  }
  function paintSelection(userId, state) {
    const host = ensureLayer(), rect = host ? rangeRect(state) : null;
    if (!host) return;
    if (!rect || rect.width <= 0 || rect.height <= 0) { removeSelection(userId); return; }
    removeSelection(userId); removeCursor(userId);
    const box = document.createElement("div");
    box.className = "ss-remote-selection";
    box.dataset.userId = userId;
    if (typeof state.worksheetIndex === "number") box.dataset.worksheetIndex = String(state.worksheetIndex);
    box.setAttribute("aria-hidden", "true");
    box.style.cssText = "position:absolute;box-sizing:border-box;border:1px solid " + state.color +
      ";background:" + state.color + ";opacity:0.16;border-radius:2px;pointer-events:none;z-index:19;";
    box.style.left = rect.left + "px"; box.style.top = rect.top + "px";
    box.style.width = rect.width + "px"; box.style.height = rect.height + "px";
    box.appendChild(makeTag(state.name, state.color));
    host.appendChild(box);
    selections.set(userId, { el: box, startRow: rect.startRow, startCol: rect.startCol,
      endRow: rect.endRow, endCol: rect.endCol,
      worksheetIndex: typeof state.worksheetIndex === "number" ? state.worksheetIndex : null });
  }
  function renderUser(userId, active) {
    removeCursor(userId); removeSelection(userId);
    const sel = remoteSelections.get(userId);
    if (sel && sel.worksheetIndex === active) {
      if (sel.startRow === sel.endRow && sel.startCol === sel.endCol) {
        placeCursor(userId, sel.name, sel.color, sel.startRow, sel.startCol, active);
      } else {
        paintSelection(userId, sel);
      }
      return;
    }
    const cur = remoteCursors.get(userId);
    if (cur && cur.worksheetIndex === active) {
      placeCursor(userId, cur.name, cur.color, cur.row, cur.col, active);
    }
  }
  function paintActive(active) {
    const ids = new Set();
    [remoteCursors, remoteSelections, cursors, selections].forEach(function (map) {
      map.forEach(function (_, id) { ids.add(id); });
    });
    ids.forEach(function (id) { renderUser(id, active); });
  }
  function showTyping(userId, name, color, row, col, worksheetIndex) {
    const host = ensureLayer(), rect = host ? cellRect(row, col) : null;
    if (!host) return;
    if (!rect || rect.width <= 0 || rect.height <= 0) { clearTyping(userId); return; }
    clearTyping(userId);
    const pill = document.createElement("div");
    pill.className = "ss-remote-typing";
    pill.dataset.userId = userId;
    if (typeof worksheetIndex === "number") pill.dataset.worksheetIndex = String(worksheetIndex);
    pill.setAttribute("aria-hidden", "true");
    pill.textContent = tr("collab-typing-one", "{ $name } is typing…", { name: name });
    pill.style.cssText =
      "position:absolute;padding:2px 8px;font-size: var(--id-text-xs);line-height:16px;font-style:italic;" +
      "color:var(--sheet-fg, var(--id-gray-100));background:" + color + ";border-radius: var(--id-radius-pill);white-space:nowrap;" +
      "pointer-events:none;box-shadow:0 2px 6px color-mix(in srgb, var(--id-ink) 45%, transparent);";
    pill.style.left = rect.left + "px"; pill.style.top = (rect.top + rect.height + 2) + "px";
    host.appendChild(pill);
    typing.set(userId, { el: pill, worksheetIndex: typeof worksheetIndex === "number" ? worksheetIndex : null });
  }
  function clearTyping(userId) {
    const t = typing.get(userId);
    if (t && t.el && t.el.parentNode) t.el.parentNode.removeChild(t.el); typing.delete(userId);
  }
  function resolveCell(msg) {
    if (msg.row !== undefined && msg.col !== undefined) {
      var row = finiteNumber(msg.row, null), col = finiteNumber(msg.col, null);
      if (row === null || col === null) return null;
      return { row: Math.max(0, Math.floor(row)), col: Math.max(0, Math.floor(col)) };
    }
    if (msg.position === undefined) return null;
    var position = nonNegativeInt(msg.position, null);
    if (position === null) return null;
    const g = grid();
    const cols = g && typeof g.totalCols === "number" && g.totalCols > 0 ? Math.floor(g.totalCols) : 16384;
    return { row: Math.floor(position / cols), col: position % cols };
  }
  function cursorAtSelectionEnd(sel, cell, worksheetIndex) {
    if (!sel) return false;
    if (typeof sel.worksheetIndex === "number" && typeof worksheetIndex === "number" &&
        sel.worksheetIndex !== worksheetIndex) return false;
    return cell.row === sel.endRow && cell.col === sel.endCol;
  }
  function parseA1Cell(ref) {
    if (!ref) return null;
    try {
      if (window.SheetDefaults && typeof window.SheetDefaults.parseCellRef === "function") {
        return window.SheetDefaults.parseCellRef(String(ref));
      }
    } catch (_) { /* fall back to the local parser */ }
    var m = /^([A-Z]+)(\d+)$/i.exec(String(ref).trim()), col = 0, letters;
    if (!m) return null;
    letters = m[1].toUpperCase();
    for (var i = 0; i < letters.length; i += 1) col = col * 26 + (letters.charCodeAt(i) - 64);
    var row = parseInt(m[2], 10) - 1;
    return !isFinite(row) || row < 0 || col < 1 ? null : { row: row, col: col - 1 };
  }
  function findPeerTarget(userId) {
    const sel = remoteSelections.get(userId);
    if (sel) return { row: sel.startRow, col: sel.startCol, worksheetIndex: sel.worksheetIndex };
    const cur = remoteCursors.get(userId);
    if (cur) return { row: cur.row, col: cur.col, worksheetIndex: cur.worksheetIndex };
    for (var i = 0; i < onlineUsers.length; i += 1) {
      var user = onlineUsers[i], cell;
      if (!user || user.user_id !== userId) continue;
      cell = parseA1Cell(user.current_cell);
      if (!cell) return null;
      var ws = typeof user.current_worksheet === "number" && isFinite(user.current_worksheet)
        ? Math.max(0, Math.floor(user.current_worksheet)) : activeWorksheet();
      return { row: cell.row, col: cell.col, worksheetIndex: ws };
    }
    return null;
  }
  function stopFollow() { followedUserId = null; }
  function switchWorksheetTo(index) {
    var switched = false;
    try {
      if (window.SheetTabs && typeof window.SheetTabs.switchWorksheet === "function") {
        window.SheetTabs.switchWorksheet(index); switched = true;
      }
    } catch (_) { switched = false; }
    if (switched) return;
    try {
      var D = window.SheetDefaults;
      var inst = D && typeof D.getActiveSheetInstance === "function" ? D.getActiveSheetInstance() : null;
      if (inst && typeof inst.worksheetIndex === "number") inst.worksheetIndex = index;
      if (D) D.WORKSHEET_INDEX = index;
    } catch (_) { /* no active sheet instance */ }
    if (!document || typeof document.dispatchEvent !== "function") return;
    try {
      var event = typeof window.CustomEvent === "function"
        ? new window.CustomEvent("gb-sheet-tab", { detail: { index: index }, bubbles: true })
        : { type: "gb-sheet-tab", detail: { index: index } };
      document.dispatchEvent(event);
    } catch (_) { /* offline harness without CustomEvent */ }
  }
  function applyFollowTarget(target) {
    if (!target) return;
    const targetWs = typeof target.worksheetIndex === "number" && target.worksheetIndex >= 0
      ? Math.floor(target.worksheetIndex) : activeWorksheet();
    if (targetWs !== activeWorksheet()) switchWorksheetTo(targetWs);
    paintActive(targetWs);
    const g = grid();
    if (g && typeof g.ensureVisible === "function") g.ensureVisible(target.row, target.col);
    else if (g && typeof g.selectCell === "function") g.selectCell(target.row, target.col, true);
  }
  function maybeFollow(userId) {
    if (followedUserId !== userId) return;
    const A = window.GBCollabAudience;
    if (A && !A.followAllowed(A.current())) { stopFollow(); return; }
    const target = findPeerTarget(userId);
    if (target) applyFollowTarget(target);
  }
  window.SheetPresence = {
    cursor: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.cursorAllowed(A.current())) {
        removeCursor(msg.user_id); remoteCursors.delete(msg.user_id);
        if (followedUserId === msg.user_id) stopFollow(); return;
      }
      const cell = resolveCell(msg);
      if (!cell) {
        removeCursor(msg.user_id); removeSelection(msg.user_id);
        remoteCursors.delete(msg.user_id); remoteSelections.delete(msg.user_id);
        if (followedUserId === msg.user_id) stopFollow(); return;
      }
      const ws = worksheetOf(msg, activeWorksheet());
      const name = msg.user_name || msg.user_id || "User";
      const color = msg.user_color || "var(--id-accent)";
      if (cursorAtSelectionEnd(remoteSelections.get(msg.user_id), cell, ws)) return;
      remoteSelections.delete(msg.user_id);
      remoteCursors.set(msg.user_id, { name: name, color: color,
        row: cell.row, col: cell.col, worksheetIndex: ws });
      renderUser(msg.user_id, activeWorksheet());
      maybeFollow(msg.user_id);
    },
    selection: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.selectionAllowed(A.current())) { removeSelection(msg.user_id); remoteSelections.delete(msg.user_id); return; }
      let sel = msg.value !== undefined ? msg.value : msg.content;
      if (typeof sel === "string") {
        try { sel = JSON.parse(sel); } catch (_) { sel = null; }
      }
      if (!sel || typeof sel !== "object" ||
          typeof sel.start_row !== "number" || typeof sel.start_col !== "number" ||
          typeof sel.end_row !== "number" || typeof sel.end_col !== "number") {
        removeSelection(msg.user_id); remoteSelections.delete(msg.user_id); return;
      }
      let ws = typeof sel.worksheet_index === "number" ? sel.worksheet_index : msg.worksheet_index;
      if (typeof ws !== "number" || !isFinite(ws) || ws < 0) ws = activeWorksheet();
      ws = Math.floor(ws);
      const name = msg.user_name || msg.user_id || "User", color = msg.user_color || "var(--id-accent)";
      const startRow = Math.max(0, Math.min(Math.floor(sel.start_row), Math.floor(sel.end_row)));
      const endRow = Math.max(0, Math.max(Math.floor(sel.start_row), Math.floor(sel.end_row)));
      const startCol = Math.max(0, Math.min(Math.floor(sel.start_col), Math.floor(sel.end_col)));
      const endCol = Math.max(0, Math.max(Math.floor(sel.start_col), Math.floor(sel.end_col)));
      if (!isFinite(startRow) || !isFinite(endRow) || !isFinite(startCol) || !isFinite(endCol)) {
        removeSelection(msg.user_id); remoteSelections.delete(msg.user_id); return;
      }
      remoteCursors.delete(msg.user_id);
      remoteSelections.set(msg.user_id, { name: name, color: color,
        startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol, worksheetIndex: ws });
      renderUser(msg.user_id, activeWorksheet());
      maybeFollow(msg.user_id);
    },
    typing: function (msg) {
      if (!msg) return;
      const A = window.GBCollabAudience;
      if (A && !A.typingAllowed(A.current())) { clearTyping(msg.user_id); return; }
      const cell = resolveCell(msg);
      if (!cell) return;
      const ws = worksheetOf(msg, activeWorksheet());
      if (ws !== activeWorksheet()) { clearTyping(msg.user_id); return; }
      const name = msg.user_name || msg.user_id || "User";
      const color = msg.user_color || "var(--id-accent)";
      showTyping(msg.user_id, name, color, cell.row, cell.col, ws);
    },
    clearTyping: clearTyping,
    reconcile: function (event) { paintActive(activeWorksheet(event)); },
    sync: function (users) {
      const A = window.GBCollabAudience;
      const safe = A ? A.visibleUsers(A.current(), users || []) : (users || []);
      onlineUsers = safe;
      const active = new Set(safe.map(function (u) { return u.user_id; }));
      cursors.forEach(function (_, id) { if (!active.has(id)) removeCursor(id); });
      selections.forEach(function (_, id) { if (!active.has(id)) removeSelection(id); });
      typing.forEach(function (_, id) { if (!active.has(id)) clearTyping(id); });
      remoteCursors.forEach(function (_, id) { if (!active.has(id)) remoteCursors.delete(id); });
      remoteSelections.forEach(function (_, id) { if (!active.has(id)) remoteSelections.delete(id); });
      if (followedUserId && !active.has(followedUserId)) stopFollow();
    },
    list: function () { return onlineUsers.slice(); },
    follow: function (userId) {
      const A = window.GBCollabAudience;
      if (A && !A.followAllowed(A.current())) { stopFollow(); return; }
      if (userId === null || userId === undefined || userId === "") { stopFollow(); return; }
      const target = findPeerTarget(userId);
      if (!target) { stopFollow(); return; }
      followedUserId = userId;
      applyFollowTarget(target);
    },
    stopFollow: stopFollow,
    following: function () { return followedUserId; },
    activeWorksheet: activeWorksheet,
    clearAll: function () {
      cursors.forEach(function (_, id) { removeCursor(id); });
      selections.forEach(function (_, id) { removeSelection(id); });
      typing.forEach(function (_, id) { clearTyping(id); });
      remoteCursors.clear(); remoteSelections.clear(); onlineUsers = []; stopFollow();
    }
  };
  if (document.addEventListener) {
    document.addEventListener("gb-sheet-tab", function (event) {
      paintActive(activeWorksheet(event));
    });
    document.addEventListener("gb-sheet-selection", function (event) {
      var collab = window.GBCollab, sel = event && event.detail;
      if (!collab || !sel || typeof collab.isConnected !== "function" || !collab.isConnected()) return;
      const ws = activeWorksheet();
      if (sel.startRow === sel.endRow && sel.startCol === sel.endCol) {
        collab.send("cursor", { row: sel.startRow, col: sel.startCol, worksheet_index: ws });
        return;
      }
      collab.send("selection", {
        row: sel.startRow, col: sel.startCol, worksheet_index: ws,
        value: JSON.stringify({
          start_row: sel.startRow, start_col: sel.startCol,
          end_row: sel.endRow, end_col: sel.endCol, worksheet_index: ws
        })
      });
    });
  }
})();
