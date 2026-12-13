"use strict";
(function (window) {
  var LIVE_ID = "gb-aria-live";
  var live = null;
  var pending = [];
  var batchTimer = null;
  var lastText = "";
  var lastAt = 0;

  function tr(key, fallback, params) {
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params);
      if (value != null && value !== key) return String(value);
    }
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function ensureLive() {
    if (live && live.parentNode) return live;
    live = document.getElementById(LIVE_ID);
    if (!live) {
      live = document.createElement("div");
      live.id = LIVE_ID;
      live.setAttribute("role", "status");
      live.setAttribute("aria-live", "polite");
      live.setAttribute("aria-atomic", "true");
      live.style.cssText =
        "position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);" +
        "clip-path:inset(50%);white-space:nowrap;";
      document.body.appendChild(live);
    }
    return live;
  }

  function write(text, assertive) {
    var region = ensureLive();
    region.setAttribute("aria-live", assertive ? "assertive" : "polite");
    region.textContent = "";
    window.setTimeout(function () { region.textContent = String(text); }, 30);
  }

  function flush() {
    if (batchTimer) {
      window.clearTimeout(batchTimer);
      batchTimer = null;
    }
    if (!pending.length) return;
    var messages = pending;
    pending = [];
    var text;
    if (messages.length <= 2) {
      text = messages.join(" · ");
    } else {
      text = messages.slice(0, 2).join(" · ") + " · " +
        tr("live-updates-more", "+{count} more", { count: messages.length - 2 });
    }
    lastText = text;
    lastAt = Date.now();
    write(text, false);
  }

  // #3609 — polite announcements are batched and deduplicated so a burst of
  // collaborator presence/edit events does not queue one utterance per event.
  // Real alerts pass assertive=true and are spoken immediately.
  function announce(text, assertive) {
    var value = String(text == null ? "" : text).trim();
    if (!value) return;
    if (assertive) {
      if (batchTimer) {
        window.clearTimeout(batchTimer);
        batchTimer = null;
      }
      pending = [];
      lastText = value;
      lastAt = Date.now();
      write(value, true);
      return;
    }
    var now = Date.now();
    if (value === lastText && now - lastAt < 2500) return;
    if (pending.length && pending[pending.length - 1] === value) return;
    pending.push(value);
    if (batchTimer) window.clearTimeout(batchTimer);
    batchTimer = window.setTimeout(flush, 350);
  }

  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    var wasOpen = !!(document.querySelector(".gbc-open, .gba-open, .gbv-open, .gbs-open") ||
      (window.GBCollabFollow && document.querySelector("#gb-follow-panel") &&
       document.querySelector("#gb-follow-panel").style.display === "block"));
    if (!wasOpen) return;
    if (window.GBCollabComments) window.GBCollabComments.close();
    if (window.GBCollabActivity) window.GBCollabActivity.close();
    if (window.GBCollabVersions) window.GBCollabVersions.close();
    if (window.GBCollabFollow) window.GBCollabFollow.hide();
    e.stopPropagation();
  });

  window.GBCollabA11y = {
    announce: announce,
    announceCritical: function (text) { announce(text, true); },
    flush: flush,
    ensureLive: ensureLive
  };
})(window);
