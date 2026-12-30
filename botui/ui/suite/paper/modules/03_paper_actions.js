"use strict";
// #3506 — keep the writing surface calm while a processed selection becomes a
// reviewable list: every suggestion keeps its source, can be accepted once or
// dismissed, and never replaces the original note.
(function (window) {
  var suggestionSeq = 0;
  var saved = { range: null, text: "", noteId: "" };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function paperRoot() {
    if (window.__gbPaper && typeof window.__gbPaper.getRoot === "function") {
      var live = window.__gbPaper.getRoot();
      if (live) return live;
    }
    var app = document.getElementById ? document.getElementById("paper-app") : null;
    return app && (typeof app.isConnected !== "boolean" || app.isConnected) ? app : null;
  }

  function byId(id) {
    if (window.__gbPaper && typeof window.__gbPaper.getElementById === "function") {
      var resolved = window.__gbPaper.getElementById(id);
      if (resolved) return resolved;
    }
    var root = paperRoot();
    if (root && typeof root.querySelector === "function") {
      if (root.id === id) return root;
      var found = root.querySelector("#" + id);
      if (found && (typeof found.isConnected !== "boolean" || found.isConnected)) return found;
    }
    var fallback = document.getElementById ? document.getElementById(id) : null;
    return fallback && (typeof fallback.isConnected !== "boolean" || fallback.isConnected) ? fallback : null;
  }

  function editor() {
    if (window.__gbPaper && typeof window.__gbPaper.getEditor === "function") {
      var live = window.__gbPaper.getEditor();
      if (live) return live;
    }
    return byId("editor-content");
  }

  function noteId() {
    if (window.__gbPaper && typeof window.__gbPaper.getActiveDocumentId === "function") {
      var active = window.__gbPaper.getActiveDocumentId();
      if (active) return active;
    }
    var app = byId("paper-app");
    return (app && app.getAttribute("data-note-id")) || "note";
  }

  function capture() {
    var sel = window.getSelection ? window.getSelection() : null;
    var root = editor();
    if (!sel || !sel.rangeCount || !root) return;
    var range = sel.getRangeAt(0);
    if (!root.contains(range.commonAncestorContainer)) return;
    var text = String(range.toString() || "").trim();
    if (!text) return;
    saved = { range: range.cloneRange(), text: text, noteId: noteId() };
    var selectionInput = byId("selected-text-input");
    if (selectionInput && selectionInput.value !== text) selectionInput.value = text;
    var excerpt = byId("paper-selection-excerpt");
    if (excerpt) excerpt.textContent = text.length > 160 ? text.slice(0, 160) + "…" : text;
  }

  function restore() {
    if (!saved.range) return false;
    var root = editor();
    if (!root || !root.contains(saved.range.startContainer)) return false;
    var sel = window.getSelection ? window.getSelection() : null;
    if (!sel) return false;
    try {
      sel.removeAllRanges();
      sel.addRange(saved.range);
      root.focus({ preventScroll: true });
    } catch (error) {
      return false;
    }
    return true;
  }

  function viewSource(text) {
    if (restore()) {
      var range = saved.range;
      var node = range.startContainer;
      var el = node && node.nodeType === 1 ? node : (node ? node.parentElement : null);
      if (el && typeof el.scrollIntoView === "function") el.scrollIntoView({ block: "nearest", inline: "nearest" });
      return true;
    }
    var root = editor();
    if (!root) return false;
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      if ((walker.currentNode.nodeValue || "").indexOf(text) >= 0) {
        var found = document.createRange();
        found.selectNodeContents(walker.currentNode);
        var sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(found);
        return true;
      }
    }
    return false;
  }

  function acceptedStorageKey() {
    return "gb-paper-accepted:" + noteId();
  }

  function acceptedSet() {
    try {
      var raw = window.sessionStorage.getItem(acceptedStorageKey());
      var list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list : [];
    } catch (error) {
      return [];
    }
  }

  function remember(text) {
    var list = acceptedSet();
    if (list.indexOf(text) < 0) list.push(text);
    try { window.sessionStorage.setItem(acceptedStorageKey(), JSON.stringify(list.slice(-200))); } catch (error) { /* private mode */ }
  }

  function alreadyAccepted(text) {
    return acceptedSet().indexOf(text) >= 0;
  }

  function insertNextStep(text) {
    var root = editor();
    if (!root || alreadyAccepted(text)) return false;
    var row = document.createElement("div");
    row.className = "todo-item paper-next-step";
    row.setAttribute("data-paper-next-step", "1");
    var box = document.createElement("input");
    box.type = "checkbox";
    box.className = "todo-checkbox";
    var span = document.createElement("span");
    span.textContent = text;
    row.appendChild(box);
    row.appendChild(span);
    root.appendChild(row);
    remember(text);
    root.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }

  function suggestionNodes() {
    var content = byId("ai-response-content");
    if (!content) return [];
    var nodes = Array.prototype.slice.call(content.querySelectorAll("li"));
    if (!nodes.length) {
      nodes = Array.prototype.slice.call(content.children).filter(function (node) {
        return /^(P|DIV|BLOCKQUOTE)$/.test(node.tagName || "");
      });
    }
    if (!nodes.length) {
      nodes = String(content.innerText || "").split(/\r?\n/).filter(function (line) {
        return line.trim().length > 2;
      });
    }
    return nodes;
  }

  function textOf(node) {
    if (typeof node === "string") return node.trim();
    return String(node.textContent || "").trim();
  }

  function decorate() {
    var content = byId("ai-response-content");
    if (!content || content.getAttribute("data-paper-reviewed") === "1") return;
    var nodes = suggestionNodes();
    var lines = nodes.map(textOf).filter(function (text) {
      return text && !/^AI Response$/i.test(text);
    });
    if (!lines.length) return;
    content.setAttribute("data-paper-reviewed", "1");
    content.textContent = "";
    var head = document.createElement("p");
    head.className = "paper-suggestions-head";
    head.textContent = t("paper-review-head", "Review each suggestion before adding it to the note.");
    content.appendChild(head);
    var list = document.createElement("ul");
    list.className = "paper-suggestions";
    lines.forEach(function (text) {
      var id = "paper-suggestion-" + (++suggestionSeq);
      var item = document.createElement("li");
      item.className = "paper-suggestion";
      item.setAttribute("data-suggestion-id", id);
      var body = document.createElement("p");
      body.className = "paper-suggestion-text";
      body.textContent = text;
      var actions = document.createElement("div");
      actions.className = "paper-suggestion-actions";
      var source = document.createElement("button");
      source.type = "button";
      source.className = "paper-suggestion-source";
      source.textContent = t("paper-review-source", "View source");
      source.addEventListener("click", function () { viewSource(saved.text || text); });
      var accept = document.createElement("button");
      accept.type = "button";
      accept.className = "btn-primary paper-suggestion-accept";
      accept.textContent = t("paper-review-accept", "Accept as next step");
      accept.addEventListener("click", function () {
        if (insertNextStep(text)) {
          item.classList.add("is-accepted");
          accept.disabled = true;
          accept.textContent = t("paper-review-accepted", "Added");
        } else {
          accept.disabled = true;
          accept.textContent = t("paper-review-duplicate", "Already added");
        }
      });
      var dismiss = document.createElement("button");
      dismiss.type = "button";
      dismiss.className = "btn-secondary paper-suggestion-dismiss";
      dismiss.textContent = t("paper-review-dismiss", "Dismiss");
      dismiss.addEventListener("click", function () {
        item.classList.add("is-dismissed");
        item.hidden = true;
        var status = byId("paper-review-status");
        if (status) status.textContent = t("paper-review-dismissed", "Suggestion dismissed. The note and the source text are unchanged.");
        if (actions.isConnected) actions.hidden = true;
      });
      actions.appendChild(source);
      actions.appendChild(accept);
      actions.appendChild(dismiss);
      item.appendChild(body);
      item.appendChild(actions);
      list.appendChild(item);
    });
    content.appendChild(list);
    var status = document.createElement("p");
    status.id = "paper-review-status";
    status.className = "paper-review-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    content.appendChild(status);
    var panel = byId("ai-response");
    if (panel) panel.classList.remove("hidden");
  }

  function openExcerptReview() {
    if (!saved.text) {
      capture();
    }
    var host = byId("paper-excerpt-review");
    if (!host) return;
    if (!saved.text) {
      host.hidden = false;
      host.textContent = t("paper-next-steps-select", "Select the text you want to turn into next steps first.");
      return;
    }
    host.hidden = false;
    host.innerHTML =
      '<p class="paper-excerpt-label"></p>' +
      '<blockquote class="paper-excerpt-text" id="paper-selection-excerpt"></blockquote>' +
      '<div class="paper-excerpt-actions">' +
      '<button type="button" class="btn-primary" id="paper-excerpt-use"></button>' +
      '<button type="button" class="btn-secondary" id="paper-excerpt-cancel"></button>' +
      "</div>";
    var label = host.querySelector(".paper-excerpt-label");
    var excerpt = host.querySelector("#paper-selection-excerpt");
    label.textContent = t("paper-next-steps-review", "Review the chosen excerpt. Nothing is sent until you open and send the draft in Chat.");
    excerpt.textContent = saved.text.length > 280 ? saved.text.slice(0, 280) + "…" : saved.text;
    host.querySelector("#paper-excerpt-use").textContent = t("paper-next-steps-use", "Turn this into next steps");
    host.querySelector("#paper-excerpt-cancel").textContent = t("action-cancel", "Cancel");
    host.querySelector("#paper-excerpt-use").addEventListener("click", openEntityChat);
    host.querySelector("#paper-excerpt-cancel").addEventListener("click", function () {
      host.hidden = true;
      restore();
    });
  }

  function openEntityChat() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    var excerpt = saved.text;
    var expected = excerpt;
    var expectedRange = saved.range;
    window.GBEntityChat.open({
      app: "paper",
      title: t("paper-next-steps-title", "Turn this selection into next steps"),
      context: {
        label: t("paper-next-steps-context", "Note {id} · selected excerpt · {chars} characters", {
          id: String(saved.noteId).slice(0, 8),
          chars: excerpt.length,
        }),
      },
      question: t("paper-next-steps-question", "Turn this selection into clear next steps. Keep the original note intact and do not include other notes."),
      placeholder: t("paper-next-steps-placeholder", "Describe the next steps you need"),
      resolve: function () {
        var root = editor();
        var stillThere = root && expectedRange && root.contains(expectedRange.startContainer) &&
          String(expectedRange.toString() || "").trim() === expected;
        return stillThere
          ? { allowed: true }
          : { allowed: false, message: t("paper-next-steps-stale", "The selected text changed, so the draft was not created. Select it again.") };
      },
    });
    var host = byId("paper-excerpt-review");
    if (host) host.hidden = true;
  }

  function decorateStatus() {
    var root = paperRoot();
    var center = root && root.querySelector ? root.querySelector(".paper-status-bar .status-center") : document.querySelector(".paper-status-bar .status-center");
    if (!center || byId("paper-save-destination")) return;
    var node = document.createElement("span");
    node.id = "paper-save-destination";
    node.className = "status-item paper-save-destination";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    node.textContent = t("paper-save-destination-initial", "This workspace");
    center.appendChild(node);
  }

  function stampSaved() {
    var node = byId("paper-save-destination");
    if (!node) return;
    var status = byId("save-status");
    var state = status && status.getAttribute("data-state");
    if (state === "saved" || state === "saving") {
      var time = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
      node.textContent = t("paper-save-destination", "This workspace · {time}", { time: time });
      node.setAttribute("data-save-destination", "workspace");
    } else if (state === "error") {
      node.textContent = t("paper-save-destination-local", "Local draft on this device");
      node.setAttribute("data-save-destination", "local");
    }
  }

  function refreshStatus() {
    var status = byId("save-status");
    if (status && typeof MutationObserver === "function" && !status.__paperStatusObserved) {
      status.__paperStatusObserved = true;
      new MutationObserver(stampSaved).observe(status, { attributes: true, attributeFilter: ["data-state"], childList: true, characterData: true, subtree: true });
    }
    decorateStatus();
    stampSaved();
  }

  function init() {
    if (window.__gbPaperActionsCleanup) return;
    // #4761 — the editor/toolbar partials can load after this module. Keep
    // selection capture on the document and resolve the editor lazily so it
    // works regardless of which partial settles first.
    var onMouse = function (event) {
      var root = editor();
      if (root && root.contains(event.target)) capture();
    };
    var onKey = function (event) {
      var root = editor();
      if (root && root.contains(event.target)) capture();
    };
    var onSelection = function () {
      var sel = window.getSelection ? window.getSelection() : null;
      var root = editor();
      if (sel && sel.rangeCount && root && root.contains(sel.anchorNode)) capture();
    };
    var onClick = function (event) {
      var next = event.target && event.target.closest
        ? event.target.closest("#paperNextStepsBtn") : null;
      if (!next) return;
      event.preventDefault();
      openExcerptReview();
    };
    var onSwap = function (event) {
      var target = event.detail && event.detail.target;
      if (target && (target.id === "ai-response-content" || (target.closest && target.closest("#ai-response-content")))) {
        target.removeAttribute("data-paper-reviewed");
        decorate();
      }
      refreshStatus();
    };
    var onRequest = function (event) {
      var path = (event.detail && event.detail.pathInfo && event.detail.pathInfo.requestPath) || "";
      if (path.indexOf("/api/ui/paper/ai/") === 0) {
        var content = byId("ai-response-content");
        if (content) content.removeAttribute("data-paper-reviewed");
        decorate();
      }
    };
    var onEscape = function (event) {
      if (event.key === "Escape" && saved.range) restore();
    };
    document.addEventListener("mouseup", onMouse);
    document.addEventListener("keyup", onKey);
    document.addEventListener("selectionchange", onSelection);
    document.addEventListener("click", onClick);
    document.addEventListener("htmx:afterSwap", onSwap);
    document.addEventListener("htmx:afterRequest", onRequest);
    document.addEventListener("keydown", onEscape);
    window.__gbPaperActionsCleanup = function () {
      document.removeEventListener("mouseup", onMouse);
      document.removeEventListener("keyup", onKey);
      document.removeEventListener("selectionchange", onSelection);
      document.removeEventListener("click", onClick);
      document.removeEventListener("htmx:afterSwap", onSwap);
      document.removeEventListener("htmx:afterRequest", onRequest);
      document.removeEventListener("keydown", onEscape);
    };
    refreshStatus();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.PaperActions = { capture: capture, restore: restore, decorate: decorate, openExcerptReview: openExcerptReview };
})(window);
