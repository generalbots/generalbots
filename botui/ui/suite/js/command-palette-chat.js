"use strict";

/*
 * Command palette — handing a command to Chat (#3599).
 *
 * The palette never executes a command itself: a selected command is written
 * into the chat composer as a draft the user reviews and sends, or, when the
 * composer is not mounted, offered through the shared entity-chat handoff.
 * Nothing here dispatches Enter.
 */
(function (window, document) {
  if (window.GBPaletteChat) return;

  function send(cmd, tr) {
    if (!cmd) return;
    var text = cmd.method && cmd.path
      ? tr("palette-execute", "Execute {method} {path} and summarize the result.", {
        method: cmd.method,
        path: cmd.path,
      })
      : tr("palette-use-command", "Use the {command} command to {summary}.", {
        command: cmd.name || "command",
        summary: cmd.summary || cmd.label || "",
      });

    var input = document.getElementById("messageInput");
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
    input.value = text;
    input.dispatchEvent(new Event("input"));
    if (typeof input.focus === "function") input.focus();
  }

  window.GBPaletteChat = { send: send };
})(window, document);
