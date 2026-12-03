"use strict";
/* slides events — sidebar, collab, auth, canvas styles, HTMX listeners */

// Toolbar forms send the deck id as `id`/`presentation_id` = "current". Once a
// deck is open, point those parameters at the real id so save/rename/export
// and element actions reach the open deck. Scoped to Slides requests so
// opening a deck never rewrites generic `id` params for Docs/Sheets toolbars.
document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path ||
    (detail.pathInfo && detail.pathInfo.requestPath) || "";
  if (path.indexOf("/slides/") === -1) return;
  var parameters = detail.parameters || {};
  // Toolbar forms address the visible slide as "current"; always send its
  // 0-based index.
  var canvas = document.getElementById("slide-canvas");
  var visibleSlide = canvas && canvas.dataset.slideId ? canvas.dataset.slideId : "0";
  ["slide", "slide_index", "current_slide"].forEach(function (key) {
    if (parameters[key] === "current") {
      parameters[key] = parseInt(visibleSlide, 10) || 0;
    }
  });
  if (parameters.current_slide === undefined) {
    parameters.current_slide = parseInt(visibleSlide, 10) || 0;
  }
  var real = getSlidesPresentationId();
  if (!real) return;
  ["id", "presentation_id"].forEach(function (key) {
    if (parameters[key] === "current" || parameters[key] === "new") parameters[key] = real;
  });
});

// Re-render the current slide after a toolbar insert. The element API answers
// JSON, so those forms save with hx-swap="none" and ask for a fresh view
// instead of replacing the canvas with the response body.
// A successful insert saves and refreshes the slide; close its modal too.
// AI answers are JSON ({response}); render the text in the modal's result box
// instead of swapping the object into the DOM.
document.addEventListener("htmx:afterSwap", function (event) {
  // The insert dialog ships `position` defaulting to 0, so "+ → Adicionar
  // Slide" put the new slide before slide 1: the canvas kept showing the
  // slide on screen and the deck looked unchanged (UAT SLIDE-02). Default to
  // "right after the slide being viewed". The form may load into a child of
  // the modal container (e.g. modal body), so accept swaps inside it too.
  var target = event.detail && event.detail.target;
  if (!target) return;
  var container = (target.id === "slides-modal-container")
    ? target
    : (target.closest ? target.closest("#slides-modal-container") : null);
  if (!container) return;
  var position = container.querySelector('input[name="position"]');
  if (!position) return;
  var canvas = document.getElementById("slide-canvas");
  var current = canvas && canvas.dataset.slideId ? parseInt(canvas.dataset.slideId, 10) : 0;
  if (isNaN(current)) current = 0;
  position.value = String(current + 1);
});

document.addEventListener("htmx:afterRequest", function (event) {
  var detail = event.detail || {};
  var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
  if (path !== "/api/slides/ai" || !detail.successful) return;
  var text = "";
  try {
    var data = JSON.parse(detail.xhr.responseText);
    text = data.response || data.result || "";
  } catch (error) {
    text = detail.xhr.responseText;
  }
  var host = document.getElementById("slides-modal-container");
  var target = host ? host.querySelector("#ai-result") : null;
  if (target) target.textContent = text;
});

window.GBSlidesEndPresent = function () {
  try {
    if (document.fullscreenElement && document.exitFullscreen) {
      document.exitFullscreen().catch(function (err) {
        /* Best-effort fullscreen exit when ending presentation. */
        console.debug("[gb-slides] Exit fullscreen failed:", err);
      });
    }
  } catch (error) { window.gbLogError ? gbLogError(error, "GBSlidesEndPresent") : console.error("GBSlidesEndPresent", error); }
  if (window.SlidesPresenter && window.SlidesPresenter.releasePresenter) {
    window.SlidesPresenter.releasePresenter();
  }
};

// Start presentation: the API call created the session; go fullscreen and
// announce presenter mode locally. Previously its JSON replaced the button.
window.GBSlidesStartPresent = function () {
  try {
    if (document.documentElement.requestFullscreen) {
      document.documentElement.requestFullscreen().catch(function (err) {
        /* Best-effort fullscreen for presentation mode. */
        console.debug("[gb-slides] Fullscreen request failed:", err);
      });
    }
  } catch (error) { window.gbLogError ? gbLogError(error, "GBSlidesStartPresent") : console.error("GBSlidesStartPresent", error); }
  if (window.SlidesPresenter && window.SlidesPresenter.takePresenter) {
    window.SlidesPresenter.takePresenter();
  }
};

// Export handler is provided by modules/08_toolbar.js (GBSlidesExport).

window.afterSlideInsert = function (element) {
  var insertedAt = null;
  if (element && element.querySelector) {
    var posInput = element.querySelector('input[name="position"]');
    if (posInput && posInput.value !== "") {
      var parsed = parseInt(posInput.value, 10);
      if (!isNaN(parsed)) insertedAt = parsed;
    }
  }
  var modal = element && element.closest ? element.closest(".sl-modal") : null;
  if (modal) {
    modal.remove();
  } else {
    // Toolbar forms render as a bare form inside #modal-container.
    var container = element && element.closest ? element.closest("#slides-modal-container") : null;
    if (container) container.innerHTML = "";
    else if (element && element.remove) element.remove();
  }
  if (window.refreshSlideView) window.refreshSlideView(insertedAt);
};

// #2459 — the one normalized slide-transition signal. gbPerfSignal only emits
// the app label ("slides"); no deck id, slide content or user data is carried.
function gbSlidesMarkTransition() {
  if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("slides", "slide");
}

window.refreshSlideView = function (slideIndex) {
  var canvas = document.getElementById("slide-canvas");
  var index = (slideIndex !== undefined && slideIndex !== null)
    ? String(slideIndex)
    : ((canvas && canvas.dataset.slideId) || "0");
  var deck = window.__SLIDES_PRESENTATION_ID || "current";
  gbSlidesMarkTransition();
  if (!window.htmx) return;
  htmx.ajax(
    "GET",
    "/suite/slides/fragments/presentation-view?id=" + encodeURIComponent(deck) +
      "&slide=" + encodeURIComponent(index),
    { target: "#slides-content", swap: "innerHTML" }
  );
  // The canvas and the thumbnail rail are separate containers; adding a
  // slide refreshed only the canvas, leaving the rail one slide behind.
  var thumbs = document.getElementById("sidebar-thumbs");
  if (thumbs) {
    htmx.ajax(
      "GET",
      "/suite/slides/fragments/slide-thumbnails?id=" + encodeURIComponent(deck),
      { target: "#sidebar-thumbs", swap: "innerHTML" }
    );
  }
};

document.addEventListener("click", function (e) {
  var tab = e.target.closest("[data-sidebar-tab]");
  if (tab) {
    var which = tab.dataset.sidebarTab;
    $$(".sidebar-tab").forEach(function (b) {
      b.classList.toggle("active", b === tab);
      b.style.background = b === tab ? "var(--id-surface-alt)" : "var(--id-surface-solid)";
      b.style.color = b === tab ? "var(--id-text)" : "var(--id-muted)";
    });
    $$(".sidebar-content").forEach(function (c) {
      c.style.display = c.dataset.sidebarContent === which ? "flex" : "none";
    });
    try { sessionStorage.setItem(SIDEBAR_TAB_KEY, which); } catch (_) { window.gbLogError ? gbLogError(_, "refreshSlideView") : console.error("refreshSlideView", _); }
  }
});

// #1715 — the delete API existed with no caller; the presentation card's
// Delete button resolves through here. The list fragment refreshes in place
// (scoped to this app window — #sidebar-files also exists in the docs app).
function deletePresentation(id) {
  if (!id || !(window.GBModal||{confirm:confirm}).confirm((window.gbT ? window.gbT("slides-delete-confirm", "Delete this presentation?") : "Delete this presentation?"))) return;
  fetch("/api/slides/delete", {
    method: "POST",
    headers: Object.assign(
      { "Content-Type": "application/json" },
      (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
        ? window.GBSidebarConvos.authHeaders()
        : {}
    ),
    body: JSON.stringify({ id: id }),
  })
    .then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    })
    .then(function () {
      var scope = document.querySelector('[id^="window-body-slides"]') || document;
      var list = scope.querySelector("#sidebar-files");
      if (window.htmx && list) {
        htmx.ajax("GET", "/suite/slides/fragments/presentation-list", {
          target: list,
          swap: "innerHTML",
        });
      }
      if (window.__SLIDES_PRESENTATION_ID === id) {
        window.__SLIDES_PRESENTATION_ID = null;
      }
      var status = scope.querySelector("#saveStatus");
      if (status) status.textContent = (window.gbT ? window.gbT("slides-deleted", "Presentation deleted") : "Presentation deleted");
    })
    .catch(function (err) {
      var scope = document.querySelector('[id^="window-body-slides"]') || document;
      var status = scope.querySelector("#saveStatus");
      if (status) {
        status.textContent = window.gbT
          ? window.gbT("slides-delete-failed", "Delete failed: {error}", { error: err.message })
          : "Delete failed: " + err.message;
      }
    });
}
window.deletePresentation = deletePresentation;

function initSidebar() {
  var saved = null;
  try { saved = sessionStorage.getItem(SIDEBAR_TAB_KEY); } catch (_) { window.gbLogError ? gbLogError(_, "initSidebar") : console.error("initSidebar", _); }
  if (saved) {
    var btn = document.querySelector('[data-sidebar-tab="' + saved + '"]');
    if (btn) btn.click();
  }
}

function injectCanvasStyles() {
  if (document.getElementById("slides-canvas-styles")) return;
  var style = document.createElement("style");
  style.id = "slides-canvas-styles";
  style.textContent =
    ".sl-canvas-scroll{flex:1;display:flex;align-items:center;justify-content:center;overflow:auto;background:var(--id-ink);padding:32px;}"+
    ".sl-canvas{position:relative;width:960px;height:540px;background:var(--id-gray-100);border-radius:6px;box-shadow:0 8px 32px color-mix(in srgb, var(--id-ink) 40%, transparent);transform-origin:center center;}"+
    ".sl-element{position:absolute;cursor:move;user-select:none;box-sizing:border-box;outline:none;}"+
    ".sl-element[data-type='title'] h1,.sl-element[data-type='text'] p{margin:0;padding:4px 8px;}"+
    ".sl-thumb{background:var(--id-ink);border:1px solid var(--id-ink);border-radius:4px;padding:8px;cursor:pointer;transition:border-color 0.15s;}"+
    ".sl-thumb:hover{border-color:var(--id-accent);}"+
    ".sl-thumb.active{border-color:var(--id-accent);background:var(--id-accent-text);}"+
    ".sl-thumb-preview{position:relative;width:100%;aspect-ratio:16/9;background:var(--id-gray-100);border-radius:2px;overflow:hidden;}"+
    ".sl-thumb-num{font-size:11px;color:var(--id-gray-400);margin-top:4px;text-align:center;}";
  document.head.appendChild(style);
}

function initAuth() {
  if (window.GBAuthGuard) GBAuthGuard.injectLoginButton(document.getElementById("gb-auth-button"));
}

// Single source of truth for the active presentation id. A fresh blank deck
// gets a stable, unique id up front so it can never be persisted under the
// shared "current" sentinel (which would overwrite every other blank deck).
function getSlidesPresentationId() {
  var id = window.__SLIDES_PRESENTATION_ID;
  if (id && id !== "current" && id !== "new") return id;
  var minted = (window.crypto && typeof window.crypto.randomUUID === "function")
    ? window.crypto.randomUUID()
    : "deck-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  window.__SLIDES_PRESENTATION_ID = minted;
  return minted;
}
window.getSlidesPresentationId = getSlidesPresentationId;

// Every toolbar form used to post presentation_id "current" and
// slide_index "current" literally, so acting on an imported/saved deck wrote
// to the blank deck (or 404'd). htmx re-evaluates `js:` values per request.
function gbSlidesParams() {
  var canvas = document.getElementById("slide-canvas");
  var slide = canvas ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
  var selected = window.SlideCanvas && window.SlideCanvas.selectedId
    ? window.SlideCanvas.selectedId
    : "";
  return {
    presentation_id: getSlidesPresentationId(),
    slide_index: slide,
    current_slide: slide,
    element_id: selected || "",
  };
}
window.gbSlidesParams = gbSlidesParams;

// hx-vals cannot use `js:` here: htmx evaluates it while processing the
// injected window, before this module exists, and then binds nothing at all.
// Rewrite the literal "current"/"new" placeholders at request time instead.
document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path || "";
  if (path.indexOf("/slides/") === -1) return;
  var params = detail.parameters || {};
  var canvas = document.getElementById("slide-canvas");
  var current = canvas ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
  if (params.presentation_id === "current" || params.presentation_id === "new") {
    params.presentation_id = getSlidesPresentationId();
  }
  if (params.id === "current" || params.id === "new") {
    params.id = getSlidesPresentationId();
  }
  ["slide_index", "current_slide", "slide"].forEach(function (key) {
    if (params[key] === "current") params[key] = current;
  });
  if (!params.element_id &&
      (path.indexOf("/forms/animation") !== -1 ||
       path.indexOf("/api/slides/element/update") !== -1)) {
    params.element_id = (window.SlideCanvas && window.SlideCanvas.selectedId) || "";
  }
});

// #3055 — the socket used to be opened during boot, before the deck id was
// known, so it joined a freshly minted UUID room and two people on the same
// deck never met. The boot flow now connects after the id is resolved, and a
// later deep link rebinds the socket to the deck it opens.
function rebindCollab() {
  if (!window.GBCollab) return;
  var id = getSlidesPresentationId();
  if (!id || id === "current" || id === "new") return;
  if (window.GBCollab.docId === id) return;
  initCollab();
}
window.gbSlidesRebindCollab = rebindCollab;

function initCollab() {
  if (!window.GBCollab) return;
  window.GBCollab.connect({
    app: "slides",
    docId: getSlidesPresentationId(),
    collaboratorsEl: document.getElementById("collaborators"),
    onConnect: function () {},
    onDisconnect: function () {
      if (window.SlidesPresence) window.SlidesPresence.clearAll();
    },
    onMessage: function (msg) {
      if (!msg) return;
      var t = msg.msg_type;
      if (t === "cursor") { if (window.SlidesPresence) window.SlidesPresence.cursor(msg); }
      else if (t === "laser") { if (window.SlidesPresenter) window.SlidesPresenter.laser(msg); }
      else if (t === "question") { if (window.SlidesPresenter) window.SlidesPresenter.question(msg); }
      else if (t === "question_upvote" || t === "question_answered") {
        if (window.SlidesPresenter && window.SlidesPresenter.refreshQa) window.SlidesPresenter.refreshQa();
      }
      else if (t === "remote_nav") { if (window.SlidesPresenter) window.SlidesPresenter.remoteNav(msg); }
      else if (t === "presenter_take" || t === "presenter_assign" || t === "presenter_release") {
        if (window.SlidesPresenter) window.SlidesPresenter.presenter(msg);
      }
    },
    onSelection: function (msg) {
      if (window.SlidesPresence) window.SlidesPresence.selection(msg);
    },
    onTyping: function (msg) {
      if (!msg || !window.SlidesPresence) return;
      if (msg.msg_type === "typing_start") window.SlidesPresence.typing(msg);
      else if (msg.msg_type === "typing_stop") window.SlidesPresence.clearTyping(msg.user_id);
    },
    onPresence: function (users) {
      if (window.SlidesPresence) window.SlidesPresence.sync(users);
    },
    onEdit: function (msg) {
      // `content` travels inside `data`, the field the server relays; an older
      // sibling may still send it at the top level (#3056).
      var raw = msg && (msg.content || (msg.data && msg.data.content));
      if (!raw) return;
      try {
        var update = JSON.parse(raw);
        if (update.element_id && update.x !== undefined && update.y !== undefined) {
          // The thumbnail rail carries the same [data-id] and comes first
          // in the DOM; scope the edit to the live canvas (#3056).
          var el = document.querySelector('#slide-canvas [data-id="' + update.element_id + '"]')
            || document.querySelector('#slides-content [data-id="' + update.element_id + '"]');
          if (el) {
            el.style.left = update.x + "px";
            el.style.top = update.y + "px";
            if (update.width) el.style.width = update.width + "px";
            if (update.height) el.style.height = update.height + "px";
            if (update.rotation !== undefined) {
              el.dataset.rotation = update.rotation;
              el.style.transform = "rotate(" + update.rotation + "deg)";
            }
            // #3056 — text edits must reach the peer too. The server already
            // persisted them, so a peer that ignored this payload showed stale
            // copy until it reloaded. Only the text container is replaced so
            // the element's inline geometry and children stay intact.
            if (typeof update.text === "string") {
              var textHost = el.querySelector(".sl-text, p, span");
              if (textHost) textHost.textContent = update.text;
              else el.textContent = update.text;
            }
          }
        }
      } catch (_) { window.gbLogError ? gbLogError(_, "onEdit") : console.error("onEdit", _); }
    }
  });
}

document.addEventListener("htmx:afterSwap", function (e) {
  if (e.target.id === "slides-content" || (e.target.closest && e.target.closest("#slides-content"))) {
    // Any rendered deck (import or metadata card) tells the toolbar which id
    // to address; never adopt the legacy "current"/"new" sentinel.
    var view = document.getElementById("slides-view");
    if (view && view.dataset.presentationId) {
      var adopted = view.dataset.presentationId;
      if (adopted && adopted !== "current" && adopted !== "new") {
        window.__SLIDES_PRESENTATION_ID = adopted;
        var titleInput = document.getElementById("presTitle");
        if (titleInput) {
          titleInput.setAttribute(
            "hx-vals",
            JSON.stringify({ id: adopted, action: "rename" })
          );
          if (window.htmx) htmx.process(titleInput);
        }
      }
    }
    SlideCanvas.attach(document.getElementById("slides-content"));
    if (typeof checkSlidesDraftOnLoad === "function") checkSlidesDraftOnLoad();
  }
  if (e.target.id === "sidebar-thumbs" || (e.target.closest && e.target.closest("#sidebar-thumbs"))) {
    $$(".sl-thumb", e.target).forEach(function (thumb) {
      thumb.addEventListener("click", function () {
        var slideId = thumb.dataset.slide;
        var view = document.getElementById("slides-content");
        if (view && slideId) {
          // Thumbnails are the real slide-navigation control: this handler, not
          // refreshSlideView, loads the next visible slide (#2459).
          gbSlidesMarkTransition();
          htmx.ajax("GET", "/suite/slides/fragments/presentation-view", {
            target: "#slides-content",
            swap: "innerHTML",
            values: { id: getSlidesPresentationId(), slide: slideId }
          });
        }
        // Presenter drives every follower's slide (remote control).
        if (window.SlidesPresenter && window.SlidesPresenter.isPresenter && window.SlidesPresenter.isPresenter()) {
          var idx = $$(".sl-thumb").indexOf(thumb);
          if (idx >= 0 && window.GBCollab) window.GBCollab.send("remote_nav", { slide_index: idx });
        }
      });
    });
  }
});
