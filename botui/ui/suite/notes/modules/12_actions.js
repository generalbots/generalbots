"use strict";

/*
 * Sticky Notes card actions (#3543, #4031, #4136).
 * Binds per-card sharing, the "turn this note into a task draft" chat action
 * and the personal reminder editor, and keeps the Share/Delete accessible
 * names in step with the current note title. Typing refreshes the names in
 * place, without replacing the editor.
 */
(function () {
  if (!window.GBNotes) return;

  var PREVIEW = 30;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function find(key) {
    var items = window.GBNotes.list();
    for (var i = 0; i < items.length; i += 1) {
      if (window.GBNotes.keyOf(items[i]) === String(key)) return items[i];
    }
    return null;
  }

  // A short current title: the note's first words, or its time when empty.
  function title(note) {
    var text = String((note && note.text) || "").replace(/\s+/g, " ").trim();
    if (!text) return fallbackTitle(note);
    if (text.length <= PREVIEW) return text;
    return text.slice(0, PREVIEW).trim() + "…";
  }

  function fallbackTitle(note) {
    var ts = note && note.ts ? note.ts : Date.now();
    if (typeof window.gbFormatDateTime === "function") {
      return window.gbFormatDateTime(new Date(ts));
    }
    return String(ts);
  }

  function label(kind, note) {
    var share = kind === "share";
    return t(
      share ? "notes-share-note" : "notes-delete-note",
      share ? "Share note: {title}" : "Delete note: {title}",
      { title: title(note) }
    );
  }

  // The note behind an action, with the text the editor shows right now.
  function describe(key, text) {
    var note = find(key);
    if (!note) return { text: typeof text === "string" ? text : "", ts: Date.now() };
    if (typeof text !== "string") return note;
    return Object.assign({}, note, { text: text });
  }

  function apply(card, note) {
    if (!card || typeof card.querySelector !== "function") return;
    [["[data-share-key]", "share"], ["[data-del-key]", "delete"]].forEach(function (pair) {
      var button = card.querySelector(pair[0]);
      if (!button || typeof button.setAttribute !== "function") return;
      var text = label(pair[1], note);
      button.setAttribute("aria-label", text);
      button.setAttribute("title", text);
    });
  }

  function cards(board) {
    if (!board || typeof board.querySelectorAll !== "function") return [];
    return Array.prototype.slice.call(board.querySelectorAll(".note-card"));
  }

  function refresh(board, key, text) {
    var note = describe(key, text);
    var updated = 0;
    cards(board).forEach(function (card) {
      if (!card || card.getAttribute("data-key") !== String(key)) return;
      apply(card, note);
      updated += 1;
    });
    return updated;
  }

  function relabel(board) {
    cards(board).forEach(function (card) {
      if (card && typeof card.getAttribute === "function") {
        apply(card, describe(card.getAttribute("data-key")));
      }
    });
  }

  // Typing updates the action names live; the textarea is never replaced.
  function follow(board) {
    if (!board || typeof board.querySelectorAll !== "function") return;
    Array.prototype.slice.call(board.querySelectorAll("textarea[data-key]")).forEach(function (editor) {
      editor.addEventListener("input", function () {
        refresh(board, editor.dataset.key, editor.value);
      });
    });
  }

  function share(board) {
    Array.from(board.querySelectorAll("[data-share-key]")).forEach(function (button) {
      button.addEventListener("click", function () {
        var key = button.dataset.shareKey;
        window.GBCollabShare.open({
          resourceType: "note",
          resourceId: key,
          // Resolved at open time so the dialog names the note as it reads now.
          title: label("share", describe(key)),
        });
      });
    });
  }

  // Remind me opens the personal date/time editor on this card (#4031).
  function remind(board) {
    Array.from(board.querySelectorAll("[data-remind-key]")).forEach(function (button) {
      button.addEventListener("click", function () {
        if (window.GBNotesReminders) window.GBNotesReminders.openEditor(button);
      });
    });
  }

  function chat(board) {
    Array.from(board.querySelectorAll("[data-chat-key]")).forEach(function (button) {
      button.addEventListener("click", function () {
        var key = button.dataset.chatKey;
        var note = find(key);
        if (!note || !window.GBEntityChat) return;
        var excerpt = String(note.text || "").slice(0, 400);
        window.GBEntityChat.open({
          app: "notes",
          title: t("notes-chat-task", "Turn this note into a task draft"),
          question: t("notes-chat-question", "Turn this note into a task draft. Show me the draft and ask before creating anything."),
          context: { label: t("notes-chat-context", "Note: {text}", { text: excerpt }) },
          resolve: function () {
            return { allowed: board.isConnected && find(key) !== null };
          },
        });
      });
    });
  }

  function bind(board) {
    if (!board) return;
    share(board);
    chat(board);
    remind(board);
    relabel(board);
    follow(board);
  }

  window.GBNotesActions = { bind: bind, refresh: refresh, label: label, title: title };
})();
