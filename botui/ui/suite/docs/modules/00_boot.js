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
        if (typeof ensureDocArticle === "function") ensureDocArticle();
        if (typeof docsAssignHeadingIds === "function") docsAssignHeadingIds(activeArticle());
        setTitle(doc.title || "Untitled Document");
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
        '" style="display:block;width:100%;text-align:left;padding:10px 12px;margin:0 0 4px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:var(--id-ink);font-size: var(--id-text-xs);cursor:pointer;">' +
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
        return response.json();
      })
      .then(function (saved) {
        // #3270 — title saves go through the same write-back path; name the
        // written file instead of a bare "saved".
        var degraded = false;
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show(saved, { app: "docs", dedupe: true });
        }
        if (window.GBOfficeOutcome) {
          degraded = window.GBOfficeOutcome.isDegraded(window.GBOfficeOutcome.normalize(saved));
        }
        status(
          degraded
            ? docsT("office-save-title-degraded", "Saved with a warning")
            : docsT("docs-all-changes-saved", "All changes saved"),
          false
        );
        markActiveDocPersisted();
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

  function startBlank() {
    var host = document.getElementById("docs-content");
    if (!host) return;
    host.innerHTML = "";
    var article = typeof ensureDocArticle === "function" ? ensureDocArticle() : null;
    if (article && typeof docsEnsureArticleDocId === "function") docsEnsureArticleDocId(article);
    setTitle(window.docsT ? docsT("docs-untitled", "Untitled Document") : "Untitled Document");
  }

  function docsRefreshSidebar() {
    markActiveDocPersisted();
    return json("/api/docs/list")
      .then(renderSidebar)
      .catch(function (err) {
        console.error("[docs] Failed to refresh sidebar:", err);
      });
  }
  window.docsRefreshSidebar = docsRefreshSidebar;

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

  function start() {
    if (!document.getElementById("docs-content")) return;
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
    var wanted = params.get("id") || deepLink.id || "";
    json("/api/docs/list")
      .then(function (items) {
        return renderSidebar(items).then(function () {
          if (wanted) {
            return json("/api/docs/load?id=" + encodeURIComponent(wanted))
              .then(renderView)
              .catch(function () {
                startBlank();
                setTitle(window.docsT ? docsT("docs-untitled", "Untitled Document") : "Untitled Document");
                status(docsT ? docsT("docs-not-found", "Document not found") : "Document not found", true);
              });
          }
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

  document.addEventListener("gb:deep-link", function (event) {
    var params = (event && event.detail && event.detail.params) || {};
    if (params.blank === true) startBlank();
  });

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
