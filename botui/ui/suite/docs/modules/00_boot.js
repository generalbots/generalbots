"use strict";
/* docs boot — binds the JSON document API to the server-rendered fragments.
 *
 * The editor shell in docs.html is an HTMX surface, but /api/docs/* speaks
 * JSON. Without this bridge the sidebar dumped the raw list JSON and the
 * document view requested a fragment route that no longer exists.
 *
 * Flow:
 *   GET  /api/docs/list              -> document metadata[]
 *   POST /suite/docs/fragments/doc-list  -> sidebar HTML
 *   GET  /api/docs/load?id=<id>      -> full document
 *   POST /suite/docs/fragments/view  -> editor HTML (article[contenteditable])
 *
 * The app is normally injected into the desktop shell, where DOMContentLoaded
 * has already fired, so start() also runs immediately when the document is
 * ready.
 */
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

  // A successful save (autosave via docsRefreshSidebar, or a title blur) is
  // the point where the minted id actually exists in Drive. Clear the transient
  // blank flag and let the collab watcher open its single socket for that id.
  // No-op for a real Drive doc, which never carried the flag.
  function markActiveDocPersisted() {
    if (typeof docsClearBlankDocUnsaved !== "function") return;
    var article = activeArticle();
    if (!article || !docsClearBlankDocUnsaved(article)) return;
    if (typeof window.docsSyncCollab === "function") window.docsSyncCollab();
  }

  function processHtmx(host) {
    if (window.htmx && typeof htmx.process === "function") htmx.process(host);
  }

  // The fragment routes (/suite/docs/fragments/*) are proxied to botserver,
  // which rejects a token-less call with 401/403 — so the docs app could never
  // list or open a document. Same header the other docs calls already send.
  function docsAccessToken() {
    var token = "";
    try {
      if (typeof window.getGBAccessToken === "function") token = window.getGBAccessToken() || "";
    } catch (e) { window.gbLogError ? gbLogError(e, "docsAccessToken") : console.error("docsAccessToken", e); }
    if (!token) {
      try {
        if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
          token = window.GBSecurity.getToken() || "";
        }
      } catch (e) { window.gbLogError ? gbLogError(e, "docsAccessToken") : console.error("docsAccessToken", e); }
    }
    if (!token) {
      try {
        token =
          window.localStorage.getItem("gb-access-token") ||
          window.sessionStorage.getItem("gb-access-token") ||
          window.localStorage.getItem("gb_token") ||
          window.sessionStorage.getItem("gb_token") ||
          "";
      } catch (e) { window.gbLogError ? gbLogError(e, "docsAccessToken") : console.error("docsAccessToken", e); }
    }
    return token || "";
  }

  function docsAuthHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var token = docsAccessToken();
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function json(url, options) {
    var opts = Object.assign({}, options || {});
    opts.headers = docsAuthHeaders(opts.headers);
    return fetch(url, opts).then(function (response) {
      if (!response.ok) throw new Error(url + " -> " + response.status);
      return response.json();
    });
  }

  /* #GHSA-pg7j-pqpj-87m3 — view-fragment decode + allowlist lives in
   * docs-view-html.js; the fallback fails closed (no body inserted). */
  function viewHtml() {
    var helper = window.DocsViewHtml;
    if (helper && typeof helper.decodeFragment === "function") return helper;
    return { sanitize: escapeHtml, decodeFragment: function () { return ""; } };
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
        if (!response.ok) throw new Error("view -> " + response.status);
        return response.text();
      })
      .catch(function () {
        // The fragment route is server-rendered; when it is unavailable (403,
        // offline desktop build) the app still has to be editable instead of
        // showing an empty window.
        host.innerHTML = localViewHtml(doc);
        bindLocalView(host);
        return null;
      })
      .then(function (html) {
        if (html !== null && html !== undefined) {
          host.innerHTML = viewHtml().decodeFragment(html);
          processHtmx(host);
        }
        if (typeof attachEditorHandlers === "function") attachEditorHandlers(host);
        // Tag the rendered article with the semantic fill target so a UI-hint
        // plan can write into an already-open document too (#2184).
        if (typeof ensureDocArticle === "function") ensureDocArticle();
        // #2252 — a server-rendered view arrives after this script start();
        // give its headings ids so the TOC panel can link to them.
        if (typeof docsAssignHeadingIds === "function") docsAssignHeadingIds(activeArticle());
        setTitle(doc.title || "Untitled Document");
        // #2253 — the toolbar answers the same question the Share dialog does:
        // is a read-only link active for this document? A reader on a link is
        // already read-only and never asks.
        if (typeof refreshDocsShareState === "function") refreshDocsShareState();
        var stats = document.getElementById("doc-stats");
        if (stats) {
          var text = String(doc.content || "").replace(/<[^>]*>/g, " ");
          var words = text.trim().split(/\s+/).filter(Boolean).length;
          stats.textContent = docsT(
            "docs-word-count",
            words + (words === 1 ? " word" : " words"),
            { count: words },
          );
        }
      });
  }

  function renderSidebar(items) {
    var host = document.getElementById("sidebar-files");
    if (!host) return Promise.resolve();
    if (!items.length) {
      var emptyMsg = (typeof docsT === "function")
        ? docsT("docs-no-documents-yet", "No documents yet. Click + New.")
        : "No documents yet. Click + New.";
      host.innerHTML =
        '<div style="padding:14px;color:var(--palette-94a3b8);font-size: var(--id-text-xs);">' +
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
        if (!response.ok) throw new Error("list -> " + response.status);
        return response.text();
      })
      .catch(function () {
        host.innerHTML = localSidebarHtml(items);
        bindLocalSidebar(host);
        return null;
      })
      .then(function (html) {
        if (html !== null && html !== undefined) {
          host.innerHTML = html;
          processHtmx(host);
        }
      });
  }

  /* Local renderers — the same shapes the fragments produce, built in the
   * browser so Docs works when /suite/docs/fragments/* is unavailable. */
  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function localSidebarHtml(items) {
    var rows = items.map(function (item) {
      var title = item.title || "Untitled Document";
      return (
        '<button type="button" class="dc-file-row" data-doc-id="' +
        escapeHtml(item.id) +
        '" style="display:block;width:100%;text-align:left;padding:10px 12px;margin:0 0 4px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:var(--palette-e2e8f0);font-size: var(--id-text-xs);cursor:pointer;">' +
        escapeHtml(title) +
        "</button>"
      );
    });
    return rows.join("");
  }

  function bindLocalSidebar(host) {
    host.addEventListener("click", function (event) {
      var row = event.target.closest("[data-doc-id]");
      if (!row) return;
      json("/api/docs/load?id=" + encodeURIComponent(row.dataset.docId))
        .then(renderView)
        .catch(function (error) {
          status("Could not open the document: " + error.message, true);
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
    fetch("/api/docs/save", {
      method: "POST",
      headers: docsAuthHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        id: activeDocId(),
        title: input.value,
        content: article.innerHTML
      })
    })
      .then(function (response) {
        if (!response.ok) throw new Error("http " + response.status);
        status("All changes saved", false);
        markActiveDocPersisted();
        // #3014 — a renamed document must show its new name in the sidebar
        // without a full reload; the card was rendered from the old title.
        if (typeof window.docsRefreshSidebar === "function") {
          try { window.docsRefreshSidebar(); } catch (e) {
            window.gbLogError ? gbLogError(e, "docsRefreshSidebar") : console.error("docsRefreshSidebar", e);
          }
        }
      })
      .catch(function () {
        status("Title not saved", true);
      });
  }

  /* #2184 — empty editor surface used when a plan drives this window. */
  function startBlank() {
    var host = document.getElementById("docs-content");
    if (!host) return;
    host.innerHTML = "";
    var article = typeof ensureDocArticle === "function" ? ensureDocArticle() : null;
    // docsEnsureArticleDocId() flags a freshly minted id as unsaved, so the
    // collab watcher stays offline until the first save persists this doc.
    if (article && typeof docsEnsureArticleDocId === "function") docsEnsureArticleDocId(article);
    setTitle(window.docsT ? docsT("docs-untitled", "Untitled Document") : "Untitled Document");
  }

  function docsRefreshSidebar() {
    // The only production caller is the autosave success hook (02_save.js),
    // so reaching here means the current doc id was just persisted to Drive.
    markActiveDocPersisted();
    return json("/api/docs/list")
      .then(renderSidebar)
      .catch(function (err) {
        console.error("[docs] Failed to refresh sidebar:", err);
      });
  }
  window.docsRefreshSidebar = docsRefreshSidebar;

  /* #2253 — a share link is a read-only view. The token is the only
   * credential, so the document is resolved by the server from the token, never
   * from `?id=` in the URL (a reader must not be able to swap in another id). */
  function openSharedLink(token) {
    var host = document.getElementById("docs-content");
    if (host) host.innerHTML = "";
    status(docsT("docs-shared-loading", "Loading shared document…"), false);
    fetch("/api/docs/shared/" + encodeURIComponent(token))
      .then(function (response) {
        if (!response.ok) throw new Error("link -> " + response.status);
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
            '<div class="gb-state gb-state-error" style="padding:32px;color:var(--palette-f87171);">' +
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

  function start() {
    if (!document.getElementById("docs-content")) return;
    // A deep link has no query string of its own (the shell URL stays
    // /suite/desktop.html) and passes the file through __gbAppParams__. Without
    // this guard start() loaded/created a blank document in parallel with the
    // Drive open and the last fetch won, so a chat attachment opened a blank
    // Docs (#1711).
    var deepLink = window.__gbAppParams__ || {};
    var params = new URLSearchParams(window.location.search);
    // #2253 — a share link opens the document read-only. Checked before every
    // other branch: the link must never fall through to the "most recent
    // document" path, which would show a different document.
    var linkToken = params.get("link") || deepLink.link;
    if (linkToken) {
      openSharedLink(linkToken);
      return;
    }
    // #2184 — a UI-hint plan opens Docs expecting an EMPTY surface to draw in
    // (blank: true). Loading the most recent document here would fill the
    // wrong one and the plan's fill would land on a stale doc.
    if (params.get("blank") === "true" || deepLink.blank === true) {
      startBlank();
      return;
    }
    if (params.get("file") || deepLink.file) return;
    // #2184 — the same race applies to a VM/agent-workspace file
    // (?vmConvId=&vmPath=): 99_init renders it, then this start() loaded the
    // most recent Drive document on top and the last write won, so "Open in
    // app" showed an unrelated document instead of the generated file.
    if (params.get("vmConvId") || params.get("vmPath") || deepLink.vmConvId || deepLink.vmPath) {
      return;
    }
    // Deep links may carry the document id in shell params (__gbAppParams__)
    // instead of the page URL. Honor it so app://docs?id=<id> opens that doc.
    var wanted = params.get("id") || deepLink.id || "";
    json("/api/docs/list")
      .then(function (items) {
        return renderSidebar(items).then(function () {
          if (wanted) {
            return json("/api/docs/load?id=" + encodeURIComponent(wanted))
              .then(renderView)
              .catch(function () {
                // Unknown/unloadable id: do not silently open another document.
                startBlank();
                setTitle(window.docsT ? docsT("docs-untitled", "Untitled Document") : "Untitled Document");
                status(docsT ? docsT("docs-not-found", "Document not found") : "Document not found", true);
              });
          }
          // Launcher/default open: start a new document instead of silently
          // loading the most recently updated one (which would arm autosave on
          // someone else's draft). Existing documents remain available in the
          // sidebar.
          if (items.length) {
            startBlank();
            return;
          }
          return json("/api/docs/new").then(renderView);
        });
      })
      .catch(function (error) {
        status("Docs failed to load: " + error.message, true);
      });
  }

  document.addEventListener(
    "blur",
    function (event) {
      if (event.target && event.target.id === "docTitle") saveTitle();
    },
    true
  );

  // A window that is already open (re-targeted by a plan) must also clear
  // itself when the caller asks for a blank surface.
  document.addEventListener("gb:deep-link", function (event) {
    var params = (event && event.detail && event.detail.params) || {};
    if (params.blank === true) startBlank();
  });

  // The sidebar cards open a saved document through HTMX (hx-get
  // "/suite/docs/fragments/view-by-id" -> #docs-content). The body arrives
  // entity-escaped; decode and allowlist it BEFORE insertion so every
  // afterSwap consumer (editor, TOC, page guides) sees inert, real markup.
  document.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "docs-content") return;
    if (typeof detail.serverResponse !== "string") return;
    if (detail.serverResponse.indexOf("docs-doc-view") === -1) return;
    detail.serverResponse = viewHtml().decodeFragment(detail.serverResponse);
  });

  document.addEventListener("htmx:afterSwap", function (event) {
    if (event.target && event.target.id === "docs-content") {
      var view = document.getElementById("doc-view");
      if (view && view.dataset && view.dataset.title) setTitle(view.dataset.title);
    }
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
