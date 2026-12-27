"use strict";


var vmReferencePattern = /\[([^\]\n]{1,200})\]\(vmfile:([^)\s]+)\)/g;

function vmReferenceCardElement(label, target) {
  var parts = vmSplitTarget(target);
  if (!parts || !parts.path) return null;
  var card = document.createElement("span");
  card.className = "gb-attachment";
  card.dataset.path = parts.path;
  card.dataset.conversationId = parts.conversationId || "";
  card.dataset.contentType = vmFileMimeType(parts.path);
  card.dataset.order = "0";
  card.innerHTML =
    '<span class="gb-attachment-icon">' + vmFileIcon(parts.path) + "</span>" +
    '<span class="gb-attachment-order">0</span>' +
    '<a class="gb-attachment-name" href="#" target="_blank" rel="noopener noreferrer"></a>' +
    '<span class="gb-content-type-badge gb-type-badge">' + vmEscapeHtml(vmContentTypeBadge(parts.path)) + "</span>" +
    '<span class="gb-attachment-desc gb-attachment-minor">' + vmEscapeHtml(vmAttachmentDescription(parts.path)) + "</span>" +
    '<span class="gb-latest-chip gb-attachment-latest">Latest</span>' +
    vmAttachmentButtons(parts.path);
  card.querySelector(".gb-attachment-name").textContent =
    (label || "").trim() || parts.path.split("/").pop();
  return card;
}

function vmRenderCodeReferences(root) {
  if (!root || !root.querySelectorAll) return;
  var blocks = root.querySelectorAll("pre code, code.gb-code-body");
  for (var b = 0; b < blocks.length; b++) {
    var block = blocks[b];
    if (block.querySelector(".gb-attachment")) continue;
    var text = block.textContent || "";
    if (text.indexOf("vmfile:") === -1) continue;
    var fragment = document.createDocumentFragment();
    var last = 0;
    var hit;
    vmReferencePattern.lastIndex = 0;
    while ((hit = vmReferencePattern.exec(text)) !== null) {
      if (hit.index > last) fragment.appendChild(document.createTextNode(text.slice(last, hit.index)));
      var card = vmReferenceCardElement(hit[1], hit[2]);
      if (card) fragment.appendChild(card);
      last = hit.index + hit[0].length;
    }
    if (last === 0) continue;
    if (last < text.length) fragment.appendChild(document.createTextNode(text.slice(last)));
    while (block.firstChild) block.removeChild(block.firstChild);
    block.appendChild(fragment);
  }
}

function vmRenderInlineReferences(root) {
  if (!root || !root.querySelectorAll) return;
  var nodes = root.querySelectorAll(".message-content, .bot-message, .message-text");
  var pattern = vmReferencePattern;
  for (var i = 0; i < nodes.length; i++) {
    var node = nodes[i];
    if (node.querySelector(".gb-attachment")) continue;
    var walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT, null);
    var targets = [];
    var textNode;
    while ((textNode = walker.nextNode())) {
      if (textNode.nodeValue && textNode.nodeValue.indexOf("vmfile:") !== -1) {
        targets.push(textNode);
      }
    }
    if (!targets.length) continue;
    for (var t = 0; t < targets.length; t++) {
      var current = targets[t];
      var value = current.nodeValue;
      var replaced = document.createDocumentFragment();
      var last = 0;
      var hit;
      pattern.lastIndex = 0;
      while ((hit = pattern.exec(value)) !== null) {
        if (hit.index > last) {
          replaced.appendChild(document.createTextNode(value.slice(last, hit.index)));
        }
        var card = vmReferenceCardElement(hit[1], hit[2]);
        if (!card) continue;
        replaced.appendChild(card);
        last = hit.index + hit[0].length;
      }
      if (!replaced.childNodes.length) continue;
      if (last < value.length) {
        replaced.appendChild(document.createTextNode(value.slice(last)));
      }
      if (current.parentNode) current.parentNode.replaceChild(replaced, current);
    }
  }
}

function vmDropEmptyListItems(root) {
  if (!root || !root.querySelectorAll) return;
  var items = root.querySelectorAll("li");
  for (var i = 0; i < items.length; i++) {
    var li = items[i];
    if (li.textContent.trim() !== "") continue;
    if (!li.querySelector(".gb-attachment")) continue;
    var list = li.parentElement;
    if (!list || !list.parentElement) continue;
    while (li.firstChild) {
      list.parentElement.insertBefore(li.firstChild, list);
    }
    li.remove();
    if (!list.querySelector("li")) {
      var heading = list.previousElementSibling;
      list.remove();
      if (heading && /^(files|arquivos)\s*:?$/i.test((heading.textContent || "").trim())) {
        heading.remove();
      }
    }
  }
}

function hydrateVmAttachmentsNow(container) {
  if (!container) return Promise.resolve();
  if (typeof ChatState === "undefined" || !ChatState.suppressPersist) {
    vmFolderOrder = {};
  }
  var ownerConversation = vmConversationIdForElement(container);
  var conversationPromise = ownerConversation
    ? Promise.resolve(ownerConversation)
    : vmCurrentConversationId();
  vmRenderCodeReferences(container);
  vmRenderInlineReferences(container);
  vmDropEmptyListItems(container);
  var cards = container.querySelectorAll(".gb-attachment");
  for (var i = 0; i < cards.length; i++) vmBindAttachment(cards[i]);

  var anchor = vmAttachmentAnchor(container);
  if (!anchor) return;
  vmGroupAttachments(anchor);

  if (typeof ChatState !== "undefined" && ChatState.suppressPersist) {
    conversationPromise.then(function (conversationId) {
      if (!conversationId) return;
      var seen = VmAttachments.renderedPaths[conversationId];
      if (!seen) {
        seen = {};
        VmAttachments.renderedPaths[conversationId] = seen;
      }
      var cards = anchor.querySelectorAll(".gb-attachment");
      for (var index = 0; index < cards.length; index++) {
        if (cards[index].dataset.path) seen[cards[index].dataset.path] = true;
      }
      return vmAttachmentsRequest(
        "/api/agent/vm/files?conversation_id=" + encodeURIComponent(conversationId)
      ).then(function (data) {
        ((data && data.files) || []).forEach(function (name) {
          seen["output/" + name] = true;
        });
      });
    }).catch(function () {   });
    return Promise.resolve();
  }
  return conversationPromise
    .then(function (conversationId) {
      if (!conversationId) return;
      var seen = VmAttachments.renderedPaths[conversationId];
      if (!seen) {
        seen = {};
        VmAttachments.renderedPaths[conversationId] = seen;
      }
      var fallbackPane = anchor.closest ? anchor.closest(".chat-pane-messages") : null;
      var fallback = null;
      if (fallbackPane) {
        var paneBots = fallbackPane.querySelectorAll(".message.bot");
        fallback = paneBots.length ? paneBots[paneBots.length - 1] : null;
      }
      fallback = fallback || vmLatestBotMessage() || anchor;
      var present = {};
      var existing = fallback.querySelectorAll(".gb-attachment");
      for (var j = 0; j < existing.length; j++) {
        present[existing[j].dataset.path] = true;
        seen[existing[j].dataset.path] = true;
      }
      return vmAttachmentsRequest(
        "/api/agent/vm/files?conversation_id=" + encodeURIComponent(conversationId)
      ).then(function (data) {
        var files = (data && data.files) || [];
        var missing = files.filter(function (name) {
          var path = "output/" + name;
          return !seen[path] && !present[path];
        });
        if (!missing.length) {
          vmGroupAttachments(fallback);
          return;
        }
        if (!fallback.isConnected) return;
        var wrapper = document.createElement("div");
        wrapper.className = "gb-attachments";
        missing.forEach(function (name) {
          var path = "output/" + name;
          var card = vmAppendCard(wrapper, conversationId, path, name);
          if (card) card.dataset.gbOlder = "1";
          seen[path] = true;
        });
        var target = fallback.querySelector(".message-content") || fallback;
        target.appendChild(wrapper);
        vmGroupAttachments(fallback);
        if (
          typeof ChatState !== "undefined" &&
          !ChatState.isUserScrolling &&
          typeof scrollToBottom === "function"
        ) {
          scrollToBottom(false);
        }
      });
    });
}

function hydrateVmAttachments(container) {
  if (!container) return Promise.resolve(true);
  var run = function () { return hydrateVmAttachmentsNow(container); };
  try {
    return Promise.resolve(run()).then(function () { return true; }, function (err) {
      vmNotifyError(err, run);
      return false;
    });
  } catch (err) {
    vmNotifyError(err, run);
    return Promise.resolve(false);
  }
}

(function vmWatchRunAttachments() {
  if (typeof MutationObserver !== "function") return;
  var timer = null;
  function sweep() {
    var pane = document.getElementById("messages");
    if (!pane) return;
    var bots = pane.querySelectorAll(".message.bot");
    for (var i = 0; i < bots.length; i++) {
      var msg = bots[i];
      if (msg.querySelector(".gb-attachment")) continue;
      if ((msg.textContent || "").indexOf("vmfile:") === -1) continue;
      hydrateVmAttachments(msg);
    }
  }
  function watch() {
    if (!document.body) return;
    new MutationObserver(function () {
      if (timer) return;
      timer = setTimeout(function () { timer = null; sweep(); }, 150);
    }).observe(document.body, { childList: true, subtree: true });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", watch, { once: true });
  } else {
    watch();
  }
})();
