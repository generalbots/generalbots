"use strict";

/*
 * Sticky Notes reminder editor (#4031).
 * The card's "Remind me" button opens one inline date/time panel at a time on
 * that card. Save, Snooze, Dismiss and Cancel all go through the personal store
 * in modules/14_reminders.js, so the card is redrawn from the same state.
 */
(function () {
  if (!window.GBNotes) return;

  var HOUR_MS = 60 * 60 * 1000;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function store() {
    return window.GBNotesReminders || {};
  }

  function announce(key, fallback) {
    var node = document.getElementById("notesReminderStatus");
    if (!node) return;
    node.textContent = t(key, fallback);
    node.hidden = false;
  }

  function cardOf(node) {
    while (node) {
      if (node.classList && typeof node.classList.contains === "function" &&
        node.classList.contains("note-card")) return node;
      node = node.parentNode;
    }
    return null;
  }

  function inputValue(ms) {
    var date = new Date(ms);
    if (!isFinite(date.getTime())) return "";
    function pad(value) { return (value < 10 ? "0" : "") + value; }
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
  }

  function closePanel(panel) {
    if (!panel) return;
    if (panel.parentNode && typeof panel.parentNode.removeChild === "function") {
      panel.parentNode.removeChild(panel);
    } else {
      panel.hidden = true;
    }
  }

  function panelButton(row, label, action) {
    var node = document.createElement("button");
    node.type = "button";
    node.textContent = label;
    node.dataset.reminderAction = action;
    row.appendChild(node);
    return node;
  }

  function openEditor(buttonNode) {
    if (!buttonNode) return null;
    var api = store();
    var key = buttonNode.dataset ? String(buttonNode.dataset.remindKey || "") : "";
    var card = cardOf(buttonNode);
    if (!card || !key || typeof api.entry !== "function") return null;
    var existing = typeof card.querySelector === "function" ? card.querySelector(".note-reminder-panel") : null;
    if (existing) {
      var focus = existing.querySelector ? existing.querySelector("input") : null;
      if (focus && typeof focus.focus === "function") focus.focus();
      return existing;
    }
    var saved = api.entry(key);
    var panel = document.createElement("div");
    panel.className = "note-reminder-panel";
    var label = document.createElement("label");
    label.className = "note-reminder-label";
    label.textContent = saved
      ? t("notes-reminder-edit", "Edit reminder time")
      : t("notes-remind-me", "Remind me");
    var input = document.createElement("input");
    input.type = "datetime-local";
    input.step = "60";
    input.className = "note-reminder-input";
    input.value = inputValue(saved ? saved.dueAtMs : Math.ceil((Date.now() + HOUR_MS) / 300000) * 300000);
    label.appendChild(input);
    panel.appendChild(label);

    var row = document.createElement("div");
    row.className = "note-reminder-actions";
    panel.appendChild(row);
    var save = panelButton(row, t("notes-reminder-save", "Save reminder"), "save");
    save.addEventListener("click", function () {
      var when = new Date(input.value).getTime();
      if (!isFinite(when) || when <= 0) {
        announce("notes-reminder-invalid", "Pick a valid date and time.");
        if (typeof input.focus === "function") input.focus();
        return;
      }
      if (api.set(key, when)) closePanel(panel);
    });
    var snoozeButton = panelButton(row, t("notes-reminder-snooze", "Snooze 10 minutes"), "snooze");
    snoozeButton.addEventListener("click", function () {
      if (api.snooze(key, api.snoozeMs)) closePanel(panel);
    });
    if (saved) {
      var dismissButton = panelButton(row, t("notes-reminder-dismiss", "Dismiss reminder"), "dismiss");
      dismissButton.addEventListener("click", function () {
        if (api.dismiss(key)) closePanel(panel);
      });
    }
    var cancel = panelButton(row, t("action-cancel", "Cancel"), "cancel");
    cancel.addEventListener("click", function () { closePanel(panel); });
    input.addEventListener("keydown", function (event) {
      if (event && event.key === "Escape") closePanel(panel);
    });
    var limits = document.createElement("p");
    limits.className = "note-reminder-limits";
    limits.textContent = t("notes-reminder-limits",
      "Reminders stay in this browser and appear when you return to Sticky Notes.");
    panel.appendChild(limits);
    card.appendChild(panel);
    if (typeof input.focus === "function") input.focus();
    return panel;
  }

  window.GBNotesReminderEditor = { open: openEditor, inputValue: inputValue };
  if (window.GBNotesReminders) window.GBNotesReminders.openEditor = openEditor;
})();
