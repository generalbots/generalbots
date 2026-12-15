"use strict";
function sanitizeTranslatedHtml(html) {
  if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
  return String(html === null || html === undefined ? "" : html)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}
function activeDocIdTranslate() {
  var article = document.querySelector("article[data-doc-id]");
  return (article && article.dataset && article.dataset.docId) || "current";
}
function docsTranslateT(key, fallback) {
  return window.gbT ? window.gbT(key, fallback) : fallback;
}
function docsTranslateEscape(value) {
  if (typeof docsEscapeHtml === "function") return docsEscapeHtml(value);
  return String(value === null || value === undefined ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
function docsTranslatePlain(html) {
  if (document.createElement) {
    try {
      var holder = document.createElement("div");
      holder.innerHTML = sanitizeTranslatedHtml(html);
      return holder.textContent || "";
    } catch (e) {
      window.gbLogError ? gbLogError(e, "docsTranslatePlain") : console.error("docsTranslatePlain", e);
    }
  }
  return String(html === null || html === undefined ? "" : html)
    .replace(/<[^>]*>/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}
function docsTranslateStatus(message, isError) {
  var status = document.getElementById("translate-status");
  if (status) status.textContent = message;
  if (typeof setSaveStatus === "function") setSaveStatus(message, !!isError);
}
function docsTranslateUnavailable() { if (typeof setSaveStatus === "function") setSaveStatus("Translation unavailable", true); }
// #3855 — a translation replaces the whole document between a known pre-image
// and a known result, so it is one complete replace transaction. The plain-text
// delta flattened blocks and marks, so the event carries the complete formatted
// body; the editor's input handler emits it, and this fallback keeps the
// transaction intact when that handler is not bound (a standalone host).
function emitCompleteDocsReplace(replacement) {
  var collab = window.GBCollab;
  if (!collab || typeof collab.sendEdit !== "function") return false;
  if (typeof collab.isConnected === "function" && !collab.isConnected()) return false;
  try {
    if (typeof collab.debouncedTypingStart === "function") collab.debouncedTypingStart(replacement.position);
    collab.sendEdit({
      position: replacement.position,
      content: replacement.html,
      length: replacement.html.length,
      removeLength: replacement.removeLength,
      format: "html"
    });
    return true;
  } catch (e) {
    window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
    return false;
  }
}
// #3850 — one request owns the editor instance, document, revision and
// selection it started from. A cancel, a newer request, a document swap or a
// user edit makes the result stale: it may never mutate the article, emit a
// collaboration event or autosave translated content.
var DOCS_TRANSLATE_SEQ = 0;
var docsTranslateCurrent = null;
function docsTranslateSnapshot(article) {
  var selection = null;
  if (typeof getSelectionCharacterOffsets === "function") {
    try {
      selection = getSelectionCharacterOffsets(article);
    } catch (e) {
      window.gbLogError ? gbLogError(e, "docsTranslateSnapshot") : console.error("docsTranslateSnapshot", e);
      selection = null;
    }
  }
  return {
    article: article,
    docId: activeDocIdTranslate(),
    html: article.innerHTML,
    revision: typeof article.__gbEditorRevision === "number" ? article.__gbEditorRevision : null,
    selection: selection
  };
}
function docsTranslateDiscard(op) {
  if (!op || op.applied) return false;
  if (!op.cancelled) {
    op.cancelled = true;
    if (op.controller && typeof op.controller.abort === "function") {
      try { op.controller.abort(); } catch (e) {
        window.gbLogError ? gbLogError(e, "docsTranslateDiscard") : console.error("docsTranslateDiscard", e);
      }
    }
  }
  op.proposal = null;
  return true;
}
function docsTranslateBegin(lang, modal) {
  var article = getActiveArticle();
  if (!article) return null;
  if (docsTranslateCurrent) docsTranslateDiscard(docsTranslateCurrent);
  var snapshot = docsTranslateSnapshot(article);
  DOCS_TRANSLATE_SEQ += 1;
  var op = {
    id: DOCS_TRANSLATE_SEQ,
    lang: lang || "English",
    modal: !!modal,
    article: snapshot.article,
    docId: snapshot.docId,
    html: snapshot.html,
    revision: snapshot.revision,
    selection: snapshot.selection,
    controller: typeof AbortController === "function" ? new AbortController() : null,
    cancelled: false,
    applied: false,
    started: true,
    proposal: null
  };
  docsTranslateCurrent = op;
  return op;
}
function docsTranslateIsCurrent(op) {
  return !!op && docsTranslateCurrent === op && !op.cancelled && !op.applied;
}
function docsTranslateIsFresh(op) {
  if (!docsTranslateIsCurrent(op)) return false;
  var article = getActiveArticle();
  if (!article || article !== op.article) return false;
  if (typeof article.isConnected === "boolean" && !article.isConnected) return false;
  if (activeDocIdTranslate() !== op.docId) return false;
  if (article.innerHTML !== op.html) return false;
  if (op.revision !== null && typeof article.__gbEditorRevision === "number" &&
      article.__gbEditorRevision !== op.revision) return false;
  return true;
}
function docsTranslateRestoreSelection(op) {
  if (!op.selection || typeof op.selection.end !== "number") return;
  if (typeof setCaretPosition !== "function" || !op.article) return;
  var length = (op.article.textContent || "").length;
  try { setCaretPosition(op.article, Math.max(0, Math.min(op.selection.end, length))); } catch (e) {
    window.gbLogError ? gbLogError(e, "docsTranslateRestoreSelection") : console.error("docsTranslateRestoreSelection", e);
  }
}
function docsTranslateRenderedHtml(translated) {
  if (/<[a-z][\s\S]*>/i.test(translated)) return sanitizeTranslatedHtml(translated);
  if (typeof docsRenderBlocks === "function") return sanitizeTranslatedHtml(docsRenderBlocks(translated));
  return sanitizeTranslatedHtml(translated);
}
async function docsTranslateRequest(op) {
  try {
    await fetch("/api/docs/autosave", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ id: op.docId, content: op.html })
    });
  } catch (e) {
    window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
  }
  if (!docsTranslateIsCurrent(op)) return { ok: false, cancelled: true };
  try {
    var init = {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({
        document_id: op.docId,
        action: "translate",
        prompt: op.lang,
        selected_text: op.html,
        translate_lang: op.lang
      })
    };
    if (op.controller) init.signal = op.controller.signal;
    var res = await fetch("/api/docs/ai/translate", init);
    if (!res.ok) throw new Error("http " + res.status);
    var j = await res.json();
    if (j && (j.result === "unavailable" || j.error)) {
      throw new Error(j.error || "translation unavailable");
    }
    var translated = (j && j.result === "success" &&
      (j.content || j.response || j.text)) || "";
    if (!translated) translated = (j && (j.content || j.response || j.text)) || "";
    if (!translated) throw new Error("translation unavailable");
    return { ok: true, html: docsTranslateRenderedHtml(translated) };
  } catch (e) {
    if (!op.cancelled) {
      window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
    }
    return { ok: false, cancelled: !!op.cancelled, error: e && e.message ? e.message : "translation unavailable" };
  }
}
function docsTranslateApplyPendingReplace(article) {
  try {
    article.dispatchEvent(new Event("input", { bubbles: true }));
  } catch (e) {
    window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
  }
  if (article.__docsPendingReplace) {
    var replacement = article.__docsPendingReplace;
    article.__docsPendingReplace = null;
    emitCompleteDocsReplace(replacement);
  }
}
async function docsTranslateCommit(op) {
  if (!docsTranslateIsFresh(op) || !op.proposal) return false;
  op.applied = true;
  var article = op.article;
  var previousText = article.textContent || "";
  article.innerHTML = op.proposal.html;
  // #3855 — the whole document was replaced between two known texts. Queue the
  // exact formatted replacement so the editor emits one complete replace event
  // instead of inferring a partial insertion/deletion from the caret and the
  // length delta. This innerHTML is the body the autosave writes, so the peer
  // can reproduce it byte for byte.
  article.__docsPendingReplace = {
    position: 0,
    html: article.innerHTML,
    textLength: (article.textContent || "").length,
    removeLength: previousText.length
  };
  docsTranslateApplyPendingReplace(article);
  docsTranslateRestoreSelection(op);
  if (typeof updatePageCount === "function") updatePageCount();
  var lang = op.lang;
  if (typeof setSaveStatus === "function") setSaveStatus("Translated to " + lang, false);
  try {
    await fetch("/api/docs/autosave", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ id: op.docId, content: article.innerHTML })
    });
  } catch (e) {
    window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
  }
  if (window.GBCollabVersions && typeof window.GBCollabVersions.snapshot === "function") {
    try {
      window.GBCollabVersions.snapshot({
        resourceType: "docs",
        resourceId: String(op.docId),
        content: article.innerHTML
      });
    } catch (e) {
      window.gbLogError ? gbLogError(e, "translateDocument") : console.error("translateDocument", e);
    }
  }
  return true;
}
async function translateDocument(lang) {
  var op = docsTranslateBegin(lang || "English", false);
  if (!op) return false;
  var result = await docsTranslateRequest(op);
  if (!result || !result.ok) {
    if (docsTranslateCurrent === op) docsTranslateCurrent = null;
    if (!result || !result.cancelled) docsTranslateUnavailable();
    return false;
  }
  if (!docsTranslateIsCurrent(op)) return false;
  if (!docsTranslateIsFresh(op)) {
    if (docsTranslateCurrent === op) docsTranslateCurrent = null;
    docsTranslateStatus(docsTranslateT("docs-translate-stale", "The document changed. Generate a new translation."), true);
    return false;
  }
  op.proposal = { html: result.html };
  var applied = await docsTranslateCommit(op);
  if (docsTranslateCurrent === op) docsTranslateCurrent = null;
  return applied;
}
function docsTranslateModalHost() {
  return document.getElementById("docs-modal-container");
}
function docsTranslateShell(title, body, buttons, status, op) {
  var statusHtml = '<p id="translate-status" role="status" aria-live="polite" style="margin:0;font-size:var(--id-text-xs);color:var(--id-muted);">' + docsTranslateEscape(status || "") + "</p>";
  return [
    '<div class="docs-modal" id="translate-modal" data-translate-op="' + op.id + '" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
    '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:420px;max-width:92vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:12px;">',
    '<h3 style="margin:0;font-size: var(--id-text-base);">' + docsTranslateEscape(title) + "</h3>", body,
    '<div style="display:flex;gap:8px;justify-content:flex-end;">' + buttons + "</div>", statusHtml, "</div></div>"
  ].join("");
}
function docsTranslateLanguageOptions(selected) {
  return [["English", "docs-lang-lang-en", "English"], ["Portuguese", "docs-lang-lang-pt", "Portuguese"], ["Spanish", "docs-lang-lang-es", "Spanish"], ["French", "docs-lang-lang-fr", "French"], ["German", "docs-lang-lang-de", "German"], ["Italian", "docs-lang-lang-it", "Italian"]].map(function (row) {
    return '<option value="' + row[0] + '"' + (selected === row[0] ? " selected" : "") + ">" + docsTranslateEscape(docsTranslateT(row[1], row[2])) + "</option>";
  }).join("");
}
function docsTranslateFormBody(selected) {
  return '<label style="font-size: var(--id-text-xs);color:var(--id-muted);">' + docsTranslateEscape(docsTranslateT("docs-translate-target-language", "Target language")) +
    '<select id="translate-lang" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;">' +
    docsTranslateLanguageOptions(selected) + "</select></label>";
}
function docsTranslateCancelButton() {
  return '<button type="button" id="translate-cancel" onclick="closeTranslateModal()" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">' + docsTranslateEscape(docsTranslateT("action-cancel", "Cancel")) + "</button>";
}
function docsTranslateStartButton() {
  return '<button type="button" id="translate-start" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">' + docsTranslateEscape(docsTranslateT("docs-translate-action", "Translate")) + "</button>";
}
function docsTranslateWireStart(op) {
  var button = document.getElementById("translate-start");
  if (!button) return;
  button.onclick = async function () {
    var select = document.getElementById("translate-lang");
    var lang = select && select.value ? select.value : op.lang;
    button.disabled = true;
    button.textContent = docsTranslateT("docs-translating", "Translating...");
    await translateStart(lang);
  };
}
function docsTranslateWireCancel() {
  var cancel = document.getElementById("translate-cancel");
  if (cancel) cancel.onclick = closeTranslateModal;
}
function docsTranslateRenderForm(op, message, isError) {
  var host = docsTranslateModalHost();
  if (!host) return;
  host.innerHTML = docsTranslateShell(docsTranslateT("docs-translate-title", "Translate document"), docsTranslateFormBody(op.lang), docsTranslateCancelButton() + docsTranslateStartButton(), message, op);
  if (message) docsTranslateStatus(message, isError);
  docsTranslateWireStart(op);
  docsTranslateWireCancel();
}
function docsTranslateRenderPending(op) {
  var host = docsTranslateModalHost();
  if (!host) return;
  var busy = docsTranslateT("docs-translating", "Translating...");
  host.innerHTML = docsTranslateShell(docsTranslateT("docs-translate-title", "Translate document"), '<p style="margin:0;font-size:var(--id-text-sm);">' + docsTranslateEscape(busy) + "</p>",
    docsTranslateCancelButton() + '<button type="button" id="translate-start" disabled style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:wait;font-weight:600;">' + docsTranslateEscape(busy) + "</button>", busy, op);
  docsTranslateWireCancel();
  docsTranslateStatus(busy, false);
}
function docsTranslatePreview(label, id, html) {
  return '<div class="docs-translate-preview-block" style="min-width:0;"><div style="font-size:var(--id-text-xs);font-weight:600;color:var(--id-muted);">' + docsTranslateEscape(label) + "</div>" +
    '<div id="' + id + '" style="margin-top:4px;max-height:140px;overflow:auto;white-space:pre-wrap;font-size:var(--id-text-xs);background:var(--id-paper);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);padding:8px;">' + docsTranslateEscape(docsTranslatePlain(html)) + "</div></div>";
}
function docsTranslateRenderReview(op) {
  var host = docsTranslateModalHost();
  if (!host) return;
  host.innerHTML = docsTranslateShell(docsTranslateT("docs-translate-review-title", "Review translation"),
    '<div id="translate-review" style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">' + docsTranslatePreview(docsTranslateT("docs-translate-original", "Original"), "translate-original", op.html) + docsTranslatePreview(docsTranslateT("docs-translate-proposal", "Proposal"), "translate-proposal", op.proposal.html) + "</div>",
    '<button type="button" id="translate-discard" onclick="translateDiscard()" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">' + docsTranslateEscape(docsTranslateT("docs-translate-discard", "Discard")) + "</button>" +
      '<button type="button" id="translate-apply" onclick="translateApply()" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">' + docsTranslateEscape(docsTranslateT("docs-translate-apply", "Apply translation")) + "</button>",
    docsTranslateT("docs-translate-ready", "Translation ready for review."), op);
  var apply = document.getElementById("translate-apply");
  if (apply) apply.onclick = translateApply;
  var discard = document.getElementById("translate-discard");
  if (discard) discard.onclick = translateDiscard;
  docsTranslateStatus(docsTranslateT("docs-translate-ready", "Translation ready for review."), false);
}
function docsTranslateRenderStale(op) {
  op.proposal = null;
  docsTranslateRenderForm(op, docsTranslateT("docs-translate-stale", "The document changed. Generate a new translation."), true);
}
async function translateStart(lang) {
  var op = docsTranslateBegin(lang || "English", true);
  if (!op) return null;
  docsTranslateRenderPending(op);
  var result = await docsTranslateRequest(op);
  if (!docsTranslateIsCurrent(op)) return null;
  if (!result || !result.ok) {
    docsTranslateRenderForm(op, "Translation unavailable", true);
    return null;
  }
  if (!docsTranslateIsFresh(op)) {
    docsTranslateRenderStale(op);
    return null;
  }
  op.proposal = { html: result.html };
  docsTranslateRenderReview(op);
  return op.proposal;
}
async function translateApply() {
  var op = docsTranslateCurrent;
  if (!op || !op.proposal || op.applied) return false;
  if (!docsTranslateIsFresh(op)) {
    if (docsTranslateCurrent === op) docsTranslateRenderStale(op);
    else docsTranslateStatus(docsTranslateT("docs-translate-stale", "The document changed. Generate a new translation."), true);
    return false;
  }
  var applied = await docsTranslateCommit(op);
  if (applied) {
    if (docsTranslateCurrent === op) docsTranslateCurrent = null;
    var host = docsTranslateModalHost();
    if (host) host.innerHTML = "";
  }
  return applied;
}
function translateDiscard() {
  return translateCancel();
}
function translateCancel() {
  var op = docsTranslateCurrent;
  var started = !!(op && op.started);
  if (op) docsTranslateDiscard(op);
  docsTranslateCurrent = null;
  var host = docsTranslateModalHost();
  if (host) host.innerHTML = "";
  if (started) {
    docsTranslateStatus(docsTranslateT("docs-translate-cancelled", "Translation cancelled. Your text was kept."), false);
  }
  return !!op;
}
function openTranslateModal() {
  var host = docsTranslateModalHost();
  if (!host) return;
  if (docsTranslateCurrent && docsTranslateCurrent.modal) docsTranslateDiscard(docsTranslateCurrent);
  docsTranslateCurrent = null;
  DOCS_TRANSLATE_SEQ += 1;
  var op = {
    id: DOCS_TRANSLATE_SEQ,
    lang: "English",
    modal: true,
    proposal: null,
    cancelled: false,
    applied: false,
    started: false
  };
  docsTranslateCurrent = op;
  docsTranslateRenderForm(op, "", false);
}
function closeTranslateModal() {
  var op = docsTranslateCurrent;
  if (op && op.modal && !op.applied) {
    translateCancel();
    return;
  }
  var host = docsTranslateModalHost();
  if (host) host.innerHTML = "";
}
window.openTranslateModal = openTranslateModal;
window.closeTranslateModal = closeTranslateModal;
window.translateStart = translateStart;
window.translateApply = translateApply;
window.translateCancel = translateCancel;
window.translateDiscard = translateDiscard;
window.GBDocsTranslate = translateDocument;
window.GBDocsTranslate.start = translateStart;
window.GBDocsTranslate.cancel = translateCancel;
window.GBDocsTranslate.apply = translateApply;
window.GBDocsTranslate.discard = translateDiscard;
window.translateDocument = translateDocument;
