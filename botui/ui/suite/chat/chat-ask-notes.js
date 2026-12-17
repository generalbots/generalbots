"use strict";
/*
 * #3834 — speaker notes in the Chat review panel. The chip is the explicit
 * remove affordance; the real composer keeps the notes as a separate block so
 * Send actually carries them and the short question is never rewritten.
 */
(function (window, document) {
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function composer() {
    return document.getElementById("messageInput");
  }

  function dispatchInput(input) {
    try { input.dispatchEvent(new window.Event("input", { bubbles: true })); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "GBChatAskNotes.input");
    }
  }

  function block(notes) {
    if (!notes) return "";
    return t("chat-ask-about-notes-label", "Speaker notes (private draft):") + "\n" + notes;
  }

  function seed(notes) {
    var input = composer();
    var text = block(notes);
    if (!input || !text) return;
    var current = String(input.value || "");
    if (current.indexOf(text) !== -1) return;
    input.value = current.trim()
      ? current.replace(/\s*$/, "") + "\n\n" + text
      : text;
    dispatchInput(input);
  }

  function remove(notes) {
    var input = composer();
    var text = block(notes);
    if (!input || !text) return;
    var current = String(input.value || "");
    var at = current.indexOf(text);
    if (at === -1) {
      var label = t("chat-ask-about-notes-label", "Speaker notes (private draft):");
      at = current.lastIndexOf(label);
      if (at === -1) return;
    }
    input.value = current.slice(0, at).replace(/\s*$/, "");
    dispatchInput(input);
  }

  function mount(el, onRemove) {
    if (!el || el.querySelector(".gb-chat-ask-notes")) return;
    var row = document.createElement("span");
    row.className = "gb-chat-ask-notes";
    row.hidden = true;
    var text = document.createElement("span");
    text.className = "gb-chat-ask-notes-text";
    var button = document.createElement("button");
    button.type = "button";
    button.className = "gb-chat-ask-notes-remove";
    button.addEventListener("click", onRemove);
    row.appendChild(text);
    row.appendChild(button);
    var jump = el.querySelector(".gb-chat-ask-jump");
    if (jump && jump.parentNode === el) el.insertBefore(row, jump);
    else el.appendChild(row);
  }

  function render(el, ctx) {
    var row = el && el.querySelector(".gb-chat-ask-notes");
    if (!row) return;
    var notes = String(ctx && ctx.notes || "").trim();
    row.hidden = !notes;
    if (!notes) return;
    row.querySelector(".gb-chat-ask-notes-text").textContent =
      t("chat-ask-about-notes-included", "Speaker notes included");
    var button = row.querySelector(".gb-chat-ask-notes-remove");
    var label = t("chat-ask-about-notes-remove", "Remove speaker notes");
    button.textContent = t("chat-ask-about-notes-remove-short", "Remove");
    button.setAttribute("aria-label", label);
    button.setAttribute("title", label);
  }

  // #3834 — read-only snapshot of the reviewable draft. `notes` is absent when
  // the speaker removed them or the handoff carried none, so a caller can tell
  // "no notes in the draft" from "notes still loading".
  function review(ctx) {
    if (!ctx) return null;
    var out = {
      source: ctx.source || ctx.notesKey || "",
      context: ctx.excerpt || "",
      question: ctx.question || "",
      crossApp: ctx.crossApp === true
    };
    if (ctx.projectId) out.projectId = ctx.projectId;
    if (ctx.projectName) out.projectName = ctx.projectName;
    if (ctx.branch) out.branch = ctx.branch;
    if (ctx.file) out.file = ctx.file;
    if (typeof ctx.recheck === "function") out.recheck = ctx.recheck;
    if (ctx.notes) {
      out.notes = ctx.notes;
      out.notesKey = ctx.notesKey || out.source;
    }
    return out;
  }

  // #3834 — a payload's notes only belong in the draft when they carry the
  // source that produced them (deck + slide). Unbound notes are never shown.
  function bind(payload) {
    var source = String(payload && payload.source || "").trim().slice(0, 120);
    var notes = String(payload && payload.notes || "");
    var key = String(payload && payload.notesKey || "").trim() || source;
    if (!notes || !key || key !== source) return { source: source, notes: "", notesKey: "" };
    return { source: source, notes: notes, notesKey: key };
  }

  window.GBChatAskNotes = {
    block: block, seed: seed, remove: remove, mount: mount, render: render,
    bind: bind, review: review
  };
})(window, document);
