"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var bound = false;
  var observersBound = false;
  var P = {
    active: false, root: null, audience: null, dock: null, summaryNode: null,
    previewCurrent: null, previewNext: null, currentLabel: null, nextLabel: null,
    counterNode: null, timerNode: null, countdownNode: null, notesNode: null,
    notesSize: null, current: null, good: null, pending: null, pendingToken: 0,
    notesToken: 0, notesController: null, previousFocus: null, timerTicker: null,
    timerStart: 0, deck: "", revision: "", summary: null, staticFallback: false, pointer: null,
    loadingKey: "", audienceWindow: null, audienceMode: "single-screen", audienceStatus: null,
    focusToken: 0, backgroundHidden: []
  };
  function byId(id) {
    return document.getElementById ? document.getElementById(id) : null;
  }
  function usableFocusTarget(node) {
    if (!node || node === document.body || node === document.documentElement) return false;
    if (typeof node.focus !== "function") return false;
    if (typeof node.isConnected === "boolean" && !node.isConnected) return false;
    if (node.disabled === true) return false;
    return true;
  }
  function addFocusCandidate(list, node) {
    if (node && list.indexOf(node) < 0) list.push(node);
  }
  function resolveReturnFocus(options) {
    var list = [];
    if (options) {
      addFocusCandidate(list, options.returnFocus);
      addFocusCandidate(list, options.invoker);
    }
    var active = document.activeElement;
    if (active && !(P.root && typeof P.root.contains === "function" &&
        P.root.contains(active))) {
      addFocusCandidate(list, active);
    }
    addFocusCandidate(list, byId("presenterBtn"));
    addFocusCandidate(list, byId("slidesPresentBtn"));
    addFocusCandidate(list, byId("slDeliveryToolsBtn"));
    for (var i = 0; i < list.length; i += 1) {
      if (usableFocusTarget(list[i])) return list[i];
    }
    return null;
  }
  function restoreFocusNow(preferred) {
    var list = [];
    addFocusCandidate(list, preferred);
    addFocusCandidate(list, byId("presenterBtn"));
    addFocusCandidate(list, byId("slidesPresentBtn"));
    addFocusCandidate(list, byId("slDeliveryToolsBtn"));
    for (var i = 0; i < list.length; i += 1) {
      var candidate = list[i];
      if (!usableFocusTarget(candidate)) continue;
      if (document.activeElement === candidate) return candidate;
      try { candidate.focus(); } catch (error) { continue; }
      if (document.activeElement === candidate) return candidate;
    }
    return null;
  }
  function activeNeedsFocusRestore() {
    var active = document.activeElement;
    if (!active || active === document.body || active === document.documentElement) return true;
    if (P.root && typeof P.root.contains === "function" && P.root.contains(active)) return true;
    return false;
  }
  // #4186 — present mode is a modal dialog: keep the editor behind it out of
  // the tab order/accessibility tree until the show exits.
  function hideBackground(root) {
    restoreBackground();
    var body = document.body;
    if (!body || !body.children || typeof Array.prototype.slice !== "function") return;
    Array.prototype.slice.call(body.children).forEach(function (node) {
      if (!node || node === root || !node.tagName) return;
      var tag = String(node.tagName).toUpperCase();
      if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK" || tag === "TEMPLATE") return;
      var entry = {
        node: node,
        ariaHidden: node.getAttribute ? node.getAttribute("aria-hidden") : null,
        inert: node.getAttribute ? node.getAttribute("inert") : null
      };
      if (node.setAttribute) {
        node.setAttribute("aria-hidden", "true");
        node.setAttribute("inert", "");
      }
      P.backgroundHidden.push(entry);
    });
  }
  function restoreBackground() {
    if (!P.backgroundHidden || !P.backgroundHidden.length) {
      P.backgroundHidden = [];
      return;
    }
    P.backgroundHidden.forEach(function (entry) {
      var node = entry && entry.node;
      if (!node || !node.setAttribute) return;
      if (entry.ariaHidden === null) {
        if (node.removeAttribute) node.removeAttribute("aria-hidden");
      } else node.setAttribute("aria-hidden", entry.ariaHidden);
      if (entry.inert === null) {
        if (node.removeAttribute) node.removeAttribute("inert");
      } else node.setAttribute("inert", entry.inert);
    });
    P.backgroundHidden = [];
  }
  function focusPresenterDialog(presenterMode) {
    if (!P.root) return;
    if (presenterMode && P.dock && D.presenterInput &&
        typeof D.presenterInput.focusables === "function") {
      var order = D.presenterInput.focusables(P.dock);
      if (order.length && typeof order[0].focus === "function") {
        try { order[0].focus(); } catch (error) { /* optional */ }
        if (document.activeElement === order[0]) return;
      }
    }
    if (typeof P.root.focus === "function") {
      try { P.root.focus(); } catch (error) { /* optional */ }
    }
  }
  function focusStillValid(token) {
    return token === P.focusToken && !P.active;
  }
  function scheduleFocusRestore(preferred, token) {
    function retry() {
      if (!focusStillValid(token)) return;
      if (!activeNeedsFocusRestore()) return;
      restoreFocusNow(preferred);
    }
    restoreFocusNow(preferred);
    if (typeof window.setTimeout === "function") {
      [0, 60, 200].forEach(function (delay) {
        window.setTimeout(retry, delay);
      });
    }
    if (typeof window.requestAnimationFrame === "function") {
      try { window.requestAnimationFrame(retry); } catch (error) { /* optional */ }
    }
  }
  function restoreAfterFullscreen(preferred, token) {
    var done = false;
    var fallbackTimer = null;
    function cleanup() {
      if (document.removeEventListener) {
        document.removeEventListener("fullscreenchange", onFullscreenChange, true);
      }
    }
    function finish() {
      if (done) return;
      done = true;
      cleanup();
      if (fallbackTimer !== null && typeof window.clearTimeout === "function") {
        try { window.clearTimeout(fallbackTimer); } catch (error) { /* optional */ }
      }
      if (!focusStillValid(token)) return;
      scheduleFocusRestore(preferred, token);
    }
    function onFullscreenChange() {
      if (!document.fullscreenElement) finish();
    }
    if (document.addEventListener) {
      document.addEventListener("fullscreenchange", onFullscreenChange, true);
    }
    var request = null;
    try {
      request = document.exitFullscreen();
    } catch (error) {
      request = null;
    }
    if (request && typeof request.then === "function") {
      request.then(finish, finish);
    }
    if (!done && typeof window.setTimeout === "function") {
      fallbackTimer = window.setTimeout(finish, 400);
    } else if (!request && !done) {
      finish();
    }
  }
  function audienceWindowOpen() {
    try {
      if (typeof window.open !== "function") return null;
      return window.open("", "gb-slides-audience",
        "popup=yes,width=960,height=540,menubar=no,toolbar=no,location=no,status=no");
    } catch (error) { return null; }
  }
  function audienceWindowBuild(win) {
    if (!win || !win.document) return null;
    try {
      var doc = win.document;
      if (doc.title !== undefined) doc.title = D.tr("slides-presenter-audience-title", "Slide audience");
      var head = doc.head || doc.documentElement;
      var body = doc.body || doc.documentElement;
      while (head && head.firstChild) head.removeChild(head.firstChild);
      while (body && body.firstChild) body.removeChild(body.firstChild);
      if (document.querySelectorAll) {
        Array.prototype.slice.call(document.querySelectorAll("style")).forEach(function (node) {
          var style = doc.createElement("style");
          style.textContent = node.textContent || "";
          if (head) head.appendChild(style);
        });
        Array.prototype.slice.call(document.querySelectorAll('link[rel="stylesheet"]')).forEach(function (node) {
          var link = doc.createElement("link");
          link.rel = "stylesheet";
          link.href = node.href || node.getAttribute("href") || "";
          if (head) head.appendChild(link);
        });
      }
      var extra = doc.createElement("style");
      extra.textContent = "html,body{margin:0;width:100%;height:100%;overflow:hidden;" +
        "background:var(--id-ink);}#sd-audience-window{position:fixed;inset:0;display:flex;" +
        "align-items:center;justify-content:center;background:var(--id-ink);}" +
        "#sd-audience-window .sd-scene-viewport{width:100%;height:100%;max-width:100vw;max-height:100vh;}";
      if (head) head.appendChild(extra);
      var root = doc.createElement("div");
      root.id = "sd-audience-window";
      root.className = "sd-audience-output sd-presenter-audience-window";
      root.setAttribute("data-role", "audience");
      root.setAttribute("data-audience-window", "true");
      root.style.position = "fixed";
      root.style.inset = "0";
      root.style.width = "100%";
      root.style.height = "100%";
      root.style.overflow = "hidden";
      if (body) body.appendChild(root);
      // Keep focus in the presenter window: focusing the audience popup stole
      // keyboard/Escape control and left focus on BODY after it closed.
      return { win: win, root: root };
    } catch (error) {
      try { win.close(); } catch (closeError) { /* already closed */ }
      return null;
    }
  }
  D.presenterAudience = {
    open: function (P) {
      if (!P) return "single-screen";
      if (P.audienceWindow && P.audienceWindow.win && P.audienceWindow.win.closed !== true &&
          P.audienceWindow.root) {
        P.audienceMode = "window";
        return P.audienceMode;
      }
      var built = audienceWindowBuild(audienceWindowOpen());
      P.audienceWindow = built;
      if (built && built.win && typeof built.win.addEventListener === "function") {
        try {
          built.win.addEventListener("resize", function () {
            if (!P.active || !P.current || P.audienceWindow !== built) return;
            if (!built.root || (built.win && built.win.closed === true)) return;
            if (D.renderScene) D.renderScene(built.root, P.current, { info: P.current });
          });
        } catch (error) { /* window listener is optional */ }
      }
      P.audienceMode = built ? "window" : "single-screen";
      return P.audienceMode;
    },
    render: function (P, info) {
      if (!P || !info) return false;
      var rendered = false;
      if (P.audienceWindow && P.audienceWindow.win && P.audienceWindow.win.closed === true) {
        P.audienceWindow = null;
        P.audienceMode = "single-screen";
      }
      if (P.audience) rendered = D.renderScene(P.audience, info, { info: info }) || rendered;
      if (P.audienceWindow && P.audienceWindow.root &&
          (!P.audienceWindow.win || P.audienceWindow.win.closed !== true)) {
        if (D.renderScene(P.audienceWindow.root, info, { info: info })) rendered = true;
      }
      return rendered;
    },
    refresh: function (P) {
      if (!P) return false;
      var wasWindow = P.audienceMode === "window";
      if (P.audienceWindow && P.audienceWindow.win && P.audienceWindow.win.closed === true) {
        P.audienceWindow = null;
        P.audienceMode = "single-screen";
      }
      return wasWindow && P.audienceMode !== "window";
    },
    close: function (P) {
      if (!P || !P.audienceWindow) return;
      try { if (P.audienceWindow.win && !P.audienceWindow.win.closed) P.audienceWindow.win.close(); }
      catch (error) { /* already closed */ }
      P.audienceWindow = null;
      P.audienceMode = "single-screen";
    }
  };

  function tr(key, fallback, params) {
    var text = D.tr(key, fallback, params);
    if (!params) return String(text === undefined || text === null ? fallback : text);
    return String(text === undefined || text === null ? fallback : text).replace(/\{(\w+)\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }
  function paintAudienceMode() {
    if (P.root && P.root.setAttribute) {
      P.root.setAttribute("data-audience-mode", P.audienceMode || "single-screen");
      P.root.setAttribute("data-audience-window", P.audienceMode === "window" ? "true" : "false");
    }
    if (P.audienceStatus) {
      P.audienceStatus.textContent = P.audienceMode === "window"
        ? tr("slides-presenter-audience-window-active",
          "Audience window open — slide output only, no notes or controls")
        : tr("slides-presenter-audience-single-screen",
          "Single-screen fallback — audience output stays behind presenter controls");
      P.audienceStatus.setAttribute("data-audience-mode", P.audienceMode || "single-screen");
    }
  }
  function paintAudience(info) {
    if (D.presenterAudience && typeof D.presenterAudience.render === "function") {
      return D.presenterAudience.render(P, info);
    }
    return D.renderScene(P.audience, info, { info: info });
  }
  function paintTimer() {
    if (!P.active) return;
    if (D.presenterAudience && typeof D.presenterAudience.refresh === "function" &&
        D.presenterAudience.refresh(P)) {
      paintAudienceMode();
      D.presenterSupport.paintSummary(P);
      if (P.current) paintAudience(P.current);
    }
    if (P.timerNode) P.timerNode.textContent = D.formatTime(Date.now() - P.timerStart);
    if (P.countdownNode) {
      var remaining = D.console && typeof D.console.countdown === "function" ? D.console.countdown() : 0;
      P.countdownNode.textContent = D.formatTime(remaining);
    }
  }
  function paintPresenterInfo(info, next) {
    P.current = info;
    P.good = info;
    if (P.staticFallback) {
      P.audience.setAttribute("data-static-fallback", "true");
      P.audience.className = "sd-presenter-audience sd-audience-output sd-static-fallback";
    } else {
      if (P.audience.removeAttribute) P.audience.removeAttribute("data-static-fallback");
      P.audience.className = "sd-presenter-audience sd-audience-output";
    }
    P.audience.setAttribute("data-deck-revision", info.revision);
    P.audience.setAttribute("data-slide-key", info.key);
    P.audience.setAttribute("data-slide-index", String(info.index));
    if (P.previewCurrent) {
      if (P.previewCurrent.style && info.pageWidth > 0 && info.pageHeight > 0) {
        P.previewCurrent.style.aspectRatio = info.pageWidth + " / " + info.pageHeight;
      }
      D.renderScene(P.previewCurrent, info, { info: info });
    }
    if (P.previewNext) {
      if (next) {
        if (P.previewNext.style && next.pageWidth > 0 && next.pageHeight > 0) {
          P.previewNext.style.aspectRatio = next.pageWidth + " / " + next.pageHeight;
        }
        D.renderScene(P.previewNext, next, { info: next });
      } else {
        P.previewNext.textContent = "";
        P.previewNext.setAttribute("data-slide-key", "");
      }
    }
    if (P.currentLabel) {
      P.currentLabel.textContent = tr("slides-delivery-console-current", "Current slide");
      P.currentLabel.setAttribute("data-i18n-params", JSON.stringify({ n: info.index + 1 }));
      P.currentLabel.setAttribute("data-slide-key", info.key);
    }
    if (P.nextLabel) {
      P.nextLabel.textContent = tr("slides-delivery-console-next", "Next slide");
      P.nextLabel.setAttribute("data-i18n-params", JSON.stringify({ n: next ? next.index + 1 : info.index + 1 }));
      P.nextLabel.setAttribute("data-slide-key", next ? next.key : "");
    }
    if (P.counterNode) {
      P.counterNode.textContent = tr("slides-delivery-slide", "Slide { $n }", { n: info.index + 1 }) +
        " / " + D.slideCount();
    }
    D.presenterSupport.loadNotes(P, info);
    D.presenterSupport.preloadAdjacent(info);
  }
  function commitPresenter(info) {
    if (!info || info.deck !== D.deck() || String(info.revision) !== D.revision()) return false;
    P.loadingKey = info.key;
    var painted = paintAudience(info);
    if (!painted) {
      var deck = D.deck();
      var revision = D.revision();
      D.preloadScene(info, function (ok) {
        if (!ok || !P.active || P.loadingKey !== info.key) return;
        if (D.deck() !== deck || D.revision() !== revision) return;
        if (P.pending && P.pending.key !== info.key) return;
        if (!paintAudience(info)) return;
        P.loadingKey = "";
        paintPresenterInfo(info, D.presenterSupport.nextInfo(info));
      });
      return false;
    }
    P.loadingKey = "";
    paintPresenterInfo(info, D.presenterSupport.nextInfo(info));
    return true;
  }
  function presenterNavigate(target) {
    var info = D.resolveSlide(target);
    if (!info) return Promise.resolve(null);
    if (P.current && P.current.index === info.index && P.current.key === info.key &&
        D.currentSlide() === info.index && D.slideKey(info.index) === info.key) {
      return Promise.resolve(P.current);
    }
    var token = (P.pendingToken += 1);
    var deck = D.deck();
    var revision = D.revision();
    P.pending = info;
    if (typeof D.jump === "function" && !D.jump(info)) {
      P.pending = null;
      return Promise.resolve(null);
    }
    return D.waitForSlide(info, {
      timeout: 1500,
      revision: revision,
      strictRevision: true,
      isCancelled: function () { return token !== P.pendingToken; }
    }).then(function (resolved) {
      if (token !== P.pendingToken) return null;
      if (!resolved || D.deck() !== deck || D.revision() !== revision) {
        if (P.pending === info) P.pending = null;
        return null;
      }
      if (resolved.index !== info.index) {
        if (P.pending === info) P.pending = null;
        return null;
      }
      if (info.key && resolved.key && resolved.key !== info.key &&
          D.slideKey(resolved.index) !== info.key) {
        if (P.pending === info) P.pending = null;
        return null;
      }
      if (P.pending === info) P.pending = null;
      if (!commitPresenter(resolved)) return null;
      return resolved;
    });
  }
  function sync() {
    if (!P.active) return false;
    if (D.presenterAudience && typeof D.presenterAudience.refresh === "function" &&
        D.presenterAudience.refresh(P)) {
      paintAudienceMode();
      D.presenterSupport.paintSummary(P);
      if (P.current) paintAudience(P.current);
    }
    var info = D.resolveSlide(D.currentSlide());
    if (!info) return false;
    if (P.pending) {
      if (info.index !== P.pending.index) return false;
      if (P.pending.key && info.key && info.key !== P.pending.key &&
          D.slideKey(info.index) !== P.pending.key) return false;
      P.pending = null;
      return commitPresenter(info);
    }
    if (P.current && info.index === P.current.index && info.key === P.current.key &&
        info.revision === P.current.revision) return true;
    return commitPresenter(info);
  }
  function advance(delta) {
    var base = P.current || D.resolveSlide(D.currentSlide());
    if (!base) return false;
    var count = Math.max(1, D.slideCount());
    var index;
    if (D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive()) {
      index = delta > 0 ? D.customShows.nextIndex(base.index) : D.customShows.prevIndex(base.index);
    } else {
      index = Math.max(0, Math.min(count - 1, base.index + delta));
    }
    if (index === base.index) return false;
    var target = D.resolveSlide(index);
    if (!target) return false;
    presenterNavigate(target);
    return true;
  }
  function goTo(target) {
    var info = D.resolveSlide(target);
    if (!info) return false;
    return !!presenterNavigate(info);
  }
  function onKeyDown(event) { D.presenterInput.keyDown(P, event, { exit: exit, advance: advance, goTo: goTo }); }
  function redraw() { D.presenterInput.redraw(P); }
  function build() {
    if (P.root && P.root.parentNode) return P.root;
    var root = D.el("section", "sd-presenter-mode");
    root.id = "sd-presenter-mode";
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-modal", "true");
    root.setAttribute("aria-label", tr("slides-presenter-view", "Presenter View"));
    root.setAttribute("tabindex", "-1");
    root.style.cssText = "position:fixed;inset:0;z-index:var(--z-blocker,9999);display:none;" +
      "background:var(--id-ink);color:var(--id-ink);";
    P.audience = D.el("div", "sd-presenter-audience sd-audience-output");
    P.audience.id = "sd-presenter-audience";
    P.audience.setAttribute("data-role", "audience");
    P.audience.style.cssText = "position:absolute;inset:0;display:flex;align-items:center;justify-content:center;" +
      "padding:16px;box-sizing:border-box;background:var(--id-ink);";
    root.appendChild(P.audience);
    D.presenterInput.bindAudience(P, advance);
    var dock = D.el("aside", "sd-presenter-dock");
    dock.id = "sd-presenter-dock";
    dock.setAttribute("aria-label", tr("slides-presenter-view", "Presenter View"));
    dock.style.cssText = "position:absolute;right:16px;bottom:16px;width:min(420px,calc(100vw - 32px));" +
      "max-height:calc(100vh - 32px);overflow:auto;display:none;flex-direction:column;gap:8px;padding:12px;" +
      "box-sizing:border-box;border:1px solid var(--id-line);border-radius:var(--id-radius-control);" +
      "background:var(--id-surface-solid);color:var(--id-ink);box-shadow:var(--id-shadow-float);";
    P.dock = dock;
    var head = D.el("div", "sd-notes-head");
    head.appendChild(D.el("h2", "sd-dialog-title", "slides-presenter-view", "Presenter View"));
    var timerWrap = D.el("div", "sd-timer");
    P.timerNode = D.el("strong", "sd-timer-value");
    P.timerNode.id = "sd-presenter-timer";
    P.timerNode.textContent = "0:00";
    timerWrap.appendChild(P.timerNode);
    P.countdownNode = D.el("strong", "sd-timer-value sd-console-countdown");
    P.countdownNode.id = "sd-presenter-countdown";
    P.countdownNode.textContent = "0:00";
    timerWrap.appendChild(P.countdownNode);
    head.appendChild(timerWrap);
    dock.appendChild(head);
    var nav = D.el("div", "sd-console-nav");
    nav.appendChild(D.button("slides-delivery-previous", "Previous", function () { advance(-1); }));
    nav.appendChild(D.button("slides-delivery-next", "Next", function () { advance(1); }, "primary"));
    var counter = D.el("span", "sd-console-counter");
    counter.id = "sd-presenter-counter";
    P.counterNode = counter;
    nav.appendChild(counter);
    nav.appendChild(D.button("slides-present-exit", "Exit presentation", function () { exit(); }));
    dock.appendChild(nav);
    P.summaryNode = D.el("p", "sd-hint sd-presenter-summary");
    P.summaryNode.id = "sd-presenter-summary";
    P.summaryNode.setAttribute("role", "status");
    P.summaryNode.setAttribute("aria-live", "polite");
    dock.appendChild(P.summaryNode);
    P.audienceStatus = D.el("p", "sd-hint sd-presenter-audience-status");
    P.audienceStatus.id = "sd-presenter-audience-status";
    P.audienceStatus.setAttribute("role", "status");
    P.audienceStatus.setAttribute("aria-live", "polite");
    dock.appendChild(P.audienceStatus);
    var previews = D.el("div", "sd-previews");
    [["sd-presenter-current-label", "slides-delivery-console-current", "Current slide", "sd-presenter-preview-current"],
     ["sd-presenter-next-label", "slides-delivery-console-next", "Next slide", "sd-presenter-preview-next"]]
      .forEach(function (spec) {
        var box = D.el("div", "sd-preview");
        var label = D.el("h3", "sd-preview-label", spec[1], spec[2]);
        label.id = spec[0];
        if (spec[3] === "sd-presenter-preview-current") P.currentLabel = label;
        else P.nextLabel = label;
        box.appendChild(label);
        var frame = document.createElement("div");
        frame.className = "sd-preview-frame";
        frame.id = spec[3];
        if (spec[3] === "sd-presenter-preview-current") P.previewCurrent = frame;
        else P.previewNext = frame;
        box.appendChild(frame);
        previews.appendChild(box);
      });
    dock.appendChild(previews);
    var notesHead = D.el("div", "sd-notes-head");
    notesHead.appendChild(D.el("h3", "sd-notes-title", "slides-delivery-console-notes", "Speaker notes"));
    var size = document.createElement("select");
    size.id = "sd-presenter-note-size";
    D.labelled(size, "data-i18n-aria-label", "slides-delivery-console-notes-zoom", "Notes zoom");
    ["90%", "100%", "115%", "130%"].forEach(function (value) {
      var option = document.createElement("option");
      option.value = value;
      option.textContent = value;
      size.appendChild(option);
    });
    size.value = "100%";
    P.notesSize = size;
    size.addEventListener("change", function () {
      if (P.notesNode) P.notesNode.style.fontSize = size.value;
    });
    notesHead.appendChild(size);
    dock.appendChild(notesHead);
    var notes = D.el("div", "sd-presenter-notes");
    notes.id = "sd-presenter-notes";
    notes.setAttribute("role", "status");
    notes.setAttribute("aria-live", "polite");
    notes.style.cssText = "white-space:pre-wrap;overflow-wrap:anywhere;min-height:3em;padding:8px;" +
      "border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-fill);" +
      "font-size:100%;line-height:1.5;";
    P.notesNode = notes;
    dock.appendChild(notes);
    root.appendChild(dock);
    document.body.appendChild(root);
    P.root = root;
    return root;
  }
  function start(options) {
    if (typeof options === "string") options = { from: options };
    options = options || {};
    build();
    var presenterMode = options.presenter === true;
    if (P.dock) P.dock.style.display = presenterMode ? "flex" : "none";
    if (P.root && P.root.setAttribute) {
      P.root.setAttribute("data-presenter-mode", presenterMode ? "presenter" : "audience");
    }
    if (!P.active) {
      P.previousFocus = resolveReturnFocus(options);
      P.focusToken += 1;
      P.active = true;
      P.deck = D.deck();
      P.revision = D.revision();
      P.current = null;
      P.good = null;
      P.loadingKey = "";
      P.pending = null;
      P.pendingToken += 1;
      P.summary = D.presenterSupport.summary();
      P.staticFallback = P.summary.staticFallback;
      if (presenterMode && D.presenterAudience) P.audienceMode = D.presenterAudience.open(P);
      else if (D.presenterAudience) { D.presenterAudience.close(P); P.audienceMode = "single-screen"; }
      paintAudienceMode();
      D.presenterSupport.paintSummary(P);
      if (typeof D.presenterSupport.refreshSummary === "function") D.presenterSupport.refreshSummary(P);
      P.timerStart = Date.now();
      paintTimer();
      if (P.timerTicker === null && typeof window.setInterval === "function") {
        P.timerTicker = window.setInterval(paintTimer, 1000);
      }
      P.root.style.display = "block";
      hideBackground(P.root);
      if (document.addEventListener) document.addEventListener("keydown", onKeyDown, true);
      focusPresenterDialog(presenterMode);
      var initial = D.resolveSlide(D.currentSlide());
      if (initial) commitPresenter(initial);
    } else {
      if (presenterMode && D.presenterAudience && P.audienceMode !== "window") {
        P.audienceMode = D.presenterAudience.open(P);
        if (P.current) paintAudience(P.current);
      } else if (!presenterMode && D.presenterAudience) {
        D.presenterAudience.close(P);
        P.audienceMode = "single-screen";
      }
      paintAudienceMode();
      focusPresenterDialog(presenterMode);
    }
    var target;
    if (options.from === "beginning") target = D.resolveSlide(0);
    else if (options.target !== undefined) target = D.resolveSlide(options.target);
    else target = D.resolveSlide(D.currentSlide());
    if (target && (!P.current || target.index !== P.current.index || target.key !== P.current.key)) {
      presenterNavigate(target);
    }
    if (options.fullscreen !== false && P.root.requestFullscreen && !document.fullscreenElement) {
      try { P.root.requestFullscreen().catch(function () { /* optional */ }); } catch (error) { /* optional */ }
    }
    return true;
  }
  function exit() {
    if (!P.active) return false;
    P.active = false;
    var restore = P.previousFocus;
    P.previousFocus = null;
    var token = (P.focusToken += 1);
    P.pendingToken += 1;
    P.pending = null;
    P.loadingKey = "";
    if (D.presenterAudience) D.presenterAudience.close(P);
    P.audienceMode = "single-screen";
    paintAudienceMode();
    restoreBackground();
    D.presenterSupport.cancelNotes(P);
    if (P.timerTicker !== null && typeof window.clearInterval === "function") {
      window.clearInterval(P.timerTicker);
      P.timerTicker = null;
    }
    if (P.root) P.root.style.display = "none";
    if (P.root && typeof P.root.contains === "function" &&
        document.activeElement && P.root.contains(document.activeElement) &&
        document.body && typeof document.body.focus === "function") {
      try { document.body.focus(); } catch (error) { /* focus optional */ }
    }
    if (document.removeEventListener) document.removeEventListener("keydown", onKeyDown, true);
    if (document.fullscreenElement && typeof document.exitFullscreen === "function") {
      // Fullscreen exit is asynchronous and Chromium resets focus to BODY when
      // the fullscreen element is hidden, so restore focus after it settles.
      restoreAfterFullscreen(restore, token);
    } else {
      scheduleFocusRestore(restore, token);
    }
    return true;
  }
  D.presenter = {
    start: start,
    exit: exit,
    close: exit,
    isActive: function () { return P.active; },
    sync: sync,
    redraw: redraw,
    advance: advance,
    goTo: goTo,
    summary: function (model) { return D.presenterSupport.summary(model); },
    current: function () { return P.current; },
    refreshNotes: function () {
      if (P.active && P.current) D.presenterSupport.loadNotes(P, P.current);
    },
    audienceMode: function () { return P.audienceMode; },
    staticFallback: function () { return P.staticFallback; },
    root: function () { return P.root; }
  };
  function tools(invoker) {
    var menuInvoker = invoker || null;
    function startFromMenu(options) {
      var returnFocus = menuInvoker || byId("slDeliveryToolsBtn");
      var startOptions = {};
      Object.keys(options || {}).forEach(function (key) { startOptions[key] = options[key]; });
      if (returnFocus && !startOptions.returnFocus) startOptions.returnFocus = returnFocus;
      return D.presenter.start(startOptions);
    }
    var dialog = D.openDialog({
      titleKey: "slides-delivery-tools-title",
      titleFallback: "Delivery tools",
      onBuild: function (api) {
        api.body.appendChild(D.localNote());
        var entries = [
          ["slides-present-from-beginning", "Present from beginning", function () {
            startFromMenu({ from: "beginning" });
          }],
          ["slides-present-from-current", "Present from current slide", function () {
            startFromMenu({ from: "current" });
          }],
          ["slides-present-view", "Presenter View", function () {
            startFromMenu({ from: "current", presenter: true });
          }],
          ["slides-present-exit", "Exit presentation", function () {
            D.presenter.exit();
          }],
          ["slides-delivery-section-shows", "Custom shows", function () { D.customShows.open(); }],
          ["slides-delivery-section-sections", "Sections", function () { D.sections.open(); }],
          ["slides-delivery-section-captions", "Captions", function () { D.captions.open(); }],
          ["slides-delivery-section-rehearsal", "Rehearsal", function () { D.rehearsal.open(); }],
          ["slides-delivery-section-handouts", "Handouts", function () { D.handouts.open(); }],
          ["slides-delivery-section-recording", "Recording", function () { D.recording.open(); }]
        ];
        entries.forEach(function (entry) {
          api.body.appendChild(D.button(entry[0], entry[1], function () {
            dialog.close();
            entry[2]();
          }, "menu"));
        });
        api.addButton("slides-delivery-close", "Close", function () { dialog.close(); });
      }
    });
    return dialog;
  }
  function notify() {
    if (D.notifySlideChanged) D.notifySlideChanged();
    if (D.console && typeof D.console.isOpen === "function" && D.console.isOpen() &&
        typeof D.console.sync === "function") {
      D.console.sync();
    }
    if (D.presenter && D.presenter.isActive() && D.presenter.isActive()) D.presenter.sync();
  }
  function bindObservers() {
    if (observersBound) return;
    observersBound = true;
    if (typeof document.addEventListener === "function") {
      document.addEventListener("htmx:afterSwap", function () {
        if (typeof window.setTimeout === "function") {
          window.setTimeout(notify, 0);
        } else {
          notify();
        }
      });
    }
    if (typeof window.MutationObserver === "function" && document.getElementById) {
      try {
        var observer = new window.MutationObserver(notify);
        var content = document.getElementById("slides-content");
        var thumbs = document.getElementById("sidebar-thumbs");
        if (content) {
          observer.observe(content, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ["data-slide-id", "data-slide-key"]
          });
        }
        if (thumbs) {
          observer.observe(thumbs, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ["data-slide-id", "data-slide-key", "data-index", "data-thumb-key"]
          });
        }
      } catch (error) { /* observer unavailable */ }
    }
    if (typeof window.addEventListener === "function") {
      window.addEventListener("resize", function () {
        if (D.presenter && D.presenter.isActive() && D.presenter.isActive()) D.presenter.redraw();
      });
    }
  }
  function bind() {
    if (bound) return;
    var consoleButton = document.getElementById("slDeliveryConsoleBtn");
    var toolsButton = document.getElementById("slDeliveryToolsBtn");
    var presenterButton = document.getElementById("presenterBtn");
    if (!consoleButton && !toolsButton && !presenterButton) return;
    bound = true;
    if (consoleButton) {
      consoleButton.addEventListener("click", function () { D.console.open(); });
    }
    if (toolsButton) {
      toolsButton.addEventListener("click", function () { tools(toolsButton); });
    }
    if (presenterButton) {
      presenterButton.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        if (event && event.stopImmediatePropagation) event.stopImmediatePropagation();
        else if (event && event.stopPropagation) event.stopPropagation();
        D.presenter.start({ from: "current", presenter: true, returnFocus: presenterButton });
      }, true);
    }
    bindObservers();
  }
  D.tools = tools;
  D.init = function () {
    bind();
    D.captions.apply();
    D.recording.resume();
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", D.init);
  } else {
    D.init();
  }
})(window);
