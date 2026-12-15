"use strict";

document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path ||
    (detail.pathInfo && detail.pathInfo.requestPath) || "";
  if (path.indexOf("/slides/") === -1) return;
  var parameters = detail.parameters || {};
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

document.addEventListener("htmx:afterSwap", function (event) {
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

// #3840 — "Criar com IA" used to submit the seed prompt baked into hx-vals
// instead of the text the user typed. The fragment now keeps only the deck
// identity in hx-vals; read the live control again here so a cached fragment
// cannot resurrect the seed, trim it once, refuse an empty instruction and
// stamp each request so a late reply cannot overwrite a newer generation.
var slidesAiRequestSeq = 0;

function slidesAiResultNode() {
  var host = document.getElementById("slides-modal-container");
  return host && host.querySelector ? host.querySelector("#ai-result") : null;
}

function slidesAiSay(message) {
  var target = slidesAiResultNode();
  if (target) target.textContent = message;
}

function slidesAiPromptField(form) {
  return form && form.querySelector
    ? form.querySelector('textarea[name="prompt"], input[name="prompt"]')
    : null;
}

function slidesAiRefuseEmpty(field) {
  if (field && field.focus) field.focus();
  slidesAiSay(window.gbT ? window.gbT(
    "slides-ai-prompt-required",
    "Descreva a apresentação antes de continuar."
  ) : "Descreva a apresentação antes de continuar.");
}

// `required` stops the browser's submit event for an empty control, so the
// configRequest handler alone could not explain why nothing happened. Catch
// the button too; whitespace-only text still reaches this path.
document.addEventListener("click", function (event) {
  var button = event.target && event.target.closest
    ? event.target.closest('button[type="submit"]')
    : null;
  if (!button) return;
  var form = button.closest ? button.closest("form") : null;
  if (!form || form.getAttribute("hx-post") !== "/api/slides/ai") return;
  var field = slidesAiPromptField(form);
  if (!field || String(field.value || "").trim()) return;
  if (event.preventDefault) event.preventDefault();
  slidesAiRefuseEmpty(field);
});

document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
  if (path !== "/api/slides/ai") return;
  var form = detail.elt || event.target;
  var field = slidesAiPromptField(form);
  var parameters = detail.parameters || (detail.parameters = {});
  var prompt = field && typeof field.value === "string" ? field.value.trim() : "";
  if (!prompt) {
    if (event.preventDefault) event.preventDefault();
    delete parameters.prompt;
    delete parameters.command;
    slidesAiRefuseEmpty(field);
    return;
  }
  // The textarea is the sole instruction: overwrite the value htmx merged
  // from hx-vals and send the edited text exactly once.
  parameters.prompt = prompt;
  delete parameters.command;
  var target = slidesAiResultNode();
  var token = (slidesAiRequestSeq += 1);
  if (target) target.__gbSlidesAiToken = token;
  detail.__gbSlidesAiToken = token;
  detail.__gbSlidesAiResult = target;
  slidesAiSay(window.gbT ? window.gbT("slides-ai-generating", "Gerando slides…") : "Gerando slides…");
});

document.addEventListener("htmx:afterRequest", function (event) {
  var detail = event.detail || {};
  var path = (detail.pathInfo && detail.pathInfo.requestPath) || detail.path || "";
  if (path !== "/api/slides/ai") return;
  var requestConfig = detail.requestConfig || detail;
  var token = requestConfig.__gbSlidesAiToken;
  var pending = requestConfig.__gbSlidesAiResult;
  var target = slidesAiResultNode();
  if (!target) return;
  // A newer submit replaced the generation, or the dialog was closed and
  // reopened. Either way this reply belongs to a surface that no longer owns
  // the panel, so discard it instead of showing an obsolete prompt's output.
  if (token !== undefined && (!pending || pending !== target || target.__gbSlidesAiToken !== token)) return;
  if (!detail.successful || !detail.xhr) {
    target.textContent = window.gbT ? window.gbT(
      "slides-ai-failed",
      "Não foi possível gerar os slides. Tente novamente."
    ) : "Não foi possível gerar os slides. Tente novamente.";
    return;
  }
  var text = "";
  try {
    var data = JSON.parse(detail.xhr.responseText);
    text = data.response || data.result || "";
  } catch (error) {
    text = detail.xhr.responseText;
  }
  // #3845 — keep a typed notes proposal inert and let the review surface show
  // its preview, Apply and Undo controls. Plain answers keep the old path.
  if (window.GBSlidesAiResult) {
    var canvas = document.getElementById("slide-canvas");
    var index = canvas ? parseInt(canvas.dataset.slideId, 10) : NaN;
    window.GBSlidesAiResult.render(target, data || { response: text }, {
      deckId: getSlidesPresentationId(),
      slideIndex: isFinite(index) && index >= 0 ? index : null
    });
  } else {
    target.textContent = text;
  }
});

function releaseSlidesPresenter() {
  if (window.SlidesPresenter && window.SlidesPresenter.releasePresenter) {
    window.SlidesPresenter.releasePresenter();
  }
}

window.GBSlidesEndPresent = function () {
  if (window.GBInputMode && window.GBInputMode.isActive("slides-present")) {
    window.GBInputMode.exit("slides-present", { reason: "api" });
    return;
  }
  try {
    if (document.fullscreenElement && document.exitFullscreen) {
      document.exitFullscreen().catch(function (err) {
        console.debug("[gb-slides] Exit fullscreen failed:", err);
      });
    }
  } catch (error) { window.gbLogError ? gbLogError(error, "GBSlidesEndPresent") : console.error("GBSlidesEndPresent", error); }
  releaseSlidesPresenter();
};

window.GBSlidesStartPresent = function () {
  if (window.GBInputMode) {
    window.GBInputMode.enter({
      name: "slides-present",
      labelKey: "docs-presenting",
      labelFallback: "Presenting",
      destination: window.gbT ? window.gbT("slides-input-destination", "the slide presentation")
        : "the slide presentation",
      keyboard: true,
      escape: true,
      fullscreen: true,
      fullscreenElement: document.documentElement,
      exitOnFullscreenLoss: true,
      exitLabelKey: "slides-present-exit",
      exitFallback: "Exit presentation",
      onExit: function () { releaseSlidesPresenter(); }
    });
  } else {
    try {
      if (document.documentElement.requestFullscreen) {
        document.documentElement.requestFullscreen().catch(function (err) {
          console.debug("[gb-slides] Fullscreen request failed:", err);
        });
      }
    } catch (error) { window.gbLogError ? gbLogError(error, "GBSlidesStartPresent") : console.error("GBSlidesStartPresent", error); }
  }
  if (window.SlidesPresenter && window.SlidesPresenter.takePresenter) {
    window.SlidesPresenter.takePresenter();
  }
};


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
    var container = element && element.closest ? element.closest("#slides-modal-container") : null;
    if (container) container.innerHTML = "";
    else if (element && element.remove) element.remove();
  }
  if (window.refreshSlideView) window.refreshSlideView(insertedAt);
};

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
  var thumbs = document.getElementById("sidebar-thumbs");
  if (thumbs) {
    // #3711 — a larger deck updates the touched preview in place; the full
    // rail is only requested when the change is structural (no slide index).
    var rail = window.GBSlidesThumbWindow;
    var target = slideIndex === undefined || slideIndex === null ? null : slideIndex;
    if (rail && rail.refreshSlide && target !== null && rail.refreshSlide(thumbs, target, deck)) return;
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

function deletePresentation(id) {
  if (!id) return;
  var question = window.gbT ? window.gbT("slides-delete-confirm", "Delete this presentation?") : "Delete this presentation?";
  var asked = (window.GBModal && typeof window.GBModal.confirm === "function")
    ? window.GBModal.confirm(question, { destructive: true })
    : Promise.resolve(false);
  asked.then(function (confirmed) {
    if (confirmed) deletePresentationConfirmed(id);
  });
  return asked;
}

function deletePresentationConfirmed(id) {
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
    onConnect: function () {
      if (!window.GBUndoEngine || typeof window.GBUndoEngine.flush !== "function") return;
      window.GBUndoEngine.setOnline(true);
      window.GBUndoEngine.flush().then(function (result) {
        if (!result || !result.synced || !(window.GBToasts && window.GBToasts.show)) return;
        window.GBToasts.show(
          typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
          typeof gbT === "function"
            ? gbT("collab-offline-synced", "Back online — { $count } offline edit(s) merged", { count: result.synced })
            : "Back online — offline edits merged",
          "success"
        );
      }).catch(function () {});
    },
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
      var raw = msg && (msg.content || (msg.data && msg.data.content));
      if (!raw) return;
      try {
        var update = JSON.parse(raw);
        if (update.element_id && update.x !== undefined && update.y !== undefined) {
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
  var target = (e.detail && e.detail.target) || e.target;
  if (!target) return;
  var viewHost = target.id === "slides-content"
    ? target
    : (target.closest ? target.closest("#slides-content") : null);
  if (viewHost) {
    var view = document.getElementById("slides-view");
    if (!view && viewHost.querySelector) {
      view = viewHost.querySelector(".sl-view[data-presentation-id]") ||
        viewHost.querySelector(".sl-view");
    }
    if (view && view.dataset.presentationId) {
      // #3756 — a metadata-card swap must bind the title, save target and
      // filmstrip together. The explicit open path also lands here and is
      // idempotent, so both paths share this sync.
      if (window.gbSlidesSyncOpenedView) {
        window.gbSlidesSyncOpenedView(view);
      } else {
        var adopted = view.dataset.presentationId;
        if (adopted && adopted !== "current" && adopted !== "new") {
          window.__SLIDES_PRESENTATION_ID = adopted;
          var titleInput = document.getElementById("presTitle");
          if (titleInput) {
            titleInput.setAttribute(
              "hx-vals",
              JSON.stringify({ id: adopted, action: "rename" })
            );
            if (window.htmx && typeof htmx.process === "function") htmx.process(titleInput);
          }
          if (window.gbSlidesRequestThumbnails) window.gbSlidesRequestThumbnails(adopted);
        }
      }
    }
    SlideCanvas.attach(viewHost);
    if (typeof checkSlidesDraftOnLoad === "function") checkSlidesDraftOnLoad();
  }
  var thumbsHost = target.id === "sidebar-thumbs"
    ? target
    : (target.closest ? target.closest("#sidebar-thumbs") : null);
  if (thumbsHost) {
    var rail = thumbsHost.querySelector ? thumbsHost.querySelector("[data-deck-id]") : null;
    var railId = rail && rail.getAttribute ? rail.getAttribute("data-deck-id") : "";
    // Reject a late blank-deck rail; the requested deck is fetched again.
    if (railId && window.gbSlidesRailOpened && window.gbSlidesRailOpened(railId) === false) return;
    $$(".sl-thumb", thumbsHost).forEach(function (thumb) {
      thumb.addEventListener("click", function () {
        var slideId = thumb.dataset.slide;
        var view = document.getElementById("slides-content");
        if (view && slideId) {
          gbSlidesMarkTransition();
          htmx.ajax("GET", "/suite/slides/fragments/presentation-view", {
            target: "#slides-content",
            swap: "innerHTML",
            values: { id: getSlidesPresentationId(), slide: slideId }
          });
        }
        if (window.SlidesPresenter && window.SlidesPresenter.isPresenter && window.SlidesPresenter.isPresenter()) {
          var all = window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.nodes
            ? window.GBSlidesThumbWindow.nodes(thumbsHost, ".sl-thumb")
            : $$(".sl-thumb");
          var idx = all.indexOf(thumb);
          if (idx >= 0 && window.GBCollab) window.GBCollab.send("remote_nav", { slide_index: idx });
        }
      });
    });
  }
});
