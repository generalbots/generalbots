"use strict";
(function () {
  var active = false;
  var previousEditable = null;
  var exitBar = null;

  function article() {
    return document.querySelector("article[contenteditable]") ||
      document.querySelector("article");
  }

  function pageHeight() {
    return Math.max(200, window.innerHeight * 0.85);
  }

  function nextPage() {
    window.scrollBy({ top: pageHeight(), behavior: "smooth" });
  }

  function prevPage() {
    window.scrollBy({ top: -pageHeight(), behavior: "smooth" });
  }

  function buildExitBar() {
    if (exitBar) return exitBar;
    exitBar = document.createElement("div");
    exitBar.className = "docs-present-exitbar";
    var previousLabel = docsT("docs-present-prev", "Previous page");
    var nextLabel = docsT("docs-present-next", "Next page");
    exitBar.innerHTML =
      '<span class="docs-present-legend">' + docsT("docs-presenting", "Presenting") + '</span>' +
      '<button type="button" class="docs-present-page" data-act="prev" title="' + previousLabel +
      '" aria-label="' + previousLabel + '">\u25B2</button>' +
      '<button type="button" class="docs-present-page" data-act="next" title="' + nextLabel +
      '" aria-label="' + nextLabel + '">\u25BC</button>' +
      '<button type="button" class="docs-present-release" data-act="release">' +
      docsT("input-mode-release-keyboard", "Release keyboard") + '</button>' +
      '<button type="button" class="docs-present-stop">' +
      docsT("docs-present-exit", "Exit presentation") + '</button>';
    exitBar.addEventListener("click", function (event) {
      var button = event.target.closest("button");
      if (!button) return;
      if (button.dataset.act === "next") nextPage();
      else if (button.dataset.act === "prev") prevPage();
      else if (button.dataset.act === "release") {
        if (window.GBInputMode) window.GBInputMode.releaseKeyboard();
      } else exit();
    });
    document.body.appendChild(exitBar);
    return exitBar;
  }

  function onKey(event) {
    if (!active) return;
    if (event.key === "Escape") {
      event.preventDefault();
      exit();
      return;
    }
    if (event.key === "PageDown" || event.key === "ArrowDown" || event.key === " ") {
      event.preventDefault();
      nextPage();
      return;
    }
    if (event.key === "PageUp" || event.key === "ArrowUp") {
      event.preventDefault();
      prevPage();
    }
  }

  function enter() {
    if (active) return;
    var body = document.body;
    var doc = article();
    previousEditable = doc ? doc.getAttribute("contenteditable") : null;
    if (doc) doc.setAttribute("contenteditable", "false");
    body.classList.add("docs-presenting");
    active = true;
    buildExitBar();
    document.addEventListener("keydown", onKey, true);
    if (window.GBInputMode) {
      window.GBInputMode.enter({
        name: "docs-present",
        labelKey: "docs-presenting",
        labelFallback: "Presenting",
        destination: docsT("docs-input-destination", "the document presentation"),
        keyboard: true,
        escape: true,
        fullscreen: true,
        fullscreenElement: document.documentElement,
        exitOnFullscreenLoss: true,
        exitLabelKey: "docs-present-exit",
        exitFallback: "Exit presentation",
        onExit: function () { exit(); }
      });
    } else if (document.documentElement.requestFullscreen && !document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(function (err) {
        console.debug("[gb-docs] Fullscreen request failed:", err);
      });
    }
    window.scrollTo({ top: 0, behavior: "auto" });
  }

  function exit() {
    if (!active) return;
    active = false;
    if (window.GBInputMode && window.GBInputMode.isActive("docs-present")) {
      window.GBInputMode.exit("docs-present", { reason: "api" });
    }
    document.body.classList.remove("docs-presenting");
    document.removeEventListener("keydown", onKey, true);
    var doc = article();
    if (doc) {
      if (previousEditable === null) doc.removeAttribute("contenteditable");
      else doc.setAttribute("contenteditable", previousEditable);
    }
    if (exitBar) {
      exitBar.remove();
      exitBar = null;
    }
    if (document.fullscreenElement && document.exitFullscreen) {
      document.exitFullscreen().catch(function (err) {
        console.debug("[gb-docs] Exit fullscreen failed:", err);
      });
    }
  }

  function toggle() {
    if (active) exit();
    else enter();
  }

  document.addEventListener("fullscreenchange", function () {
    if (!document.fullscreenElement && active) exit();
  });

  window.DocsPresent = {
    enter: enter,
    exit: exit,
    toggle: toggle,
    isActive: function () { return active; },
    nextPage: nextPage,
    prevPage: prevPage,
  };
})();
