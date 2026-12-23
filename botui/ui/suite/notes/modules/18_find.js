"use strict";

/*
 * Sticky Notes find (#4007).
 * Find a note by its text and return to its exact place on the board: a live
 * match count, compact excerpts with the matched range marked, previous/next
 * navigation and a jump that scrolls the board, highlights the card and
 * selects the matched words in its editor — in board and list view.
 *
 * Searching is read-only: it never moves, rewrites or deletes a note, so the
 * coordinates, the stacking order and the undo stack stay exactly as they were.
 * With the board hidden the result list stays empty (no stale snippets) and
 * nothing is sent to Chat.
 */
(function () {
  if (!window.GBNotes) return;

  // A re-injected window keeps this store; only its elements are new.
  if (window.GBNotesFind) {
    if (typeof window.GBNotesFind.attach === "function") window.GBNotesFind.attach();
    return;
  }

  var COMMAND_ID = "notes.find";
  var MAX_ROWS = 20;
  var EXCERPT = 32;

  var state = { open: false, query: "", matches: [], at: -1, revealed: false, source: null };

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function el(id) {
    return document.getElementById(id);
  }

  function root() {
    return el("gb-notes");
  }

  function boardEl() {
    var core = window.GBNotesCore;
    if (core && typeof core.board === "function") return core.board();
    return el("notesBoard");
  }

  function esc(value) {
    var core = window.GBNotesCore;
    if (core && typeof core.escape === "function") return core.escape(value);
    return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function hidden() {
    return !!(window.GBNotesView && window.GBNotesView.isHidden());
  }

  // Case- and accent-insensitive text plus a map back to the original offsets,
  // so "cafe" finds "Café" and the selection still covers the accented word.
  function fold(text) {
    var source = String(text == null ? "" : text);
    var folded = "";
    var map = [];
    for (var i = 0; i < source.length; i += 1) {
      var part = source.charAt(i);
      if (typeof part.normalize === "function") {
        part = part.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
      }
      part = part.toLowerCase();
      for (var j = 0; j < part.length; j += 1) {
        folded += part.charAt(j);
        map.push(i);
      }
    }
    return { text: folded, map: map };
  }

  function matchesFor(query) {
    var needle = fold(query).text;
    if (!needle) return [];
    var out = [];
    var notes = window.GBNotes.list() || [];
    var visible = window.GBNotesGroups ? window.GBNotesGroups.filter(notes) : notes;
    visible.forEach(function (note) {
      var text = String(note.text == null ? "" : note.text);
      var hay = fold(text);
      var from = 0;
      var at = hay.text.indexOf(needle, from);
      while (at !== -1) {
        out.push({
          key: window.GBNotes.keyOf(note),
          start: hay.map[at],
          end: hay.map[at + needle.length - 1] + 1,
          text: text,
        });
        from = at + needle.length;
        at = hay.text.indexOf(needle, from);
      }
    });
    return out;
  }

  function excerpt(match) {
    var start = match.start;
    var end = match.end;
    var lead = match.text.slice(Math.max(0, start - EXCERPT), start);
    var tail = match.text.slice(end, end + EXCERPT);
    return {
      lead: (start > EXCERPT ? "…" : "") + lead,
      hit: match.text.slice(start, end),
      tail: tail + (match.text.length > end + EXCERPT ? "…" : ""),
    };
  }

  function cardFor(key) {
    var board = boardEl();
    if (!board || typeof board.querySelectorAll !== "function") return null;
    var cards = Array.prototype.slice.call(board.querySelectorAll(".note-card"));
    for (var i = 0; i < cards.length; i += 1) {
      if (cards[i].getAttribute("data-key") === String(key)) return cards[i];
    }
    return null;
  }

  function scrollToCard(board, card) {
    if (!board || !card || typeof board.getBoundingClientRect !== "function") return false;
    if (typeof card.getBoundingClientRect !== "function") return false;
    // Reveal the editor through both the free-position board and the window.
    var field = card.querySelector && card.querySelector("textarea[data-key]");
    var target = field || card;
    if (typeof target.scrollIntoView === "function") {
      target.scrollIntoView({ block: "nearest", inline: "nearest" });
      return true;
    }
    var boardBox = board.getBoundingClientRect();
    var cardBox = card.getBoundingClientRect();
    if (!boardBox || !cardBox) return false;
    var top = Math.max(0, (cardBox.top - boardBox.top) + (board.scrollTop || 0) - 16);
    var left = Math.max(0, (cardBox.left - boardBox.left) + (board.scrollLeft || 0) - 16);
    if (typeof board.scrollTo === "function") board.scrollTo({ top: top, left: left, behavior: "smooth" });
    else { board.scrollTop = top; board.scrollLeft = left; }
    return true;
  }

  // Outline every matching card and the chosen one without touching placement.
  function markAll() {
    var board = boardEl();
    if (!board || typeof board.querySelectorAll !== "function") return 0;
    var keys = {};
    state.matches.forEach(function (match) { keys[match.key] = true; });
    var current = state.at >= 0 ? state.matches[state.at] : null;
    var off = hidden();
    var marked = 0;
    Array.prototype.slice.call(board.querySelectorAll(".note-card")).forEach(function (card) {
      var key = card.getAttribute ? card.getAttribute("data-key") : "";
      if (card.classList) {
        card.classList.toggle("is-find-match", !off && !!keys[key]);
        card.classList.toggle("is-find-current", !off && !!current && key === String(current.key));
      }
      if (!off && keys[key]) marked += 1;
    });
    return marked;
  }

  function renderResults() {
    var list = el("notesFindResults");
    if (!list) return 0;
    if (hidden() || !state.query || !state.matches.length) {
      list.innerHTML = "";
      return 0;
    }
    var rows = state.matches.slice(0, MAX_ROWS);
    list.innerHTML = rows.map(function (match, index) {
      var piece = excerpt(match);
      return '<li role="presentation"><button type="button" class="notes-find-result' +
        (index === state.at ? " is-current" : "") + '" role="option" aria-selected="' +
        (index === state.at ? "true" : "false") + '" data-find-at="' + index + '">' +
        '<span class="notes-find-excerpt">' + esc(piece.lead) + "<mark>" + esc(piece.hit) +
        "</mark>" + esc(piece.tail) + "</span></button></li>";
    }).join("");
    Array.prototype.slice.call(list.querySelectorAll("[data-find-at]")).forEach(function (button) {
      button.addEventListener("click", function () {
        jump(Number(button.getAttribute("data-find-at")));
      });
    });
    return rows.length;
  }

  function updateCount() {
    var node = el("notesFindCount");
    if (!node) return;
    if (hidden()) {
      node.textContent = t("notes-find-hidden", "Show the board to see search results.");
      return;
    }
    if (!state.query) {
      node.textContent = "";
      return;
    }
    if (!state.matches.length) {
      node.textContent = t("notes-find-none", "No notes match.");
      return;
    }
    node.textContent = t("notes-find-count", "Match {current} of {total}", {
      current: state.at + 1,
      total: state.matches.length,
    });
  }

  // Focus the note, select the matched words and bring its card into view.
  function reveal(match) {
    var board = boardEl();
    if (!board || !match) return false;
    var card = cardFor(match.key);
    if (!card) return false;
    scrollToCard(board, card);
    var editor = typeof card.querySelector === "function" ? card.querySelector("textarea[data-key]") : null;
    if (!editor) return false;
    if (typeof editor.setSelectionRange === "function") {
      editor.setSelectionRange(match.start, match.end);
    } else {
      editor.selectionStart = match.start;
      editor.selectionEnd = match.end;
    }
    if (typeof editor.focus === "function") {
      try {
        editor.focus({ preventScroll: true });
      } catch (err) {
        window.gbLog && window.gbLog.warn
          ? window.gbLog.warn("notes: focus without scroll failed: " + err)
          : null;
        editor.focus();
      }
    }
    return true;
  }

  function jump(index) {
    if (!state.matches.length) {
      state.at = -1;
      markAll();
      renderResults();
      updateCount();
      return false;
    }
    var total = state.matches.length;
    state.at = ((Number(index) % total) + total) % total;
    markAll();
    renderResults();
    updateCount();
    if (hidden()) return false;
    state.revealed = reveal(state.matches[state.at]);
    return state.revealed;
  }

  function next() {
    if (!state.revealed) return jump(state.at < 0 ? 0 : state.at);
    return jump(state.at + 1);
  }

  function prev() {
    if (!state.revealed) return jump(state.at < 0 ? 0 : state.at);
    return jump(state.at - 1);
  }
  function search(value) {
    state.query = typeof value === "string" ? value : "";
    state.matches = hidden() ? [] : matchesFor(state.query);
    state.at = state.matches.length ? 0 : -1;
    state.revealed = false;
    markAll();
    renderResults();
    updateCount();
    return state.matches.length;
  }

  function clear() {
    state.query = "";
    state.matches = [];
    state.at = -1;
    state.revealed = false;
    var input = el("notesFindInput");
    if (input) input.value = "";
    var list = el("notesFindResults");
    if (list) list.innerHTML = "";
    var count = el("notesFindCount");
    if (count) count.textContent = "";
    markAll();
    return true;
  }
  function sourceElement(candidate) {
    var container = root();
    var inside = candidate && container && typeof container.contains === "function" && container.contains(candidate);
    return inside ? candidate : el("notesFind");
  }

  function open() {
    var panel = el("notesFindPanel");
    if (!panel) return false;
    if (!state.open) state.source = sourceElement(document.activeElement);
    state.open = true;
    panel.hidden = false;
    var button = el("notesFind");
    if (button) button.setAttribute("aria-expanded", "true");
    var input = el("notesFindInput");
    if (input) {
      input.value = state.query;
      if (typeof input.focus === "function") input.focus();
    }
    updateCount();
    renderResults();
    return true;
  }

  function close() {
    var was = state.open;
    state.open = false;
    var panel = el("notesFindPanel");
    if (panel) panel.hidden = true;
    var button = el("notesFind");
    if (button) button.setAttribute("aria-expanded", "false");
    clear();
    if (!was) return false;
    var target = sourceElement(state.source);
    state.source = null;
    if (target && typeof target.focus === "function") target.focus();
    return true;
  }

  function onKeyDown(event) {
    var key = String(event.key || "");
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && key.toLowerCase() === "f") {
      if (event.preventDefault) event.preventDefault();
      open();
      return;
    }
    if (key !== "Escape" || !state.open) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    close();
  }

  function onInputKeyDown(event) {
    var key = String(event.key || "");
    if (key === "Escape") {
      if (event.preventDefault) event.preventDefault();
      close();
      return;
    }
    if (key !== "Enter") return;
    if (event.preventDefault) event.preventDefault();
    if (event.shiftKey) prev();
    else next();
  }

  function onInput() {
    var input = el("notesFindInput");
    search(input ? input.value : "");
  }

  function bind(id, type, fn) {
    var node = el(id);
    if (!node || node["__gbFind" + type]) return false;
    node["__gbFind" + type] = true;
    node.addEventListener(type, fn);
    return true;
  }

  // The palette offers the same command for the focused Sticky Notes window.
  function registerCommand() {
    var registry = window.GBCommands;
    if (!registry || !registry.commands) return false;
    if (!registry.commands[COMMAND_ID]) {
      registry.commands[COMMAND_ID] = {
        labelKey: "notes-find",
        fallback: "Find notes",
        tooltipKey: "notes-find",
        tooltip: "Find a note by its text",
        shortcut: "Control+F",
      };
    }
    var button = el("notesFind");
    if (button && typeof registry.decorate === "function") registry.decorate(button);
    return true;
  }

  // A re-render replaces every card: keep the outlines on the new nodes.
  function hookRender() {
    var render = window.GBNotesRender;
    if (!render || render.__gbFindHooked) return false;
    var draw = render.draw;
    if (typeof draw !== "function") return false;
    render.draw = function () {
      var out = draw.apply(render, arguments);
      if (state.open) search(state.query);
      return out;
    };
    render.__gbFindHooked = true;
    return true;
  }

  // Idempotent: an HTMX re-injection keeps the store but gets fresh elements.
  function attach() {
    bind("notesFind", "click", function () {
      if (state.open) close();
      else open();
    });
    bind("notesFindInput", "input", onInput);
    bind("notesFindInput", "keydown", onInputKeyDown);
    bind("notesFindPrev", "click", prev);
    bind("notesFindNext", "click", next);
    bind("notesFindClose", "click", close);
    var container = root();
    if (container && !container.__gbFindKeys) {
      container.__gbFindKeys = true;
      container.addEventListener("keydown", onKeyDown);
    }
    var panel = el("notesFindPanel");
    if (panel) panel.hidden = !state.open;
    var button = el("notesFind");
    if (button) button.setAttribute("aria-expanded", state.open ? "true" : "false");
    registerCommand();
    hookRender();
    if (state.open) search(state.query);
    return true;
  }

  window.GBNotesFind = {
    open: open, close: close, search: search, clear: clear, next: next, prev: prev,
    jump: jump, attach: attach,
    isOpen: function () { return state.open; },
    query: function () { return state.query; },
    matches: function () { return state.matches.slice(); },
    current: function () { return state.at; },
    commandId: COMMAND_ID,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", attach, { once: true });
  } else {
    attach();
  }
})();
