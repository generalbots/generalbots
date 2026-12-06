"use strict";

function sanitizeDocsDraftHtml(html) {
  if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
  return String(html === null || html === undefined ? "" : html)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function setSaveStatus(text, isError) {
  var el = document.getElementById("saveStatus");
  if (el) {
    el.textContent = text;
    el.style.color = isError ? SAVE_ERR_COLOR : SAVE_OK_COLOR;
  }
}

var saveTimer = null;
function docDraftKey(id) { return "docs:" + (id || "unknown"); }
function resolveDocsSaveId(id) {
  var docId = id;
  if (!docId || docId === "current") {
    var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
    if (article && typeof docsEnsureArticleDocId === "function") {
      docId = docsEnsureArticleDocId(article);
    } else if (article && article.dataset) {
      docId = article.dataset.docId || "";
    }
  }
  if (!docId || docId === "current") return "";
  return String(docId);
}
function scheduleSave(id, content) {
  if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return;
  var docId = resolveDocsSaveId(id);
  if (!docId) {
    setSaveStatus("Save failed: missing document id", true);
    return;
  }
  clearTimeout(saveTimer);
  setSaveStatus("Saving...", false);
  saveTimer = setTimeout(function () {
    fetch("/api/docs/autosave", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: docId, content: content })
    })
      .then(function (r) {
        if (r.status === 401 || r.status === 403) {
          var denial = new Error("denied");
          denial.denied = true;
          throw denial;
        }
        if (!r.ok) throw new Error("http " + r.status);
        return r.json();
      })
      .then(function (saved) {
        // #3270 — the response names the file that was written and its
        // fidelity; a degraded save must never look like a green check.
        var degraded = false;
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show(saved, { app: "docs", dedupe: true });
        }
        if (window.GBOfficeOutcome) {
          degraded = window.GBOfficeOutcome.isDegraded(window.GBOfficeOutcome.normalize(saved));
        }
        setSaveStatus(
          degraded
            ? docsT("office-save-title-degraded", "Saved with a warning")
            : docsT("docs-all-changes-saved", "All changes saved"),
          false
        );
        if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("docs", "save");
        if (window.GBOfflineDraft) window.GBOfflineDraft.clear(docDraftKey(docId));
        if (window.GBCollabActivity) {
          window.GBCollabActivity.record({
            resourceType: "docs",
            resourceId: String(docId),
            action: "edit",
            payload: {}
          }).catch(function (err) {
            console.debug("[gb-docs] Activity record failed:", err);
          });
        }
        if (window.GBCollabVersions) {
          window.GBCollabVersions.snapshot({
            resourceType: "docs",
            resourceId: String(docId),
            content: content
          }).catch(function (err) {
            console.debug("[gb-docs] Collab snapshot failed:", err);
          });
        }
        if (typeof window.docsRefreshSidebar === "function") {
          window.docsRefreshSidebar();
        }
      })
      .catch(function (err) {
        if (err && err.denied) {
          setSaveStatus(docsT("docs-save-denied", "You do not have permission to edit this document."), true);
          return;
        }
        if (window.GBOfflineDraft) window.GBOfflineDraft.save(docDraftKey(docId), content);
        setSaveStatus("Offline — saved locally", true);
        if (window.GBOfflineDraft) {
          window.GBOfflineDraft.showBanner("You're offline — changes are saved locally");
        }
      });
  }, SAVE_DEBOUNCE_MS);
}

function restoreDocDraft() {
  var article = getActiveArticle();
  if (!article) return;
  var docId = (typeof docsEnsureArticleDocId === "function")
    ? docsEnsureArticleDocId(article)
    : (article.dataset ? article.dataset.docId : "");
  if (!docId || docId === "current" || !window.GBOfflineDraft) return;
  var draft = window.GBOfflineDraft.load(docDraftKey(docId));
  if (!draft) return;
  if (window.GBOfflineDraft.isOnline()) {
    fetch("/api/docs/autosave", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: docId, content: draft.c })
    })
      .then(function (r) { if (!r.ok) throw new Error("http " + r.status); return r.json(); })
      .then(function () {
        window.GBOfflineDraft.clear(docDraftKey(docId));
        window.GBOfflineDraft.hideBanner();
        setSaveStatus("All changes saved", false);
      })
      .catch(function () { setSaveStatus("Still offline — saved locally", true); });
  } else {
    var safeDraft = sanitizeDocsDraftHtml(draft.c);
    article.innerHTML = safeDraft;
    scheduleSave(docId, safeDraft);
    if (window.updatePageCount) window.updatePageCount();
  }
}

function checkDocDraftOnLoad() {
  if (!window.GBOfflineDraft) return;
  var article = getActiveArticle();
  if (!article) return;
  var docId = (typeof docsEnsureArticleDocId === "function")
    ? docsEnsureArticleDocId(article)
    : (article.dataset ? article.dataset.docId : "");
  if (!docId || docId === "current") return;
  if (!window.GBOfflineDraft.has(docDraftKey(docId))) return;
  window.GBOfflineDraft.showBanner(
    "You have unsaved changes from a previous session",
    { sticky: true, actionLabel: "Restore", onAction: restoreDocDraft }
  );
  window.GBOfflineDraft.onReconnect(restoreDocDraft);
}

var DocumentAIDriver = {
  summarize: function (id) {
    return fetch("/api/docs/ai", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: id, action: "summarize" })
    }).then(function (r) { return r.json(); }).then(function (j) { return j.content || j.response || (j.result && j.result !== "success" ? j.result : ""); }).catch(function () { return ""; });
  },
  expand: function (id, prompt) {
    return fetch("/api/docs/ai", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: id, action: "expand", prompt: prompt })
    }).then(function (r) { return r.json(); }).then(function (j) { return j.content || j.response || (j.result && j.result !== "success" ? j.result : ""); }).catch(function () { return ""; });
  },
  improve: function (id) {
    return fetch("/api/docs/ai", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: id, action: "improve" })
    }).then(function (r) { return r.json(); }).then(function (j) { return j.content || j.response || (j.result && j.result !== "success" ? j.result : ""); }).catch(function () { return ""; });
  },
  simplify: function (id) {
    return fetch("/api/docs/ai", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: id, action: "simplify" })
    }).then(function (r) { return r.json(); }).then(function (j) { return j.content || j.response || (j.result && j.result !== "success" ? j.result : ""); }).catch(function () { return ""; });
  }
};

document.addEventListener("htmx:configRequest", function (event) {
  var parameters = (event.detail && event.detail.parameters) || {};
  var elt = event.detail && event.detail.elt;
  var path = (elt && elt.getAttribute && elt.getAttribute("hx-post")) || "";
  if (path.indexOf("/suite/docs/fragments/") === 0) {
    var scope = elt && elt.closest ? (elt.closest("[id^=window-body-docs]") || document) : document;
    var article = scope.querySelector("#doc-content");
    if (article) parameters.content = article.innerHTML;
  }
  var keys = ["id", "doc_id", "document_id"];
  var needsRewrite = keys.some(function (key) { return parameters[key] === "current"; });
  if (!needsRewrite) return;
  var view = document.querySelector("#doc-view[data-id]");
  var article = document.querySelector("article[data-doc-id]");
  var docId = (view && view.getAttribute("data-id")) ||
    (article && article.dataset ? article.dataset.docId : "") || "";
  if (!docId || docId === "current") {
    if (article && typeof docsEnsureArticleDocId === "function") {
      docId = docsEnsureArticleDocId(article);
    }
  }
  if (!docId || docId === "current") return;
  keys.forEach(function (key) {
    if (parameters[key] === "current") parameters[key] = docId;
  });
});
