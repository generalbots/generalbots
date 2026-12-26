"use strict";
/* #4799 — suggest installing BotPlugin on clipboard shortcuts in Slides.
 * The listener only observes the shortcut; it never cancels the native event. */
(function (window, document) {
  "use strict";
  if (!window || !document || window.__gbSlidesClipboardSuggestBound) return;
  window.__gbSlidesClipboardSuggestBound = true;

  function closestApp(node) {
    if (!node) return null;
    if (node.nodeType === 3) node = node.parentNode;
    if (node && typeof node.closest === "function") {
      try {
        return node.closest('[data-gb-app="slides"]');
      } catch (error) {
        return null;
      }
    }
    return null;
  }

  function onKeyDown(event) {
    var bridge = window.GBBotPlugin;
    if (!bridge || typeof bridge.onClipboardShortcut !== "function") return;
    var root = closestApp(event && event.target);
    if (!root && document.activeElement) root = closestApp(document.activeElement);
    if (!root) return;
    bridge.onClipboardShortcut(event, { app: "slides", surface: root });
  }

  document.addEventListener("keydown", onKeyDown);
})(window, document);
