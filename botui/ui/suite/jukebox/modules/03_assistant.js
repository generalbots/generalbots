"use strict";

// #3520 — contextual Chat handoff. The panel is the shared #3464 contract:
// a removable chip, an editable question and a recheck before opening Chat.
// Nothing here sends a message or starts audio.
(function (window) {
  if (window.GBJukeboxAssistantBridge) return;

  var handle = null;

  function attach(host, config) {
    if (!window.GBEntityChat || !host || !config) return null;
    handle = window.GBEntityChat.attach(host, {
      entity: { type: "app", id: "jukebox", name: config.name || "Station" },
      context: typeof config.context === "function" ? config.context() : config.context,
      question: config.question || "",
      recheck: config.recheck
    });
    return handle;
  }

  function update(next) {
    if (handle && typeof handle.update === "function") handle.update(next || {});
  }

  window.GBJukeboxAssistantBridge = { attach: attach, update: update };
})(window);
