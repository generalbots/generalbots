"use strict";

function gbSlidesActiveCanvas() {
  if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
    var active = window.SlideCanvas.activeCanvas();
    if (active) return active;
  }
  return document.getElementById("slide-canvas");
}

function slidesClientLocale() {
  try {
    if (window.localStorage) {
      var stored = window.localStorage.getItem("gb-locale");
      if (stored) return String(stored);
    }
  } catch (_) { /* storage may be unavailable */ }
  try {
    if (window.i18n && typeof window.i18n.getCurrentLocale === "function") {
      var live = window.i18n.getCurrentLocale();
      if (live) return String(live);
    }
  } catch (_) { /* i18n is optional in harnesses */ }
  if (document.documentElement && document.documentElement.lang) {
    return String(document.documentElement.lang);
  }
  if (window.navigator && window.navigator.language) {
    return String(window.navigator.language);
  }
  return "";
}

function slidesCurrentPresentation(deckId) {
  var presentation = window.__SLIDES_PRESENTATION__ || null;
  if (!presentation || !Array.isArray(presentation.slides)) return null;
  if (deckId && presentation.id && String(presentation.id) !== String(deckId)) return null;
  return presentation;
}

function slidesSlideNotes(deckId, slideIndex) {
  var presentation = slidesCurrentPresentation(deckId);
  if (!presentation) return null;
  var index = parseInt(slideIndex, 10);
  if (!isFinite(index) || index < 0) return null;
  var slide = presentation.slides[index];
  if (!slide) return null;
  return typeof slide.notes === "string" ? slide.notes : "";
}

function slidesRememberSlideNotes(deckId, slideIndex, notes) {
  var presentation = slidesCurrentPresentation(deckId);
  if (!presentation) return;
  var index = parseInt(slideIndex, 10);
  if (!isFinite(index) || index < 0) return;
  var slide = presentation.slides[index];
  if (slide) slide.notes = String(notes == null ? "" : notes);
}
window.gbSlidesRememberSlideNotes = slidesRememberSlideNotes;

document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path ||
    (detail.pathInfo && detail.pathInfo.requestPath) || "";
  if (path.indexOf("/slides/") === -1) return;
  var headers = detail.headers || {};
  if (!headers["X-Locale"] && !headers["x-locale"]) {
    var locale = slidesClientLocale();
    if (locale) headers["X-Locale"] = locale;
  }
  detail.headers = headers;
  var parameters = detail.parameters || {};
  var canvas = gbSlidesActiveCanvas();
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
  if (path.indexOf("/forms/notes") !== -1 && parameters.notes === undefined) {
    var notes = slidesSlideNotes(parameters.presentation_id, parameters.slide_index);
    if (notes !== null) parameters.notes = notes;
  }
});

document.addEventListener("htmx:afterRequest", function (event) {
  var detail = event.detail || {};
  var path = (detail.pathInfo && detail.pathInfo.requestPath) || detail.path || "";
  if (path.indexOf("/api/slides/slide/notes") === -1 || !detail.successful) return;
  var config = detail.requestConfig || {};
  var parameters = config.parameters || {};
  var notes = parameters.notes;
  if (notes === undefined && detail.elt && typeof detail.elt.querySelector === "function") {
    var field = detail.elt.querySelector('textarea[name="notes"]');
    if (field) notes = field.value;
  }
  if (notes === undefined) return;
  var deckId = parameters.presentation_id || parameters.id || getSlidesPresentationId();
  var slideIndex = parameters.slide_index !== undefined
    ? parameters.slide_index
    : parameters.current_slide;
  slidesRememberSlideNotes(deckId, slideIndex, notes);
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
  var canvas = gbSlidesActiveCanvas();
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
    "Describe the presentation before continuing."
  ) : "Describe the presentation before continuing.");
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
  slidesAiSay(window.gbT ? window.gbT("slides-ai-generating", "Generating slides…") : "Generating slides…");
});

document.addEventListener("htmx:afterRequest", function (event) {
  var detail = event.detail || {};
  var path = (detail.pathInfo && detail.pathInfo.requestPath) || detail.path || "";
  if (path !== "/api/slides/ai") return;
  var requestConfig = detail.requestConfig || detail;
  var token = requestConfig.__gbSlidesAiToken;
  var pending = requestConfig.__gbSlidesAiResult;
  var snapshot = requestConfig.__gbSlidesAiSnapshot || null;
  var target = slidesAiResultNode();
  if (!target) return;
  // A newer submit replaced the generation, or the dialog was closed and
  // reopened. Either way this reply belongs to a surface that no longer owns
  // the panel, so discard it instead of showing an obsolete prompt's output.
  if (token !== undefined && (!pending || pending !== target || target.__gbSlidesAiToken !== token)) return;
  // The presenter moved to another slide (or deck) while the model was
  // thinking: the answer belongs to the slide the request named, so keep it
  // out of the panel rather than binding it to the wrong slide (#3842).
  var stale = window.SlidesAI && typeof window.SlidesAI.rejectResult === "function"
    ? window.SlidesAI.rejectResult(snapshot, target)
    : "";
  if (stale) return;
  if (!detail.successful || !detail.xhr) {
    target.textContent = window.gbT ? window.gbT(
      "slides-ai-failed",
      "Could not generate the slides. Try again."
    ) : "Could not generate the slides. Try again.";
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
    var context;
    if (window.SlidesAI && typeof window.SlidesAI.resultContext === "function") {
      context = window.SlidesAI.resultContext(snapshot);
    } else {
      var canvas = gbSlidesActiveCanvas();
      var liveIndex = canvas ? parseInt(canvas.dataset.slideId, 10) : NaN;
      context = {
        deckId: getSlidesPresentationId(),
        slideIndex: isFinite(liveIndex) && liveIndex >= 0 ? liveIndex : null
      };
    }
    if (typeof context.slideIndex === "number") {
      target.setAttribute("data-ai-slide-index", String(context.slideIndex));
    }
    window.GBSlidesAiResult.render(target, data || { response: text }, context);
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
  var delivery = window.GBSlidesDelivery;
  if (delivery && delivery.presenter && typeof delivery.presenter.isActive === "function" &&
      delivery.presenter.isActive() && typeof delivery.presenter.exit === "function") {
    delivery.presenter.exit();
  }
  if (window.GBTouchPresent && typeof window.GBTouchPresent.isOpen === "function" &&
      window.GBTouchPresent.isOpen() && typeof window.GBTouchPresent.close === "function") {
    window.GBTouchPresent.close();
  }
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

window.GBSlidesStartPresent = function (options) {
  options = options || {};
  var from = options.from === "beginning" ? "beginning" : "current";
  var delivery = window.GBSlidesDelivery;
  // #4197/#4202 — Present opens the shared presentation surface on the
  // current scene. Audience Present stays free of notes/timers/chrome; the
  // presenter view keeps its dock. Never fall back to a fullscreen editor.
  if (delivery && delivery.presenter && typeof delivery.presenter.start === "function") {
    var startOptions = {
      from: from,
      presenter: options.presenter === true,
      fullscreen: options.fullscreen !== false
    };
    if (options.returnFocus) startOptions.returnFocus = options.returnFocus;
    if (options.invoker) startOptions.invoker = options.invoker;
    if (delivery.presenter.start(startOptions) === true) {
      if (window.SlidesPresenter && window.SlidesPresenter.takePresenter) {
        window.SlidesPresenter.takePresenter();
      }
      return true;
    }
  }
  if (window.GBTouchPresent && typeof window.GBTouchPresent.open === "function") {
    window.GBTouchPresent.open(from === "beginning" ? 0 : undefined);
    if (window.SlidesPresenter && window.SlidesPresenter.takePresenter) {
      window.SlidesPresenter.takePresenter();
    }
    return true;
  }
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
  return true;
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

// #4199 — thumbnail navigation is separate from bulk selection/reorder. A plain
// click or key activates one slide; the active key stays tied to the stable
// thumb key, and an older completion cannot replace a newer selection.
var slidesThumbNav = { seq: 0, pending: null, confirmedKey: "", confirmedSlide: "", controller: null };

function slidesThumbHost() { return document.getElementById("sidebar-thumbs"); }

function slidesThumbKeyOf(thumb) {
  if (!thumb || !thumb.getAttribute) return "";
  return String(thumb.getAttribute("data-thumb-key") || thumb.getAttribute("data-slide") ||
    thumb.getAttribute("data-index") || "");
}

function slidesThumbSlideOf(thumb) {
  if (!thumb || !thumb.getAttribute) return "";
  var raw = thumb.getAttribute("data-slide");
  if (raw === null || raw === "") raw = thumb.getAttribute("data-index");
  return raw === null ? "" : String(raw);
}

function slidesThumbNodes(host) {
  if (!host) return [];
  if (window.GBSlidesThumbWindow && typeof window.GBSlidesThumbWindow.nodes === "function") {
    return window.GBSlidesThumbWindow.nodes(host, ".sl-thumb");
  }
  return Array.prototype.slice.call(host.querySelectorAll(".sl-thumb"));
}

function slidesThumbByKey(host, key) {
  if (!key) return null;
  var list = slidesThumbNodes(host);
  for (var i = 0; i < list.length; i += 1) {
    if (slidesThumbKeyOf(list[i]) === key) return list[i];
  }
  return null;
}

function slidesThumbBySlide(host, slide) {
  if (slide === null || slide === undefined || slide === "") return null;
  var list = slidesThumbNodes(host);
  for (var i = 0; i < list.length; i += 1) {
    if (slidesThumbSlideOf(list[i]) === String(slide)) return list[i];
  }
  return null;
}

function slidesActiveThumb() {
  var host = slidesThumbHost();
  var strip = window.GBSlidesFilmstrip;
  if (strip && typeof strip.current === "function") {
    var current = strip.current();
    var found = current ? slidesThumbByKey(host, current) : null;
    if (found) return found;
  }
  if (!host || !host.querySelector) return null;
  var active = host.querySelector(".sl-thumb.active");
  if (active) return active;
  var nodes = slidesThumbNodes(host);
  for (var i = 0; i < nodes.length; i += 1) {
    if (nodes[i].getAttribute("aria-current") === "true") return nodes[i];
  }
  return null;
}

function slidesMarkActiveThumb(thumb) {
  var strip = window.GBSlidesFilmstrip;
  if (strip && typeof strip.setCurrent === "function") {
    strip.setCurrent(thumb || "");
    return thumb || null;
  }
  var host = slidesThumbHost();
  var nodes = slidesThumbNodes(host);
  var key = thumb ? slidesThumbKeyOf(thumb) : "";
  nodes.forEach(function (node) {
    var on = !!thumb && (node === thumb || (key && slidesThumbKeyOf(node) === key));
    if (node.classList) {
      if (on) node.classList.add("active");
      else node.classList.remove("active");
    }
    if (node.setAttribute) {
      if (on) node.setAttribute("aria-current", "true");
      else node.removeAttribute("aria-current");
      node.setAttribute("tabindex", on ? "0" : "-1");
    }
  });
  return thumb || null;
}

function slidesViewHtmlValid(html, deckId) {
  if (typeof html !== "string" || !html) return false;
  var parsed = null;
  try {
    if (typeof document.createElement === "function") {
      var temp = document.createElement("div");
      temp.innerHTML = html;
      parsed = temp.querySelector ? temp.querySelector(".sl-view[data-presentation-id]") : null;
    }
  } catch (error) { parsed = null; }
  if (parsed) {
    var id = parsed.getAttribute("data-presentation-id") || "";
    if (!id || id === "current" || id === "new") return false;
    if (deckId && deckId !== "current" && id !== deckId) return false;
    return true;
  }
  if (html.indexOf("sl-view") === -1 || html.indexOf("data-presentation-id=") === -1) return false;
  if (/id="sl-error"|gb-state-error/.test(html)) return false;
  if (deckId && deckId !== "current" && html.indexOf('data-presentation-id="' + deckId + '"') === -1) return false;
  return true;
}

function slidesClearNavMessage() {
  var host = document.getElementById("slides-tools-status");
  if (!host || !host.__gbSlidesNavMessage) return;
  var stale = host.querySelector && host.querySelector(".sl-nav-retry");
  if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
  host.textContent = "";
  host.__gbSlidesNavMessage = false;
}

function slidesNavMessage(message, retry) {
  var strip = window.GBSlidesFilmstrip;
  if (strip && typeof strip.announceMessage === "function") strip.announceMessage(message);
  var host = document.getElementById("slides-tools-status");
  if (!host) return;
  host.textContent = message;
  host.hidden = false;
  host.__gbSlidesNavMessage = true;
  if (!retry || typeof host.appendChild !== "function" || typeof document.createElement !== "function") return;
  var stale = host.querySelector && host.querySelector(".sl-nav-retry");
  if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
  var button = document.createElement("button");
  button.type = "button";
  button.className = "save-status-retry sl-nav-retry";
  button.textContent = typeof window.gbT === "function" ? window.gbT("slides-retry-action", "Try again") : "Try again";
  button.setAttribute("aria-label", button.textContent);
  button.addEventListener("click", function () {
    slidesClearNavMessage();
    retry();
  });
  host.appendChild(button);
}

function slidesNavSuccess(token) {
  var pending = slidesThumbNav.pending;
  if (!pending || pending.seq !== token) return;
  slidesThumbNav.confirmedKey = pending.key;
  slidesThumbNav.confirmedSlide = pending.slideId;
  slidesThumbNav.pending = null;
  var host = slidesThumbHost();
  var current = slidesThumbByKey(host, pending.key) || slidesThumbBySlide(host, pending.slideId);
  if (current) slidesMarkActiveThumb(current);
  slidesClearNavMessage();
}

function slidesNavFail(token) {
  var pending = slidesThumbNav.pending;
  if (!pending || pending.seq !== token) return;
  slidesThumbNav.pending = null;
  var host = slidesThumbHost();
  var previous = slidesThumbByKey(host, pending.previousKey) ||
    slidesThumbBySlide(host, pending.previousSlide) || slidesActiveThumb();
  slidesMarkActiveThumb(previous);
  if (previous && document.activeElement && host && host.contains &&
      host.contains(document.activeElement) && typeof previous.focus === "function") {
    previous.focus();
  }
  var message = typeof window.gbT === "function"
    ? window.gbT("slides-deck-read-retry", "Could not read the presentation. Your current deck was not changed — try again.")
    : "Could not read the presentation. Your current deck was not changed — try again.";
  slidesNavMessage(message, function () {
    var live = slidesThumbByKey(slidesThumbHost(), pending.key) || pending.thumb;
    gbSlidesNavigateThumb(live);
  });
}

function gbSlidesBindContentView(viewHost) {
  var view = document.getElementById("slides-view");
  if (!view && viewHost.querySelector) {
    view = viewHost.querySelector(".sl-view[data-presentation-id]") || viewHost.querySelector(".sl-view");
  }
  if (view && view.dataset && view.dataset.presentationId) {
    if (window.gbSlidesSyncOpenedView) {
      window.gbSlidesSyncOpenedView(view);
    } else {
      var adopted = view.dataset.presentationId;
      if (adopted && adopted !== "current" && adopted !== "new") {
        window.__SLIDES_PRESENTATION_ID = adopted;
        var titleInput = document.getElementById("presTitle");
        if (titleInput) {
          titleInput.setAttribute("hx-vals", JSON.stringify({ id: adopted, action: "rename" }));
          if (window.htmx && typeof htmx.process === "function") htmx.process(titleInput);
        }
        if (window.gbSlidesRequestThumbnails) window.gbSlidesRequestThumbnails(adopted);
      }
    }
  }
  if (window.SlideCanvas && typeof window.SlideCanvas.attach === "function") window.SlideCanvas.attach(viewHost);
  // #4194 — expose the deck identity on the canvas and announce readiness so a
  // reopen check never mistakes the previous or blank canvas for the opened
  // deck, and callers awaiting gbSlidesOpenDeck can verify the canvas matches.
  var deckId = view && view.dataset && view.dataset.presentationId ? view.dataset.presentationId : "";
  var canvasHost = viewHost.querySelector ? viewHost.querySelector("#slide-canvas") : null;
  if (!canvasHost && typeof document.getElementById === "function") canvasHost = document.getElementById("slide-canvas");
  if (canvasHost && deckId) {
    if (canvasHost.dataset) canvasHost.dataset.deckId = deckId;
    if (typeof canvasHost.setAttribute === "function") canvasHost.setAttribute("data-deck-id", deckId);
    var openGen = null;
    if (viewHost.dataset && viewHost.dataset.gbSlidesOpenGeneration !== undefined) {
      var parsed = parseInt(viewHost.dataset.gbSlidesOpenGeneration, 10);
      if (!isNaN(parsed)) openGen = parsed;
    }
    try {
      if (typeof window.CustomEvent === "function" && document.dispatchEvent) {
        document.dispatchEvent(new CustomEvent("gb:slides-canvas-ready", {
          detail: { id: deckId, generation: openGen, canvas: canvasHost }
        }));
      }
    } catch (_) { /* event is optional in offline harnesses */ }
    if (typeof resolveDeckOpenWaiters === "function") {
      resolveDeckOpenWaiters(openGen, deckId, { ok: true, canvas: true });
    }
  }
  // #3055 — a view swap or followed slide switch replaces the canvas DOM.
  // Repaint remembered peer cursor/selection overlays onto the new elements
  // right away instead of waiting for the peer to move again.
  if (window.SlidesPresence && typeof window.SlidesPresence.repaint === "function") {
    window.SlidesPresence.repaint();
  }
  if (typeof checkSlidesDraftOnLoad === "function") checkSlidesDraftOnLoad();
}

function slidesApplyViewHtml(html) {
  var target = document.getElementById("slides-content");
  if (!target) return false;
  target.innerHTML = html;
  gbSlidesBindContentView(target);
  if (window.SlidesTableMedia && typeof window.SlidesTableMedia.refreshContent === "function") {
    window.SlidesTableMedia.refreshContent();
  }
  if (window.htmx && typeof window.htmx.process === "function") {
    try { window.htmx.process(target); } catch (error) { /* optional */ }
  }
  return true;
}

function slidesFetchView(seq, url, deckId, signal) {
  var fetchFn = typeof window.fetch === "function" ? window.fetch.bind(window)
    : (typeof fetch === "function" ? fetch : null);
  if (!fetchFn) { slidesNavFail(seq); return Promise.resolve(false); }
  var options = { credentials: "same-origin" };
  if (signal) options.signal = signal;
  return Promise.resolve(fetchFn(url, options))
    .then(function (response) {
      if (!response || !response.ok) throw new Error("HTTP " + (response ? response.status : 0));
      return response.text ? response.text() : "";
    })
    .then(function (html) {
      if (seq !== slidesThumbNav.seq) return false;
      if (!slidesViewHtmlValid(html, deckId)) throw new Error("invalid slide fragment");
      if (!slidesApplyViewHtml(html)) throw new Error("invalid slide fragment");
      if (signal && slidesThumbNav.controller && slidesThumbNav.controller.signal === signal) slidesThumbNav.controller = null;
      slidesNavSuccess(seq);
      return true;
    })
    .catch(function (error) {
      if (error && error.name === "AbortError") return false;
      if (seq === slidesThumbNav.seq) {
        slidesThumbNav.controller = null;
        slidesNavFail(seq);
      }
      return false;
    });
}

function gbSlidesNavigateThumb(thumb) {
  if (!thumb) return Promise.resolve(false);
  var host = slidesThumbHost();
  var slideId = slidesThumbSlideOf(thumb);
  var key = slidesThumbKeyOf(thumb);
  if (slideId === "") return Promise.resolve(false);
  var previous = slidesActiveThumb();
  if (!previous) {
    var canvas = gbSlidesActiveCanvas();
    var currentSlide = canvas && canvas.dataset ? canvas.dataset.slideId : null;
    if (currentSlide !== null && currentSlide !== undefined) previous = slidesThumbBySlide(host, currentSlide);
  }
  if (!slidesThumbNav.pending && previous) {
    slidesThumbNav.confirmedKey = slidesThumbKeyOf(previous);
    slidesThumbNav.confirmedSlide = slidesThumbSlideOf(previous);
  }
  if (!slidesThumbNav.confirmedKey) {
    slidesThumbNav.confirmedKey = previous ? slidesThumbKeyOf(previous) : key;
    slidesThumbNav.confirmedSlide = previous ? slidesThumbSlideOf(previous) : slideId;
  }
  var seq = (slidesThumbNav.seq += 1);
  if (slidesThumbNav.controller && typeof slidesThumbNav.controller.abort === "function") {
    try { slidesThumbNav.controller.abort(); } catch (_) {}
  }
  var controller = typeof AbortController === "function" ? new AbortController() : null;
  slidesThumbNav.controller = controller;
  slidesThumbNav.pending = {
    seq: seq, key: key, slideId: slideId, thumb: thumb,
    previousKey: slidesThumbNav.confirmedKey,
    previousSlide: slidesThumbNav.confirmedSlide
  };
  slidesMarkActiveThumb(thumb);
  slidesClearNavMessage();
  gbSlidesMarkTransition();
  var strip = window.GBSlidesFilmstrip;
  if (strip && typeof strip.announce === "function") strip.announce(thumb);
  var deckId = (typeof getSlidesPresentationId === "function" && getSlidesPresentationId()) ||
    window.__SLIDES_PRESENTATION_ID || "current";
  var url = "/suite/slides/fragments/presentation-view?id=" + encodeURIComponent(deckId) +
    "&slide=" + encodeURIComponent(slideId);
  return slidesFetchView(seq, url, deckId, controller ? controller.signal : null);
}
window.gbSlidesNavigateThumb = gbSlidesNavigateThumb;

function slidesOnThumbClick(event) {
  var target = event.target;
  if (!target || !target.closest) return;
  var host = slidesThumbHost();
  if (!host) return;
  var thumb = target.closest(".sl-thumb");
  if (!thumb || (host.contains && !host.contains(thumb))) return;
  if (target.closest("button, .sl-thumb-actions")) return;
  var strip = window.GBSlidesFilmstrip;
  if (strip && typeof strip.consumeClickSuppression === "function" && strip.consumeClickSuppression()) {
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    return;
  }
  if (strip && typeof strip.isDragging === "function" && strip.isDragging()) return;
  if (event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (event.preventDefault) event.preventDefault();
  gbSlidesNavigateThumb(thumb);
  if (window.SlidesPresenter && window.SlidesPresenter.isPresenter && window.SlidesPresenter.isPresenter()) {
    var all = slidesThumbNodes(host);
    var idx = all.indexOf(thumb);
    if (idx >= 0 && window.GBCollab) window.GBCollab.send("remote_nav", { slide_index: idx });
  }
}

function bindSlidesThumbNavigation() {
  if (document.__gbSlidesThumbNavBound || typeof document.addEventListener !== "function") return;
  document.__gbSlidesThumbNavBound = true;
  document.addEventListener("click", slidesOnThumbClick);
  document.addEventListener("htmx:configRequest", function (event) {
    var detail = event.detail || {};
    var headers = detail.headers || {};
    var raw = headers["X-GB-Slides-Nav"] || headers["x-gb-slides-nav"];
    if (raw === undefined || raw === null || raw === "") return;
    detail.__gbSlidesNavToken = parseInt(raw, 10);
  });
  document.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event.detail || {};
    var config = detail.requestConfig || {};
    var token = config.__gbSlidesNavToken;
    if (token === undefined || token === null || isNaN(Number(token))) return;
    token = Number(token);
    var target = detail.target;
    if (!target || target.id !== "slides-content") return;
    if (token !== slidesThumbNav.seq) {
      detail.shouldSwap = false;
      return;
    }
    var deckId = (typeof getSlidesPresentationId === "function" && getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
    if (detail.isError || (detail.xhr && detail.xhr.status >= 400) ||
        !slidesViewHtmlValid(detail.serverResponse, deckId)) {
      detail.shouldSwap = false;
      slidesNavFail(token);
    }
  });
  document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    var config = detail.requestConfig || {};
    var token = config.__gbSlidesNavToken;
    if (token === undefined || token === null || isNaN(Number(token))) return;
    token = Number(token);
    if (!detail.successful) {
      slidesNavFail(token);
      return;
    }
    if (token === slidesThumbNav.seq && slidesThumbNav.pending &&
        slidesThumbNav.pending.seq === token) {
      slidesNavSuccess(token);
    }
  });
}
bindSlidesThumbNavigation();

window.refreshSlideView = function (slideIndex, options) {
  var opts = options || {};
  var canvas = gbSlidesActiveCanvas();
  var index = (slideIndex !== undefined && slideIndex !== null)
    ? String(slideIndex)
    : ((canvas && canvas.dataset.slideId) || "0");
  var deck = window.__SLIDES_PRESENTATION_ID || "current";
  gbSlidesMarkTransition();
  if (!window.htmx) return;
  var viewTarget = document.getElementById("slides-content");
  if (!viewTarget || (typeof viewTarget.isConnected === "boolean" && !viewTarget.isConnected)) return;
  htmx.ajax(
    "GET",
    "/suite/slides/fragments/presentation-view?id=" + encodeURIComponent(deck) +
      "&slide=" + encodeURIComponent(index),
    { target: "#slides-content", swap: "innerHTML" }
  );
  var thumbs = document.getElementById("sidebar-thumbs");
  if (thumbs && typeof thumbs.isConnected === "boolean" && !thumbs.isConnected) return;
  if (thumbs && !opts.skipRail) {
    // #3711 — a larger deck updates the touched preview in place; the full
    // rail is only requested when the change is structural (no slide index)
    // or when a reorder changed every slide index on the server.
    var rail = window.GBSlidesThumbWindow;
    var target = slideIndex === undefined || slideIndex === null ? null : slideIndex;
    if (rail && rail.refreshSlide && target !== null && !opts.fullRail &&
        rail.refreshSlide(thumbs, target, deck)) return;
    htmx.ajax(
      "GET",
      "/suite/slides/fragments/slide-thumbnails?id=" + encodeURIComponent(deck),
      { target: "#sidebar-thumbs", swap: "innerHTML" }
    );
  }
};

// #4133 — the sidebar tabs and the Files catalogue are scoped to this Slides
// window in 04c_sidebar_files.js; the document-wide handler here used to
// toggle other apps' panels and open the wrong window's tab.

// #3799 — presentation deletion lives in 04a_delete_presentation.js and opens
// the named Office task dialog instead of a generic confirm.

function injectCanvasStyles() {
  if (document.getElementById("slides-canvas-styles")) return;
  var style = document.createElement("style");
  style.id = "slides-canvas-styles";
  style.textContent =
    ".sl-canvas-scroll{flex:1;display:flex;align-items:center;justify-content:center;overflow:auto;background:var(--id-ink);padding:24px;min-height:0;}"+
    ".sl-canvas{position:relative;background:var(--id-gray-100);border-radius:6px;box-shadow:0 8px 32px color-mix(in srgb, var(--id-ink) 40%, transparent);transform-origin:top left;flex:0 0 auto;}"+
    ".sl-element{position:absolute;cursor:move;user-select:none;box-sizing:border-box;outline:none;}"+
    ".sl-preview-element{cursor:default !important;pointer-events:none !important;}"+
    ".sl-text{width:100%;min-width:0;}"+
    ".sl-element .sl-paragraph{margin:0;padding:0;}"+
    ".sl-element[contenteditable='true'],.sl-element .sl-text[contenteditable='true']{user-select:text;-webkit-user-select:text;cursor:text;}"+
    ".sl-element[data-type='title'] h1{margin:0;padding:0;}"+
    ".sl-thumb{background:var(--id-ink);border:1px solid var(--id-ink);border-radius:4px;padding:8px;cursor:pointer;transition:border-color 0.15s;}"+
    ".sl-thumb:hover{border-color:var(--id-accent);}"+
    ".sl-thumb.active{border-color:var(--id-accent);background:var(--id-accent-text);}"+
    ".sl-thumb-preview{position:relative;width:100%;background:var(--id-gray-100);border-radius:2px;overflow:hidden;}"+
    ".sl-thumb-num{font-size:11px;color:var(--id-gray-400);margin-top:4px;text-align:center;}"+
    ".sl-zoom-controls{display:inline-flex;align-items:center;gap:2px;}"+
    ".sl-zoom-pct{min-width:46px;font-size:var(--id-text-xs);font-variant-numeric:tabular-nums;border:0;background:transparent;color:var(--id-muted);cursor:pointer;padding:4px 6px;border-radius:var(--id-radius-sm);}"+
    ".sl-zoom-pct:hover{background:var(--id-fill);color:var(--id-ink);}"+
    "#slZoomFitBtn.is-active{background:var(--id-accent-soft);color:var(--id-accent-text);}";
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
  var canvas = gbSlidesActiveCanvas();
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
  var canvas = gbSlidesActiveCanvas();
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
      var flushDone = Promise.resolve();
      var hasFlush = window.GBUndoEngine && typeof window.GBUndoEngine.flush === "function";
      if (hasFlush) {
        window.GBUndoEngine.setOnline(true);
        flushDone = window.GBUndoEngine.flush().then(function (result) {
          if (!result || !result.synced || !(window.GBToasts && window.GBToasts.show)) return;
          window.GBToasts.show(
            typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
            typeof gbT === "function"
              ? gbT("collab-offline-synced", "Back online — { $count } offline edit(s) merged", { count: result.synced })
              : "Back online — offline edits merged",
            "success"
          );
        }).catch(function () {});
      }
      var resync = window.SlidesCollabResync;
      if (resync && typeof resync.catchUp === "function") {
        flushDone.then(function () { return resync.catchUp(); }).catch(function () {});
      }
    },
    onDisconnect: function () {
      if (window.SlidesPresence) window.SlidesPresence.clearAll();
    },
    onResync: function (info) {
      window.__gbSlidesResync = info || { reason: "lagged", skipped: 0 };
      if (window.GBCollabA11y) {
        var text = typeof gbT === "function" ? gbT("collab-resync", "Syncing missed changes…") : "Syncing missed changes…";
        window.GBCollabA11y.announce(text);
      }
      if (window.SlidesCollabResync && typeof window.SlidesCollabResync.catchUp === "function") {
        window.SlidesCollabResync.catchUp();
      }
    },
    onMessage: function (msg) {
      if (!msg) return;
      var t = msg.msg_type;
      if (t === "element_updated" || t === "element_added" || t === "element_deleted") {
        if (window.SlidesCollabResync && typeof window.SlidesCollabResync.catchUp === "function") {
          window.SlidesCollabResync.catchUp();
        }
        return;
      }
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
        if (!update || !update.element_id) return;
        var canvas = gbSlidesActiveCanvas();
        if (canvas && canvas.dataset && canvas.dataset.slideId !== undefined &&
            msg && msg.slide_index !== undefined && msg.slide_index !== null) {
          var liveSlide = parseInt(canvas.dataset.slideId, 10);
          var updateSlide = parseInt(msg.slide_index, 10);
          if (isFinite(liveSlide) && isFinite(updateSlide) && liveSlide !== updateSlide) return;
        }
        var el;
        if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
          el = window.SlideCanvas.elementById(update.element_id);
        } else {
          var escapedId = String(update.element_id).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
          el = document.querySelector('#slide-canvas [data-id="' + escapedId + '"]');
        }
        if (!el) return;
        if (window.SlidesCollabResync && typeof window.SlidesCollabResync.applyElementUpdate === "function") {
          window.SlidesCollabResync.applyElementUpdate(el, update);
        } else {
          if (update.x !== undefined) el.style.left = update.x + "px";
          if (update.y !== undefined) el.style.top = update.y + "px";
          if (update.width !== undefined) el.style.width = update.width + "px";
          if (update.height !== undefined) el.style.height = update.height + "px";
          if (update.rotation !== undefined) {
            el.dataset.rotation = update.rotation;
            el.style.transform = "rotate(" + update.rotation + "deg)";
            if (window.SlideCanvas && typeof window.SlideCanvas.updateRotationInput === "function") {
              window.SlideCanvas.updateRotationInput(el);
            }
          }
          var deltaType = (el.dataset && el.dataset.type) || update.element_type || "text";
          deltaType = String(deltaType).toLowerCase();
          if ((deltaType === "text" || deltaType === "title" || deltaType === "shape") &&
              typeof update.text === "string") {
            var textHost = el.querySelector ? el.querySelector(".sl-text") : null;
            if (textHost) textHost.textContent = update.text;
            else if (deltaType !== "shape") el.textContent = update.text;
          }
          if (window.SlideCanvas && typeof window.SlideCanvas.syncHandles === "function") {
            window.SlideCanvas.syncHandles(el);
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
    gbSlidesBindContentView(viewHost);
    var detail = (e && e.detail) || {};
    var config = detail.requestConfig || {};
    var navToken = config.__gbSlidesNavToken;
    if (navToken !== undefined && navToken !== null && !isNaN(Number(navToken)) &&
        Number(navToken) === slidesThumbNav.seq && slidesThumbNav.pending &&
        slidesThumbNav.pending.seq === Number(navToken)) {
      slidesNavSuccess(Number(navToken));
    }
  }
  var thumbsHost = target.id === "sidebar-thumbs"
    ? target
    : (target.closest ? target.closest("#sidebar-thumbs") : null);
  if (thumbsHost) {
    var rail = thumbsHost.querySelector ? thumbsHost.querySelector("[data-deck-id]") : null;
    var railId = rail && rail.getAttribute ? rail.getAttribute("data-deck-id") : "";
    // Reject a late blank-deck rail; the requested deck is fetched again.
    if (railId && window.gbSlidesRailOpened && window.gbSlidesRailOpened(railId) === false) return;
    if (window.GBSlidesFilmstrip && typeof window.GBSlidesFilmstrip.refresh === "function") {
      window.GBSlidesFilmstrip.refresh();
    }
  }
});
