"use strict";

(function () {
  if (window.GBNotes) return;

  const KEY = "gb-sticky-notes";
  const COLORS = ["#fef3c7", "#fde68a", "#d9f99d", "#a7f3d0", "#bfdbfe", "#fbcfe8"];

  let serverMode = false;
  let serverNotes = [];
  const patchTimers = {};
  const failedPatches = {};
  let lastRemoved = null;
  const textBases = {};
  const textTimers = {};

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function recordUndo(entry) {
    if (window.GBNotesRecover) window.GBNotesRecover.record(entry);
  }

  function boardElement() {
    return document.getElementById("notesBoard") || document.getElementById("notes-list") || document.querySelector(".notes-list.notes-board, .notes-list#gb-notes .notes-board, #gb-notes .notes-list");
  }

  function statusHost() {
    let host = document.getElementById("notesSaveStatus");
    if (host) return host;
    const board = boardElement();
    if (!board || !board.parentNode) return null;
    host = document.createElement("div");
    host.id = "notesSaveStatus";
    host.className = "notes-save-status";
    host.setAttribute("role", "status");
    host.setAttribute("aria-live", "polite");
    host.hidden = true;
    board.parentNode.insertBefore(host, board);
    return host;
  }

  function updateStatus() {
    const host = statusHost();
    if (!host) return;
    const keys = Object.keys(failedPatches);
    if (!keys.length) {
      host.hidden = true;
      host.textContent = "";
      return;
    }
    host.hidden = false;
    const sample = failedPatches[keys[0]];
    const preview = String(sample || "").slice(0, 40);
    host.textContent = preview
      ? t("notes-save-failed-note", "Could not save the note starting “{text}”.", { text: preview })
      : t("notes-save-failed", "Some note edits were not saved.");
    if (keys.length > 1) host.textContent += " " + t("notes-save-failed-more", "{count} notes need attention.", { count: keys.length });
    const retry = document.createElement("button");
    retry.type = "button";
    retry.className = "note-retry";
    retry.textContent = t("action-retry", "Retry");
    retry.addEventListener("click", retryFailed);
    host.appendChild(document.createTextNode(" "));
    host.appendChild(retry);
  }

  function retryFailed() {
    Object.keys(failedPatches).forEach(function (key) {
      const value = failedPatches[key];
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ text: value }),
      }).then(function () {
        if (failedPatches[key] === value) delete failedPatches[key];
        updateStatus();
      }).catch(function (err) {
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: retry failed: " + err) : null;
      });
    });
  }

  function readLocal() {
    try {
      return gbStoreGet(KEY, []);
    } catch (e) {
      return [];
    }
  }

  function writeLocal(list) {
    try {
      localStorage.setItem(KEY, JSON.stringify(list));
    } catch (e) { window.gbLogError ? gbLogError(e, "write") : console.error("write", e); }
  }

  function authHeaders() {
    const headers = { "Content-Type": "application/json" };
    const token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token");
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function api(path, options) {
    const opts = Object.assign({ headers: authHeaders() }, options || {});
    return fetch(path, opts).then(function (res) {
      if (!res.ok) throw new Error("HTTP " + res.status);
      return res.json();
    });
  }

  function list() {
    return serverMode ? serverNotes : readLocal();
  }

  function canEdit(note) {
    if (!serverMode) return true;
    return note.role === "owner" || note.role === "editor" || note.mine === true;
  }

  function entryKey(note) {
    return note && note.id ? String(note.id) : String(note.ts);
  }

  function syncFromServer() {
    return api("/api/notes")
      .then(function (data) {
        const incoming = Array.isArray(data.notes) ? data.notes : [];
        serverNotes = incoming.map(function (note) {
          const key = entryKey(note);
          if (failedPatches[key] === undefined) return note;
          return Object.assign({}, note, { text: failedPatches[key] });
        });
        serverMode = true;
        render();
        updateStatus();
      })
      .catch(function (err) {
        serverMode = false;
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: server sync failed: " + err) : null;
        render();
      });
  }

  function render() {
    const board = boardElement();
    if (!board) return;
    const items = list();
    const count = document.getElementById("notesCount");
    if (count) count.textContent = items.length + " note" + (items.length === 1 ? "" : "s");
    if (!items.length) {
      board.style.position = "";
      board.style.minHeight = "";
      if (window.gbStates) {
        window.gbStates.empty(board, {
          icon: "note",
          titleKey: "notes-empty-title",
          titleFallback: "No notes yet",
          descKey: "notes-empty-desc",
          descFallback: "Sticky notes stay on your board until you delete them. Capture a thought before it goes.",
          actionKey: "notes-empty-action",
          actionFallback: "Create your first note",
          onAction: function () { add(); },
        });
      } else if (typeof window.gbT === "function") {
        board.innerHTML = "";
        var empty = document.createElement("div");
        empty.className = "notes-empty";
        empty.setAttribute("role", "status");
        empty.setAttribute("aria-live", "polite");
        empty.textContent = window.gbT("notes-empty-title", "No notes yet");
        board.appendChild(empty);
      }
      return;
    }
    const hasPos = items.some(function (n) { return n && typeof n.x === "number" && typeof n.y === "number"; });
    board.style.position = hasPos ? "relative" : "";
    board.style.minHeight = hasPos ? "600px" : "";
    board.innerHTML = items
      .map(function (n, i) {
        const key = entryKey(n);
        const editable = canEdit(n);
        let posStyle = "";
        if (typeof n.x === "number" && typeof n.y === "number") {
          posStyle = "position:absolute;left:" + n.x + "px;top:" + n.y + "px;width:220px;z-index:" + (10 + i) + ";" + (editable ? "cursor:grab;" : "");
        }
        const tsStr = String(n.ts);
        const notePreview = String(n.text || "").slice(0, 30).replace(/"/g, "&quot;");
        const keyAttr = ' data-key="' + escapeHtml(key) + '" data-ts="' + tsStr + '"';
        const shareBtn = serverMode && n.mine && window.GBCollabShare
          ? '<button class="note-share" data-share-key="' + escapeHtml(key) + '" title="Share" aria-label="Share note: ' + escapeHtml(notePreview) + '">' + (window.GBIcons ? window.GBIcons.html("arrowUpRight", 14) : "") + '</button>'
          : "";
        const readonlyAttr = editable ? "" : " readonly";
        return (
          '<div class="note-card" style="background:' + escapeHtml(n.color || COLORS[0]) + ";" + posStyle + '"' + keyAttr + '>' +
          '<textarea data-key="' + escapeHtml(key) + '" data-gb-field="text" placeholder="Write…"' + readonlyAttr + ">" + escapeHtml(n.text) + "</textarea>" +
          '<div class="note-card-footer">' +
          '<span class="note-time">' + gbFormatDateTime(new Date(n.ts)) + "</span>" +
          shareBtn +
          '<button class="note-chat" data-chat-key="' + escapeHtml(key) + '" title="' + escapeHtml(t("notes-chat-task", "Turn this note into a task draft")) + '" aria-label="' + escapeHtml(t("notes-chat-task", "Turn this note into a task draft")) + '">' + (window.GBIcons ? window.GBIcons.html("message", 14) : "💬") + "</button>" +
          (editable ? '<button class="note-del" data-del-key="' + escapeHtml(key) + '" title="Delete" aria-label="Delete note: ' + escapeHtml(notePreview) + '">' + (window.GBIcons ? window.GBIcons.html("close", 14) : "") + '</button>' : "") +
          "</div>" +
          "</div>"
        );
      })
      .join("");

    Array.from(board.querySelectorAll("textarea[data-key]")).forEach(function (ta) {
      ta.addEventListener("input", function () { textChanged(ta.dataset.key, ta.value); });
      ta.addEventListener("blur", function () { flushText(ta.dataset.key); });
    });

    Array.from(board.querySelectorAll("[data-del-key]")).forEach(function (btn) {
      btn.addEventListener("click", function () {
        const key = btn.dataset.delKey;
        window.GBModal.confirm(
          typeof window.gbT === "function" ? window.gbT("notepad-delete-confirm", "Delete this note?") : "Delete this note?",
          function () { remove(key, { record: true }); }
        );
      });
    });

    Array.from(board.querySelectorAll("[data-share-key]")).forEach(function (btn) {
      btn.addEventListener("click", function () {
        window.GBCollabShare.open({
          resourceType: "note",
          resourceId: btn.dataset.shareKey,
          title: "Share note",
        });
      });
    });

    Array.from(board.querySelectorAll("[data-chat-key]")).forEach(function (btn) {
      btn.addEventListener("click", function () {
        const key = btn.dataset.chatKey;
        const note = list()[indexOfKey(list(), key)];
        if (!note || !window.GBEntityChat) return;
        const excerpt = String(note.text || "").slice(0, 400);
        window.GBEntityChat.open({
          app: "notes",
          title: t("notes-chat-task", "Turn this note into a task draft"),
          question: t("notes-chat-question", "Turn this note into a task draft. Show me the draft and ask before creating anything."),
          context: { label: t("notes-chat-context", "Note: {text}", { text: excerpt }) },
          resolve: function () {
            return { allowed: board.isConnected && indexOfKey(list(), key) !== -1 };
          }
        });
      });
    });

    if (window.GBNotesArrange) window.GBNotesArrange.attach(board);
  }

  function add(text, color) {
    const body = typeof text === "string" ? text : "";
    let chosen = (typeof color === "string") ? color : null;
    if (!chosen && body) {
      const m = body.match(/(?:^|\s)(yellow|blue|green|pink|amber|cyan|purple)(?:\s|$)/i);
      if (m) {
        const map = { yellow: "#fef3c7", blue: "#bfdbfe", green: "#d9f99d", pink: "#fbcfe8", amber: "#fde68a", cyan: "#a7f3d0", purple: "#fbcfe8" };
        chosen = map[m[1].toLowerCase()] || null;
      }
    }
    const clean = body.replace(/(?:^|\s)(yellow|blue|green|pink|amber|cyan|purple)(?:\s|$)/i, " ").trim();
    const pick = chosen || COLORS[Math.floor(Math.random() * COLORS.length)];
    if (serverMode) {
      api("/api/notes", {
        method: "POST",
        body: JSON.stringify({ text: clean, color: pick }),
      }).then(function (created) {
        serverNotes.unshift({
          id: created.id,
          ts: created.ts,
          text: clean,
          color: pick,
          role: "owner",
          mine: true,
        });
        render();
      }).catch(function (err) {
        window.gbLogError ? gbLogError(err, "add") : console.error("add", err);
      });
      return null;
    }
    const local = readLocal();
    const newest = local.reduce(function (max, n) { return Math.max(max, Number(n.ts) || 0); }, 0);
    const ts = Math.max(Date.now(), newest + 1);
    local.unshift({ text: clean, color: pick, ts: ts });
    writeLocal(local);
    render();
    return ts;
  }

  function indexOfKey(items, key) {
    for (let i = 0; i < items.length; i += 1) {
      if (entryKey(items[i]) === String(key)) return i;
    }
    return -1;
  }

  function textChanged(key, value) {
    const items = list();
    const at = indexOfKey(items, key);
    if (at === -1 || typeof value !== "string") return false;
    if (textBases[key] === undefined) textBases[key] = String(items[at].text || "");
    if (textBases[key] === value) return true;
    if (!serverMode) {
      const local = readLocal();
      const index = indexOfKey(local, key);
      if (index === -1) return false;
      local[index].text = value;
      writeLocal(local);
      clearTimeout(textTimers[key]);
      textTimers[key] = setTimeout(function () { flushText(key); }, 700);
      return true;
    }
    clearTimeout(patchTimers[key]);
    if (failedPatches[key] !== undefined) {
      delete failedPatches[key];
      updateStatus();
    }
    patchTimers[key] = setTimeout(function () {
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ text: value }),
      }).then(function () {
        const current = serverNotes[indexOfKey(serverNotes, key)];
        if (current) current.text = value;
        if (failedPatches[key] === value) delete failedPatches[key];
        updateStatus();
        flushText(key);
      }).catch(function (err) {
        failedPatches[key] = value;
        updateStatus();
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: patch failed: " + err) : null;
      });
    }, 600);
    return true;
  }

  function flushText(key) {
    clearTimeout(textTimers[key]);
    delete textTimers[key];
    const before = textBases[key];
    delete textBases[key];
    if (before === undefined) return false;
    const items = list();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    const after = String(items[at].text || "");
    if (before === after) return false;
    recordUndo({ kind: "text", key: String(key), before: before, after: after });
    return true;
  }

  function patch(key, text) {
    if (typeof text !== "string") return false;
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1) return false;
      serverNotes[at].text = text;
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ text: text }),
      }).then(function () {
        if (failedPatches[String(key)] === text) delete failedPatches[String(key)];
        updateStatus();
      }).catch(function (err) {
        failedPatches[String(key)] = text;
        updateStatus();
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: patch failed: " + err) : null;
      });
      render();
      return true;
    }
    const items = readLocal();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    items[at].text = text;
    writeLocal(items);
    render();
    return true;
  }

  function move(key, x, y) {
    if (typeof x !== "number" || typeof y !== "number" || !isFinite(x) || !isFinite(y)) return false;
    const nx = Math.max(0, Math.round(x));
    const ny = Math.max(0, Math.round(y));
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1) return false;
      serverNotes[at].x = nx;
      serverNotes[at].y = ny;
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ x: nx, y: ny }),
      }).catch(function (err) {
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: move failed: " + err) : null;
      });
      render();
      return true;
    }
    const items = readLocal();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    items[at].x = nx;
    items[at].y = ny;
    writeLocal(items);
    render();
    return true;
  }

  function restore(note) {
    if (!note) return false;
    const copy = Object.assign({}, note);
    if (serverMode) {
      api("/api/notes", {
        method: "POST",
        body: JSON.stringify({
          text: String(copy.text || ""),
          color: copy.color,
          x: typeof copy.x === "number" ? Math.round(copy.x) : null,
          y: typeof copy.y === "number" ? Math.round(copy.y) : null,
        }),
      }).then(function (created) {
        serverNotes.unshift(Object.assign(copy, {
          id: created.id,
          ts: created.ts,
          role: "owner",
          mine: true,
          text: copy.text,
          color: copy.color,
        }));
        render();
      }).catch(function (err) {
        window.gbLogError ? gbLogError(err, "restore") : console.error("restore", err);
      });
      return true;
    }
    const items = readLocal();
    items.push(copy);
    items.sort(function (a, b) { return (Number(b.ts) || 0) - (Number(a.ts) || 0); });
    writeLocal(items);
    render();
    return true;
  }

  function remove(key, options) {
    const record = !!(options && options.record);
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1) return false;
      const snapshot = Object.assign({}, serverNotes[at]);
      api("/api/notes/" + encodeURIComponent(key), { method: "DELETE" })
        .then(function () {
          serverNotes.splice(at, 1);
          if (failedPatches[String(key)] !== undefined) {
            delete failedPatches[String(key)];
            updateStatus();
          }
          if (record) recordUndo({ kind: "delete", key: String(key), note: snapshot });
          render();
        })
        .catch(function (err) {
          window.gbLogError ? gbLogError(err, "remove") : console.error("remove", err);
        });
      return true;
    }
    const items = readLocal();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    const snapshot = Object.assign({}, items[at]);
    items.splice(at, 1);
    writeLocal(items);
    if (record) recordUndo({ kind: "delete", key: String(key), note: snapshot });
    render();
    return true;
  }

  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function boot() {
    const addBtn = document.getElementById("notesAdd");
    if (addBtn) addBtn.addEventListener("click", add);
    render();
    updateStatus();
    syncFromServer();
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) syncFromServer();
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }

  window.GBNotes = {
    add: add, patch: patch, remove: remove, render: render, sync: syncFromServer,
    move: move, restore: restore, textChanged: textChanged, flushText: flushText,
    recordUndo: recordUndo, list: list, keyOf: entryKey,
  };
})();
