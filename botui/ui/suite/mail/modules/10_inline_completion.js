/* #3942 — opt-in inline writing completion for the actual compose editor.
 * The ghost is an overlay, never a child of compose-body, so draft snapshots,
 * hidden serialization and outgoing payloads cannot contain unaccepted text. */
"use strict";

(function (window, document) {
  if (window.GBMailInlineCompletion) return;
  var timer = null;
  var requestSeq = 0;
  var active = null;
  var composing = false;
  var ghost = null;
  var insertButton = null;

  function body() { return document.getElementById("compose-body"); }
  function enabled() {
    var checkbox = document.getElementById("compose-inline-completion");
    return !!(checkbox && checkbox.checked);
  }
  function text(value) {
    return String(value == null ? "" : value).replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ");
  }
  function prefix() {
    var editor = body();
    var selection = window.getSelection && window.getSelection();
    if (!editor || !selection || !selection.rangeCount || !editor.contains(selection.anchorNode)) return null;
    var range = selection.getRangeAt(0);
    if (!range.collapsed) return null;
    var before = range.cloneRange();
    before.selectNodeContents(editor);
    before.setEnd(range.startContainer, range.startOffset);
    var value = text(before.toString()).replace(/\s+/g, " ").trim();
    if (!value) return null;
    return { value: value.slice(-240), range: range.cloneRange(), rect: range.getBoundingClientRect() };
  }
  function clear() {
    if (timer) { clearTimeout(timer); timer = null; }
    requestSeq += 1;
    active = null;
    if (ghost) { ghost.remove(); ghost = null; }
    if (insertButton) { insertButton.remove(); insertButton = null; }
  }
  function announce(message) {
    var region = document.getElementById("compose-status");
    if (region && message) region.textContent = message;
  }
  function provider(input) {
    if (typeof window.GBMailInlineCompletionProvider === "function") {
      return Promise.resolve(window.GBMailInlineCompletionProvider(input));
    }
    var prompt = [
      "Complete the user's current email sentence with one short continuation.",
      "Return only the continuation, without quotes, greetings or explanation.",
      "Do not invent names, dates, amounts, attachments, recipients or commitments.",
      "Current writing:", input.prefix
    ].join("\n");
    return fetch("/api/ai/generate-reply", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ context: prompt, mode: "inline_completion" })
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function (result) {
      return result && Array.isArray(result.suggestions) ? result.suggestions[0] : "";
    });
  }
  function normalize(value) {
    var result = text(value).replace(/^["'\s]+|["'\s]+$/g, "").replace(/\s+/g, " ").trim();
    if (!result || result.length > 180 || /[<>]/.test(result)) return "";
    return result;
  }
  function place(value, info, seq) {
    if (!value || seq !== requestSeq || !info || !body() || !body().contains(info.range.startContainer)) return;
    ghost = document.createElement("span");
    ghost.className = "gb-mail-inline-ghost";
    ghost.setAttribute("aria-hidden", "true");
    ghost.textContent = value;
    var rect = info.rect;
    ghost.style.left = Math.max(4, rect.left) + "px";
    ghost.style.top = Math.max(4, rect.bottom + 2) + "px";
    document.body.appendChild(ghost);
    insertButton = document.createElement("button");
    insertButton.type = "button";
    insertButton.className = "gb-mail-inline-insert";
    var insertLabel = window.gbT ? window.gbT("mail-inline-insert", "Insert suggestion") : "Insert suggestion";
    insertButton.textContent = insertLabel;
    insertButton.setAttribute("aria-label", insertLabel);
    insertButton.addEventListener("mousedown", function (event) { event.preventDefault(); });
    insertButton.addEventListener("click", accept);
    insertButton.style.left = Math.max(4, rect.left) + "px";
    insertButton.style.top = Math.max(4, rect.bottom + 26) + "px";
    document.body.appendChild(insertButton);
    active = { value: value, range: info.range, seq: seq };
  }
  function accept() {
    if (!active || active.seq !== requestSeq) return;
    var editor = body();
    if (!editor || !editor.contains(active.range.startContainer)) { clear(); return; }
    var selection = window.getSelection && window.getSelection();
    active.range.deleteContents();
    var node = document.createTextNode(active.value);
    active.range.insertNode(node);
    active.range.setStartAfter(node); active.range.collapse(true);
    if (selection) { selection.removeAllRanges(); selection.addRange(active.range); }
    clear();
    editor.dispatchEvent(new Event("input", { bubbles: true }));
    announce("Suggestion inserted");
  }
  function schedule() {
    clear();
    if (!enabled() || composing) return;
    var info = prefix();
    if (!info) return;
    var seq = requestSeq;
    timer = setTimeout(function () {
      timer = null;
      provider({ prefix: info.value, revision: seq, locale: document.documentElement.lang || "en" })
        .then(function (value) { place(normalize(value), info, seq); })
        .catch(function () { /* A completion failure never blocks typing or save. */ });
    }, 500);
  }
  function bind() {
    var editor = body();
    var checkbox = document.getElementById("compose-inline-completion");
    if (!editor || !checkbox || editor.dataset.inlineCompletionBound === "1") return;
    editor.dataset.inlineCompletionBound = "1";
    try { checkbox.checked = window.localStorage.getItem("gb.mail.inline-completion") === "1"; } catch (error) { void error; }
    checkbox.addEventListener("change", function () {
      try { window.localStorage.setItem("gb.mail.inline-completion", checkbox.checked ? "1" : "0"); } catch (error) { void error; }
      clear();
      if (checkbox.checked) schedule();
    });
    editor.addEventListener("compositionstart", function () { composing = true; clear(); });
    editor.addEventListener("compositionend", function () { composing = false; schedule(); });
    editor.addEventListener("input", schedule);
    editor.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && active) { event.preventDefault(); clear(); return; }
      if (event.key === "Tab" && active) { event.preventDefault(); accept(); }
    });
    document.addEventListener("selectionchange", function () {
      var selection = window.getSelection && window.getSelection();
      if (!selection || !selection.anchorNode || !editor.contains(selection.anchorNode)) clear();
    });
    document.addEventListener("visibilitychange", function () { if (document.hidden) clear(); });
  }
  window.GBMailInlineCompletion = { bind: bind, clear: clear, accept: accept };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
  document.addEventListener("click", function (event) {
    if (event.target && event.target.closest && event.target.closest("#compose-modal")) bind();
  });
})(window, document);
