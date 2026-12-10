"use strict";

/* Boot-budget loader: injects optional modules after the first paint.

   Stated mobile target (not a measured claim): 350 KB compressed JS and
   120 KB CSS at 390px, measured by Lighthouse in #2421. This file only moves
   modules out of the parser-blocking path; it measures nothing itself. */

(function (global) {
  var COMPACT_QUERY = "(max-width: 767px)";
  var doc = global.document;

  var DEFERRED = {
    desktop: [
      "/suite/js/screensavers.js?v=2",
      "/suite/js/snap-assist.js?v=1",
      "/suite/js/virtual-desktops.js?v=1",
      "/suite/js/control-center.js?v=1",
      "/suite/js/lock-screen.js?v=5",
      "/suite/js/power-menu.js?v=3",
      "/suite/js/restarting-screen.js?v=1",
      "/suite/js/os-recovery.js?v=4",
      "/suite/js/screen-capture-guard.js?v=1",
      "/suite/js/network-security.js?v=2",
      "/suite/js/a11y-controls.js?v=2",
      "/suite/js/os-first-run.js?v=3",
      "/suite/js/spotlight.js?v=1"
    ],
    chat: [
      "/suite/js/vendor/chart.umd.min.js",
      "/suite/chat/chat-artifacts.js?v=5",
      "/suite/chat/chat-live-artifact-svg.js?v=10",
      "/suite/chat/chat-artifact-overlay.js?v=1",
      "/suite/chat/chat-live-artifact.js?v=13",
      "/suite/chat/modules/20_tabs.js?v=10",
      "/suite/chat/modules/20_tabs_render.js?v=10",
      "/suite/chat/modules/21_tabs_events.js?v=10",
      "/suite/chat/modules/21_tabs_events_boot.js?v=10",
      "/suite/chat/modules/multichat/01_state.js?v=64",
      "/suite/chat/modules/multichat/02_dom.js?v=68",
      "/suite/chat/modules/multichat/03_tabs.js?v=64",
      "/suite/chat/modules/multichat/04_socket.js?v=65",
      "/suite/chat/modules/multichat/05_send.js?v=65",
      "/suite/chat/modules/multichat/06_events.js?v=65",
      "/suite/chat/modules/multichat/07_boot.js?v=66",
      "/suite/chat/modules/vm_attachments/01_state_mime.js?v=23",
      "/suite/chat/modules/vm_attachments/02_links.js?v=23",
      "/suite/chat/modules/vm_attachments/03_preview.js?v=24",
      "/suite/chat/modules/vm_attachments/04_bind.js?v=24",
      "/suite/chat/modules/vm_attachments/05_folder.js?v=25",
      "/suite/chat/modules/vm_attachments/05a_external_save.js?v=1",
      "/suite/chat/modules/vm_attachments/06_hydrate.js?v=24",
      "/suite/chat/modules/71_run_timeline.js?v=11",
      "/suite/chat/modules/71_run_timeline_rows.js?v=11",
      "/suite/chat/modules/71_run_timeline_frames.js?v=12",
      "/suite/chat/modules/72_surface_renderer.js?v=4",
      "/suite/chat/modules/72_surface_connect_steps.js?v=1",
      "/suite/chat/modules/72_surface_forms.js?v=7",
      "/suite/chat/modules/72_surface_connect.js?v=1",
      "/suite/chat/modules/72_surface_cards.js?v=6",
      "/suite/chat/modules/74_viz.js?v=1",
      "/suite/chat/modules/73_app_frame.js?v=8",
      "/suite/chat/modules/74_subagents.js?v=1",
      "/suite/chat/modules/76_voice.js?v=5",
      "/suite/chat/modules/76_voice_duplex_audio.js?v=1",
      "/suite/chat/modules/76_voice_duplex_a.js?v=3",
      "/suite/chat/modules/76_voice_duplex_b.js?v=3",
      "/suite/chat/modules/77_camera_preview.js?v=1",
      "/suite/chat/modules/77_camera.js?v=3",
      "/suite/chat/modules/78_voice_mode.js?v=4"
    ]
  };

  /* #3296 — the chat page also carries shared app modules (Related links, the
     goal picker, the Drive upload decorator) and their two stylesheets. They
     are only needed once the person opens a picker or panel, so they load after
     the first paint in every viewport instead of blocking the chat boot graph.
     Nothing here is desktop-only, hence a separate list from DEFERRED. */
  var LATE = {
    desktop: [],
    chat: [
      "/suite/chat/chat-drive-upload.js?v=3",
      "/suite/links/links.js?v=1",
      "/suite/goals/modules/10_goal_picker_model.js?v=1",
      "/suite/goals/modules/11_goal_picker_dom.js?v=1",
      "/suite/goals/modules/12_goal_picker_surfaces.js?v=1"
    ]
  };

  var LATE_CSS = {
    desktop: [],
    chat: [
      "/suite/links/links.css?v=1",
      "/suite/goals/goal-picker.css?v=1"
    ]
  };

  var POST_INIT = {
    desktop: [
      function () {
        if (global.GBSnapAssist && typeof global.GBSnapAssist.init === "function") {
          global.GBSnapAssist.init();
        }
      },
      function () {
        if (global.VirtualDesktops && typeof global.VirtualDesktops.init === "function") {
          global.VirtualDesktops.init(doc.getElementById("desktop-content"));
        }
      },
      function () {
        if (global.GBOSLock && !global.GBOSLock.isOsEdition()) return;
        if (global.ControlCenter && typeof global.ControlCenter.init === "function") {
          global.ControlCenter.init();
        }
      },
      function () {
        if (global.GBOSLock && !global.GBOSLock.isOsEdition()) return;
        if (global.LockScreen && typeof global.LockScreen.init === "function") {
          global.LockScreen.init();
        }
      },
      function () {
        if (global.Spotlight && typeof global.Spotlight.init === "function") {
          global.Spotlight.init();
        }
      }
    ],
    chat: []
  };

  var COMPACT_TARGETS = {
    desktop: ["#trayLock"],
    chat: ["#cameraBtn", "#voiceBtn", "#voiceDuplexBtn"]
  };

  var state = {
    desktop: { injected: false, ready: false },
    chat: { injected: false, ready: false }
  };

  function isCompact() {
    return !!(global.matchMedia && global.matchMedia(COMPACT_QUERY).matches);
  }

  function afterFirstPaint(callback) {
    if (typeof global.requestAnimationFrame === "function") {
      global.requestAnimationFrame(function () {
        global.requestAnimationFrame(callback);
      });
    } else {
      global.setTimeout(callback, 0);
    }
  }

  function gate(selector) {
    var nodes = doc.querySelectorAll(selector);
    for (var i = 0; i < nodes.length; i++) {
      var el = nodes[i];
      if (el.getAttribute("data-gb-boot-gated") === "1") continue;
      el.setAttribute("data-gb-boot-gated", "1");
      el.setAttribute("aria-disabled", "true");
      if ("disabled" in el) el.disabled = true;
      el.style.opacity = "0.45";
      el.style.cursor = "not-allowed";
    }
  }

  function applyCompactAffordances(scope) {
    if (!isCompact()) return;
    var selectors = COMPACT_TARGETS[scope] || [];
    for (var i = 0; i < selectors.length; i++) gate(selectors[i]);
  }

  function announce(scope, mode) {
    try {
      doc.documentElement.setAttribute("data-gb-boot-budget", scope + ":" + mode);
      global.dispatchEvent(new global.CustomEvent("gb-boot-budget-ready", {
        detail: { scope: scope, mode: mode }
      }));
    } catch (e) {
    }
  }

  function runPostInit(scope) {
    var actions = POST_INIT[scope] || [];
    for (var i = 0; i < actions.length; i++) {
      try {
        actions[i]();
      } catch (e) {
        if (global.console && global.console.warn) {
          global.console.warn("[boot-budget] post-init failed for " + scope, e);
        }
      }
    }
    state[scope].ready = true;
    announce(scope, "deferred");
  }

  function injectInOrder(urls, scope) {
    loadInOrder(urls, function () { runPostInit(scope); });
  }

  function loadInOrder(urls, done) {
    var index = 0;

    function next() {
      if (index >= urls.length) {
        done();
        return;
      }
      var url = urls[index++];
      var el = doc.createElement("script");
      el.src = url;
      el.async = false;
      el.onload = next;
      el.onerror = function () {
        if (global.console && global.console.warn) {
          global.console.warn("[boot-budget] optional module failed to load: " + url);
        }
        next();
      };
      (doc.head || doc.body).appendChild(el);
    }

    next();
  }

  function injectStyles(urls) {
    for (var i = 0; i < urls.length; i++) {
      if (doc.querySelector('link[data-gb-late-css="' + urls[i] + '"]')) continue;
      var el = doc.createElement("link");
      el.rel = "stylesheet";
      el.href = urls[i];
      el.setAttribute("data-gb-late-css", urls[i]);
      (doc.head || doc.body).appendChild(el);
    }
  }

  function injectLate(scope) {
    injectStyles(LATE_CSS[scope] || []);
    loadInOrder(LATE[scope] || [], function () {});
  }

  function onReady(scope) {
    applyCompactAffordances(scope);
    if (isCompact()) {
      state[scope].ready = true;
      injectLate(scope);
      announce(scope, "compact");
      return;
    }
    if (state[scope].injected) return;
    state[scope].injected = true;
    afterFirstPaint(function () {
      injectLate(scope);
      injectInOrder(DEFERRED[scope] || [], scope);
    });
  }

  var SECURITY_NOTICES_SRC = "/suite/js/import-security-notices.js?v=1";

  function ensureImportSecurityNotices() {
    var existing = doc.querySelector('script[src^="/suite/js/import-security-notices.js"]');
    if (existing) return;
    var el = doc.createElement("script");
    el.src = SECURITY_NOTICES_SRC;
    (doc.head || doc.body).appendChild(el);
  }

  function init(scope) {
    if (!state[scope] || !doc) return;
    ensureImportSecurityNotices();
    if (doc.readyState === "loading") {
      doc.addEventListener("DOMContentLoaded", function () {
        onReady(scope);
      }, { once: true });
    } else {
      onReady(scope);
    }
  }

  function hookChatSwap() {
    if (!doc.body || !global.htmx) {
      if (doc.readyState !== "loading") return;
      doc.addEventListener("DOMContentLoaded", hookChatSwap, { once: true });
      return;
    }
    doc.body.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      var fragment = target && target.querySelector
        ? target.querySelector("#chat-app")
        : null;
      if (fragment || (target && target.id === "chat-app")) init("chat");
    });
  }

  global.GBBootBudget = {
    init: init,
    isCompact: isCompact,
    deferred: DEFERRED,
    late: LATE,
    lateStyles: LATE_CSS,
    ensureImportSecurityNotices: ensureImportSecurityNotices
  };

  hookChatSwap();
})(window);
