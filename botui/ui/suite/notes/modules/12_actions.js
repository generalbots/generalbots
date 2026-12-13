"use strict";

/*
 * Sticky Notes card actions (#3543).
 * Binds per-card sharing and the "turn this note into a task draft" chat action.
 */
(function () {
  if (!window.GBNotes) return;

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

  function share(board) {
    Array.from(board.querySelectorAll("[data-share-key]")).forEach(function (button) {
      button.addEventListener("click", function () {
        window.GBCollabShare.open({
          resourceType: "note",
          resourceId: button.dataset.shareKey,
          title: "Share note",
        });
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
  }

  window.GBNotesActions = { bind: bind };
})();
