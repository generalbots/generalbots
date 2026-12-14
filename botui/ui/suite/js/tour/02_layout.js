(function (window, document) {
  "use strict";

  /*
   * Spotlight and callout placement (#3606, split from 02_overlay.js).
   *
   * The callout follows a visible control in the active window. On a narrow
   * viewport it becomes a bottom sheet instead of a 360px card that the
   * clamping would otherwise squeeze against the target. When the target is
   * removed — a dynamic panel changed, a row collapsed — the tour asks the
   * overlay to re-validate the current step instead of leaving the callout
   * pointing at a detached node.
   */
  var T = window.__GBTour;
  if (!T) return;

  var R = T.runtime;

  function reducedMotion() {
    return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  }

  function scrollToTarget(target) {
    try {
      target.scrollIntoView({
        block: "center",
        inline: "center",
        behavior: reducedMotion() ? "auto" : "smooth",
      });
    } catch (e) {
      try {
        target.scrollIntoView();
      } catch (ignore) {
      }
    }
  }

  function schedulePosition() {
    if (R.positionScheduled) return;
    R.positionScheduled = true;
    window.requestAnimationFrame(function () {
      R.positionScheduled = false;
      position();
    });
  }

  function targetGone(target) {
    if (!target) return true;
    if (!document.documentElement.contains(target)) return true;
    if (target.hidden === true) return true;
    if (target.getAttribute && target.getAttribute("hidden") !== null) return true;
    if (target.disabled === true) return true;
    if (target.getAttribute && target.getAttribute("aria-disabled") === "true") return true;
    return false;
  }

  function narrowViewport() {
    return window.innerWidth <= 560;
  }

  function placeSheet(callout, cardHeight) {
    callout.classList.add("gb-tour-callout--sheet");
    callout.classList.remove("gb-tour-callout--above");
    callout.classList.remove("gb-tour-callout--center");
    callout.style.left = "12px";
    callout.style.width = Math.max(window.innerWidth - 24, 16) + "px";
    callout.style.top = Math.max(window.innerHeight - cardHeight - 12, 12) + "px";
    callout.style.visibility = "visible";
  }

  function position() {
    if (!R.state || !R.layer || !R.state.currentTarget || !R.layer.spotlight || !R.layer.callout) return;
    var target = R.state.currentTarget;
    if (targetGone(target)) {
      if (typeof T.revalidate === "function") T.revalidate();
      return;
    }
    var rect = target.getBoundingClientRect();
    var pad = 8;
    var width = Math.max(rect.width, 16);
    var height = Math.max(rect.height, 16);

    var spotlight = R.layer.spotlight;
    spotlight.style.top = Math.max(rect.top - pad, 0) + "px";
    spotlight.style.left = Math.max(rect.left - pad, 0) + "px";
    spotlight.style.width = Math.min(width + pad * 2, window.innerWidth) + "px";
    spotlight.style.height = Math.min(height + pad * 2, window.innerHeight) + "px";

    var callout = R.layer.callout;
    var step = R.state.def.steps[R.state.index] || {};
    var preference = step.placement || "below";
    var margin = 16;
    var gap = 14;
    callout.style.visibility = "hidden";
    var cardWidth = callout.offsetWidth;
    var cardHeight = callout.offsetHeight;

    if (narrowViewport()) {
      placeSheet(callout, cardHeight);
      return;
    }
    callout.classList.remove("gb-tour-callout--sheet");

    var left = rect.left + rect.width / 2 - cardWidth / 2;
    var top = rect.bottom + gap;
    var placement = "below";

    if (preference === "right" && rect.right + gap + cardWidth <= window.innerWidth - margin) {
      left = rect.right + gap;
      top = rect.top + rect.height / 2 - cardHeight / 2;
      placement = "right";
    } else if (preference === "above" && rect.top - cardHeight - gap >= margin) {
      top = rect.top - cardHeight - gap;
      placement = "above";
    }

    if (top + cardHeight > window.innerHeight - margin && placement !== "above") {
      top = rect.top - cardHeight - gap;
      placement = "above";
    }
    left = Math.max(margin, Math.min(window.innerWidth - cardWidth - margin, left));
    if (top < margin) {
      top = margin;
      placement = "center";
    }

    callout.style.left = left + "px";
    callout.style.top = top + "px";
    callout.style.visibility = "visible";
    callout.classList.toggle("gb-tour-callout--above", placement === "above");
    callout.classList.toggle("gb-tour-callout--center", placement === "center");
  }

  T.position = position;
  T.schedulePosition = schedulePosition;
  T.scrollToTarget = scrollToTarget;
})(window, document);
