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
    loadingKey: ""
  };
  function tr(key, fallback, params) {
    var text = D.tr(key, fallback, params);
    if (!params) return String(text === undefined || text === null ? fallback : text);
    return String(text === undefined || text === null ? fallback : text).replace(/\{(\w+)\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }
  function paintTimer() {
    if (!P.active) return;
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
    var painted = D.renderScene(P.audience, info, { info: info });
    if (!painted) {
      var deck = D.deck();
      var revision = D.revision();
      D.preloadScene(info, function (ok) {
        if (!ok || !P.active || P.loadingKey !== info.key) return;
        if (D.deck() !== deck || D.revision() !== revision) return;
        if (P.pending && P.pending.key !== info.key) return;
        if (!D.renderScene(P.audience, info, { info: info })) return;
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
      var previous = document.activeElement;
      if (!previous || previous === document.body || previous === document.documentElement) {
        previous = document.getElementById("presenterBtn") || previous;
      }
      P.previousFocus = previous;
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
      D.presenterSupport.paintSummary(P);
      P.timerStart = Date.now();
      paintTimer();
      if (P.timerTicker === null && typeof window.setInterval === "function") {
        P.timerTicker = window.setInterval(paintTimer, 1000);
      }
      P.root.style.display = "block";
      if (document.addEventListener) document.addEventListener("keydown", onKeyDown, true);
      var initial = D.resolveSlide(D.currentSlide());
      if (initial) commitPresenter(initial);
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
    P.pendingToken += 1;
    P.pending = null;
    P.loadingKey = "";
    D.presenterSupport.cancelNotes(P);
    if (P.timerTicker !== null && typeof window.clearInterval === "function") {
      window.clearInterval(P.timerTicker);
      P.timerTicker = null;
    }
    if (P.root) P.root.style.display = "none";
    if (document.removeEventListener) document.removeEventListener("keydown", onKeyDown, true);
    if (document.fullscreenElement && document.exitFullscreen) {
      try { document.exitFullscreen().catch(function () { /* optional */ }); } catch (error) { /* optional */ }
    }
    var restore = P.previousFocus;
    if (!restore || restore === document.body || restore === document.documentElement ||
        (typeof restore.isConnected === "boolean" && !restore.isConnected)) {
      restore = document.getElementById("presenterBtn");
    }
    if (restore && typeof restore.focus === "function") restore.focus();
    P.previousFocus = null;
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
    staticFallback: function () { return P.staticFallback; },
    root: function () { return P.root; }
  };
  function tools() {
    var dialog = D.openDialog({
      titleKey: "slides-delivery-tools-title",
      titleFallback: "Delivery tools",
      onBuild: function (api) {
        api.body.appendChild(D.localNote());
        var entries = [
          ["slides-present-from-beginning", "Present from beginning", function () {
            D.presenter.start({ from: "beginning" });
          }],
          ["slides-present-from-current", "Present from current slide", function () {
            D.presenter.start({ from: "current" });
          }],
          ["slides-present-view", "Presenter View", function () {
            D.presenter.start({ from: "current", presenter: true });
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
      toolsButton.addEventListener("click", function () { tools(); });
    }
    if (presenterButton) {
      presenterButton.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        if (event && event.stopImmediatePropagation) event.stopImmediatePropagation();
        else if (event && event.stopPropagation) event.stopPropagation();
        D.presenter.start({ from: "current", presenter: true });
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
