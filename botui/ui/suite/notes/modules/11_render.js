"use strict";

/*
 * Sticky Notes board rendering (#4135).
 * Card markup and placement live here so the core store stays small. Every
 * board note is absolutely positioned: saved cards keep their coordinates and
 * new or coordinate-less cards take a free slot. The newest card is on top and
 * a freshly created note receives focus in its editor.
 */
(function () {
  if (!window.GBNotes) return;

  var pendingFocusKey = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function core() {
    return window.GBNotesCore || {};
  }

  function escapeHtml(text) {
    if (typeof core().escape === "function") return core().escape(text);
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function palette() {
    var colors = core().colors;
    return Array.isArray(colors) && colors.length ? colors : ["#fef3c7"];
  }

  function boardElement() {
    if (typeof core().board === "function") return core().board();
    return document.getElementById("notesBoard") || document.getElementById("notes-list");
  }

  function hasCoords(note) {
    return !!note && typeof note.x === "number" && typeof note.y === "number";
  }

  function countLabel(visible, total) {
    if (visible !== total) {
      return t("notes-count-filtered", "{visible} of {total} notes", { visible: visible, total: total });
    }
    return total === 1
      ? t("notes-count-one", "1 note")
      : t("notes-count", "{count} notes", { count: total });
  }

  function clearBoard(board) {
    board.innerHTML = "";
    board.style.position = "";
    board.style.minHeight = "";
    pendingFocusKey = null;
  }

  // A filter with no cards is not an empty board: offer a way back to All.
  function groupEmpty(board) {
    clearBoard(board);
    if (window.gbStates && typeof window.gbStates.empty === "function") {
      window.gbStates.empty(board, {
        icon: "note",
        titleKey: "notes-groups-empty-title",
        titleFallback: "No notes in this group",
        descKey: "notes-groups-empty-desc",
        descFallback: "Move a note here from its Move to group menu, or create a new one.",
        actionKey: "notes-groups-empty-action",
        actionFallback: "Show all notes",
        onAction: function () { window.GBNotesGroups.setSelected("all"); },
      });
      return;
    }
    board.innerHTML = "";
    var empty = document.createElement("div");
    empty.className = "notes-empty";
    empty.setAttribute("role", "status");
    empty.setAttribute("aria-live", "polite");
    empty.textContent = t("notes-groups-empty-title", "No notes in this group");
    board.appendChild(empty);
    var action = document.createElement("button");
    action.type = "button";
    action.className = "notes-groups-action";
    action.textContent = t("notes-groups-empty-action", "Show all notes");
    action.addEventListener("click", function () { window.GBNotesGroups.setSelected("all"); });
    board.appendChild(action);
  }

  function render() {
    var board = boardElement();
    if (!board) return;
    var denied = core().denied && core().denied();
    var add = document.getElementById("notesAdd");
    if (add) add.disabled = !!denied;
    if (denied) {
      clearBoard(board);
      ["notesCount", "notesReminderBanner", "notesGroupsPanel"].forEach(function (id) {
        var node = document.getElementById(id);
        if (node && id === "notesCount") node.textContent = "";
        else if (node) node.hidden = true;
      });
      return;
    }
    var all = window.GBNotes.list();
    // Filtering hides cards, never re-arranges them: placement is computed for
    // the whole board so every note keeps its coordinates across group switches.
    var items = window.GBNotesGroups ? window.GBNotesGroups.filter(all) : all;
    if (window.GBNotesPin) {
      items = items.slice().sort(function (a, b) {
        var pa = window.GBNotesPin.has(window.GBNotes.keyOf(a)) ? 1 : 0;
        var pb = window.GBNotesPin.has(window.GBNotes.keyOf(b)) ? 1 : 0;
        return pb - pa;
      });
    }
    var count = document.getElementById("notesCount");
    if (count) count.textContent = countLabel(items.length, all.length);
    if (!all.length) {
      clearBoard(board);
      if (window.GBNotesGroups) window.GBNotesGroups.refresh();
      if (window.gbStates) {
        window.gbStates.empty(board, {
          icon: "note",
          titleKey: "notes-empty-title",
          titleFallback: "No notes yet",
          descKey: "notes-empty-desc",
          descFallback: "Sticky notes stay on your board until you delete them. Capture a thought before it goes.",
          actionKey: "notes-empty-action",
          actionFallback: "Create your first note",
          onAction: function () { window.GBNotes.add(); },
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
    if (!items.length) {
      groupEmpty(board);
      if (window.GBNotesGroups) window.GBNotesGroups.refresh();
      return;
    }

    var order = {};
    all.forEach(function (n, i) { order[window.GBNotes.keyOf(n)] = i; });
    var listView = !!(window.GBNotesView && window.GBNotesView.isList());
    var placement = !listView && window.GBNotesPlacement
      ? window.GBNotesPlacement.assign(board, all)
      : null;
    var positions = placement ? placement.positions : null;
    var positioned = !listView && (positions ? true : all.some(hasCoords));
    var serverMode = typeof core().isServer === "function" ? core().isServer() : false;
    var defaults = palette();
    board.style.position = positioned ? "relative" : "";
    board.style.minHeight = positioned ? (placement ? placement.height : 600) + "px" : "";
    board.innerHTML = items
      .map(function (n, i) {
        var key = window.GBNotes.keyOf(n);
        var editable = window.GBNotes.canEdit(n);
        var slot = positions ? positions[key] : (hasCoords(n) ? { x: n.x, y: n.y } : null);
        // Newest note first: it must stay on top of identical/overlapping cards.
        var rank = order[key] === undefined ? i : order[key];
        var zIndex = 10 + (all.length - rank);
        var posStyle = "";
        if (!listView && slot) {
          posStyle = "position:absolute;left:" + slot.x + "px;top:" + slot.y + "px;width:220px;z-index:" + zIndex + ";" + (editable ? "cursor:grab;" : "");
        }
        var notePreview = String(n.text || "").slice(0, 30).replace(/"/g, "&quot;");
        var keyAttr = ' data-key="' + escapeHtml(key) + '" data-ts="' + String(n.ts) + '" data-z="' + zIndex + '"';
        // A personal reminder is attached to the note key, never to shared text.
        var reminder = window.GBNotesReminders ? window.GBNotesReminders.entry(key) : null;
        var reminderDue = !!(reminder && reminder.dueAtMs <= Date.now());
        var reminderTime = reminder ? window.GBNotesReminders.format(reminder) : "";
        var reminderLabel = reminder
          ? t("notes-reminder-due", "Reminder due {time}", { time: reminderTime })
          : t("notes-remind-me", "Remind me");
        var pinned = window.GBNotesPin ? window.GBNotesPin.has(key) : false;
        var pinLabel = pinned
          ? t("notes-unpin", "Unpin note: {title}", { title: notePreview || t("notes-reminder-untitled", "Untitled note") })
          : t("notes-pin", "Pin note: {title}", { title: notePreview || t("notes-reminder-untitled", "Untitled note") });
        var pinBtn = '<button class="note-pin' + (pinned ? " is-pinned" : "") +
          '" data-pin-key="' + escapeHtml(key) + '" aria-pressed="' + (pinned ? "true" : "false") +
          '" title="' + escapeHtml(pinLabel) + '" aria-label="' + escapeHtml(pinLabel) + '">' +
          (window.GBIcons ? window.GBIcons.html("pin", 14) : "★") + '</button>';
        var remindBtn = '<button class="note-remind' + (reminder ? " is-set" : "") +
          (reminderDue ? " is-overdue" : "") + '" data-remind-key="' + escapeHtml(key) +
          '" title="' + escapeHtml(reminderLabel) + '" aria-label="' + escapeHtml(reminderLabel) +
          '">' +
          (window.GBIcons ? window.GBIcons.html(reminder ? "bell" : "clock", 14) : "⏰") + '</button>';
        var colorLabel = escapeHtml(t("notes-change-color", "Change note color"));
        var colorBtn = editable && !n.pending
          ? '<button class="note-color" data-color-key="' + escapeHtml(key) + '" title="' + colorLabel +
            '" aria-label="' + colorLabel + '">🎨</button>' : "";
        var shareBtn = serverMode && n.mine && window.GBCollabShare
          ? '<button class="note-share" data-share-key="' + escapeHtml(key) + '" title="' + escapeHtml(t("action-share", "Share")) + '" aria-label="' + escapeHtml(t("notes-share-note", "Share note: {title}", { title: notePreview })) + '">' + (window.GBIcons ? window.GBIcons.html("arrowUpRight", 14) : "") + '</button>'
          : "";
        // Personal project membership, chosen from a labelled select so moving
        // a card is keyboard-only and never depends on dragging (#4030).
        var groupSelect = window.GBNotesGroups
          ? window.GBNotesGroups.selectMarkup(key, t("notes-groups-move-note",
            "Move note to group: {title}", { title: notePreview || t("notes-reminder-untitled", "Untitled note") }))
          : "";
        return (
          '<div class="note-card' + (pinned ? " is-pinned" : "") + '" style="background:' + escapeHtml(/^#[a-f0-9]{6}$/i.test(n.color) ? n.color : defaults[0]) + ";" + posStyle + '"' + keyAttr +
          (reminderDue ? ' data-remind-due="1"' : "") + '>' +
          '<textarea data-key="' + escapeHtml(key) + '" data-gb-field="text" placeholder="Write…"' + (editable ? "" : " readonly") + ">" + escapeHtml(n.text) + "</textarea>" +
          '<div class="note-card-footer">' +
          '<span class="note-time">' + gbFormatDateTime(new Date(n.ts)) + "</span>" +
          colorBtn + pinBtn +
          remindBtn +
          shareBtn +
          '<button class="note-chat" data-chat-key="' + escapeHtml(key) + '" title="' + escapeHtml(t("notes-chat-task", "Turn this note into a task draft")) + '" aria-label="' + escapeHtml(t("notes-chat-task", "Turn this note into a task draft")) + '">' + (window.GBIcons ? window.GBIcons.html("message", 14) : "💬") + "</button>" +
          (window.GBNotes.canDelete(n) ? '<button class="note-del" data-del-key="' + escapeHtml(key) +
            '" title="' + escapeHtml(t("action-delete", "Delete")) + '" aria-label="' +
            escapeHtml(t("notes-delete-note", "Delete note: {title}", { title: notePreview })) + '">' +
            (window.GBIcons ? window.GBIcons.html("close", 14) : "") + '</button>' : "") +
          "</div>" +
          groupSelect +
          "</div>"
        );
      })
      .join("");

    Array.from(board.querySelectorAll("textarea[data-key]")).forEach(function (ta) {
      ta.addEventListener("input", function () { window.GBNotes.textChanged(ta.dataset.key, ta.value); });
      ta.addEventListener("blur", function () { window.GBNotes.flushText(ta.dataset.key); });
    });

    if (window.GBNotesGroups) {
      Array.from(board.querySelectorAll("[data-group-key]")).forEach(function (select) {
        select.addEventListener("change", function () {
          window.GBNotesGroups.move(select.dataset.groupKey, select.value || null);
        });
      });
    }

    Array.from(board.querySelectorAll("[data-color-key]")).forEach(function (button) {
      button.addEventListener("click", function () {
        window.GBNotes.recolor(button.dataset.colorKey);
      });
    });

    Array.from(board.querySelectorAll("[data-pin-key]")).forEach(function (btn) {
      btn.addEventListener("click", function (event) {
        event.preventDefault();
        if (window.GBNotesPin) window.GBNotesPin.toggle(btn.getAttribute("data-pin-key"));
      });
    });

    Array.from(board.querySelectorAll("[data-del-key]")).forEach(function (btn) {
      btn.addEventListener("click", function () {
        var key = btn.dataset.delKey;
        window.GBModal.confirm(
          t("notepad-delete-confirm", "Delete this note?"),
          function () { window.GBNotes.remove(key, { record: true }); }
        );
      });
    });

    if (window.GBNotesActions) window.GBNotesActions.bind(board);
    if (window.GBNotesArrange) window.GBNotesArrange.attach(board);
    if (window.GBNotesReminders) window.GBNotesReminders.refreshBanner();
    if (window.GBNotesGroups) window.GBNotesGroups.refresh();

    if (pendingFocusKey) {
      focusCard(board, pendingFocusKey);
      pendingFocusKey = null;
    }
  }

  // Put the caret in a note's editor and bring its card into view (#4135).
  function focusCard(board, key) {
    var cards = Array.from(board.querySelectorAll(".note-card"));
    for (var i = 0; i < cards.length; i += 1) {
      if (cards[i].getAttribute("data-key") !== String(key)) continue;
      var editor = cards[i].querySelector("textarea[data-key]");
      if (!editor) return false;
      if (typeof editor.scrollIntoView === "function") {
        editor.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
      if (typeof editor.focus === "function") editor.focus({ preventScroll: true });
      return true;
    }
    return false;
  }

  function focusOn(key) {
    pendingFocusKey = key === null || key === undefined ? null : String(key);
  }

  window.GBNotesRender = { draw: render, focusOn: focusOn };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", render, { once: true });
  } else {
    render();
  }
})();
