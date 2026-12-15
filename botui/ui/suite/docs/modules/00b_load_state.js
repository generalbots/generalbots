"use strict";

/*
 * #3866 — the Docs startup path printed the request it called and the status
 * it got ("Docs failed to load: /api/docs/list -> 401") into the file status
 * line. That copy names an internal endpoint, exposes a transport code and
 * offers no way back. A startup failure is a category now: the file area shows
 * localized guidance next to a recovery action (sign in, or retry), and
 * neither the copy nor a log line carries the path or the code.
 */

var DOCS_LOAD_FAILURE = {
  auth: "auth",
  unavailable: "unavailable",
  notFound: "notFound"
};

/* 401/403 mean the session is gone, 404 means the document is missing.
 * Everything else (offline, 5xx, an unreadable body) is retryable. */
function docsFailureKind(status) {
  var code = Number(status) || 0;
  if (code === 401 || code === 403) return DOCS_LOAD_FAILURE.auth;
  if (code === 404) return DOCS_LOAD_FAILURE.notFound;
  return DOCS_LOAD_FAILURE.unavailable;
}

/* A request failure carries the category only. URL, status and the transport
 * error stay off the object, so no later copy or log line can leak them. */
function docsRequestFailure(status) {
  var failure = new Error("docs request failed");
  failure.docsFailure = status === undefined || status === null
    ? DOCS_LOAD_FAILURE.unavailable
    : docsFailureKind(status);
  return failure;
}

function docsFailureOf(error) {
  var kind = error && error.docsFailure;
  if (kind === DOCS_LOAD_FAILURE.auth || kind === DOCS_LOAD_FAILURE.notFound) return kind;
  return DOCS_LOAD_FAILURE.unavailable;
}

/* The login page accepts ?redirect= and validates it as a same-origin target.
 * Carrying the current address back restores the intended document once the
 * session is renewed. */
function docsSignInReturnUrl(wanted) {
  var base = window.GB_LOGIN_URL || "/login";
  var href = "";
  try { href = String(window.location.href || ""); } catch (error) { href = ""; }
  if (!href) return base + "?redirect=" + encodeURIComponent("/");
  var id = String(wanted || "");
  if (id && !/[?&]id=/.test(href)) {
    href += (href.indexOf("?") === -1 ? "?" : "&") + "id=" + encodeURIComponent(id);
  }
  return base + "?redirect=" + encodeURIComponent(href);
}

function docsStateT(key, fallback) {
  return typeof docsT === "function" ? docsT(key, fallback) : fallback;
}

/* #4157 — Docs and Sheets both ship a Files panel. Sheets keeps the generic
 * `#sidebar-files` id; Docs must never paint that sibling window's panel. Every
 * lookup starts at the Docs app, and a fixture without the app root (older
 * regressions mount the bare host) still resolves its own panel. */
function docsSidebarScope() {
  var app = document.getElementById("docs-app");
  return app && typeof app.querySelector === "function" ? app : document;
}

function docsSidebarPanel(which) {
  var name = String(which || "files");
  var scope = docsSidebarScope();
  var selector = '[data-sidebar-content="' + name + '"]';
  var panel = scope && typeof scope.querySelector === "function"
    ? scope.querySelector(selector)
    : null;
  if (panel) return panel;
  if (name !== "files") return null;
  if (scope !== document) return scope.querySelector("#sidebar-files");
  return document.getElementById("sidebar-files");
}

/* One control: a sign-in link or a retry button. Both are native focusable
 * elements (Enter/Space work), and the 36px height keeps touch targets usable
 * in the narrow drawer layout. */
function docsStateAction(label, options) {
  var opts = options || {};
  var node = document.createElement(opts.href ? "a" : "button");
  node.className = "docs-file-recovery-action";
  node.textContent = label;
  node.style.display = "inline-flex";
  node.style.alignItems = "center";
  node.style.justifyContent = "center";
  node.style.minHeight = "36px";
  node.style.padding = "8px 14px";
  node.style.borderRadius = "var(--id-radius-sm)";
  node.style.font = "inherit";
  node.style.textDecoration = "none";
  node.style.cursor = "pointer";
  if (opts.href) {
    node.setAttribute("href", opts.href);
    node.style.background = "var(--id-accent)";
    node.style.color = "var(--id-on-accent)";
    node.style.border = "1px solid var(--id-accent)";
  } else {
    node.setAttribute("type", "button");
    node.style.background = "var(--id-surface-solid)";
    node.style.color = "var(--id-ink)";
    node.style.border = "1px solid var(--id-line)";
  }
  if (typeof opts.onClick === "function") {
    node.addEventListener("click", function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      opts.onClick();
    });
  }
  return node;
}

/* state: "loading" | "auth" | "unavailable" */
function docsRenderFileState(host, state, options) {
  if (!host) return;
  var opts = options || {};
  var current = state === "loading" || state === "auth" ? state : DOCS_LOAD_FAILURE.unavailable;
  var box = document.createElement("div");
  box.className = "docs-file-state docs-file-state-" + current;
  box.setAttribute("data-docs-file-state", current);
  box.setAttribute("role", "status");
  box.setAttribute("aria-live", "polite");
  box.style.display = "flex";
  box.style.flexDirection = "column";
  box.style.alignItems = "flex-start";
  box.style.gap = "10px";
  box.style.padding = "14px";
  box.style.fontSize = "var(--id-text-xs)";
  box.style.color = "var(--id-muted)";
  box.style.lineHeight = "1.4";
  var message = document.createElement("span");
  message.className = "docs-file-state-message";
  if (current === "loading") {
    message.textContent = docsStateT("docs-loading", "Loading documents…");
    box.appendChild(message);
  } else if (current === DOCS_LOAD_FAILURE.auth) {
    message.textContent = docsStateT(
      "docs-auth-required",
      "Sign in again to open your documents."
    );
    box.appendChild(message);
    box.appendChild(docsStateAction(docsStateT("docs-sign-in", "Sign in"), {
      href: opts.signInUrl || "/login"
    }));
  } else {
    message.textContent = docsStateT("docs-load-failed", "We couldn't load your documents.");
    box.appendChild(message);
    box.appendChild(docsStateAction(docsStateT("docs-retry", "Try again"), {
      onClick: opts.onRetry
    }));
  }
  host.innerHTML = "";
  host.appendChild(box);
}

/* Startup failed: render the recovery into the file area and hand the category
 * back to the caller. A missing document keeps the caller's blank-document
 * path and leaves the file list in place; only the retryable categories own
 * the file area. */
function docsShowLoadFailure(host, error, options) {
  var kind = docsFailureOf(error);
  if (host && kind !== DOCS_LOAD_FAILURE.notFound) {
    docsRenderFileState(host, kind, options);
  }
  return kind;
}
