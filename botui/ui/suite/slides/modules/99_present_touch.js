"use strict";
(function (window, document) {
  var D = window.GBSlidesDelivery;
  if (!D) return;

  var ID = "gb-touch-present";
  var overlay = null;
  var stage = null;
  var counter = null;
  var index = 0;
  var RERENDER_MS = 260;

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

  function render() {
    if (!overlay) return;
    var count = Math.max(1, D.slideCount());
    index = Math.max(0, Math.min(count - 1, index));
    var canvas = document.getElementById("slide-canvas");
    stage.textContent = "";
    if (canvas) {
      var clone = canvas.cloneNode(true);
      clone.removeAttribute("id");
      clone.style.width = "960px";
      clone.style.height = "540px";
      clone.style.transformOrigin = "top left";
      clone.style.pointerEvents = "none";
      var box = stage.getBoundingClientRect();
      var scale = box.width > 0 && box.height > 0
        ? Math.min(box.width / 960, box.height / 540) : 1;
      if (!isFinite(scale) || scale <= 0) scale = 1;
      clone.style.transform = "scale(" + scale + ")";
      stage.appendChild(clone);
    }
    if (counter) counter.textContent = (index + 1) + " / " + count;
  }

  function go(delta) {
    var count = Math.max(1, D.slideCount());
    var next = Math.max(0, Math.min(count - 1, index + delta));
    if (next === index) return;
    index = next;
    D.jump(index);
    window.setTimeout(render, RERENDER_MS);
  }

  function build() {
    overlay = document.createElement("div");
    overlay.id = ID;
    overlay.setAttribute("role", "dialog");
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
    stage.style.cssText = "flex:1;min-height:0;display:flex;align-items:center;justify-content:center;" +
      "overflow:hidden;padding:8px;box-sizing:border-box;";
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
      if (e.target.closest && e.target.closest("button")) return;
      sx = e.clientX; sy = e.clientY; moved = false;
    });
    overlay.addEventListener("pointermove", function (e) {
      if (Math.abs(e.clientX - sx) > 12 || Math.abs(e.clientY - sy) > 12) moved = true;
    });
    overlay.addEventListener("pointerup", function (e) {
      if (e.target.closest && e.target.closest("button")) return;
      var dx = e.clientX - sx;
      var dy = e.clientY - sy;
      if (Math.abs(dx) >= 48 && Math.abs(dx) > Math.abs(dy)) {
        go(dx < 0 ? 1 : -1);
      } else if (!moved) {
        go(e.clientX > window.innerWidth / 2 ? 1 : -1);
      }
    });

    document.body.appendChild(overlay);
  }

  function open(startIndex) {
    if (!overlay) build();
    index = typeof startIndex === "number" ? startIndex : D.currentSlide();
    overlay.style.display = "flex";
    render();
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
    } else if (document.documentElement.requestFullscreen && !document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(function () {   });
    }
  }

  function close() {
    if (window.GBInputMode && window.GBInputMode.isActive("slides-touch-present")) {
      window.GBInputMode.exit("slides-touch-present", { reason: "api" });
      return;
    }
    if (overlay) overlay.style.display = "none";
    if (document.fullscreenElement && document.exitFullscreen) {
      document.exitFullscreen().catch(function () {   });
    }
  }

  document.addEventListener("click", function (e) {
    var b = e.target && e.target.closest && e.target.closest("#presenter-panel button");
    if (b && /Iniciar/i.test(b.textContent || "")) {
      window.setTimeout(function () { open(D.currentSlide()); }, 300);
    }
  }, true);

  document.addEventListener("keydown", function (e) {
    if (e.key === "F5") { e.preventDefault(); open(D.currentSlide()); }
    else if (e.key === "Escape" && overlay && overlay.style.display === "flex") close();
  });

  window.GBTouchPresent = { open: open, close: close, go: go };
})(window, document);
