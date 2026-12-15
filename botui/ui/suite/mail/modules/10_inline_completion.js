/* #3942 — opt-in inline writing completion for the actual compose editor.
 * The ghost is an overlay, never a child of compose-body, so draft snapshots,
 * hidden serialization and outgoing payloads cannot contain unaccepted text.
 * It lives inside #compose-modal: a modal <dialog> is in the browser top
 * layer, so an overlay appended to <body> can never paint above it. */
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
  function ownerDialog(editor) {
    for (var node = editor; node && node.nodeType === 1; node = node.parentNode) {
      if (String(node.tagName || "").toLowerCase() === "dialog") return node;
    }
    return document.getElementById("compose-modal") || document.body;
  }
  // One snapshot binds the request to the draft, the caret and the text at
  // that moment; a later place/accept is refused when any of them moved.
  function snapshot() {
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
    return {
      prefix: value.slice(-240),
      content: String(editor.textContent || ""),
      range: range.cloneRange()
    };
  }
  function sameCaret(expected, current) {
    return !!expected && !!current &&
      expected.range.startContainer === current.range.startContainer &&
      expected.range.startOffset === current.range.startOffset &&
      expected.prefix === current.prefix &&
      expected.content === current.content;
  }
  function clear() {
    if (timer) { clearTimeout(timer); timer = null; }
    requestSeq += 1;
    active = null;
    if (ghost) { ghost.remove(); ghost = null; }
    if (insertButton) { insertButton.remove(); insertButton = null; }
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
  function normalize(value, prefixValue) {
    var result = text(value).replace(/^["'\s]+|["'\s]+$/g, "").replace(/\s+/g, " ").trim();
    if (!result || result.length > 180 || /[<>]/.test(result)) return "";
    // The issue's example keeps the separator space ("…envio" + " o resumo…").
    if (prefixValue && !/\s$/.test(prefixValue) && !/^[,.;:!?]/.test(result)) result = " " + result;
    return result;
  }
  function position() {
    if (!active || !ghost) return;
    var range = active.range;
    var rect = range && range.getBoundingClientRect ? range.getBoundingClientRect() : null;
    if (!rect) return;
    ghost.style.left = Math.max(4, rect.left) + "px";
    ghost.style.top = Math.max(4, rect.bottom + 2) + "px";
    if (insertButton) {
      insertButton.style.left = Math.max(4, rect.left) + "px";
      insertButton.style.top = Math.max(4, rect.bottom + 26) + "px";
    }
  }
  function place(value, info, seq) {
    var current = snapshot();
    if (!value || seq !== requestSeq || !sameCaret(info, current)) return;
    var host = ownerDialog(body());
    ghost = document.createElement("span");
    ghost.className = "gb-mail-inline-ghost";
    ghost.setAttribute("aria-hidden", "true");
    ghost.textContent = value;
    host.appendChild(ghost);
    insertButton = document.createElement("button");
    insertButton.type = "button";
    insertButton.className = "gb-mail-inline-insert";
    var insertLabel = window.gbT ? window.gbT("mail-inline-insert", "Insert suggestion") : "Insert suggestion";
    insertButton.textContent = insertLabel;
    insertButton.setAttribute("aria-label", insertLabel);
    insertButton.addEventListener("mousedown", function (event) { event.preventDefault(); });
    insertButton.addEventListener("click", accept);
    host.appendChild(insertButton);
    active = { value: value, range: info.range, seq: seq, prefix: info.prefix, content: info.content };
    position();
  }
  function accept() {
    var suggestion = active;
    if (!suggestion || suggestion.seq !== requestSeq) return false;
    var current = snapshot();
    if (!sameCaret(suggestion, current)) { clear(); return false; }
    // One insertion per suggestion: a repeated Tab before the next response
    // finds active === null and leaves the editor untouched.
    active = null;
    var editor = body();
    if (!editor || !editor.contains(suggestion.range.startContainer)) { clear(); return false; }
    suggestion.range.deleteContents();
    var node = document.createTextNode(suggestion.value);
    suggestion.range.insertNode(node);
    suggestion.range.setStartAfter(node);
    suggestion.range.collapse(true);
    var selection = window.getSelection && window.getSelection();
    if (selection) { selection.removeAllRanges(); selection.addRange(suggestion.range); }
    clear();
    editor.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }
  function schedule() {
    clear();
    if (!enabled() || composing) return;
    var info = snapshot();
    if (!info) return;
    var seq = requestSeq;
    timer = setTimeout(function () {
      timer = null;
      provider({ prefix: info.prefix, revision: seq, locale: document.documentElement.lang || "en" })
        .then(function (value) { place(normalize(value, info.prefix), info, seq); })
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
      // Only consume Tab when the suggestion is still valid for this caret;
      // otherwise normal focus navigation keeps working.
      if (event.key === "Tab" && active && accept()) event.preventDefault();
    });
    document.addEventListener("selectionchange", function () {
      if (!active) return;
      if (!sameCaret(active, snapshot())) clear();
    });
    document.addEventListener("scroll", position, true);
    window.addEventListener("resize", position);
    document.addEventListener("visibilitychange", function () { if (document.hidden) clear(); });
  }
  window.GBMailInlineCompletion = { bind: bind, clear: clear, accept: accept, position: position };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
  // The shipped forms are injected after load: mail-templates.js fills
  // #mailTplSlot2 on the mail page, and the desktop fragment swaps in
  // partials/04_compose_modal.html. Re-bind once the swap settles.
  document.addEventListener("htmx:afterSettle", bind);
  document.addEventListener("click", function (event) {
    if (event.target && event.target.closest && event.target.closest("#compose-modal")) bind();
  });
})(window, document);
