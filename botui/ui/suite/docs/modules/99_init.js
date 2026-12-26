"use strict";

function docsOpenPublishedDriveCopy(vmPath, statusEl) {
  var fileName = String(vmPath || "").split("/").pop();
  if (!fileName) {
    if (statusEl) statusEl.textContent = docsT("docs-open-from-drive-failed", "Failed to open from Drive: no file name");
    return;
  }
  var token = (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) || "";
  var headers = token ? { Authorization: "Bearer " + token } : {};
  fetch("/api/files/search?query=" + encodeURIComponent(fileName) + "&all_buckets=true", {
    headers: headers,
    credentials: "same-origin",
  })
    .then(function (r) { if (!r.ok) throw new Error("HTTP " + r.status); return r.json(); })
    .then(function (items) {
      var lower = fileName.toLowerCase();
      var hit = (items || []).find(function (item) {
        return item && !item.is_dir && item.bucket && item.path &&
          String(item.name || item.path).toLowerCase().indexOf(lower) !== -1;
      });
      if (!hit) throw new Error("not found in Drive");
      loadDriveFileIntoEditor({ file: hit.path, bucket: hit.bucket });
    })
    .catch(function (err) {
      if (statusEl) {
        statusEl.textContent = docsT(
          "docs-open-from-drive-failed",
          "Failed to open from Drive: " + err.message,
          { error: err.message },
        );
      }
    });
}

function loadDriveFileIntoEditor(linkParams) {
  var eventParams = linkParams || null;
  var params = new URLSearchParams(window.location.search);
  var gp = window.__gbAppParams__ || {};
  var file = (eventParams && eventParams.file) || (!eventParams && params.get('file')) || (!eventParams && gp.file);
  var bucket = (eventParams && eventParams.bucket) || (!eventParams && params.get('bucket')) || (!eventParams && gp.bucket);
  var vmConvId = (eventParams && eventParams.vmConvId) || (!eventParams && params.get('vmConvId')) || (!eventParams && gp.vmConvId);
  var vmPath = (eventParams && eventParams.vmPath) || (!eventParams && params.get('vmPath')) || (!eventParams && gp.vmPath);

  if (vmConvId && vmPath) {
    var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
    if (typeof ensureDocArticle === 'function') ensureDocArticle();
    var url = '/api/agent/vm/file?conversation_id=' + encodeURIComponent(vmConvId) +
      '&path=' + encodeURIComponent(vmPath) + '&preview=1';
    var headers = token ? { Authorization: 'Bearer ' + token } : {};
    var vmStatus = (document.querySelector('[id^="window-body-docs"]') || document).querySelector('#saveStatus');
    fetch(url, { headers: headers, credentials: 'same-origin' })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.text(); })
      .then(function (html) {
        var m = html.match(/<body[^>]*>([\s\S]*)<\/body>/i);
        var content = m ? m[1] : html;
        if (typeof docsSanitizeHtml !== 'function') throw new Error('sanitizer unavailable');
        content = docsSanitizeHtml(content);
        if (!content || !String(content).trim()) throw new Error('empty preview');
        var scope = document.querySelector('[id^="window-body-docs"]') || document;
        var titleEl = scope.querySelector('#docTitle');
        if (titleEl) titleEl.value = String(vmPath).split('/').pop().replace(/\.[^.]+$/, '');
        var contentEl = scope.querySelector('#docs-content');
        var article = contentEl && contentEl.querySelector('article[contenteditable]');
        if (!article && contentEl) {
          article = document.createElement('article');
          article.className = 'docs-doc-view';
          article.setAttribute('contenteditable', 'true');
          article.id = 'doc-content';
          contentEl.appendChild(article);
          if (typeof attachEditorHandlers === 'function') attachEditorHandlers(contentEl);
        }
        if (article) {
          if (typeof capturePendingSaves === 'function') capturePendingSaves();
          article.innerHTML = content;
          if (article.dataset) article.dataset.docId = 'vm-' + vmPath;
          if (typeof docsAfterContentLoad === 'function') docsAfterContentLoad(article);
          if (window.updatePageCount) window.updatePageCount();
        }
        var statusEl = (document.querySelector('[id^="window-body-docs"]') || document).querySelector('#saveStatus');
        if (statusEl) statusEl.textContent = (typeof window.gbT === "function" ? window.gbT("docs-vm-opened", "Opened from VM") : "Opened from VM");
      })
      .catch(function (err) {
        docsOpenPublishedDriveCopy(vmPath, vmStatus);
      });
    return;
  }

  if (!file) return;

  if (!bucket && typeof window.getEffectiveBucket === 'function') {
    bucket = window.getEffectiveBucket();
  }
  if (!bucket) {
    var noBucketStatus = (document.querySelector('[id^="window-body-docs"]') || document).querySelector('#saveStatus');
    if (noBucketStatus) {
      noBucketStatus.textContent = (typeof window.gbT === "function" ? window.gbT("docs-link-no-bucket", "This link names no bucket: open the document from Drive so its bucket is known.") : "This link names no bucket: open the document from Drive so its bucket is known.");
    }
    console.warn('[docs] deep link has no bucket for:', file);
    return;
  }

  var editor = document.getElementById("docs-content");
  if (!editor) return;
  var opening = {};
  editor.docsOpening = opening;
  return docsWriteRequest('/api/docs/open-from-drive', {
    method: 'POST',
    headers: Object.assign(
      { 'Content-Type': 'application/json' },
      (function () {
        var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
        return token ? { Authorization: 'Bearer ' + token } : {};
      })()
    ),
    body: JSON.stringify({ bucket: bucket || '', path: file })
  })
    .then(function (r) {
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    })
    .then(function (doc) {
      if (!editor.isConnected || editor.docsOpening !== opening) return;
      if (!doc || !doc.id || typeof doc.content !== "string") throw new Error("Invalid document response");
      var scope = document.querySelector('[id^="window-body-docs"]') || document;
      var titleEl = scope.querySelector('#docTitle');
      if (titleEl) titleEl.value = doc.title || file.split('/').pop();
      var contentEl = scope.querySelector('#docs-content');
      var article = contentEl && contentEl.querySelector('article[contenteditable]');
      if (!article && contentEl) {
        article = document.createElement('article');
        article.className = 'docs-doc-view';
        article.setAttribute('contenteditable', 'true');
        article.id = 'doc-content';
        contentEl.appendChild(article);
        attachEditorHandlers(contentEl);
      }
      if (article) {
        if (typeof capturePendingSaves === "function") capturePendingSaves();
        if (typeof docsSanitizeHtml === "function") {
          article.innerHTML = docsSanitizeHtml(doc.content || "");
        } else if (doc.content) {
          article.textContent = doc.content;
        }
        if (article.dataset) {
          // Deep links reuse the same article. The prior file's revision
          // must never become this file's conditional write precondition.
          if (article.dataset.docId !== doc.id) {
            delete article.dataset.serverVersion;
            delete article.dataset.serverBase;
          }
          delete article.dataset.bodyPreview;
          article.dataset.docId = doc.id || file;
        }
        if (typeof docsAfterContentLoad === 'function') docsAfterContentLoad(article);
        // #3769 — a deep link opens the document without an htmx swap into
        // #docs-content, so offer its stored draft from this load path too.
        if (typeof checkDocDraftOnLoad === 'function') checkDocDraftOnLoad();
        if (window.updatePageCount) window.updatePageCount();
      }
      var scope2 = document.querySelector('[id^="window-body-docs"]') || document;
      var statusEl = scope2.querySelector('#saveStatus');
      if (statusEl) {
        statusEl.textContent = docsT('docs-opened-from-drive', 'Opened from Drive');
      }
    })
    .catch(function (err) {
      if (!editor.isConnected || editor.docsOpening !== opening) return;
      var scope3 = document.querySelector('[id^="window-body-docs"]') || document;
      var statusEl = scope3.querySelector('#saveStatus');
      if (statusEl) {
        statusEl.textContent = docsT(
          'docs-open-from-drive-failed',
          'Failed to open from Drive: ' + err.message,
          { error: err.message },
        );
      }
    });
}

function docsInit() {
  injectEditorStyles();
  initSidebar();
  initAuth();
  initCollab();
  window.DocsEditor = {
    setSaveStatus: setSaveStatus,
    scheduleSave: scheduleSave,
    AI: DocumentAIDriver,
    insertPageBreak: insertPageBreak,
    applyBlockStyle: docsApplyBlockStyle,
    applyFontFamily: (typeof docsApplyFontFamily === "function" ? docsApplyFontFamily : (window.docsApplyFontFamily || null)),
    applyFontSize: docsApplyFontSize,
    format: docsFormat,
    openHeaderFooterModal: openHeaderFooterModal,
    translateDocument: (typeof translateDocument === "function" ? translateDocument : (window.GBDocsTranslate || null)),
    translate: (typeof translateDocument === "function" ? translateDocument : (window.GBDocsTranslate || null)),
    openPageLayoutModal: openPageLayoutModal,
    applyPageLayout: applyPageLayout,
    insertHeaderFooterZone: insertHeaderFooterZone,
    updatePageCount: updatePageCount,
    renderPageGuides: renderPageGuides
  };
  watchPageGuides();
  if (typeof bindPageBreakShortcut === "function") {
    bindPageBreakShortcut(document.getElementById('window-body-docs') || null);
  }
  if (typeof bindFormatToolbar === "function") {
    bindFormatToolbar(document.getElementById('window-body-docs') || null);
  }
  if (typeof ensureDocArticle === "function") ensureDocArticle();
  var activeDoc = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (activeDoc) renderPageGuides(activeDoc);
  loadDriveFileIntoEditor();
  if (!window.__gbDocsDeepLinkBound) {
    window.__gbDocsDeepLinkBound = true;
    document.addEventListener("gb:deep-link", function (event) {
      var appId = (event.detail || {}).appId || "";
      if (appId === "docs" || appId.indexOf("docs-") === 0) {
        loadDriveFileIntoEditor((event.detail || {}).params || null);
      }
    });
  }
}

if (document.readyState === "loading") {
  window.addEventListener("DOMContentLoaded", docsInit);
} else {
  docsInit();
}
