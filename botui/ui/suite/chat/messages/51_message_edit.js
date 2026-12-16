"use strict";
/*
 * #3857 — "Edit" edits the message in place.
 *
 * The per-message Edit action used to copy the message text into #messageInput
 * and dispatch an `input` event. That displaced any unsent question and let the
 * 200 ms draft timer persist the replacement. Editing now opens a local buffer
 * on the message itself: the composer and its saved draft are never touched,
 * Save replaces only this message, Escape returns the original text, and focus
 * goes back to the Edit button.
 */
(function (window, document) {
  function messageText(div) {
    if (!div) return "";
    if (div.dataset && typeof div.dataset.originalContent === "string" && div.dataset.originalContent) {
      return div.dataset.originalContent;
    }
    var textEl = div.querySelector(".gb-message-text");
    if (textEl) return (textEl.textContent || "").trim();
    var content = div.querySelector(".message-content");
    return (content ? (content.textContent || "") : (div.textContent || "")).trim();
  }

  function focusBack(btn, div) {
    try {
      if (btn && btn.isConnected && typeof btn.focus === "function") {
        btn.focus();
        return;
      }
    } catch (error) { }
    try {
      if (div && typeof div.focus === "function") div.focus();
    } catch (error) { }
  }

  function actionButton(label, className) {
    var el = document.createElement("button");
    el.type = "button";
    el.className = "message-action-btn " + className;
    el.textContent = label;
    return el;
  }

  function restore(div, state) {
    if (state.editedTextEl && state.stash) state.editedTextEl.remove();
    if (state.stash) {
      var bar = state.host.querySelector(".message-actions");
      var originals = Array.prototype.slice.call(state.stash.childNodes || []);
      for (var i = 0; i < originals.length; i++) {
        state.host.insertBefore(originals[i], bar || null);
      }
      state.stash.remove();
    } else if (state.editedTextEl) {
      state.editedTextEl.textContent = state.originalText;
    }
    if (state.hadDataset) div.dataset.originalContent = state.originalText;
    else if (div.dataset) delete div.dataset.originalContent;
  }

  function apply(div, state, value) {
    var host = state.host;
    var bar = host.querySelector(".message-actions");
    var textEl = null;
    if (state.sender === "user") textEl = host.querySelector(".gb-message-text");
    if (textEl) {
      textEl.textContent = value;
      state.editedTextEl = textEl;
      state.stash = null;
      return;
    }
    // Bot answers have no text wrapper: keep the original DOM in a hidden
    // stash so Undo can put every node back exactly where it was.
    var stash = document.createElement("div");
    stash.className = "gb-message-original";
    stash.hidden = true;
    var nodes = Array.prototype.slice.call(host.childNodes || []);
    for (var i = 0; i < nodes.length; i++) {
      if (nodes[i] !== bar) stash.appendChild(nodes[i]);
    }
    textEl = document.createElement("div");
    textEl.className = "gb-message-text gb-edited-answer";
    textEl.textContent = value;
    host.insertBefore(stash, bar || null);
    host.insertBefore(textEl, bar || null);
    state.editedTextEl = textEl;
    state.stash = stash;
  }

  function statusRow(div, state) {
    var old = div.querySelector(".gb-message-edit-status");
    if (old) old.remove();
    var row = document.createElement("div");
    row.className = "gb-message-edit-status";
    row.setAttribute("role", "status");
    row.setAttribute("aria-live", "polite");
    var label = document.createElement("span");
    label.textContent = window.gbChatText("chat-edit-saved", "Answer updated");
    var undo = actionButton(window.gbChatText("chat-edit-undo", "Undo"),
      "gb-message-edit-undo");
    undo.addEventListener("click", function (event) {
      event.preventDefault();
      restore(div, state);
      row.remove();
      focusBack(state.btn, div);
    });
    row.appendChild(label);
    row.appendChild(undo);
    div.appendChild(row);
  }

  function open(div, sender, btn) {
    if (!div) return false;
    if (div._gbEditState) {
      try { div._gbEditState.area.focus(); } catch (error) { }
      return true;
    }
    var host = div.querySelector(".message-content") || div;
    var originalText = messageText(div);
    if (!originalText) return false;
    var oldStatus = div.querySelector(".gb-message-edit-status");
    if (oldStatus) oldStatus.remove();

    var state = {
      host: host,
      sender: sender,
      btn: btn,
      originalText: originalText,
      hadDataset: !!(div.dataset && typeof div.dataset.originalContent === "string"),
      hostWasHidden: !!host.hidden,
      editor: null,
      area: null,
      stash: null,
      editedTextEl: null
    };

    var editor = document.createElement("div");
    editor.className = "gb-message-editor";
    var area = document.createElement("textarea");
    area.className = "gb-message-editor-input";
    area.value = originalText;
    area.setAttribute("rows", String(Math.min(10, Math.max(2, originalText.split(/\r?\n/).length))));
    area.setAttribute("aria-label", window.gbChatText("chat-edit-answer", "Edit message"));
    area.setAttribute("spellcheck", "false");
    var actions = document.createElement("div");
    actions.className = "gb-message-editor-actions";
    var save = actionButton(window.gbChatText("chat-edit-save", "Save"),
      "gb-message-editor-save");
    var cancel = actionButton(window.gbChatText("chat-edit-cancel", "Cancel"),
      "gb-message-editor-cancel");
    actions.appendChild(save);
    actions.appendChild(cancel);
    editor.appendChild(area);
    editor.appendChild(actions);
    div.appendChild(editor);
    host.hidden = true;
    state.editor = editor;
    state.area = area;
    div._gbEditState = state;

    function commit(event) {
      if (event) event.preventDefault();
      var value = String(area.value || "");
      if (!value.trim()) {
        try { area.focus(); } catch (error) { }
        return;
      }
      editor.remove();
      delete div._gbEditState;
      div.dataset.originalContent = value;
      host.hidden = state.hostWasHidden;
      apply(div, state, value);
      statusRow(div, state);
      focusBack(btn, div);
    }

    function cancelEdit(event) {
      if (event) event.preventDefault();
      editor.remove();
      host.hidden = state.hostWasHidden;
      delete div._gbEditState;
      focusBack(btn, div);
    }

    save.addEventListener("click", commit);
    cancel.addEventListener("click", cancelEdit);
    area.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        cancelEdit(event);
        return;
      }
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) commit(event);
    });
    try { area.focus(); } catch (error) { }
    try { area.setSelectionRange(area.value.length, area.value.length); } catch (error) { }
    return true;
  }

  window.GBChatMessageEdit = { open: open, messageText: messageText };
})(window, document);
