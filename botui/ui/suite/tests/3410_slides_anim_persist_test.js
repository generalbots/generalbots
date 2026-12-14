"use strict";

// #3410 — ordered animation effects and transition timing must round-trip
// through the deck model (SlideElement.animations / Slide.transition_config).
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.resolve(__dirname, "..", "slides", "modules");
var failures = [];
function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}

function fallbackTranslate(key, fallback, params) {
  var text = String(fallback == null ? key : fallback);
  if (!params) return text;
  return text.replace(/\{\s*\$?(\w+)\s*\}/g, function (match, name) {
    return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
  });
}

var requests = [];
var elements = [{ dataset: { id: "el1", type: "text" } }];
var store = {};
var sandbox = {
  console: console,
  Promise: Promise,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  fetch: function (url, options) {
    requests.push({ url: url, body: options && options.body ? JSON.parse(options.body) : null });
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({ success: true }); } });
  },
  localStorage: {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem: function (key, value) { store[key] = value; },
    removeItem: function (key) { delete store[key]; }
  },
  SlideCanvas: {
    canvas: {
      dataset: { slideId: "0" },
      querySelectorAll: function () { return elements; }
    }
  },
  matchMedia: function () { return { matches: false }; }
};
sandbox.window = sandbox;
sandbox.gbT = fallbackTranslate;
sandbox.getSlidesPresentationId = function () { return "deck1"; };
vm.runInNewContext(fs.readFileSync(path.join(MODULES, "14_anim_state.js"), "utf8"), sandbox, { filename: "14_anim_state.js" });
vm.runInNewContext(fs.readFileSync(path.join(MODULES, "14b_anim_persist.js"), "utf8"), sandbox, { filename: "14b_anim_persist.js" });

var A = sandbox.SlidesAnimation;
var P = sandbox.SlidesAnimationPersistence;
check(!!A && !!P, "animation modules expose the deck persistence API");
if (!A || !P) process.exit(1);

var effect = P.toServerAnimation({
  effect: "wipe", start: "after", duration: 1500, delay: 250, direction: "up"
});
check(effect.animation_type === "wipe", "the effect id is stored as animation_type");
check(effect.trigger === "after_previous", "the playback trigger is mapped to the deck vocabulary");
check(effect.duration === 1.5 && effect.delay === 0.25, "durations move from ms to seconds");
check(effect.direction === "up", "the direction survives");

var restored = P.fromServerAnimation(
  { animation_type: "zoom", trigger: "with_previous", duration: 2, delay: 0.5, direction: "down" },
  "el1", 0
);
check(restored.effect === "zoom" && restored.elementId === "el1", "an effect keeps its element id");
check(restored.duration === 2000 && restored.delay === 500, "stored seconds return as editor milliseconds");
check(restored.start === "with", "the stored trigger returns to the editor vocabulary");
check(restored.category === "entrance", "the effect category is restored from the catalog");

var transition = P.toServerTransition({
  type: "push", duration: 700, direction: "right", easing: "ease-in", advance: "time", seconds: 4
});
check(transition.transition_type === "push" && transition.duration === 700, "transition type/duration are mapped");
check(transition.advance_on_click === false && transition.advance_after_time === 4,
  "auto-advance is stored on TransitionConfig");
var back = P.fromServerTransition({
  transition_type: "wipe", duration: 900, direction: "left", easing: "ease-out",
  advance_on_click: false, advance_after_time: 6
});
check(back.type === "wipe" && back.duration === 900, "a stored transition restores type/duration");
check(back.advance === "time" && back.seconds === 6, "a stored auto-advance restores");

check(P.hasDeckAnimationData({ slides: [] }) === false, "a deck without animation data is detected");
check(P.hasDeckAnimationData({ slides: [{ elements: [{ animations: [{ animation_type: "fade" }] }] }] }) === true,
  "element animations count as deck animation data");
check(P.hasDeckAnimationData({ slides: [{ transition_config: { transition_type: "fade" } }] }) === true,
  "a slide transition counts as deck animation data");

P.hydrate({
  id: "deck1",
  slides: [{
    elements: [{ id: "el1", animations: [{ animation_type: "wipe", trigger: "on_click", duration: 0.8, delay: 0 }] }],
    transition_config: { transition_type: "push", duration: 600, direction: "left", advance_on_click: true }
  }]
});
var slide = A.state.slides["0"];
check(!!slide && slide.effects.length === 1 && slide.effects[0].effect === "wipe",
  "loading a deck from another browser restores the ordered effect list");
check(!!slide.transition && slide.transition.type === "push" && slide.transition.duration === 600,
  "loading a deck restores its transition timing");

A.addEffect("fade", "el1");
check(A.undo() === true && A.effects().length === 1, "undo removes the last animation change");
check(A.redo() === true && A.effects().length === 2, "redo restores it");
requests.length = 0;
P.persistNow();
var animationRequest = requests.filter(function (request) {
  return request.url === "/api/slides/element/update" &&
    request.body && request.body.action === "set_animations";
})[0];
check(!!animationRequest, "persisting effects posts the deck element update");
if (animationRequest) {
  check(animationRequest.body.presentation_id === "deck1", "the deck id is part of the save");
  check(animationRequest.body.element_id === "el1", "the animation is attached to its element");
  check(Array.isArray(animationRequest.body.animations) && animationRequest.body.animations.length === 2,
    "the whole ordered list is replaced, not appended");
  check(animationRequest.body.animations[0].animation_type === "wipe" &&
    animationRequest.body.animations[1].animation_type === "fade",
    "the playback order survives the save");
}

var key = "slides:anim:v1:deck1";
check(!!store[key] && store[key].indexOf("wipe") !== -1,
  "the unsaved draft stays recoverable in localStorage");

setTimeout(function () {
  check(P.status() === "saved", "the persistence status becomes saved after the server accepts it");
  if (failures.length) {
    console.log("\n" + failures.length + " failure(s)");
    process.exit(1);
  }
  console.log("\nall slides animation checks passed");
}, 0);
