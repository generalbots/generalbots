"use strict";

// Deck persistence for animation timing (#3410).
//
// The editor keeps working in milliseconds and with its own effect ids; the
// deck model stores seconds on `SlideElement.animations` and a
// `TransitionConfig` on the slide. localStorage remains the unsaved draft.
(function (window) {
  var A = window.SlidesAnimation;
  if (!A) return;
  var STORE_PREFIX = "slides:anim:v1:";
  var TRIGGER_TO_SERVER = { click: "on_click", with: "with_previous", after: "after_previous" };
  var TRIGGER_FROM_SERVER = { on_click: "click", with_previous: "with", after_previous: "after" };
  var synced = false;
  var timer = null;
  var state = "local";

  function t(key, fallback) { return A.saT(key, fallback); }
  function msToSeconds(value) {
    var n = Number(value);
    return isFinite(n) && n > 0 ? Math.round(n) / 1000 : 0;
  }
  function secondsToMs(value) {
    var n = Number(value);
    return isFinite(n) && n > 0 ? Math.round(n * 1000) : 0;
  }
  function toServerAnimation(fx) {
    var payload = {
      animation_type: fx.effect,
      trigger: TRIGGER_TO_SERVER[fx.start] || "on_click",
      duration: msToSeconds(fx.duration),
      delay: msToSeconds(fx.delay),
      direction: fx.direction || null
    };
    if (fx.elementId) payload.target_id = fx.elementId;
    return payload;
  }
  function fromServerAnimation(animation, elementId, order) {
    var effect = (animation && animation.animation_type) || "fade";
    var def = A.effectDef(effect);
    return {
      id: "fx_" + elementId + "_" + order,
      elementId: elementId,
      effect: effect,
      category: def ? def.cat : "entrance",
      duration: secondsToMs(animation && animation.duration),
      delay: secondsToMs(animation && animation.delay),
      easing: "ease",
      start: TRIGGER_FROM_SERVER[animation && animation.trigger] || "click",
      direction: (animation && animation.direction) || "left",
      path: { x1: 0, y1: 0, cx: 0.5, cy: 0, x2: 1, y2: 0 },
      levels: []
    };
  }
  function toServerTransition(cfg) {
    cfg = cfg || {};
    var advance = cfg.advance === "time";
    return {
      transition_type: cfg.type || "none",
      duration: Number(cfg.duration) || 0,
      direction: cfg.direction || null,
      easing: cfg.easing || null,
      advance_on_click: !advance,
      advance_after_time: advance ? (Number(cfg.seconds) || 0) : null
    };
  }
  function fromServerTransition(config) {
    config = config || {};
    return {
      type: config.transition_type || "none",
      duration: Number(config.duration) || 0,
      direction: config.direction || "left",
      easing: config.easing || "ease",
      advance: config.advance_on_click === false ? "time" : "click",
      seconds: Number(config.advance_after_time) || 5
    };
  }
  function hasDeckAnimationData(presentation) {
    var slides = (presentation && presentation.slides) || [];
    for (var i = 0; i < slides.length; i++) {
      var slide = slides[i] || {};
      if (slide.transition_config || slide.transition) return true;
      var elements = slide.elements || [];
      for (var j = 0; j < elements.length; j++) {
        if (elements[j] && elements[j].animations && elements[j].animations.length) return true;
      }
    }
    return false;
  }
  function loadFor(id) {
    var raw = null;
    try { raw = window.localStorage.getItem(STORE_PREFIX + (id || "current")); } catch (e) { raw = null; }
    if (!raw) return null;
    try {
      var parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" ? parsed : null;
    } catch (e) { return null; }
  }
  function localHasData(draft) {
    if (!draft || !draft.slides || typeof draft.slides !== "object") return false;
    var keys = Object.keys(draft.slides);
    for (var i = 0; i < keys.length; i++) {
      var slide = draft.slides[keys[i]];
      if (slide && ((slide.effects && slide.effects.length) || slide.transition)) return true;
    }
    return false;
  }
  function broadcast(next, detail) {
    state = next;
    A.emit("persist", { state: next, detail: detail || null });
  }
  function schedule() {
    if (!synced) return;
    broadcast("saving");
    if (timer) clearTimeout(timer);
    timer = setTimeout(function () { timer = null; persistNow(); }, 350);
  }
  function persistNow() {
    var id = A.deckId();
    if (!synced || !id || id === "current") return Promise.resolve();
    var list = A.effects();
    var byElement = {};
    var dom = A.elements();
    for (var i = 0; i < dom.length; i++) {
      var elementId = dom[i] && dom[i].dataset ? dom[i].dataset.id : "";
      if (elementId) byElement[elementId] = [];
    }
    for (var j = 0; j < list.length; j++) {
      var fx = list[j];
      if (!fx || !fx.elementId || !byElement[fx.elementId]) continue;
      byElement[fx.elementId].push(toServerAnimation(fx));
    }
    var requests = Object.keys(byElement).map(function (key) {
      return window.fetch("/api/slides/element/update", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          presentation_id: id,
          slide_index: A.slideIndex(),
          element_id: key,
          action: "set_animations",
          animations: byElement[key]
        })
      }).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      });
    });
    if (!requests.length) { broadcast("saved"); return Promise.resolve(); }
    return Promise.all(requests)
      .then(function () {
        A.state.lastSavedAt = Date.now();
        A.saveLocal();
        broadcast("saved");
      })
      .catch(function (error) {
        console.warn("[gb-slides-anim] deck save failed; keeping the local draft", error);
        broadcast("error", error && error.message ? error.message : t("slides-anim-save-failed", "Could not save to the deck"));
      });
  }
  function flush() {
    if (!timer) return Promise.resolve();
    clearTimeout(timer);
    timer = null;
    return persistNow();
  }
  function persistTransition(index, all) {
    var id = A.deckId();
    if (!synced || !id || id === "current") return;
    var cfg = all ? A.state.defaultTransition : A.transition(index);
    var body = all
      ? { presentation_id: id, transition: toServerTransition(cfg) }
      : { presentation_id: id, slide_index: index == null ? A.slideIndex() : index, transition: toServerTransition(cfg) };
    broadcast("saving");
    window.fetch(all ? "/api/slides/transition/all" : "/api/slides/transition", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function () {
      A.state.lastSavedAt = Date.now();
      A.saveLocal();
      broadcast("saved");
    })
      .catch(function (error) {
        console.warn("[gb-slides-anim] transition save failed; keeping the local draft", error);
        broadcast("error", error && error.message ? error.message : t("slides-anim-save-failed", "Could not save to the deck"));
      });
  }
  function hydrate(presentation) {
    if (!presentation) return false;
    var fromServer = { slides: {}, defaultTransition: A.defaultTransition() };
    var slides = presentation.slides || [];
    for (var i = 0; i < slides.length; i++) {
      var slide = slides[i] || {};
      var found = [];
      var elementsOfSlide = slide.elements || [];
      for (var j = 0; j < elementsOfSlide.length; j++) {
        var element = elementsOfSlide[j] || {};
        var animations = element.animations || [];
        for (var k = 0; k < animations.length; k++) {
          found.push(fromServerAnimation(animations[k], element.id || "", k));
        }
      }
      var transition = null;
      if (slide.transition_config) transition = fromServerTransition(slide.transition_config);
      else if (slide.transition) {
        transition = fromServerTransition({
          transition_type: slide.transition.transition_type,
          duration: slide.transition.duration,
          direction: slide.transition.direction,
          advance_on_click: true
        });
      }
      if (found.length && window.GBSlidesTimelineRules &&
          typeof window.GBSlidesTimelineRules.orderEffects === "function") {
        found = window.GBSlidesTimelineRules.orderEffects(found);
      }
      if (found.length || transition) fromServer.slides[String(i)] = { effects: found, transition: transition };
      if (i === 0 && transition) fromServer.defaultTransition = transition;
    }
    var draft = loadFor(presentation.id || A.deckId());
    var unsavedDraft = localHasData(draft) &&
      (Number(draft.updatedAt) || 0) > (Number(draft.lastSavedAt) || 0);
    if (!hasDeckAnimationData(presentation) || unsavedDraft) {
      if (localHasData(draft)) {
        A.state.slides = draft.slides;
        A.state.defaultTransition = draft.defaultTransition || A.state.defaultTransition;
        A.state.reduceMotion = !!draft.reduceMotion;
        A.state.updatedAt = draft.updatedAt;
        A.state.lastSavedAt = draft.lastSavedAt;
        synced = true;
        if (A.clearHistory) A.clearHistory();
        A.saveLocal();
        A.emit("hydrated", { source: "local" });
        broadcast("local");
        return true;
      }
    }
    A.state.slides = fromServer.slides;
    A.state.defaultTransition = fromServer.defaultTransition;
    synced = true;
    if (A.clearHistory) A.clearHistory();
    A.saveLocal();
    A.emit("hydrated", { source: "deck" });
    broadcast("saved");
    return true;
  }
  function resetDeck() {
    A.state.reduceMotion = false;
    A.state.slides = {};
    A.state.defaultTransition = A.defaultTransition();
    synced = true;
    if (A.clearHistory) A.clearHistory();
    A.saveLocal();
    A.emit("hydrated", { source: "blank" });
    broadcast("saved");
  }

  window.SlidesAnimationPersistence = {
    hydrate: hydrate,
    resetDeck: resetDeck,
    schedule: schedule,
    persistNow: persistNow,
    flush: flush,
    persistTransition: persistTransition,
    status: function () { return state; },
    isSynced: function () { return synced; },
    toServerAnimation: toServerAnimation,
    fromServerAnimation: fromServerAnimation,
    toServerTransition: toServerTransition,
    fromServerTransition: fromServerTransition,
    hasDeckAnimationData: hasDeckAnimationData
  };
})(window);
