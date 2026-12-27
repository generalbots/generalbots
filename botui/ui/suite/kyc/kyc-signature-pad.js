"use strict";
/*
 * Canvas engine for the accessible KYC signature pad (#3600).
 *
 * Strokes are stored in normalised coordinates (0..1) and redrawn against the
 * current backing store, so browser zoom, device rotation, CSS scaling and the
 * 390px floating window all keep the ink under the pointer. Keyboard signing is
 * handled here too: the focused canvas has a virtual pen moved by the arrow
 * keys; Space/Enter adds a point, Escape ends the stroke and Backspace undoes.
 */
(function (global) {
  function create(canvas, options) {
    var opts = options || {};
    var state = {
      canvas: canvas,
      ctx: canvas.getContext("2d"),
      frame: canvas.parentElement,
      strokes: [],
      current: null,
      drawing: false,
      pointerId: null,
      cursor: { x: 0.5, y: 0.5 },
      focused: false,
      pointerUsed: false,
      keyboardUsed: false,
      disabled: false,
      bg: "#ffffff",
      ink: "#111111",
      resizeFrame: 0,
      observer: null
    };

    function t(key, fallback) {
      return typeof global.gbT === "function" ? global.gbT(key, fallback) : fallback;
    }

    function clamp(value) {
      if (!Number.isFinite(value)) return 0.5;
      return Math.max(0.005, Math.min(0.995, value));
    }

    function clone(strokes) {
      return (strokes || []).map(function (stroke) {
        return stroke.map(function (point) { return { x: point.x, y: point.y }; });
      });
    }

    function storedStrokes() {
      var all = clone(state.strokes);
      if (state.current && state.current.length) all.push(state.current.slice());
      return all;
    }

    function hasStrokes() {
      return state.strokes.length > 0 || !!(state.current && state.current.length > 0);
    }

    function methodKey() {
      if (state.pointerUsed && state.keyboardUsed) return "mixed";
      if (state.keyboardUsed) return "keyboard";
      return "draw";
    }

    function info() {
      return { hasStrokes: hasStrokes(), method: methodKey(), drawing: !!(state.current && state.current.length) };
    }

    function notify() {
      if (typeof opts.onChange === "function") opts.onChange(info());
    }

    function scheduleResize() {
      if (state.resizeFrame) return;
      var raf = global.requestAnimationFrame || function (fn) { return global.setTimeout(fn, 0); };
      state.resizeFrame = raf(function () {
        state.resizeFrame = 0;
        resize();
      });
    }

    function resize() {
      var rect = canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      var ratio = global.devicePixelRatio || 1;
      var width = Math.max(1, Math.round(rect.width * ratio));
      var height = Math.max(1, Math.round(rect.height * ratio));
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      var style = global.getComputedStyle ? global.getComputedStyle(canvas) : null;
      if (style) {
        if (style.backgroundColor && style.backgroundColor !== "rgba(0, 0, 0, 0)") state.bg = style.backgroundColor;
        if (style.color) state.ink = style.color;
      }
      state.ctx = canvas.getContext("2d");
      redraw();
    }

    function drawStroke(points) {
      var ctx = state.ctx;
      if (!ctx || !points || !points.length) return;
      ctx.beginPath();
      points.forEach(function (point, index) {
        var x = point.x * canvas.width;
        var y = point.y * canvas.height;
        if (index === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();
    }

    function redraw() {
      var ctx = state.ctx;
      if (!ctx) return;
      ctx.fillStyle = state.bg;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.strokeStyle = state.ink;
      ctx.lineWidth = Math.max(2, Math.round(canvas.width / 250));
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      state.strokes.forEach(drawStroke);
      if (state.current && state.current.length > 1) drawStroke(state.current);
      if (state.focused && !state.disabled) {
        ctx.beginPath();
        ctx.arc(state.cursor.x * canvas.width, state.cursor.y * canvas.height,
          Math.max(3, Math.round(canvas.width / 180)), 0, Math.PI * 2);
        ctx.fillStyle = state.ink;
        ctx.fill();
      }
    }

    function pointFromEvent(event) {
      var rect = canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return { x: 0.5, y: 0.5 };
      var clientX = event.clientX;
      var clientY = event.clientY;
      if (event.touches && event.touches.length) {
        clientX = event.touches[0].clientX;
        clientY = event.touches[0].clientY;
      } else if (event.changedTouches && event.changedTouches.length) {
        clientX = event.changedTouches[0].clientX;
        clientY = event.changedTouches[0].clientY;
      }
      return {
        x: clamp((clientX - rect.left) / rect.width),
        y: clamp((clientY - rect.top) / rect.height)
      };
    }

    function finishStroke() {
      if (state.current && state.current.length) {
        state.strokes.push(state.current);
        state.current = null;
      }
      state.drawing = false;
      state.pointerId = null;
      redraw();
      notify();
    }

    function undo() {
      if (state.disabled) return;
      if (state.current && state.current.length) state.current = null;
      else if (state.strokes.length) state.strokes.pop();
      redraw();
      notify();
    }

    function addPoint() {
      state.keyboardUsed = true;
      if (!state.current) state.current = [];
      state.current.push({ x: state.cursor.x, y: state.cursor.y });
      redraw();
      notify();
    }

    function moveCursor(dx, dy) {
      state.cursor.x = clamp(state.cursor.x + dx);
      state.cursor.y = clamp(state.cursor.y + dy);
      redraw();
    }

    function onKeyDown(event) {
      if (state.disabled) return;
      var step = event.shiftKey ? 0.04 : 0.015;
      if (event.key === "ArrowLeft") { moveCursor(-step, 0); event.preventDefault(); }
      else if (event.key === "ArrowRight") { moveCursor(step, 0); event.preventDefault(); }
      else if (event.key === "ArrowUp") { moveCursor(0, -step); event.preventDefault(); }
      else if (event.key === "ArrowDown") { moveCursor(0, step); event.preventDefault(); }
      else if (event.key === " " || event.key === "Spacebar" || event.key === "Enter") {
        if (event.shiftKey) finishStroke();
        else addPoint();
        event.preventDefault();
      } else if (event.key === "Escape") { finishStroke(); event.preventDefault(); }
      else if (event.key === "Backspace") { undo(); event.preventDefault(); }
    }

    function onPointerDown(event) {
      if (state.disabled) return;
      if (event.button != null && event.button !== 0) return;
      state.drawing = true;
      state.pointerId = event.pointerId;
      state.current = [pointFromEvent(event)];
      if (canvas.setPointerCapture) {
        try { canvas.setPointerCapture(event.pointerId); } catch (err) { /* best effort */ }
      }
      if (canvas.focus) canvas.focus();
      redraw();
      notify();
      event.preventDefault();
    }

    function onPointerMove(event) {
      if (!state.drawing || state.disabled) return;
      if (state.pointerId != null && event.pointerId != null && event.pointerId !== state.pointerId) return;
      state.current = state.current || [];
      state.current.push(pointFromEvent(event));
      redraw();
      event.preventDefault();
    }

    function onPointerUp(event) {
      if (!state.drawing) return;
      if (state.pointerId != null && event.pointerId != null && event.pointerId !== state.pointerId) return;
      state.pointerUsed = true;
      finishStroke();
      if (canvas.releasePointerCapture && event.pointerId != null) {
        try { canvas.releasePointerCapture(event.pointerId); } catch (err) { /* already released */ }
      }
      redraw();
    }

    function onPointerCancel(event) {
      if (!state.drawing) return;
      if (state.pointerId != null && event.pointerId != null && event.pointerId !== state.pointerId) return;
      state.current = null;
      state.drawing = false;
      state.pointerId = null;
      redraw();
      notify();
    }

    function setStrokes(strokes) {
      state.strokes = clone(strokes);
      state.current = null;
      state.drawing = false;
      state.pointerId = null;
      state.pointerUsed = false;
      state.keyboardUsed = false;
      redraw();
      notify();
    }

    canvas.addEventListener("pointerdown", onPointerDown);
    canvas.addEventListener("pointermove", onPointerMove);
    canvas.addEventListener("pointerup", onPointerUp);
    canvas.addEventListener("pointercancel", onPointerCancel);
    canvas.addEventListener("keydown", onKeyDown);
    canvas.addEventListener("focus", function () { state.focused = true; redraw(); });
    canvas.addEventListener("blur", function () { state.focused = false; redraw(); });

    if (global.ResizeObserver && state.frame) {
      state.observer = new global.ResizeObserver(scheduleResize);
      state.observer.observe(state.frame);
    }
    global.addEventListener("resize", scheduleResize);
    if (global.visualViewport) global.visualViewport.addEventListener("resize", scheduleResize);

    var api = {
      hasStrokes: hasStrokes,
      getStrokes: storedStrokes,
      setStrokes: setStrokes,
      undo: undo,
      finish: finishStroke,
      clear: function () {
        state.strokes = [];
        state.current = null;
        state.drawing = false;
        state.pointerId = null;
        redraw();
        notify();
      },
      focus: function () { if (canvas.focus) canvas.focus(); },
      setDisabled: function (disabled) {
        state.disabled = !!disabled;
        canvas.setAttribute("aria-disabled", state.disabled ? "true" : "false");
        redraw();
      },
      toDataURL: function () { return canvas.toDataURL("image/png"); },
      methodKey: methodKey,
      resize: function () { scheduleResize(); },
      scheduleResize: scheduleResize,
      redraw: redraw,
      instructions: function () {
        return t("kyc-signature-keyboard-help",
          "Keyboard signing: focus the pad, move with the arrow keys, press Space or Enter to add a point, Escape to end a stroke, and Backspace to undo.");
      }
    };
    scheduleResize();
    return api;
  }

  global.KYCSignaturePad = { create: create };
})(window);
