"use strict";
(function () {
  function status(text, isError) {
    if (typeof setSaveStatus === "function") setSaveStatus(text, isError);
  }

  function setTitle(title) {
    var el = document.getElementById("docTitle");
    if (el && title) el.value = title;
  }

  function activeArticle() {
    return document.querySelector("#docs-content article[contenteditable]");
  }

  function activeDocId() {
    var article = activeArticle();
    if (!article || !article.dataset) return "";
    var id = article.dataset.docId || "";
    if (!id || id === "current") {
      if (typeof docsEnsureArticleDocId === "function") {
        return docsEnsureArticleDocId(article);
      }
      return "";
    }
    return id;
  }

  function markActiveDocPersisted() {
    if (typeof docsClearBlankDocUnsaved !== "function") return;
    var article = activeArticle();
    if (!article || !docsClearBlankDocUnsaved(article)) return;
    if (typeof window.docsSyncCollab === "function") window.docsSyncCollab();
  }

  function processHtmx(host) {
    if (window.htmx && typeof htmx.process === "function") htmx.process(host);
  }

  function docsAuthHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var security = window.GBSecurity;
    return security && typeof security.buildAuthHeaders === "function"
      ? security.buildAuthHeaders(headers) : headers;
  }

  function json(url, options) {
    var opts = Object.assign({}, options || {});
    opts.headers = docsAuthHeaders(opts.headers);
    return fetch(url, opts).then(function (response) {
      if (!response.ok) throw docsRequestFailure(response.status);
      return response.json();
    }, function () {
      throw docsRequestFailure();
    });
  }

  function viewHtml() {
    var helper = window.DocsViewHtml;
    if (helper && typeof helper.decodeFragment === "function") return helper;
    return { sanitize: escapeHtml, decodeFragment: function () { return ""; } };
  }

  function bindVirtualLoadedVersion(article, version) {
    var revision = window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.Revision;
    if (article && revision && typeof revision.bindLoadedVersion === "function") {
      revision.bindLoadedVersion(article, version);
    }
  }

  function renderView(doc) {
    var host = document.getElementById("docs-content");
    if (!host) return Promise.resolve();
    return fetch("/suite/docs/fragments/view", {
      method: "POST",
      headers: docsAuthHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        id: doc.id,
        title: doc.title,
        content: doc.content
      })
    })
      .then(function (response) {
        if (!response.ok) throw docsRequestFailure(response.status);
        return response.text();
      })
      .catch(function () {
        if (typeof capturePendingSaves === "function") capturePendingSaves();
        host.innerHTML = localViewHtml(doc);
        bindLocalView(host);
        return null;
      })
      .then(function (html) {
        if (html !== null && html !== undefined) {
          if (typeof capturePendingSaves === "function") capturePendingSaves();
          host.innerHTML = viewHtml().decodeFragment(html);
          processHtmx(host);
        }
        if (typeof attachEditorHandlers === "function") attachEditorHandlers(host);
        if (typeof ensureDocArticle === "function") ensureDocArticle();
        var loaded = activeArticle();
        var virtual = window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.Editor;
        if (loaded && virtual && virtual.afterLoad) {
          virtual.afterLoad(loaded);
          if (typeof updatePageCount === "function") updatePageCount();
        }
        // #4828 — assign derived TOC anchors after the virtual model is built
        // from the stored body, so open never mutates the save baseline.
        if (typeof docsAssignHeadingIds === "function") docsAssignHeadingIds(loaded);
        setTitle(doc.title || "Untitled Document");
        // #3710 — remember the body/version this editor loaded. The save path
        // merges against this base when another editor moved on.
        if (loaded && window.DocsConflictGuard &&
            typeof window.DocsConflictGuard.adopt === "function") {
          window.DocsConflictGuard.adopt(loaded, doc);
        }
        if (loaded) bindVirtualLoadedVersion(loaded, doc.version);
        if (typeof refreshDocsShareState === "function") refreshDocsShareState();
        var stats = document.getElementById("doc-stats");
        if (stats) {
          var modelStats = loaded && virtual && virtual.stats ? virtual.stats(loaded) : null;
          if (modelStats) {
            stats.textContent = docsT(
              "docs-word-count",
              modelStats.words + (modelStats.words === 1 ? " word" : " words"),
              { count: modelStats.words },
            );
          } else {
            var text = String(doc.content || "").replace(/<[^>]*>/g, " ");
            var words = text.trim().split(/\s+/).filter(Boolean).length;
            stats.textContent = docsT(
              "docs-word-count",
              words + (words === 1 ? " word" : " words"),
              { count: words },
            );
          }
        }
        // #3769 — this is the plain load/deep-link mount, not an htmx swap into
        // #docs-content. Offer this document's stored draft here as well; the
        // check is idempotent per draft record, so a later swap cannot repeat
        // the prompt. Shared read-only links never offer a restore.
        if (doc.read_only !== true && typeof checkDocDraftOnLoad === "function") {
          checkDocDraftOnLoad();
        }
      });
  }

  function sidebarHost() {
    return typeof docsSidebarPanel === "function" ? docsSidebarPanel("files") : document.getElementById("sidebar-files");
  }

  function renderSidebar(items) {
    var host = sidebarHost();
    if (!host) return Promise.resolve();
    items = Array.isArray(items) ? items : [];
    if (!items.length) {
      var emptyMsg = (typeof docsT === "function")
        ? docsT("docs-no-documents-yet", "No documents yet. Click + New.")
        : "No documents yet. Click + New.";
      host.innerHTML =
        '<div style="padding:14px;color:var(--id-muted);font-size: var(--id-text-xs);">' +
        escapeHtml(emptyMsg) +
        "</div>";
      return Promise.resolve();
    }
    return fetch("/suite/docs/fragments/doc-list", {
      method: "POST",
      headers: docsAuthHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(items)
    })
      .then(function (response) {
        if (!response.ok) throw docsRequestFailure(response.status);
        return response.text();
      })
      .then(function (html) {
        // #4157 — a successful but empty fragment must not erase the panel.
        if (html !== null && html !== undefined && String(html).trim()) {
          host.innerHTML = html;
          processHtmx(host);
          return;
        }
        renderLocalSidebar(host, items);
      })
      .catch(function () {
        renderLocalSidebar(host, items);
      });
  }

  /* #4157 — the files panel always ends in a list, an empty message or a
   * recovery action; the local renderer needs no second request. */
  function renderLocalSidebar(host, items) {
    if (!host) return;
    var html = localSidebarHtml(items);
    if (!html || !String(html).trim()) html = minimalSidebarHtml(items);
    host.innerHTML = html;
    bindLocalSidebar(host);
    processHtmx(host);
  }

  function minimalSidebarHtml(items) {
    return (items || []).map(function (item) {
      var title = (item && item.title) || docsT("docs-untitled", "Untitled Document");
      return (
        '<button type="button" class="dc-file-row" data-doc-id="' +
        escapeHtml(item && item.id) +
        '" style="display:block;width:100%;text-align:left;padding:10px 12px;margin:0 0 4px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:var(--id-ink);font-size: var(--id-text-xs);cursor:pointer;">' +
        escapeHtml(title) +
        "</button>"
      );
    }).join("");
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function localSidebarHtml(items) {
    if (!window.DocsSidebarRows || typeof window.DocsSidebarRows.html !== "function") {
      return "";
    }
    return window.DocsSidebarRows.html(items);
  }

  function bindLocalSidebar(host) {
    if (host.__docsSidebarBound) return;
    host.__docsSidebarBound = true;
    host.addEventListener("click", function (event) {
      var row = event.target.closest("[data-doc-id]");
      if (!row) return;
      var id = row.dataset.docId;
      flushDocSave(id).then(function () {
        if (docsWrites.has(id)) throw new Error("Unsaved edits");
        return json("/api/docs/load?id=" + encodeURIComponent(id));
      })
        .then(renderView)
        .catch(function () {
          status(docsT("docs-open-failed", "Could not open the document."), true);
        });
    });
  }

  function localViewHtml(doc) {
    var pages = doc && doc.pageCount ? doc.pageCount : 1;
    return (
      '<div class="docs-pages" data-pages="' + pages + '">' +
      '<article class="docs-doc-view" contenteditable="true" spellcheck="true" ' +
      'data-doc-id="' + escapeHtml(doc.id) + '" ' +
      'data-page-h="1123" style="width:794px;min-height:1123px;padding:96px;">' +
      (viewHtml().sanitize(doc.content) || "<p><br></p>") +
      "</article></div>"
    );
  }

  function bindLocalView(host) {
    var article = host.querySelector("article.docs-doc-view");
    if (!article) return;
    if (typeof window.fitPageToWidth === "function") window.fitPageToWidth(article);
    else if (typeof window.renderPageGuides === "function") window.renderPageGuides(article);
  }

  function saveTitle() {
    if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return;
    var input = document.getElementById("docTitle");
    var article = activeArticle();
    if (!input || !article) return;
    var id = activeDocId();
    scheduleSave(id, article.innerHTML, input.value);
    flushDocSave(id);
  }

  function startBlank() {
    var host = document.getElementById("docs-content");
    if (!host) return;
    if (typeof capturePendingSaves === "function") capturePendingSaves();
    host.innerHTML = "";
    var article = typeof ensureDocArticle === "function" ? ensureDocArticle() : null;
    if (article && typeof docsEnsureArticleDocId === "function") docsEnsureArticleDocId(article);
    setTitle(window.docsT ? docsT("docs-untitled", "Untitled Document") : "Untitled Document");
  }

  var DOCS_LIST_CACHE_KEY = "gb-docs-sidebar-cache-v1";
  var DOCS_FAST_LIST_TIMEOUT_MS = 8000;
  var DOCS_FULL_LIST_TIMEOUT_MS = 90000;

  function docsCacheOwner() {
    try {
      var raw = localStorage.getItem("gb-user-data") || localStorage.getItem("gb-user");
      var user = raw ? JSON.parse(raw) : null;
      return String((user && (user.id || user.email || user.username)) || "");
    } catch (error) {
      return "";
    }
  }

  function docsCachedList() {
    try {
      var raw = sessionStorage.getItem(DOCS_LIST_CACHE_KEY);
      if (!raw) return [];
      var cached = JSON.parse(raw);
      if (!cached || cached.owner !== docsCacheOwner() || !Array.isArray(cached.items)) return [];
      return cached.items;
    } catch (error) {
      return [];
    }
  }

  function docsStoreCachedList(items) {
    try {
      sessionStorage.setItem(DOCS_LIST_CACHE_KEY, JSON.stringify({
        owner: docsCacheOwner(),
        items: Array.isArray(items) ? items : [],
        saved_at: Date.now()
      }));
    } catch (error) {
      /* private mode or storage disabled: the sidebar still works online */
    }
  }

  function docsFetchList(url, timeoutMs) {
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller ? setTimeout(function () { controller.abort(); }, timeoutMs) : null;
    return json(url, controller ? { signal: controller.signal } : {})
      .then(function (items) {
        if (timer) clearTimeout(timer);
        return Array.isArray(items) ? items : [];
      }, function (error) {
        if (timer) clearTimeout(timer);
        throw error;
      });
  }

  /* Own documents come from the fast search projection; the full list merges
   * shared documents and can take much longer on large accounts. */
  function docsFastListRequest() {
    return docsFetchList("/api/docs/search", DOCS_FAST_LIST_TIMEOUT_MS);
  }

  function docsListRequest() {
    return docsFetchList("/api/docs/list", DOCS_FULL_LIST_TIMEOUT_MS);
  }

  function docsAppendSidebarNote(host, kind, wanted) {
    if (!host) return;
    var loading = kind === "loading";
    var note = document.createElement("div");
    note.className = "docs-file-state docs-file-state-" + (loading ? "loading" : "unavailable");
    note.setAttribute("data-docs-file-state", loading ? "loading" : "stale");
    note.setAttribute("role", "status");
    note.setAttribute("aria-live", "polite");
    note.style.cssText = "display:flex;flex-direction:column;align-items:flex-start;gap:8px;padding:10px 14px;font-size:var(--id-text-xs);color:var(--id-muted);line-height:1.4;";
    var message = document.createElement("span");
    message.className = "docs-file-state-message";
    message.textContent = loading
      ? docsT("docs-loading", "Loading documents…")
      : docsT("docs-load-failed", "We couldn't load your documents.");
    note.appendChild(message);
    if (!loading && typeof docsStateAction === "function") {
      note.appendChild(docsStateAction(docsT("docs-retry", "Try again"), {
        onClick: function () { loadDocs(wanted); }
      }));
    }
    host.appendChild(note);
  }

  function docsRefreshSidebar() {
    markActiveDocPersisted();
    var run = docsLoadRun;
    return docsFastListRequest()
      .then(function (items) {
        if (run === docsLoadRun) {
          docsStoreCachedList(items);
          renderSidebar(items);
        }
        return docsListRequest()
          .then(function (full) {
            if (run !== docsLoadRun) return;
            docsStoreCachedList(full);
            renderSidebar(full);
          })
          .catch(function () { /* keep the own list when the shared merge is slow */ });
      })
      .catch(function (error) {
        // #3866 — the category is enough; the path and the status never reach
        // the console or the copy.
        console.warn("[docs] Sidebar refresh failed: " + docsFailureOf(error));
      });
  }
  window.docsRefreshSidebar = docsRefreshSidebar;

  function openSharedLink(token) {
    var host = document.getElementById("docs-content");
    if (host && typeof capturePendingSaves === "function") capturePendingSaves();
    if (host) host.innerHTML = "";
    status(docsT("docs-shared-loading", "Loading shared document…"), false);
    fetch("/api/docs/shared/" + encodeURIComponent(token))
      .then(function (response) {
        if (!response.ok) throw docsRequestFailure(response.status);
        return response.json();
      })
      .then(function (doc) {
        if (!doc || doc.read_only !== true) throw new Error("link -> not read-only");
        return renderView(doc).then(function () {
          if (typeof docsApplyReadOnly === "function") docsApplyReadOnly("shared-link");
        });
      })
      .catch(function () {
        if (host) {
          host.innerHTML =
            '<div class="gb-state gb-state-error" style="padding:32px;color:var(--id-danger-text);">' +
            escapeHtml(
              docsT(
                "docs-shared-unavailable",
                "This shared link is no longer available."
              )
            ) +
            "</div>";
        }
        setTitle(docsT("docs-shared-title", "Shared document"));
        status(docsT("docs-shared-unavailable", "This shared link is no longer available."), true);
      });
  }

  var docsLoadRun = 0;

  // #3866 — a startup failure is not a save failure: the file area offers a
  // way back, the save status keeps describing saving only. Categories keep
  // the URL and the status code out of the copy and the log.
  function docsLoadFailure(error, wanted) {
    var kind = docsShowLoadFailure(sidebarHost(), error, {
      signInUrl: docsSignInReturnUrl(wanted),
      onRetry: function () { loadDocs(wanted); }
    });
    if (kind !== DOCS_LOAD_FAILURE.notFound) return;
    startBlank();
    setTitle(docsT("docs-untitled", "Untitled Document"));
    status(docsT("docs-not-found", "Document not found"), true);
  }

  function loadDocs(wanted) {
    var run = ++docsLoadRun;
    var host = sidebarHost();
    var cached = docsCachedList();
    if (host && cached.length) {
      renderLocalSidebar(host, cached);
      docsAppendSidebarNote(host, "loading", wanted);
    } else {
      if (host) docsRenderFileState(host, "loading");
    }
    // Open a deep-linked document immediately; the recent list must not block it.
    var docPromise = null;
    if (wanted) {
      docPromise = json("/api/docs/load?id=" + encodeURIComponent(wanted))
        .then(function (doc) { return run === docsLoadRun ? renderView(doc) : null; })
        .catch(function (error) {
          if (run === docsLoadRun) docsLoadFailure(error, wanted);
          return null;
        });
    }
    function mergeFullList() {
      return docsListRequest()
        .then(function (full) {
          if (run !== docsLoadRun) return null;
          docsStoreCachedList(full);
          return renderSidebar(full);
        })
        .catch(function () { /* keep the fast own list on a shared-merge timeout */ });
    }
    return docsFastListRequest()
      .then(function (items) {
        // A late list response must never replace a newer selection.
        if (run !== docsLoadRun) return null;
        docsStoreCachedList(items);
        return renderSidebar(items).then(function () {
          if (run !== docsLoadRun) return null;
          if (wanted) {
            mergeFullList();
            return docPromise;
          }
          if (items.length) {
            startBlank();
            mergeFullList();
            return null;
          }
          return docsListRequest().then(function (full) {
            if (run !== docsLoadRun) return null;
            items = full;
            docsStoreCachedList(items);
            return renderSidebar(items).then(function () {
              if (run !== docsLoadRun) return null;
              if (items.length) {
                startBlank();
                return null;
              }
              // Only a successful empty list may create the document.
              return json("/api/docs/new")
                .then(function (doc) { return run === docsLoadRun ? renderView(doc) : null; });
            });
          });
        });
      })
      .catch(function (error) {
        if (run !== docsLoadRun) return null;
        if (cached.length) {
          renderLocalSidebar(host, cached);
          docsAppendSidebarNote(host, "unavailable", wanted);
        } else {
          docsLoadFailure(error, wanted);
        }
        if (wanted) return docPromise;
        return null;
      });
  }

  function start() {
    if (!document.getElementById("docs-content")) return;
    // #4179 — explicit local file import (file association / Open from device).
    window.gbDocsImportLocalFile = function (file) {
      if (!file) return Promise.resolve(false);
      if (typeof capturePendingSaves === "function") capturePendingSaves();
      var form = new FormData();
      form.append("file", file, file.name || "import.docx");
      return fetch("/api/docs/import", { method: "POST", body: form, credentials: "same-origin" })
        .then(function (response) {
          if (response.status === 401) throw new Error("file-assoc-unavailable-login");
          return response.json().catch(function () { return {}; }).then(function (body) {
            if (!response.ok) {
              var code = (body && (body.code || body.error)) || "inaccessible";
              throw new Error(String(code).toLowerCase().indexOf("unsupported") !== -1 ? "unsupported-format" : "import-failed");
            }
            return body;
          });
        })
        .then(function (doc) {
          if (!doc || !doc.id) throw new Error("corrupt");
          return loadDocs(doc.id);
        });
    };
    var deepLink = window.__gbAppParams__ || {};
    var params = new URLSearchParams(window.location.search);
    var linkToken = params.get("link") || deepLink.link;
    if (linkToken) {
      openSharedLink(linkToken);
      return;
    }
    if (params.get("blank") === "true" || deepLink.blank === true) {
      startBlank();
      return;
    }
    if (params.get("file") || deepLink.file) return;
    if (params.get("vmConvId") || params.get("vmPath") || deepLink.vmConvId || deepLink.vmPath) {
      return;
    }
    loadDocs(params.get("id") || deepLink.id || "");
  }

  document.addEventListener(
    "blur",
    function (event) {
      if (event.target && event.target.id === "docTitle") saveTitle();
    },
    true
  );

  document.addEventListener("gb:deep-link", function (event) {
    var params = (event && event.detail && event.detail.params) || {};
    if (params.blank === true) startBlank();
  });

  // A sidebar request may finish after a later selection. Only the most
  // recent request can replace the editor, and only with a document.
  document.addEventListener("htmx:beforeRequest", function (event) {
    var detail = event.detail;
    if (!detail || !detail.target || detail.target.id !== "docs-content") return;
    if (detail.xhr) detail.target.docsOpening = detail.xhr;
  });
  document.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "docs-content") return;
    if (typeof detail.serverResponse !== "string") return;
    if (detail.xhr && detail.target.docsOpening && detail.xhr !== detail.target.docsOpening) {
      detail.shouldSwap = false;
      return;
    }
    if (detail.serverResponse.indexOf("docs-doc-view") === -1) {
      if (detail.requestConfig && /fragments\/(view-by-id|new)/.test(detail.requestConfig.path)) {
        detail.shouldSwap = false;
        status(docsT("docs-not-found", "Could not open document"), true);
      }
      return;
    }
    detail.serverResponse = viewHtml().decodeFragment(detail.serverResponse);
  });

  document.addEventListener("htmx:afterSwap", function (event) {
    if (event.target && event.target.id === "docs-content") {
      var view = document.getElementById("doc-view");
      if (view && view.dataset && view.dataset.title) setTitle(view.dataset.title);
      // #3710 — an HTMX load also establishes the merge base.
      var article = activeArticle();
      // #4833 — a large view swapped in by HTMX must attach the virtual editor
      // before the revision is adopted, or its first edit has no block base.
      if (article && typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
      var id = view && view.dataset ? view.dataset.id : "";
      var version = view && view.dataset ? view.dataset.version : "";
      if (article && id && window.DocsConflictGuard &&
          typeof window.DocsConflictGuard.adopt === "function") {
        window.DocsConflictGuard.adopt(article, { id: id, version: version });
      }
      if (article) bindVirtualLoadedVersion(article, version);
    }
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
