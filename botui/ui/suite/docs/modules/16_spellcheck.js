"use strict";
/* Spellcheck / review flow — lists corrections, accepts per word, single-step undo. */

var spellcheckCorrections = [];

function activeDocIdSpellcheck() {
  var article = typeof getActiveArticle === "function" ? getActiveArticle()
    : document.querySelector("article[data-doc-id]");
  if (article && typeof docsEnsureArticleDocId === "function") {
    return docsEnsureArticleDocId(article);
  }
  return (article && article.dataset && article.dataset.docId && article.dataset.docId !== "current")
    ? article.dataset.docId
    : "";
}

function openSpellcheck() {
  var host = document.getElementById("docs-modal-container");
  if (!host) return;
  var st = window.gbT || function (_, fb) { return fb; };

  // Privacy first (#2484): the local checker is the default. The document text
  // below is only sent to the LLM endpoint when privacy mode was explicitly
  // disabled. Fail closed when the local namespace is missing.
  var lang = window.DocsLang;
  if (!lang || typeof lang.isPrivacyMode !== "function" || typeof lang.open !== "function") {
    GBModal.alert(st("docs-lang-privacy-blocked", "Local language tools are unavailable, so nothing was sent."));
    return;
  }
  if (lang.isPrivacyMode()) {
    if (lang.state) lang.state.activeTab = "spelling";
    lang.open();
    return;
  }

  host.innerHTML = [
    '<div class="docs-modal" id="spellcheck-modal" style="position:fixed;inset:0;background:color-mix(in srgb, var(--palette-0f172a) 85%, transparent);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
    '<div style="background:var(--palette-1e293b);border:1px solid #334155;border-radius: var(--id-radius-control);width:480px;max-width:92vw;padding:20px;color:var(--palette-f8fafc);display:flex;flex-direction:column;gap:12px;max-height:80vh;">',
    '<div style="display:flex;align-items:center;justify-content:space-between;">',
    '<h3 style="margin:0;font-size: var(--id-text-base);">' + st('docs-spellcheck-title', 'Spell check') + '</h3>',
    '<button type="button" onclick="closeSpellcheck()" style="background:none;border:none;color:var(--palette-94a3b8);font-size: var(--id-text-2xl);cursor:pointer;">×</button>',
    '</div>',
    '<div id="spellcheck-list" role="status" aria-live="polite" style="flex:1;overflow-y:auto;min-height:80px;color:var(--palette-cbd5e1);font-size: var(--id-text-xs);">' + st('docs-spellcheck-checking', 'Checking…') + '</div>',
    '<div style="display:flex;gap:8px;justify-content:flex-end;">',
    '<button type="button" onclick="closeSpellcheck()" style="background:#334155;color:var(--palette-f8fafc);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">' + st('action-close', 'Close') + '</button>',
    '</div>',
    '</div></div>'
  ].join("");

  var article = getActiveArticle();
  var text = article ? (article.innerText || article.textContent || "") : "";
  fetch("/api/docs/ai/spellcheck", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      document_id: activeDocIdSpellcheck(),
      action: "spellcheck",
      prompt: text,
      selected_text: text
    })
  })
    .then(function (r) { if (!r.ok) throw new Error("http " + r.status); return r.json(); })
    .then(function (j) {
      spellcheckCorrections = (j && Array.isArray(j.corrections)) ? j.corrections : [];
      renderSpellcheckList();
    })
    .catch(function (e) {
      var el = document.getElementById("spellcheck-list");
      if (el) el.textContent = (window.gbT ? window.gbT("docs-spellcheck-error", "Error checking spelling") : "Error checking spelling") + ": " + (e && e.message ? e.message : e);
    });
}

function closeSpellcheck() {
  var host = document.getElementById("docs-modal-container");
  if (host) host.innerHTML = "";
}

function renderSpellcheckList() {
  var el = document.getElementById("spellcheck-list");
  if (!el) return;
  var st = window.gbT || function (_, fb) { return fb; };
  if (!spellcheckCorrections.length) {
    el.innerHTML = '<div style="color:var(--palette-94a3b8);text-align:center;padding:16px;">' + st('docs-spellcheck-none', 'No corrections found.') + '</div>';
    return;
  }
  var html = "";
  spellcheckCorrections.forEach(function (c, idx) {
    if (c.accepted) return;
    html += '<div class="sc-item" data-idx="' + idx + '" style="display:flex;align-items:center;gap:8px;padding:8px;border-bottom:1px solid #334155;">' +
      '<div style="flex:1;font-size: var(--id-text-xs);">' +
      '<span style="color:var(--palette-f87171);text-decoration:line-through;">' + escapeHtmlSc(c.from) + '</span>' +
      ' → ' +
      '<span style="color:var(--palette-34d399);">' + escapeHtmlSc(c.to) + '</span>' +
      '</div>' +
      '<button type="button" onclick="acceptSpellcheckCorrection(' + idx + ')" style="background:var(--palette-10b981);color:var(--id-surface-solid);border:none;padding:4px 10px;border-radius: var(--id-radius-sm);cursor:pointer;font-size: var(--id-text-xs);">' + st('docs-spellcheck-accept', 'Accept') + '</button>' +
      '</div>';
  });
  if (!html) html = '<div style="color:var(--palette-94a3b8);text-align:center;padding:16px;">' + st('docs-spellcheck-all-applied', 'All corrections applied.') + '</div>';
  el.innerHTML = html;
}

function escapeHtmlSc(s) {
  return String(s == null ? "" : s)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function replaceFirstOccurrence(from, to) {
  var article = getActiveArticle();
  if (!article) return false;
  var walker = document.createTreeWalker(article, NodeFilter.SHOW_TEXT, null, false);
  var node;
  while ((node = walker.nextNode())) {
    var idx = (node.nodeValue || "").indexOf(from);
    if (idx !== -1) {
      var range = document.createRange();
      range.setStart(node, idx);
      range.setEnd(node, idx + from.length);
      var sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      article.focus();
      gbFormat("insertText", to);
      return true;
    }
  }
  return false;
}

function acceptSpellcheckCorrection(idx) {
  var c = spellcheckCorrections[idx];
  if (!c || c.accepted) return;
  var ok = replaceFirstOccurrence(c.from, c.to);
  if (!ok) {
    GBModal.alert(window.gbT ? window.gbT("docs-spellcheck-not-found", "Text not found in document.") : "Text not found in document.");
    return;
  }
  c.accepted = true;
  renderSpellcheckList();
  var article = getActiveArticle();
  if (article && typeof scheduleSave === "function") {
    var docId = article.dataset ? article.dataset.docId : "";
    if ((!docId || docId === "current") && typeof docsEnsureArticleDocId === "function") {
      docId = docsEnsureArticleDocId(article);
    }
    if (docId && docId !== "current") {
      scheduleSave(docId, article.innerHTML);
    }
  }
}

window.openSpellcheck = openSpellcheck;
window.closeSpellcheck = closeSpellcheck;
window.acceptSpellcheckCorrection = acceptSpellcheckCorrection;