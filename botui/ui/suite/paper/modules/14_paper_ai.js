"use strict";
(function (window) {
  var root = (function (el) {
    return (el && el.closest &&
      (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
  })(document.currentScript);
  var lastResult = "";

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function localizedError(data, status, fallbackKey, fallbackText) {
    var key = data && data.error_key ? String(data.error_key) : "";
    var code = data ? String(data.code || data.error || "").toLowerCase() : "";
    if (!key) {
      if (code === "quota_unavailable" || status === 402) key = "paper-quota-unavailable";
      else if (code === "quota_exceeded" || status === 429) key = "paper-quota-exceeded";
      else if (status === 401) key = "paper-auth-required";
      else if (status === 403) key = "paper-permission-denied";
    }
    if (!key) return t(fallbackKey, fallbackText);
    var fallback = data && data.error_key === key && data.error
      ? data.error
      : t(fallbackKey, fallbackText);
    return t(key, fallback);
  }

  function paperRoot() {
    if (window.__gbPaper && typeof window.__gbPaper.getRoot === "function") {
      var live = window.__gbPaper.getRoot();
      if (live) return live;
    }
    var app = document.getElementById ? document.getElementById("paper-app") : null;
    if (app && (typeof app.isConnected !== "boolean" || app.isConnected)) return app;
    if (root && root !== document && (typeof root.isConnected !== "boolean" || root.isConnected)) return root;
    return document;
  }

  function q(id) {
    if (window.__gbPaper && typeof window.__gbPaper.getElementById === "function") {
      var resolved = window.__gbPaper.getElementById(id);
      if (resolved) return resolved;
    }
    if (root && root !== document && root.querySelector) {
      if (root.id === id) return root;
      var inRoot = root.querySelector("#" + id);
      if (inRoot && (typeof inRoot.isConnected !== "boolean" || inRoot.isConnected)) return inRoot;
    }
    var scope = paperRoot();
    if (scope && scope !== document && scope.querySelector) {
      if (scope.id === id) return scope;
      var found = scope.querySelector("#" + id);
      if (found && (typeof found.isConnected !== "boolean" || found.isConnected)) return found;
    }
    var fallback = document.getElementById ? document.getElementById(id) : null;
    return fallback && (typeof fallback.isConnected !== "boolean" || fallback.isConnected) ? fallback : null;
  }

  function owns(target) {
    var scope = paperRoot();
    if (!scope || scope === document) return true;
    if (scope === target) return true;
    return !!(scope.contains && scope.contains(target));
  }

  function editor() {
    if (window.__gbPaper && typeof window.__gbPaper.getEditor === "function") {
      var live = window.__gbPaper.getEditor();
      if (live) return live;
    }
    return q("editor-content");
  }

  function selectedText() {
    var ed = editor();
    var selection = window.getSelection ? window.getSelection() : null;
    if (ed && selection && selection.rangeCount) {
      var text = String(selection.toString() || "").trim();
      if (text) return text;
    }
    var input = q("selected-text-input");
    return input ? String(input.value || "").trim() : "";
  }

  function responseBox() {
    var box = q("ai-response-content");
    var panel = q("ai-response");
    if (panel) panel.classList.remove("hidden");
    return box;
  }

  function renderText(text, isError) {
    var box = responseBox();
    if (!box) return;
    box.textContent = "";
    var lines = String(text || "").split(/\r?\n/);
    lines.forEach(function (line) {
      var node = document.createElement(line.trim() ? "p" : "br");
      if (line.trim()) node.textContent = line;
      box.appendChild(node);
    });
    box.setAttribute("data-error", isError ? "1" : "0");
  }

  function showError(message) {
    lastResult = "";
    renderText(message, true);
  }

  function runAction(action, payload) {
    var box = responseBox();
    if (box) box.setAttribute("aria-busy", "true");
    renderText(t("paper-ai-thinking", "Thinking…"), false);
    var body = Object.assign({}, payload || {});
    body.document_id = (q("paper-app") && q("paper-app").getAttribute("data-note-id")) || "";
    return fetch("/api/ui/paper/ai/" + encodeURIComponent(action), {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(body),
    }).then(function (resp) {
      return resp.json().catch(function () { return {}; }).then(function (data) {
        if (!resp.ok || !data.ok || typeof data.result !== "string") {
          var failure = new Error(localizedError(
            data,
            resp.status,
            "paper-ai-error",
            "Could not run the AI command."
          ));
          failure.localized = true;
          throw failure;
        }
        lastResult = data.result;
        renderText(data.result, false);
      });
    }).catch(function (error) {
      showError(error && error.localized ? error.message : t("paper-ai-error", "Could not run the AI command."));
    }).then(function () {
      var finalBox = responseBox();
      if (finalBox) finalBox.removeAttribute("aria-busy");
    });
  }

  function runSelected(action, extra) {
    var text = selectedText();
    if (!text) {
      showError(t("paper-ai-empty-selection", "Select some text first."));
      return;
    }
    var payload = Object.assign({ "selected-text": text, text: text }, extra || {});
    runAction(action, payload);
  }

  function escapeLine(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function resultText() {
    if (lastResult) return lastResult;
    var box = q("ai-response-content");
    return box ? String(box.innerText || box.textContent || "").trim() : "";
  }

  function insertResult(replaceSelection) {
    var ed = editor();
    var text = resultText();
    if (!ed || !text) return;
    if (window.PaperActions && typeof window.PaperActions.restore === "function") {
      window.PaperActions.restore();
    }
    ed.focus();
    var selection = window.getSelection ? window.getSelection() : null;
    var range = null;
    if (selection && selection.rangeCount) {
      var candidate = selection.getRangeAt(0);
      if (candidate && ed.contains(candidate.commonAncestorContainer)) range = candidate;
    }
    if (!range) {
      range = document.createRange();
      range.selectNodeContents(ed);
      range.collapse(false);
    }
    if (replaceSelection && !range.collapsed) {
      range.deleteContents();
    }
    var lines = String(text).split(/\r?\n/).filter(function (line) { return line.trim().length > 0; });
    var fragment = document.createDocumentFragment();
    lines.forEach(function (line) {
      var p = document.createElement("p");
      p.innerHTML = escapeLine(line.trim());
      fragment.appendChild(p);
    });
    if (!fragment.childNodes.length) return;
    var lastNode = fragment.lastChild;
    range.insertNode(fragment);
    if (selection && lastNode) {
      var after = document.createRange();
      after.setStartAfter(lastNode);
      after.collapse(true);
      selection.removeAllRanges();
      selection.addRange(after);
    }
    ed.dispatchEvent(new Event("input", { bubbles: true }));
    if (window.__gbPaper && typeof window.__gbPaper.scheduleAutosave === "function") {
      window.__gbPaper.scheduleAutosave();
    }
  }

  function copyResult() {
    var text = resultText();
    if (!text || !navigator.clipboard || typeof navigator.clipboard.writeText !== "function") return;
    navigator.clipboard.writeText(text).catch(function () { /* clipboard unavailable */ });
  }

  function onAiClick(event) {
    var target = event.target;
    if (!target || !target.closest || !owns(target)) return;
    var actionButton = target.closest("[data-ai-action]");
    if (actionButton) {
      event.preventDefault();
      var action = actionButton.getAttribute("data-ai-action");
      if (action === "custom") {
        var text = selectedText();
        if (!text) {
          showError(t("paper-ai-empty-selection", "Select some text first."));
          return;
        }
        var promptNode = q("ai-custom-prompt");
        var prompt = promptNode ? String(promptNode.value || "").trim() : "";
        if (!prompt) {
          showError(t("paper-ai-custom-required", "Enter a custom AI command."));
          return;
        }
        runSelected("custom", { prompt: prompt });
        return;
      }
      if (action === "translate") {
        var select = q("translate-lang");
        runSelected("translate", { "translate-lang": select ? select.value : "es" });
        return;
      }
      runSelected(action, {});
      return;
    }
    var toneButton = target.closest(".tone-btn[data-tone]");
    if (toneButton) {
      event.preventDefault();
      var group = toneButton.parentElement ? toneButton.parentElement.querySelectorAll(".tone-btn") : [];
      Array.prototype.forEach.call(group, function (button) { button.classList.remove("active"); });
      toneButton.classList.add("active");
      var tone = toneButton.getAttribute("data-tone") || "neutral";
      runSelected("tone", { tone: tone });
      return;
    }
    if (target.closest("#copy-ai-response")) {
      event.preventDefault();
      copyResult();
      return;
    }
    if (target.closest("#insert-ai-response")) {
      event.preventDefault();
      insertResult(false);
      return;
    }
    if (target.closest("#replace-ai-response")) {
      event.preventDefault();
      insertResult(true);
    }
  }

  if (window.__gbPaperAICleanup) window.__gbPaperAICleanup();
  document.addEventListener("click", onAiClick);
  window.__gbPaperAICleanup = function () {
    document.removeEventListener("click", onAiClick);
  };

  window.__gbPaperAI = { runAction: runAction, insertResult: insertResult };
})(window);
