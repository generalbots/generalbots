"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var elapsedMs = 0;
  var startedAt = 0;
  var running = false;
  var ticker = null;
  var dialog = null;
  var timeNode = null;
  var audienceNode = null;
  var presentMode = false;
  var currentKey = "";
  var currentIndex = -1;
  var currentRevision = "";
  var lastGood = null;
  var pendingTarget = null;
  var pendingRevision = "";
  var pendingToken = 0;
  var countdownNode = null;
  var countdownRemaining = 0;
  var countdownEndsAt = 0;

  function elapsed() {
    return running ? elapsedMs + (Date.now() - startedAt) : elapsedMs;
  }
  function start() {
    if (running) return;
    running = true;
    startedAt = Date.now();
    if (ticker === null) ticker = window.setInterval(paintTime, 1000);
  }
  function pause() {
    if (!running) return;
    elapsedMs = elapsed();
    running = false;
    startedAt = 0;
    if (ticker !== null) { window.clearInterval(ticker); ticker = null; }
  }
  function reset() {
    elapsedMs = 0;
    startedAt = running ? Date.now() : 0;
    countdownRemaining = 0;
    countdownEndsAt = 0;
    paintTime();
    paintCountdown();
  }
  function paintTime() {
    if (timeNode) timeNode.textContent = D.formatTime(elapsed());
    if (countdownEndsAt > 0) countdownRemaining = Math.max(0, countdownEndsAt - Date.now());
    paintCountdown();
  }
  function countdown() {
    if (countdownEndsAt > 0) return Math.max(0, countdownEndsAt - Date.now());
    return countdownRemaining;
  }
  function setCountdown(ms) {
    countdownRemaining = Math.max(0, Number(ms) || 0);
    countdownEndsAt = countdownRemaining > 0 ? Date.now() + countdownRemaining : 0;
    paintCountdown();
    return countdown();
  }
  function paintCountdown() {
    if (countdownNode) countdownNode.textContent = D.formatTime(countdown());
  }

  function nextIndex() {
    var current = D.currentSlide();
    if (D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive()) {
      return D.customShows.nextIndex(current);
    }
    return Math.min(D.slideCount() - 1, current + 1);
  }
  function previousIndex() {
    var current = D.currentSlide();
    if (D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive()) {
      return D.customShows.prevIndex(current);
    }
    return Math.max(0, current - 1);
  }
  function nextInfoFor(info) {
    if (!info) return null;
    var index;
    if (D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive()) {
      index = D.customShows.nextIndex(info.index);
    } else {
      index = Math.min(D.slideCount() - 1, info.index + 1);
      if (index === info.index) return null;
    }
    var next = D.resolveSlide(index);
    if (!next) return null;
    if (next.index === info.index && !(D.customShows && D.customShows.isActive && D.customShows.isActive())) {
      return null;
    }
    return next;
  }

  function paintPreview(host, info, allowEmpty) {
    if (!host) return false;
    if (!info) {
      if (allowEmpty) {
        host.textContent = "";
        host.setAttribute("data-slide-key", "");
        if (host.removeAttribute) host.removeAttribute("data-slide-index");
      }
      return false;
    }
    var painted = typeof D.renderScene === "function" ? D.renderScene(host, info, { info: info }) : false;
    if (!painted) {
      var deck = D.deck();
      var revision = D.revision();
      var infoIndex = info.index;
      D.preloadScene(info, function (ok) {
        if (!ok || !lastGood) return;
        if (D.deck() !== deck || D.revision() !== revision) return;
        if (pendingTarget) return;
        if (host.id === "sd-preview-current") {
          if (lastGood.key !== info.key || info.key !== currentKey) return;
        } else if (host.id === "sd-preview-next") {
          var wanted = nextInfoFor(lastGood);
          if (!wanted || wanted.key !== info.key || wanted.index !== infoIndex) return;
        }
        D.renderScene(host, info, { info: info });
      });
    }
    return painted;
  }

  function loadNotes(info) {
    if (D.notes && typeof D.notes.load === "function") D.notes.load(info);
  }
  function saveNotes() {
    if (!D.notes || typeof D.notes.save !== "function") return false;
    return D.notes.save(lastGood || D.resolveSlide(D.currentSlide()));
  }

  function paintAudience() {
    if (!audienceNode) return;
    var key = presentMode
      ? "slides-delivery-console-audience-presenter"
      : "slides-delivery-console-audience-local";
    var fallback = presentMode
      ? "Presenter view opened — audience sync unavailable locally"
      : "Local preview — no audience window connected";
    D.labelled(audienceNode, "data-i18n", key, fallback);
    audienceNode.setAttribute("role", "status");
    audienceNode.setAttribute("aria-live", "polite");
    audienceNode.setAttribute("data-slide-key", currentKey);
    audienceNode.setAttribute("data-slide-index", String(currentIndex));
    audienceNode.setAttribute("data-deck-revision", currentRevision);
  }

  function preloadAdjacent(info) {
    if (!info) return;
    [-1, 1].forEach(function (delta) {
      var index = info.index + delta;
      if (index < 0 || index >= D.slideCount()) return;
      var target = D.resolveSlide(index);
      if (!target) return;
      D.preloadScene(target, function (ok) {
        if (ok && lastGood && lastGood.key === info.key) paintCommitted();
      });
    });
  }

  function commit(info) {
    if (!info) return false;
    if (info.deck !== D.deck()) return false;
    if (String(info.revision) !== D.revision()) return false;
    lastGood = info;
    currentIndex = info.index;
    currentKey = info.key;
    currentRevision = info.revision;
    loadNotes(info);
    paintCommitted();
    preloadAdjacent(info);
    return true;
  }

  function paintCommitted() {
    if (!lastGood) return;
    var current = lastGood;
    var currentHost = document.getElementById("sd-preview-current");
    if (currentHost && currentHost.style && current.pageWidth > 0 && current.pageHeight > 0) {
      currentHost.style.aspectRatio = current.pageWidth + " / " + current.pageHeight;
    }
    paintPreview(currentHost, current, false);
    var next = nextInfoFor(current);
    var nextHost = document.getElementById("sd-preview-next");
    if (nextHost && nextHost.style && next) {
      nextHost.style.aspectRatio = (next.pageWidth || current.pageWidth) + " / " +
        (next.pageHeight || current.pageHeight);
    }
    paintPreview(nextHost, next, !next);
    var currentLabel = document.getElementById("sd-console-current-label");
    if (currentLabel) {
      D.labelled(currentLabel, "data-i18n", "slides-delivery-console-current", "Current slide");
      currentLabel.setAttribute("data-i18n-params", JSON.stringify({ n: current.index + 1 }));
      currentLabel.setAttribute("data-slide-key", current.key);
    }
    var nextLabel = document.getElementById("sd-console-next-label");
    if (nextLabel) {
      D.labelled(nextLabel, "data-i18n", "slides-delivery-console-next", "Next slide");
      nextLabel.setAttribute("data-i18n-params", JSON.stringify({ n: next ? next.index + 1 : current.index + 1 }));
      nextLabel.setAttribute("data-slide-key", next ? next.key : "");
    }
    var notes = document.getElementById("sd-console-notes");
    var notesText = D.notes && typeof D.notes.text === "function" ? D.notes.text() : "";
    if (notes && document.activeElement !== notes) {
      notes.value = notesText;
      notes.setAttribute("data-slide-key", current.key);
    }
    var empty = document.getElementById("sd-console-notes-empty");
    if (empty) empty.style.display = notesText ? "none" : "";
    var counter = document.getElementById("sd-console-counter");
    if (counter) {
      counter.textContent = D.tr("slides-delivery-slide", "Slide { $n }", { n: current.index + 1 }) +
        " / " + D.slideCount();
    }
    paintAudience();
    paintTime();
  }

  function matchesPending(info) {
    if (!pendingTarget || !info) return false;
    if (info.index !== pendingTarget.index) return false;
    if (pendingRevision && String(D.revision()) !== pendingRevision) return false;
    if (pendingTarget.key && info.key && info.key !== pendingTarget.key &&
        D.slideKey(info.index) !== pendingTarget.key) return false;
    return true;
  }

  function sync() {
    if (!dialog && !presentMode) return false;
    var info = D.resolveSlide(D.currentSlide());
    if (!info) return false;
    if (pendingTarget) {
      if (!matchesPending(info)) return false;
      pendingTarget = null;
      return commit(info);
    }
    if (lastGood && info.index === lastGood.index && info.key === lastGood.key &&
        info.revision === lastGood.revision) {
      paintCommitted();
      return true;
    }
    return commit(info);
  }

  function render() {
    if (!dialog && !presentMode) return;
    if (!lastGood) {
      var initial = D.resolveSlide(D.currentSlide());
      if (initial) commit(initial);
      return;
    }
    sync();
  }

  function navigate(target) {
    var info = D.resolveSlide(target);
    if (!info) return Promise.resolve(null);
    var token = (pendingToken += 1);
    var deck = D.deck();
    var revision = D.revision();
    pendingTarget = info;
    pendingRevision = revision;
    if (!D.jump(info)) {
      pendingTarget = null;
      return Promise.resolve(null);
    }
    if (D.rehearsal && typeof D.rehearsal.lap === "function") D.rehearsal.lap();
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
      if (resolved.index !== info.index) {
        if (pendingTarget === info) pendingTarget = null;
        return null;
      }
      if (info.key && resolved.key && resolved.key !== info.key &&
          D.slideKey(resolved.index) !== info.key) {
        if (pendingTarget === info) pendingTarget = null;
        return null;
      }
      if (pendingTarget === info) pendingTarget = null;
      if (!commit(resolved)) return null;
      return resolved;
    });
  }
  function go(target) {
    var info = D.resolveSlide(target);
    if (!info) return false;
    navigate(info);
    return true;
  }

  function build(api) {
    api.body.appendChild(D.localNote());

    var audience = D.el("div", "sd-audience");
    audience.id = "sd-console-audience";
    audienceNode = D.el("span", "sd-audience-text");
    audience.appendChild(audienceNode);
    api.body.appendChild(audience);

    var previews = D.el("div", "sd-previews");
    [["sd-preview-current", "sd-console-current-label", "slides-delivery-console-current", "Current slide"],
     ["sd-preview-next", "sd-console-next-label", "slides-delivery-console-next", "Next slide"]]
      .forEach(function (spec) {
        var box = D.el("div", "sd-preview");
        var label = D.el("h3", "sd-preview-label", spec[2], spec[3]);
        label.id = spec[1];
        box.appendChild(label);
        var frame = document.createElement("div");
        frame.className = "sd-preview-frame";
        frame.id = spec[0];
        box.appendChild(frame);
        previews.appendChild(box);
      });
    api.body.appendChild(previews);

    var timer = D.el("div", "sd-timer");
    timer.appendChild(D.el("span", "sd-timer-label", "slides-delivery-console-timer", "Elapsed"));
    timeNode = D.el("strong", "sd-timer-value");
    timeNode.textContent = D.formatTime(elapsed());
    timer.appendChild(timeNode);
    timer.appendChild(D.el("span", "sd-timer-label", "slides-delivery-console-countdown", "Countdown"));
    countdownNode = D.el("strong", "sd-timer-value sd-console-countdown");
    countdownNode.id = "sd-console-countdown";
    countdownNode.textContent = D.formatTime(countdown());
    timer.appendChild(countdownNode);
    timer.appendChild(D.button("slides-delivery-console-pause", "Pause timer", function () {
      if (running) {
        pause();
        D.status("slides-delivery-console-paused", "Timer paused");
      } else {
        start();
        D.status("slides-delivery-console-resumed", "Timer resumed");
      }
      paintPauseLabel();
    }));
    timer.appendChild(D.button("slides-delivery-console-reset", "Reset timer", function () {
      reset();
      D.status("slides-delivery-console-reset-done", "Timer reset");
    }));
    api.body.appendChild(timer);

    var notesHead = D.el("div", "sd-notes-head");
    notesHead.appendChild(D.el("h3", "sd-notes-title", "slides-delivery-console-notes", "Speaker notes"));
    var zoom = document.createElement("select");
    D.labelled(zoom, "data-i18n-aria-label", "slides-delivery-console-notes-zoom", "Notes zoom");
    ["90%", "100%", "115%", "130%"].forEach(function (value) {
      var option = document.createElement("option");
      option.value = value;
      option.textContent = value;
      zoom.appendChild(option);
    });
    zoom.value = "100%";
    zoom.addEventListener("change", function () {
      var notesArea = document.getElementById("sd-console-notes");
      if (notesArea) notesArea.style.fontSize = zoom.value;
    });
    notesHead.appendChild(zoom);
    api.body.appendChild(notesHead);
    var notesArea = document.createElement("textarea");
    notesArea.id = "sd-console-notes";
    notesArea.rows = 4;
    notesArea.setAttribute("data-slide-key", currentKey);
    D.labelled(notesArea, "data-i18n-placeholder", "slides-delivery-console-notes-placeholder",
      "Write speaker notes…");
    D.labelled(notesArea, "data-i18n-aria-label", "slides-delivery-console-notes", "Speaker notes");
    api.body.appendChild(notesArea);
    var empty = D.el("p", "sd-hint", "slides-delivery-console-notes-empty",
      "No speaker notes for this slide.");
    empty.id = "sd-console-notes-empty";
    api.body.appendChild(empty);
    api.body.appendChild(D.button("slides-delivery-console-save-notes", "Save speaker notes", function () {
      saveNotes();
    }, "primary"));

    var nav = D.el("div", "sd-console-nav");
    nav.appendChild(D.button("slides-delivery-previous", "Previous", function () { go(previousIndex()); }));
    nav.appendChild(D.button("slides-delivery-next", "Next", function () {
      if (D.customShows && typeof D.customShows.advance === "function" && D.customShows.isActive()) {
        D.customShows.advance();
        render();
        return;
      }
      go(nextIndex());
    }, "primary"));
    var counter = D.el("span", "sd-console-counter");
    counter.id = "sd-console-counter";
    nav.appendChild(counter);
    api.body.appendChild(nav);

    api.addButton("slides-delivery-close", "Close", function () { api.close(); });
    function paintPauseLabel() {
      var buttons = api.body.querySelectorAll(".sd-timer .sd-btn");
      if (buttons[0]) {
        D.labelled(buttons[0], "data-i18n", running
          ? "slides-delivery-console-pause" : "slides-delivery-console-resume",
          running ? "Pause timer" : "Resume timer");
      }
    }
    paintPauseLabel();
    var initial = D.resolveSlide(D.currentSlide());
    if (initial) commit(initial);
    else paintCommitted();
  }

  function open() {
    if (dialog) return dialog;
    start();
    dialog = D.openDialog({
      titleKey: "slides-delivery-console-title",
      titleFallback: "Presenter console (local preview)",
      onBuild: build
    });
    var originalClose = dialog.close;
    dialog.close = function () {
      if (D.notes && typeof D.notes.cancel === "function") D.notes.cancel();
      pendingToken += 1;
      pendingTarget = null;
      pause();
      if (ticker !== null) { window.clearInterval(ticker); ticker = null; }
      timeNode = null;
      audienceNode = null;
      countdownNode = null;
      lastGood = null;
      currentKey = "";
      currentIndex = -1;
      dialog = null;
      originalClose();
    };
    D.status("slides-delivery-console-started", "Presentation timer started");
    return dialog;
  }

  D.console = {
    open: open,
    close: function () { if (dialog) dialog.close(); },
    isOpen: function () { return !!dialog; },
    elapsed: elapsed,
    pause: pause,
    reset: reset,
    start: start,
    render: render,
    sync: sync,
    go: go,
    navigate: navigate,
    saveNotes: saveNotes,
    countdown: countdown,
    setCountdown: setCountdown,
    nextIndex: nextIndex,
    previousIndex: previousIndex,
    currentInfo: function () { return lastGood; },
    nextInfo: function () { return nextInfoFor(lastGood); },
    currentKey: function () { return currentKey; },
    setPresentMode: function (active) { presentMode = !!active; paintAudience(); }
  };
})(window);
