"use strict";

/*
 * Command palette — handing a command to Chat (#3599, #3783).
 *
 * The palette never executes a command itself: a selected command is written
 * into the chat composer as a draft the user reviews and sends, or, when the
 * composer is not mounted, offered through the shared entity-chat handoff.
 * Nothing here dispatches Enter.
 *
 * #3783 — when the composer already holds an unsent draft, the prompt is
 * offered in a separate preview instead of overwriting that draft. Keep
 * writing is the default; Insert at cursor never removes the selected text;
 * Replace draft is the only path that replaces the whole draft. The composer
 * and its content are re-checked before an approved change is applied, and
 * the input event is emitted only then.
 */
(function (window, document) {
  if (window.GBPaletteChat) return;

  var PREVIEW_ID = "gb-palette-draft";
  var INPUT_ID = "messageInput";

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function buildText(cmd, tr) {
    return cmd.method && cmd.path
      ? tr("palette-execute", "Execute {method} {path} and summarize the result.", {
        method: cmd.method,
        path: cmd.path,
      })
      : tr("palette-use-command", "Use the {command} command to {summary}.", {
        command: cmd.name || "command",
        summary: cmd.summary || cmd.label || "",
      });
  }

  function selectionOf(input) {
    var length = String(input.value == null ? "" : input.value).length;
    var start = typeof input.selectionStart === "number" ? input.selectionStart : null;
    var end = typeof input.selectionEnd === "number" ? input.selectionEnd : null;
    if (start == null || end == null) {
      var range = input.selectionRange;
      if (range && typeof range.start === "number" && typeof range.end === "number") {
        start = range.start;
        end = range.end;
      } else {
        start = length;
        end = length;
      }
    }
    start = Math.max(0, Math.min(length, start));
    end = Math.max(start, Math.min(length, end));
    return { start: start, end: end };
  }

  function conversationOf(input) {
    return input && (input.getAttribute("data-conversation-id") ||
      (window.ChatState && (window.ChatState.conversationId || window.ChatState.activeConversationId))) || "";
  }

  function emitInput(input) {
    var event;
    try {
      event = new Event("input", { bubbles: true });
    } catch (error) {
      event = new Event("input");
    }
    input.dispatchEvent(event);
  }

  function stage(input, text) {
    input.value = text;
    emitInput(input);
    if (typeof input.focus === "function") input.focus();
  }

  function currentComposer(snapshot) {
    var input = document.getElementById(INPUT_ID);
    return input && input === snapshot.input && conversationOf(input) === snapshot.conversation ? input : null;
  }

  function restore(snapshot) {
    var input = currentComposer(snapshot);
    if (!input) return;
    if (typeof input.focus === "function") input.focus();
    if (typeof input.setSelectionRange === "function") {
      try {
        input.setSelectionRange(snapshot.start, snapshot.end);
      } catch (error) {
        /* input type differs */
      }
    }
  }

  function previewHtml(text, tr) {
    return '<div class="gb-palette-head"><span class="gb-palette-draft-title">' +
      escapeHtml(tr("palette-draft-title", "Chat draft")) + "</span></div>" +
      '<div class="gb-palette-body gb-palette-draft-body">' +
      '<p class="gb-palette-draft-hint" id="gb-palette-draft-hint" role="status" aria-live="polite">' +
      escapeHtml(tr("palette-draft-hint",
        "Your unsent Chat draft is kept. Choose what to do with this prompt.")) + "</p>" +
      '<pre class="gb-palette-draft-preview" aria-label="' +
      escapeHtml(tr("palette-draft-preview-label", "Proposed prompt")) + '">' +
      escapeHtml(text) + "</pre>" +
      '<div class="gb-palette-draft-actions">' +
      '<button type="button" class="gb-palette-draft-keep" data-draft-action="keep">' +
      escapeHtml(tr("palette-draft-keep", "Keep writing")) + "</button>" +
      '<button type="button" data-draft-action="insert">' +
      escapeHtml(tr("palette-draft-insert", "Insert at cursor")) + "</button>" +
      '<button type="button" data-draft-action="replace">' +
      escapeHtml(tr("palette-draft-replace", "Replace draft")) + "</button>" +
      "</div></div>";
  }

  function apply(snapshot, text, action) {
    var caret;
    if (action === "replace") {
      snapshot.input.value = text;
      caret = text.length;
    } else {
      // Insert at cursor keeps the text that was selected: the prompt is
      // spliced in at the selection start, and the selection itself is not
      // deleted unless the user explicitly chose Replace draft.
      snapshot.input.value = snapshot.value.slice(0, snapshot.start) +
        text + snapshot.value.slice(snapshot.start);
      caret = snapshot.start + text.length;
    }
    emitInput(snapshot.input);
    return caret;
  }

  function offerPreview(input, text, tr) {
    var selection = selectionOf(input);
    var snapshot = {
      input: input,
      value: input.value,
      conversation: conversationOf(input),
      start: selection.start,
      end: selection.end,
    };

    var previous = document.getElementById(PREVIEW_ID);
    if (previous && typeof previous.remove === "function") previous.remove();

    var dialog = document.createElement("div");
    dialog.id = PREVIEW_ID;
    dialog.className = "gb-palette gb-palette-draft";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    dialog.setAttribute("aria-label", tr("palette-draft-title", "Chat draft"));
    dialog.innerHTML = previewHtml(text, tr);
    document.body.appendChild(dialog);

    function close() {
      if (typeof dialog.remove === "function") dialog.remove();
    }

    function onClick(e) {
      var target = e && e.target;
      if (!target || typeof target.closest !== "function") return;
      var button = target.closest("[data-draft-action]");
      if (!button) return;
      var action = button.getAttribute("data-draft-action");
      if (action === "keep") {
        close();
        restore(snapshot);
        return;
      }
      if (action !== "insert" && action !== "replace") return;
      if (!currentComposer(snapshot) || snapshot.input.value !== snapshot.value) {
        var hint = dialog.querySelector("#gb-palette-draft-hint");
        if (hint) {
          hint.textContent = tr("palette-draft-stale",
            "The Chat draft changed, so the prompt was not inserted.");
        }
        return;
      }
      var caret = apply(snapshot, text, action);
      close();
      var staged = currentComposer(snapshot);
      if (!staged) return;
      if (typeof staged.focus === "function") staged.focus();
      if (typeof staged.setSelectionRange === "function") {
        try {
          staged.setSelectionRange(caret, caret);
        } catch (error) {
          /* input type differs */
        }
      }
    }

    dialog.addEventListener("click", onClick);
    dialog.addEventListener("keydown", function (e) {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
        restore(snapshot);
      }
    });

    var keep = dialog.querySelector('[data-draft-action="keep"]');
    if (keep && typeof keep.focus === "function") keep.focus();
    return snapshot;
  }

  function send(cmd, tr) {
    if (!cmd) return;
    var text = buildText(cmd, tr);

    var input = document.getElementById(INPUT_ID);
    if (!input) {
      if (window.GBEntityChat && typeof window.GBEntityChat.mount === "function") {
        window.GBEntityChat.mount({
          title: tr("palette-title", "Command palette"),
          entity: { type: "app", id: "chat", name: cmd.name || cmd.label || "command" },
          context: tr("palette-kind-action", "Action") + ": " + (cmd.summary || cmd.label || ""),
          question: text,
        });
      }
      return;
    }
    if (input.value.length) {
      offerPreview(input, text, tr);
      return;
    }
    stage(input, text);
  }

  window.GBPaletteChat = { send: send };
})(window, document);
