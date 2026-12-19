"use strict";
(function (window, document) {
  var D = window.GBSlidesDelivery;
  if (!D) return;

  var ID = "gb-touch-present";
  var overlay = null;
  var stage = null;
  var counter = null;
  var current = null;
  var pendingToken = 0;
  var pendingTarget = null;
  var lastFocus = null;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function button(labelKey, fallback, onClick, bg, fg) {
    var b = document.createElement("button");
    b.type = "button";
    b.textContent = t(labelKey, fallback);
    b.setAttribute("aria-label", t(labelKey, fallback));
    b.style.cssText = "min-width:44px;min-height:44px;padding:0 18px;border:0;border-radius:8px;" +
      "background:" + (bg || "var(--id-fill)") + ";color:" + (fg || "var(--id-ink)") +
      ";font-size:var(--id-text-base);font-weight:600;cursor:pointer;touch-action:manipulation;";
    b.addEventListener("click", function (e) { e.stopPropagation(); onClick(); });
    return b;
  }

  function isVisible() {
    return !!(overlay && overlay.style.display === "flex");
  }

  function paintCounter() {
    if (!counter) return;
    var count = Math.max(1, D.slideCount());
    var index = current ? current.index : Math.max(0, Math.min(count - 1, D.currentSlide()));
    counter.textContent = (index + 1) + " / " + count;
    if (current) counter.setAttribute("data-slide-key", current.key);
  }

  function render(info) {
    if (!overlay) return false;
    if (info && D.deck && info.deck && info.deck !== D.deck()) return false;
    if (info && info.revision && String(info.revision) !== D.revision()) return false;
    var painted = D.renderScene(stage, info || current, { info: info || current });
    if (painted) {
      current = info || current;
      paintCounter();
    } else if (!current && info) {
      // Keep the last good scene/counter when the scene cannot be resolved.
      return false;
    }
    return painted;
  }

  function preloadAdjacent(info) {
    if (!info) return;
    [-1, 1].forEach(function (delta) {
      var index = info.index + delta;
      if (index < 0 || index >= D.slideCount()) return;
      var target = D.resolveSlide(index);
      if (target) D.preloadScene(target);
    });
  }

  function commit(info, token, deck, revision) {
    if (token !== pendingToken) return false;
    if (!info || D.deck() !== deck || D.revision() !== revision) return false;
    if (pendingTarget) {
      var keyMismatch = pendingTarget.key && info.key && info.key !== pendingTarget.key &&
        D.slideKey(info.index) !== pendingTarget.key;
      if (info.index !== pendingTarget.index || keyMismatch) {
        pendingTarget = null;
        return false;
      }
    }
    if (!render(info)) {
      var visualToken = pendingToken;
      D.preloadScene(info, function (ok) {
        if (!ok || visualToken !== pendingToken || !isVisible()) return;
        if (D.deck() !== deck || D.revision() !== revision) return;
        if (pendingTarget && (info.index !== pendingTarget.index ||
            (pendingTarget.key && info.key && info.key !== pendingTarget.key &&
              D.slideKey(info.index) !== pendingTarget.key))) return;
        if (render(info)) {
          pendingTarget = null;
          preloadAdjacent(info);
        }
      });
      return false;
    }
    pendingTarget = null;
    preloadAdjacent(info);
    return true;
  }

  function navigate(target) {
    var info = D.resolveSlide(target);
    if (!info) return Promise.resolve(null);
    var token = (pendingToken += 1);
    var deck = D.deck();
    var revision = D.revision();
    pendingTarget = info;
    if (typeof D.jump === "function" && !D.jump(info)) {
      pendingTarget = null;
      return Promise.resolve(null);
    }
    return D.waitForSlide(info, {
      timeout: 1500,
      revision: revision,
      strictRevision: true,
      isCancelled: function () { return token !== pendingToken; }
    }).then(function (resolved) {
      if (token !== pendingToken) return null;
      if (!resolved || D.deck() !== deck || D.revision() !== revision) {
        if (pendingTarget === info) pendingTarget = null;
        return null;
      }
      if (!commit(resolved, token, deck, revision)) return null;
      return resolved;
    });
  }

  function go(delta) {
    var base = current;
    if (!base || (D.deck && base.deck && base.deck !== D.deck()) ||
        (base.revision && String(base.revision) !== D.revision())) {
      base = D.resolveSlide(D.currentSlide());
    }
    if (!base) return false;
    var count = Math.max(1, D.slideCount());
    var targetIndex;
    if (D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive()) {
      targetIndex = delta > 0 ? D.customShows.nextIndex(base.index) : D.customShows.prevIndex(base.index);
    } else {
      targetIndex = Math.max(0, Math.min(count - 1, base.index + delta));
    }
    if (targetIndex === base.index) return false;
    var target = D.resolveSlide(targetIndex);
    if (!target) return false;
    navigate(target);
    return true;
  }

  function goTo(target) {
    var info = D.resolveSlide(target);
    if (!info) return false;
    if (current && current.index === info.index && current.key === info.key &&
        (!D.deck || !current.deck || current.deck === D.deck()) &&
        (!current.revision || String(current.revision) === D.revision())) return true;
    return !!navigate(info);
  }

  function onKeyDown(event) {
    if (!isVisible() || !event) return;
    var node = event.target;
    var tag = node && node.tagName ? String(node.tagName).toUpperCase() : "";
    if (node && (node.isContentEditable || tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT")) {
      if (event.key !== "Escape") return;
    }
    var key = event.key;
    if (key === "Escape") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      close();
    } else if (key === "ArrowRight" || key === "PageDown" || key === " " || key === "MediaTrackNext") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      go(1);
    } else if (key === "ArrowLeft" || key === "PageUp" || key === "Backspace" || key === "MediaTrackPrevious") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      go(-1);
    } else if (key === "Home") {
      if (event.preventDefault) event.preventDefault();
      goTo(0);
    } else if (key === "End") {
      if (event.preventDefault) event.preventDefault();
      goTo(Math.max(0, D.slideCount() - 1));
    }
  }

  function build() {
    overlay = document.createElement("div");
    overlay.id = ID;
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", t("slides-delivery-console-current", "Presentation"));
    overlay.style.cssText = "position:fixed;inset:0;z-index:var(--z-blocker,9999);background:var(--id-surface-solid);" +
      "display:none;flex-direction:column;color:var(--id-ink);touch-action:none;";

    var bar = document.createElement("div");
    bar.style.cssText = "display:flex;align-items:center;justify-content:space-between;" +
      "gap:12px;padding:8px 12px;min-height:60px;background:var(--id-surface-alt);box-sizing:border-box;";
    counter = document.createElement("span");
    counter.setAttribute("role", "status");
    counter.setAttribute("aria-live", "polite");
    counter.style.cssText = "font-size:var(--id-text-base);font-weight:600;color:var(--id-text);";
    bar.appendChild(counter);
    bar.appendChild(button("input-mode-release-keyboard", "Release keyboard", function () {
      if (window.GBInputMode) window.GBInputMode.releaseKeyboard();
    }));
    bar.appendChild(button("action-close", "Close", close, "var(--id-danger-soft)", "var(--id-danger-text)"));
    overlay.appendChild(bar);

    stage = document.createElement("div");
    stage.className = "sd-present-touch-stage";
    stage.style.cssText = "flex:1;min-height:0;display:flex;align-items:center;justify-content:center;" +
      "overflow:hidden;padding:8px;box-sizing:border-box;position:relative;";
    overlay.appendChild(stage);

    var nav = document.createElement("div");
    nav.style.cssText = "display:flex;align-items:center;justify-content:space-between;" +
      "gap:12px;padding:8px 12px;min-height:60px;background:var(--id-surface-alt);box-sizing:border-box;";
    nav.appendChild(button("action-back", "Back", function () { go(-1); }, "var(--id-fill)", "var(--id-ink)"));
    nav.appendChild(button("action-next", "Next", function () { go(1); },
      "var(--id-accent)", "var(--id-on-accent)"));
    overlay.appendChild(nav);

    var sx = 0, sy = 0, moved = false;
    overlay.addEventListener("pointerdown", function (e) {
      if (e.target && e.target.closest && e.target.closest("button")) return;
      sx = e.clientX; sy = e.clientY; moved = false;
    });
    overlay.addEventListener("pointermove", function (e) {
      if (Math.abs(e.clientX - sx) > 12 || Math.abs(e.clientY - sy) > 12) moved = true;
    });
    overlay.addEventListener("pointerup", function (e) {
      if (e.target && e.target.closest && e.target.closest("button")) return;
      var dx = e.clientX - sx;
      var dy = e.clientY - sy;
      if (Math.abs(dx) >= 48 && Math.abs(dx) > Math.abs(dy)) {
        go(dx < 0 ? 1 : -1);
      } else if (!moved) {
        go(e.clientX > (window.innerWidth || 0) / 2 ? 1 : -1);
      }
    });

    document.body.appendChild(overlay);
  }

  function open(startIndex, options) {
    options = options || {};
    if (!overlay) build();
    lastFocus = document.activeElement;
    pendingToken += 1;
    pendingTarget = null;
    current = D.resolveSlide(D.currentSlide());
    if (!current) current = D.resolveSlide(typeof startIndex === "number" ? startIndex : 0);
    overlay.style.display = "flex";
    if (current) render(current);
    else paintCounter();
    var target;
    if (typeof startIndex === "string") target = D.resolveSlide(startIndex);
    else if (typeof startIndex === "number") target = D.resolveSlide(startIndex);
    else if (options.key) target = D.resolveSlide(options.key);
    else target = D.resolveSlide(D.currentSlide());
    if (target && (!current || target.index !== current.index || target.key !== current.key)) {
      navigate(target);
    }
    if (window.GBInputMode) {
      window.GBInputMode.enter({
        name: "slides-touch-present",
        labelKey: "docs-presenting",
        labelFallback: "Presenting",
        destination: window.gbT ? window.gbT("slides-input-destination", "the slide presentation")
          : "the slide presentation",
        keyboard: true,
        escape: true,
        bar: false,
        fullscreen: true,
        fullscreenElement: document.documentElement,
        exitOnFullscreenLoss: true,
        exitLabelKey: "slides-present-exit",
        exitFallback: "Exit presentation",
        onReleaseKeyboard: function () {
          if (counter) {
            counter.textContent = t("input-mode-keyboard-released",
              "Keyboard released. Click the surface to send input again.");
          }
        },
        onExit: close
      });
    } else if (document.documentElement && document.documentElement.requestFullscreen &&
        !document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(function () { /* optional */ });
    }
    return target;
  }

  function close() {
    pendingToken += 1;
    pendingTarget = null;
    if (overlay) overlay.style.display = "none";
    if (window.GBInputMode && window.GBInputMode.isActive("slides-touch-present")) {
      window.GBInputMode.exit("slides-touch-present", { reason: "api" });
    }
    if (document.fullscreenElement && document.exitFullscreen) {
      document.exitFullscreen().catch(function () { /* optional */ });
    }
    if (lastFocus && typeof lastFocus.focus === "function") lastFocus.focus();
    lastFocus = null;
  }

  function redraw() {
    if (!isVisible() || !current) return;
    render(current);
  }

  document.addEventListener("click", function (e) {
    var b = e.target && e.target.closest && e.target.closest("#presenter-panel button");
    if (b && /Iniciar/i.test(b.textContent || "")) {
      window.setTimeout(function () { open(D.currentSlide()); }, 300);
    }
  }, true);

  document.addEventListener("keydown", function (e) {
    // #4202 — keyboard navigation belongs to the visible presentation. The
    // slides shell owns F5/Shift+F5 so one shortcut opens one show, never a
    // second overlay on top of the presenter view.
    if (isVisible()) onKeyDown(e);
  });
  if (window.addEventListener) {
    window.addEventListener("resize", redraw);
    window.addEventListener("orientationchange", function () {
      window.setTimeout(redraw, 120);
    });
  }

  window.GBTouchPresent = {
    open: open,
    close: close,
    go: go,
    goTo: goTo,
    render: function () { return redraw(); },
    current: function () { return current; },
    isOpen: isVisible
  };
})(window, document);
