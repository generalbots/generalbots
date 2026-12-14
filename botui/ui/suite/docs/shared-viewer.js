"use strict";
(function (window) {
  var TOKEN_PARAM = "link";
  var ENDPOINT = "/api/docs/shared/";

  function byId(id) {
    return document.getElementById(id);
  }

  function text(id, value) {
    var el = byId(id);
    if (el) el.textContent = value;
  }

  function showError(message) {
    var state = byId("sharedState");
    var pages = byId("sharedPages");
    var badge = byId("sharedBadge");
    var article = byId("sharedDoc");
    // #3571 — a revalidation failure must not leave the previously rendered
    // document visible; a revoked link gets no bytes.
    if (article) {
      article.innerHTML = "";
      article.removeAttribute("data-doc-id");
    }
    if (pages) pages.hidden = true;
    if (badge) {
      badge.hidden = true;
      badge.textContent = "";
      badge.style.display = "none";
    }
    if (state) {
      state.hidden = false;
      state.classList.add("docs-shared-state-error");
      state.textContent = message;
    }
    text("sharedNotice", "This link grants no access.");
  }

  function showGone() {
    showError(
      typeof window.gbT === "function"
        ? window.gbT("docs-share-unavailable", "This shared link is no longer available.")
        : "This shared link is no longer available.",
    );
  }

  function showUnavailable() {
    showError(
      typeof window.gbT === "function"
        ? window.gbT("docs-share-open-failed", "The shared document could not be opened. Try again later.")
        : "The shared document could not be opened. Try again later.",
    );
  }

  var guardStarted = false;

  function startGuard(token) {
    // #3571 — revalidate when the reader returns to the tab; a revoked link
    // must stop rendering its cached copy without a manual reload.
    if (guardStarted || !window.GBSharedLink || !token) return;
    guardStarted = true;
    window.GBSharedLink.watch({
      endpoint: ENDPOINT,
      token: token,
      onDocument: render,
      onRevoked: showGone,
      onError: showUnavailable,
    });
  }

  function sanitize(html) {
    if (typeof window.docsSanitizeHtml === "function") return window.docsSanitizeHtml(html);
    return "";
  }

  function roleLabel(role) {
    if (role === "commenter") return "shared view — comments only in the editor";
    if (role === "editor") return "shared view — editing needs a sign-in";
    return "read-only";
  }

  function render(doc) {
    var pages = byId("sharedPages");
    var state = byId("sharedState");
    var badge = byId("sharedBadge");
    var article = byId("sharedDoc");
    var title = doc.title && String(doc.title).trim() ? String(doc.title) : "Shared document";

    text("sharedTitle", title);
    document.title = title + " — Shared (read-only)";
    if (article) {
      article.innerHTML = sanitize(doc.content);
      article.setAttribute("contenteditable", "false");
      if (doc.id) article.setAttribute("data-doc-id", String(doc.id));
    }
    if (state) {
      state.hidden = true;
      state.textContent = "";
    }
    if (pages) pages.hidden = false;
    if (badge) badge.hidden = false;
    text(
      "sharedNotice",
      "This document was shared as a read-only link (" + roleLabel(doc.role) + "). " +
        "Reopen the link to see the latest version."
    );
  }

  function boot() {
    var params = new URLSearchParams(window.location.search);
    var token = (params.get(TOKEN_PARAM) || "").trim();
    if (!token) {
      showError((typeof window.gbT === "function" ? window.gbT("docs-share-missing-token", "This link is missing its share token.") : "This link is missing its share token."));
      return;
    }
    fetch(ENDPOINT + encodeURIComponent(token), {
      headers: { Accept: "application/json" },
      credentials: "omit",
    })
      .then(function (response) {
        if (response.status === 404) throw new Error("gone");
        if (!response.ok) throw new Error("http " + response.status);
        return response.json();
      })
      .then(function (doc) {
        if (!doc || typeof doc.content !== "string") throw new Error("shape");
        render(doc);
        startGuard(token);
      })
      .catch(function (error) {
        if (error && error.message === "gone") {
          showGone();
          return;
        }
        showUnavailable();
      });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
