(function (window, document) {
  "use strict";
  var H = (document.__gb_mod_preview_host = {});

  function siblingPaths(list) {
    if (typeof list === "string") list = list.split(",");
    var seen = {};
    var out = [];
    (Array.isArray(list) ? list : []).forEach(function (entry) {
      var path = typeof entry === "string" ? entry : (entry && (entry.path || entry.file));
      if (!path || seen[path]) return;
      seen[path] = true;
      out.push(path);
    });
    return out;
  }

  function conversationMatches(node, conversation) {
    if (!conversation) return true;
    var own = node && node.getAttribute ? (node.getAttribute("data-conversation-id") || "") : "";
    return !own || own === conversation;
  }

  function cardIsVisible(node) {
    if (!node) return false;
    if (node.hidden) return false;
    var style = node.style || {};
    if (style.display === "none" || style.visibility === "hidden") return false;
    if (typeof node.getBoundingClientRect === "function") {
      var rect = node.getBoundingClientRect();
      if (rect && (rect.width <= 0 || rect.height <= 0)) return false;
    }
    return true;
  }

  function attachmentCard(path, conversation) {
    if (!path || typeof document.querySelectorAll !== "function") return null;
    var nodes = document.querySelectorAll(
      "#messages .gb-attachment[data-path], .chat-pane-messages .gb-attachment[data-path]"
    );
    var fallback = null;
    for (var i = 0; i < nodes.length; i += 1) {
      var node = nodes[i];
      if ((node.getAttribute("data-path") || "") !== path) continue;
      if (!conversationMatches(node, conversation)) continue;
      if (!fallback) fallback = node;
      if (cardIsVisible(node)) return node;
    }
    return fallback;
  }

  function closestOf(node, selector) {
    return node && typeof node.closest === "function" ? node.closest(selector) : null;
  }

  /* The list belongs to the host selection that opened Preview: its output
   * folder when the card has one, else its message, else the chat pane. */
  function attachmentScope(path, conversation) {
    var card = attachmentCard(path, conversation);
    if (card) {
      var scope =
        closestOf(card, ".gb-attachment-folder") ||
        closestOf(card, ".gb-attachments") ||
        closestOf(card, ".message") ||
        closestOf(card, ".chat-pane-messages");
      if (scope) return scope;
    }
    return document.getElementById ? document.getElementById("messages") : null;
  }

  function pathsIn(scope, conversation) {
    if (!scope || typeof scope.querySelectorAll !== "function") return [];
    var nodes = scope.querySelectorAll(".gb-attachment[data-path]");
    var entries = [];
    for (var i = 0; i < nodes.length; i += 1) {
      if (!conversationMatches(nodes[i], conversation)) continue;
      entries.push(nodes[i].getAttribute("data-path") || "");
    }
    return siblingPaths(entries);
  }

  function discoverSiblings(currentPath, conversation) {
    var scoped = pathsIn(attachmentScope(currentPath, conversation), conversation);
    if (scoped.length) return scoped;
    if (currentPath) return [currentPath];
    return [];
  }

  function focusAttachment(path, conversation) {
    var card = attachmentCard(path, conversation);
    if (!card) return false;
    var target = (card.querySelector && card.querySelector(".gb-attachment-name")) || card;
    if (!target || typeof target.focus !== "function") return false;
    if (!target.hasAttribute || !target.hasAttribute("tabindex")) {
      if (target.setAttribute) target.setAttribute("tabindex", "-1");
    }
    try {
      target.focus({ preventScroll: true });
    } catch (e) {
      target.focus();
    }
    return true;
  }

  function focusPreview(root) {
    if (!root || typeof root.focus !== "function") return;
    if (root.setAttribute && (!root.hasAttribute || !root.hasAttribute("tabindex"))) {
      root.setAttribute("tabindex", "-1");
    }
    try {
      root.focus({ preventScroll: true });
    } catch (e) {
      root.focus();
    }
  }

  function previewOwnsFocus(root, active) {
    if (root && (root === active || (root.contains && root.contains(active)))) return true;
    var wm = window.WindowManager;
    return !!(wm && String(wm.activeWindowId || "").indexOf("preview") === 0);
  }

  H.siblingPaths = siblingPaths;
  H.attachmentCard = attachmentCard;
  H.attachmentScope = attachmentScope;
  H.pathsIn = pathsIn;
  H.discoverSiblings = discoverSiblings;
  H.focusAttachment = focusAttachment;
  H.focusPreview = focusPreview;
  H.previewOwnsFocus = previewOwnsFocus;
})(window, document);
