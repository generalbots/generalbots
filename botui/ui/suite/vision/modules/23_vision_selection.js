/* #3999 — choose an area of the image before OCR, and only read that area.
 *
 * The controller owns one rectangle in normalised source space over the
 * displayed, orientation-corrected image. Dragging, the keyboard and the
 * numeric bounds only move that rectangle; choosing, moving, resetting or
 * cancelling never starts a request. The crop math lives in
 * 23_vision_selection_core.js and runs only on an explicit read.
 */
(function (global) {
  "use strict";

  var core = global.GBVisionSelectionCore;
  if (!core) return;

  var normalizeRegion = core.normalizeRegion;
  var validRegion = core.validRegion;
  var regionFromPoints = core.regionFromPoints;
  var signature = core.signature;
  var t = core.t;
  var clamp = core.clamp;
  var MIN_EDGE = core.MIN_EDGE;
  var DEFAULT_REGION = core.DEFAULT_REGION;

  var BOUNDS = [
    { id: "visionAreaLeft", field: "left", key: "vision-selection-left", fallback: "Left (%)" },
    { id: "visionAreaTop", field: "top", key: "vision-selection-top", fallback: "Top (%)" },
    { id: "visionAreaWidth", field: "width", key: "vision-selection-width", fallback: "Width (%)" },
    { id: "visionAreaHeight", field: "height", key: "vision-selection-height", fallback: "Height (%)" }
  ];

  function byId(root, id) {
    if (root && typeof root.getElementById === "function") return root.getElementById(id);
    return global.document && global.document.getElementById ? global.document.getElementById(id) : null;
  }

  function percent(value) {
    return Math.round(value * 1000) / 10;
  }

  function create(options) {
    var settings = options || {};
    var root = settings.root || global.document;
    var stage = byId(root, "visionSourceStage");
    var layer = byId(root, "visionSelectionLayer");
    var box = byId(root, "visionSelectionBox");
    var controls = byId(root, "visionSelectionControls");
    var status = byId(root, "visionSelectionStatus");
    var chooseButton = byId(root, "btnChooseArea");
    var resetButton = byId(root, "btnResetArea");
    var readButton = byId(root, "btnReadSelection");
    var inputs = {};
    BOUNDS.forEach(function (entry) { inputs[entry.field] = byId(root, entry.id); });
    var handles = box && box.querySelectorAll ? Array.prototype.slice.call(box.querySelectorAll("[data-handle]")) : [];

    var state = { region: null, valid: false, enabled: false, drag: null, dragOrigin: null };
    var onChange = typeof settings.onChange === "function" ? settings.onChange : function () {};
    var onRead = typeof settings.onRead === "function" ? settings.onRead : function () {};

    function current() {
      return normalizeRegion(state.region);
    }

    function updateStatus() {
      if (!status) return;
      if (!state.region) {
        status.textContent = "";
        status.removeAttribute("data-tone");
        return;
      }
      if (!state.valid) {
        status.textContent = t("vision-selection-invalid",
          "The area must stay inside the image and be at least 1% wide and tall.");
        status.setAttribute("data-tone", "danger");
        return;
      }
      status.textContent = t("vision-selection-summary", "Area: {width}% × {height}% at {left}%, {top}%", {
        left: percent(state.region.left),
        top: percent(state.region.top),
        width: percent(state.region.width),
        height: percent(state.region.height)
      });
      status.removeAttribute("data-tone");
    }

    function updateBounds(meta) {
      var region = state.region;
      BOUNDS.forEach(function (entry) {
        var input = inputs[entry.field];
        if (!input) return;
        if (meta && meta.source === "bounds" && meta.element === input) return;
        input.value = region ? String(percent(region[entry.field])) : "";
      });
    }

    function updateButtons() {
      var hasRegion = Boolean(state.region);
      if (readButton) {
        readButton.disabled = !(state.enabled && hasRegion && state.valid);
        readButton.setAttribute("aria-disabled", readButton.disabled ? "true" : "false");
      }
      if (resetButton) resetButton.disabled = !hasRegion;
    }

    function render(meta) {
      if (layer) layer.hidden = !state.region;
      if (box && state.region) {
        box.style.left = (state.region.left * 100) + "%";
        box.style.top = (state.region.top * 100) + "%";
        box.style.width = (state.region.width * 100) + "%";
        box.style.height = (state.region.height * 100) + "%";
      }
      updateStatus();
      updateBounds(meta);
      updateButtons();
    }

    function setRegion(raw, meta) {
      state.region = normalizeRegion(raw);
      state.valid = state.region ? validRegion(state.region) : false;
      render(meta);
      if (!(meta && meta.silent)) {
        onChange({ region: current(), valid: state.valid, signature: signature(state.region), source: meta && meta.source });
      }
      return current();
    }

    function reset(meta) {
      state.drag = null;
      return setRegion(null, meta || { source: "reset" });
    }

    function enable() {
      state.enabled = true;
      if (controls) controls.hidden = false;
      render(null);
    }

    function disable() {
      state.enabled = false;
      state.drag = null;
      if (controls) controls.hidden = true;
      return reset({ source: "disable", silent: true });
    }

    function choose() {
      if (!state.region) setRegion(DEFAULT_REGION, { source: "choose" });
      else render(null);
      if (box && typeof box.focus === "function") box.focus();
    }

    function cancel() {
      if (state.drag) {
        state.drag = null;
        setRegion(state.dragOrigin, { source: "cancel" });
        return;
      }
      reset({ source: "cancel" });
    }

    function ratio(event) {
      if (!stage || typeof stage.getBoundingClientRect !== "function") return { x: 0, y: 0 };
      var rect = stage.getBoundingClientRect();
      var width = rect.width || 1;
      var height = rect.height || 1;
      return {
        x: clamp((Number(event.clientX) - rect.left) / width, 0, 1),
        y: clamp((Number(event.clientY) - rect.top) / height, 0, 1)
      };
    }

    function startDrag(kind, event, extra) {
      state.dragOrigin = current();
      state.drag = { kind: kind, anchor: ratio(event) };
      Object.keys(extra || {}).forEach(function (key) { state.drag[key] = extra[key]; });
      if (settings.preventDefault !== false && typeof event.preventDefault === "function") event.preventDefault();
    }

    function onDown(event) {
      if (!state.enabled) return;
      if (event.button != null && event.button !== 0) return;
      var target = event.target;
      var handle = target && target.closest ? target.closest("[data-handle]") : null;
      if (handle) {
        startDrag("resize", event, { handle: handle.getAttribute("data-handle") });
        return;
      }
      var inside = box && target && (target === box || (box.contains && box.contains(target)));
      if (inside && state.region) {
        var point = ratio(event);
        startDrag("move", event, {
          grabX: point.x - state.region.left,
          grabY: point.y - state.region.top
        });
        return;
      }
      startDrag("draw", event);
    }

    function resized(handle, origin, point) {
      var left = origin.left;
      var top = origin.top;
      var right = origin.left + origin.width;
      var bottom = origin.top + origin.height;
      if (handle.indexOf("w") >= 0) left = clamp(point.x, 0, right - MIN_EDGE);
      if (handle.indexOf("e") >= 0) right = clamp(point.x, left + MIN_EDGE, 1);
      if (handle.indexOf("n") >= 0) top = clamp(point.y, 0, bottom - MIN_EDGE);
      if (handle.indexOf("s") >= 0) bottom = clamp(point.y, top + MIN_EDGE, 1);
      return { left: left, top: top, width: right - left, height: bottom - top };
    }

    function onMove(event) {
      if (!state.drag || !state.enabled) return;
      var drag = state.drag;
      var point = ratio(event);
      if (drag.kind === "draw") {
        setRegion(regionFromPoints(drag.anchor.x, drag.anchor.y, point.x, point.y), { source: "pointer" });
        return;
      }
      var origin = state.dragOrigin;
      if (!origin) return;
      if (drag.kind === "resize") {
        setRegion(resized(String(drag.handle || ""), origin, point), { source: "pointer" });
        return;
      }
      setRegion({
        left: clamp(point.x - drag.grabX, 0, 1 - origin.width),
        top: clamp(point.y - drag.grabY, 0, 1 - origin.height),
        width: origin.width,
        height: origin.height
      }, { source: "pointer" });
    }

    function onUp() {
      if (!state.drag) return;
      state.drag = null;
      if (state.region && !state.valid && state.region.width > 0 && state.region.height > 0) {
        updateStatus();
      }
    }

    function onKey(event) {
      if (!state.enabled) return;
      if (event.key === "Escape") {
        if (typeof event.preventDefault === "function") event.preventDefault();
        cancel();
        return;
      }
      var step = event.shiftKey ? 0.1 : 0.01;
      var dx = 0;
      var dy = 0;
      switch (event.key) {
        case "ArrowLeft": dx = -step; break;
        case "ArrowRight": dx = step; break;
        case "ArrowUp": dy = -step; break;
        case "ArrowDown": dy = step; break;
        default: return;
      }
      if (typeof event.preventDefault === "function") event.preventDefault();
      var region = state.region || DEFAULT_REGION;
      if (event.altKey) {
        setRegion({
          left: region.left,
          top: region.top,
          width: clamp(region.width + dx, MIN_EDGE, 1 - region.left),
          height: clamp(region.height + dy, MIN_EDGE, 1 - region.top)
        }, { source: "keyboard" });
        return;
      }
      setRegion({
        left: clamp(region.left + dx, 0, 1 - region.width),
        top: clamp(region.top + dy, 0, 1 - region.height),
        width: region.width,
        height: region.height
      }, { source: "keyboard" });
    }

    function readBounds() {
      var values = {};
      var missing = BOUNDS.some(function (entry) {
        var input = inputs[entry.field];
        var value = input ? Number(String(input.value).replace(",", ".")) : NaN;
        values[entry.field] = Number.isFinite(value) ? value / 100 : NaN;
        return !Number.isFinite(values[entry.field]);
      });
      return missing ? null : values;
    }

    function onBounds(field) {
      var values = readBounds();
      /* A cleared field marks the area invalid without discarding the shape the
       * user can still see; the read action stays blocked. */
      if (!values) {
        state.valid = false;
        updateStatus();
        updateButtons();
        return;
      }
      setRegion(values, { source: "bounds", element: inputs[field] });
    }

    if (stage) {
      stage.addEventListener("pointerdown", onDown);
      stage.addEventListener("pointercancel", onUp);
    }
    if (global.addEventListener) {
      global.addEventListener("pointermove", onMove);
      global.addEventListener("pointerup", onUp);
    }
    if (box) box.addEventListener("keydown", onKey);
    if (chooseButton) chooseButton.addEventListener("click", function () { choose(); });
    if (resetButton) resetButton.addEventListener("click", function () {
      reset({ source: "reset" });
      if (chooseButton && typeof chooseButton.focus === "function") chooseButton.focus();
    });
    if (readButton) readButton.addEventListener("click", function () {
      if (!state.region) {
        if (status) status.textContent = t("vision-selection-empty", "Choose an area before reading it.");
        return;
      }
      if (!state.valid) {
        updateStatus();
        return;
      }
      onRead(current());
    });
    BOUNDS.forEach(function (entry) {
      var input = inputs[entry.field];
      if (!input) return;
      input.addEventListener("input", function () { onBounds(entry.field); });
    });
    handles.forEach(function (handle) { handle.setAttribute("aria-hidden", "true"); });

    return {
      enable: enable,
      disable: disable,
      choose: choose,
      reset: reset,
      region: current,
      valid: function () { return state.valid; },
      signature: function () { return signature(state.region); }
    };
  }

  global.GBVisionSelection = {
    MIN_EDGE: MIN_EDGE,
    DEFAULT_REGION: DEFAULT_REGION,
    normalizeRegion: normalizeRegion,
    validRegion: validRegion,
    signature: signature,
    pixelRect: core.pixelRect,
    cropToCanvas: core.cropToCanvas,
    cropFile: core.cropFile,
    create: create
  };
})(window);
