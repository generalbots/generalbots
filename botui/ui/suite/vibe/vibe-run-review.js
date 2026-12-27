"use strict";
/* #3472 — Vibe: split review with change navigation, a collapsible output
   pane and inline recovery. Run context and Deploy confirmation live in
   vibe-run-context.js. */
(function () {
  var reviewRows = [];
  var reviewChanges = [];
  var reviewCurrent = -1;
  var reviewFile = "";
  var reviewProjectId = "";
  var reviewProjectName = "";
  var reviewBranch = "";
  var reviewGeneration = 0;
  var reviewTimer = null;
  var reviewRoot = null;
  var reviewProjectTimer = null;
  var reviewOutputTimer = null;
  var reviewTickTimer = null;
  var lastCollapseFocus = null;
  var MAX_ASK_CONTEXT = 240;
  var MAX_SNIPPET = 600;
  function newestRunDock() {
    var roots = Array.prototype.slice.call(document.querySelectorAll("#vibeRunDock"));
    for (var i = roots.length - 1; i >= 0; i--) {
      var win = roots[i].closest(".window-element-glass, .window-element");
      if (!win || !win.classList.contains("closing")) return roots[i];
    }
    return null;
  }
  function activeRoot() {
    if (reviewRoot && reviewRoot.isConnected) {
      var win = reviewRoot.closest(".window-element-glass, .window-element");
      if (!win || !win.classList.contains("closing")) return reviewRoot;
    }
    var fresh = newestRunDock();
    if (fresh) reviewRoot = fresh;
    else reviewRoot = null;
    return reviewRoot;
  }
  function byId(id) {
    var root = activeRoot();
    if (root && typeof root.querySelector === "function") return root.querySelector("#" + id);
    return document.getElementById(id);
  }
  function clearReviewView() {
    var before = byId("vibeReviewBefore");
    var after = byId("vibeReviewAfter");
    if (before) before.textContent = "";
    if (after) after.textContent = "";
    var empty = byId("vibeReviewEmpty");
    if (empty) empty.hidden = true;
    reviewRows = [];
    reviewChanges = [];
    reviewCurrent = -1;
  }
  function applyParams(text, params) {
    if (!params) return String(text == null ? "" : text);
    return Object.keys(params).reduce(function (out, name) {
      var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
      return out.replace(pattern, function () { return String(params[name] == null ? "" : params[name]); });
    }, String(text == null ? "" : text));
  }
  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (value == null) value = fallback == null ? key : fallback;
    return applyParams(value, params);
  }
  function askContext(project, projectId, branch, file, row, includeSnippet) {
    var text = t("vibe-review-ask-context",
      "Project: {project} ({projectId}) · Branch: {branch} · File: {file}", {
        project: project, projectId: projectId, branch: branch, file: file
      });
    if (!includeSnippet) return text;
    var code = [row && row.left, row && row.right].filter(function (line) {
      return line != null && String(line) !== "";
    }).join("\n").slice(0, MAX_SNIPPET);
    if (!code) return text;
    var prefix = t("vibe-review-snippet-context", "selected change: {code}", { code: "" });
    var separator = " · ";
    var room = MAX_ASK_CONTEXT - text.length - separator.length - prefix.length;
    if (room <= 0) return text;
    return text + separator + t("vibe-review-snippet-context", "selected change: {code}",
      { code: code.slice(0, room) });
  }
  function context() {
    return window.VibeRunContext || {
      projectName: function () { return String(window.currentProject || ""); },
      projectId: function () { return window.currentProjectId || ""; },
      branchName: function () { return "main"; },
      activeFile: function () { return ""; }
    };
  }
  function api(path) {
    if (typeof window.vibeApi === "function") return window.vibeApi(path);
    return vibeAuthFetch(path).then(function (response) {
      return response.json().catch(function () { return { success: false, error: "HTTP " + response.status }; });
    });
  }
  function status(message, isError) {
    var node = byId("vibeReviewStatus");
    if (!node) return;
    node.textContent = message || "";
    node.dataset.state = isError ? "error" : "";
  }
  function lineCount(diff) {
    return String(diff || "").split(/\r?\n/).length;
  }
  function pairDiff(diff) {
    var rows = [];
    var removals = [];
    var additions = [];
    function flush() {
      var max = Math.max(removals.length, additions.length);
      for (var i = 0; i < max; i++) {
        var left = i < removals.length ? removals[i] : "";
        var right = i < additions.length ? additions[i] : "";
        rows.push({ left: left, right: right, change: !!(left || right) });
      }
      removals = [];
      additions = [];
    }
    String(diff || "").split(/\r?\n/).forEach(function (line) {
      if (!line) return;
      if (line.indexOf("@@") === 0) {
        flush();
        rows.push({ left: line, right: line, hunk: true });
      } else if (line.indexOf("diff ") === 0 || line.indexOf("index ") === 0 ||
        line.indexOf("--- ") === 0 || line.indexOf("+++ ") === 0) {
        flush();
      } else if (line.charAt(0) === "-") {
        removals.push(line.slice(1));
      } else if (line.charAt(0) === "+") {
        additions.push(line.slice(1));
      } else {
        flush();
        rows.push({ left: line.slice(1), right: line.slice(1), change: false });
      }
    });
    flush();
    return rows;
  }
  function paintReview() {
    var before = byId("vibeReviewBefore");
    var after = byId("vibeReviewAfter");
    if (!before || !after) return;
    before.textContent = "";
    after.textContent = "";
    reviewChanges = [];
    reviewRows.forEach(function (row, index) {
      var left = document.createElement("span");
      left.className = "vibe-review-line" + (row.change ? " is-change" : "");
      left.textContent = row.hunk ? row.left : (row.left || " ");
      left.dataset.row = String(index);
      var right = document.createElement("span");
      right.className = "vibe-review-line" + (row.change ? " is-change" : "");
      right.textContent = row.hunk ? row.right : (row.right || " ");
      right.dataset.row = String(index);
      if (row.change) reviewChanges.push(index);
      before.appendChild(left);
      after.appendChild(right);
    });
    var empty = byId("vibeReviewEmpty");
    if (empty) empty.hidden = reviewRows.length > 0;
    reviewCurrent = -1;
    navigate(1, true);
  }
  function navigate(direction, silent) {
    if (!reviewChanges.length) {
      if (!silent) status(t("vibe-review-no-changes", "No changed lines to move through."), false);
      return;
    }
    var position = reviewCurrent;
    if (position < 0) position = direction > 0 ? -1 : 0;
    reviewCurrent = (position + direction + reviewChanges.length) % reviewChanges.length;
    var row = reviewChanges[reviewCurrent];
    var scope = activeRoot() || document;
    scope.querySelectorAll(".vibe-review-line.is-current").forEach(function (node) {
      node.classList.remove("is-current");
    });
    Array.prototype.forEach.call(scope.querySelectorAll('.vibe-review-line[data-row="' + row + '"]'), function (node) {
      node.classList.add("is-current");
      if (!silent) node.scrollIntoView({ block: "nearest", behavior: "smooth" });
    });
    status(t("vibe-review-change-count", "Change {current} of {total}", {
      current: reviewCurrent + 1,
      total: reviewChanges.length
    }), false);
  }
  function reviewFileLabel(file) {
    var node = byId("vibeReviewFile");
    if (node) node.textContent = file || t("vibe-review-no-file", "No file selected");
  }
  function retryButton(handler) {
    var bar = byId("vibeReviewStatus");
    if (!bar) return;
    bar.textContent = "";
    var message = document.createElement("span");
    message.textContent = t("vibe-review-unavailable", "Could not load the working tree diff.");
    message.style.marginRight = "8px";
    var retry = document.createElement("button");
    retry.type = "button";
    retry.textContent = t("action-retry", "Retry");
    retry.addEventListener("click", handler);
    bar.appendChild(message);
    bar.appendChild(retry);
    bar.dataset.state = "error";
  }
  function sameReviewContext(current) {
    return String(current.projectId() || "") === reviewProjectId &&
      String(current.projectName() || "") === reviewProjectName &&
      String(current.branchName() || "") === reviewBranch;
  }
  function branchParam(branch) {
    return branch ? "&branch=" + encodeURIComponent(branch) : "";
  }
  function loadReview() {
    var current = context();
    var project = current.projectName();
    var generation = ++reviewGeneration;
    reviewProjectId = String(current.projectId() || "");
    reviewProjectName = String(project || "");
    reviewBranch = String(current.branchName() || "main");
    reviewFile = "";
    clearReviewView();
    reviewFileLabel("");
    if (!activeRoot() && !document.getElementById("vibeReviewAsk")) return;
    if (!project || !current.projectId()) {
      status(t("vibe-review-select-project", "Select a project to review its changes."), false);
      return;
    }
    status(t("vibe-review-loading", "Loading changes…"), false);
    var repo = encodeURIComponent(project);
    var branchQuery = branchParam(reviewBranch);
    api("/api/git/status?repo=" + repo + branchQuery).then(function (data) {
      if (generation !== reviewGeneration || !sameReviewContext(current)) return null;
      if (!data || data.error || data.http_status >= 400 || data.success === false) throw new Error((data && data.error) || "status");
      if (data.branch && reviewBranch && String(data.branch) !== reviewBranch) {
        throw new Error("branch mismatch");
      }
      var files = (data && data.files) || [];
      if (!files.length) {
        status(t("vibe-review-clean", "No uncommitted changes in this project."), false);
        reviewRows = [];
        paintReview();
        reviewFile = "";
        reviewFileLabel("");
        return null;
      }
      var wanted = current.activeFile();
      var match = files.find(function (file) {
        return wanted && String(file.file || file).indexOf(wanted) !== -1;
      }) || files[0];
      var file = match && (match.file || match) || "";
      reviewFile = String(file);
      reviewFileLabel(file + " · " + reviewBranch);
      return api("/api/git/diff/" + encodeURIComponent(file) + "?repo=" + repo + branchQuery).then(function (diffData) {
        if (generation !== reviewGeneration || !sameReviewContext(current) ||
            reviewFile !== String(file)) return;
        if (!diffData || diffData.error || diffData.http_status >= 400 || diffData.success === false) throw new Error((diffData && diffData.error) || "diff");
        var diff = diffData && diffData.diff != null ? String(diffData.diff) : "";
        reviewRows = pairDiff(diff);
        paintReview();
        status(t("vibe-review-lines", "{count} line(s) in the diff", { count: lineCount(diff) }), false);
      });
    }).catch(function () {
      if (generation !== reviewGeneration || !sameReviewContext(current)) return;
      retryButton(function () { loadReview(); });
    });
  }
  function toggleCollapse(button, bodyId) {
    var scope = button.closest("#vibeRunDock") || document;
    var body = scope.querySelector("#" + bodyId);
    if (!body) return;
    var expanded = button.getAttribute("aria-expanded") !== "false";
    var scroll = body.scrollTop;
    var hadFocus = body.contains(document.activeElement);
    lastCollapseFocus = document.activeElement;
    button.setAttribute("aria-expanded", expanded ? "false" : "true");
    body.hidden = expanded;
    var arrow = button.querySelector(".vibe-rd-arrow");
    if (arrow) arrow.style.transform = expanded ? "rotate(-90deg)" : "";
    if (!expanded) {
      body.scrollTop = scroll;
      var current = body.querySelector(".vibe-review-line.is-current") || body.querySelector(".vibe-review-line");
      if (hadFocus && current) current.focus({ preventScroll: true });
      else button.focus({ preventScroll: true });
    } else if (lastCollapseFocus && lastCollapseFocus.isConnected) {
      lastCollapseFocus.focus({ preventScroll: true });
    }
  }
  function askAboutChange() {
    if (!reviewChanges.length) {
      status(t("vibe-review-no-change-selected", "Select a changed line first."), false);
      return;
    }
    var rowIndex = reviewChanges[reviewCurrent >= 0 ? reviewCurrent : 0];
    var row = reviewRows[rowIndex] || {};
    var snippet = byId("vibeReviewSnippet");
    var includeSnippet = !!(snippet && snippet.checked);
    var current = context();
    var file = reviewFile || current.activeFile();
    var askedProject = String(reviewProjectId || current.projectId() || "");
    var askedBranch = String(reviewBranch || current.branchName());
    var projectName = reviewProjectName || current.projectName() ||
      t("vibe-projects-unnamed", "Unnamed project");
    var text = askContext(projectName, askedProject, askedBranch,
      file || t("vibe-review-no-file", "No file selected"), row, includeSnippet);
    var question = t("vibe-review-ask-question", "Explain the selected change and suggest a test.");
    var askedGeneration = reviewGeneration;
    var identity = ("vibe-" + (askedProject || projectName || "project") + "-" +
      askedBranch + "-" + (file || "file"))
      .toLowerCase().replace(/[^a-z0-9_.:-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 118);
    var stillThere = function () {
      var live = context();
      var windowProjectId = String(window.currentProjectId || "");
      var liveProjectId = String(live.projectId() || windowProjectId);
      var allowed = liveProjectId === askedProject &&
          (!windowProjectId || String(window.currentProjectId || "") === askedProject) &&
          String(live.branchName() || "") === askedBranch &&
          askedGeneration === reviewGeneration && reviewFile === file;
      if (allowed && typeof window.GBEntityChat !== "undefined") {
        allowed = String(live.projectName() || "") === String(projectName || "");
      }
      return {
        allowed: allowed,
        message: t("vibe-review-reference-gone", "That project or file is no longer selected. Pick it again.")
      };
    };
    if (window.GBEntityChat && typeof window.GBEntityChat.mount === "function") {
      window.GBEntityChat.mount({
        title: t("vibe-review-ask-title", "Ask about this change"),
        entity: {
          type: "app",
          id: identity || "vibe-change",
          name: file || projectName || "vibe",
          branch: askedBranch,
          projectId: askedProject,
          projectName: projectName,
          file: file || ""
        },
        context: text,
        question: question,
        recheck: stillThere
      });
      return;
    }
    if (window.GBContextChat) {
      window.GBContextChat.open({
        section: current.projectName() || "vibe",
        key: file || "vibe",
        context: text,
        question: question,
        recheck: stillThere
      });
    }
  }
  var reviewListeners = [];
  function listenReview(target, type, handler) {
    if (!target) return;
    target.addEventListener(type, handler);
    reviewListeners.push({ target: target, type: type, handler: handler });
  }
  function releaseReviewListeners() {
    reviewListeners.forEach(function (entry) {
      entry.target.removeEventListener(entry.type, entry.handler);
    });
    reviewListeners = [];
  }
  function bindReview() {
    var toggle = byId("vibeReviewToggle");
    if (toggle && toggle.dataset.bound !== "1") {
      toggle.dataset.bound = "1";
      function act(event) {
        if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        toggleCollapse(toggle, "vibeReviewWrap");
      }
      listenReview(toggle, "click", act);
      listenReview(toggle, "keydown", act);
    }
    var outputToggle = byId("vibeOutputToggle");
    if (outputToggle && outputToggle.dataset.bound !== "1") {
      outputToggle.dataset.bound = "1";
      function actOutput(event) {
        if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        toggleCollapse(outputToggle, "vibeOutputWrap");
      }
      listenReview(outputToggle, "click", actOutput);
      listenReview(outputToggle, "keydown", actOutput);
    }
    var prev = byId("vibeReviewPrev");
    if (prev && prev.dataset.bound !== "1") {
      prev.dataset.bound = "1";
      listenReview(prev, "click", function () { navigate(-1, false); });
    }
    var next = byId("vibeReviewNext");
    if (next && next.dataset.bound !== "1") {
      next.dataset.bound = "1";
      listenReview(next, "click", function () { navigate(1, false); });
    }
    var reload = byId("vibeReviewReload");
    if (reload && reload.dataset.bound !== "1") {
      reload.dataset.bound = "1";
      listenReview(reload, "click", loadReview);
    }
    var ask = byId("vibeReviewAsk");
    if (ask && ask.dataset.bound !== "1") {
      ask.dataset.bound = "1";
      listenReview(ask, "click", askAboutChange);
    }
    var retry = byId("vibeRunRetry");
    if (retry && retry.dataset.bound !== "1") {
      retry.dataset.bound = "1";
      listenReview(retry, "click", function () {
        var recovery = byId("vibeRunRecovery");
        if (recovery) recovery.hidden = true;
        if (window.VibeTransport && typeof window.VibeTransport.retry === "function") {
          window.VibeTransport.retry();
        } else if (window.VibeTransport && typeof window.VibeTransport.play === "function") {
          window.VibeTransport.play();
        }
      });
    }
    var openLog = byId("vibeRunOpenLog");
    if (openLog && openLog.dataset.bound !== "1") {
      openLog.dataset.bound = "1";
      listenReview(openLog, "click", function () {
        if (window.VibeWindows && window.VibeWindows.openRunDock) window.VibeWindows.openRunDock();
        var log = byId("vibeRunnerLogList");
        if (log) log.focus();
      });
    }
  }
  function updateOutput() {
    var pre = byId("vibeRunOutputText");
    if (!pre) return;
    var lines = [];
    var runId = byId("vibeRunId");
    var state = byId("vibeRunState");
    var outcome = byId("vibeRunOutcome");
    if (runId) lines.push(runId.textContent || "—");
    if (state) lines.push(t("vibe-review-state", "State: {state}", { state: state.textContent || "—" }));
    if (outcome && outcome.textContent) lines.push(outcome.textContent);
    var log = byId("vibeRunnerLogList");
    if (log) {
      var entries = log.querySelectorAll(".vibe-runner-log-line");
      Array.prototype.slice.call(entries, -20).forEach(function (line) {
        lines.push(String(line.textContent || "").trim());
      });
    }
    pre.textContent = lines.join("\n");
  }
  function monitorRecovery() {
    var stateEl = byId("vibeRunState");
    var recovery = byId("vibeRunRecovery");
    if (!stateEl || !recovery) return;
    var value = String(stateEl.textContent || "").toUpperCase();
    var failed = value === "FAILED" || value === "CANCELLED" || value === "EXPIRED";
    if (!failed) {
      recovery.hidden = true;
      return;
    }
    var text = byId("vibeRunRecoveryText");
    if (text) {
      text.textContent = t("vibe-review-recovery", "The run did not finish. Its output is preserved — retry or open the log.");
    }
    recovery.hidden = false;
  }
  function tick() {
    if (!activeRoot()) return;
    bindReview();
    monitorRecovery();
    updateOutput();
  }
  function armTick() {
    if (reviewTimer) {
      clearInterval(reviewTimer);
      reviewTimer = null;
    }
    tick();
    reviewTimer = window.setInterval(tick, 1500);
  }
  function mount(root) {
    reviewRoot = root || newestRunDock();
    if (!reviewRoot) return;
    armTick();
    loadReview();
  }
  function unmount() {
    if (reviewTimer) {
      clearInterval(reviewTimer);
      reviewTimer = null;
    }
    if (reviewProjectTimer) {
      clearTimeout(reviewProjectTimer);
      reviewProjectTimer = null;
    }
    if (reviewOutputTimer) {
      clearTimeout(reviewOutputTimer);
      reviewOutputTimer = null;
    }
    if (reviewTickTimer) {
      clearTimeout(reviewTickTimer);
      reviewTickTimer = null;
    }
    reviewGeneration += 1;
    reviewProjectId = "";
    reviewProjectName = "";
    reviewBranch = "";
    reviewFile = "";
    reviewRows = [];
    reviewChanges = [];
    reviewCurrent = -1;
    releaseReviewListeners();
    reviewRoot = null;
    lastCollapseFocus = null;
  }

  document.addEventListener("htmx:load", function () {
    if (reviewTickTimer) clearTimeout(reviewTickTimer);
    reviewTickTimer = window.setTimeout(tick, 50);
  });
  document.addEventListener("htmx:afterSwap", function () {
    if (reviewTickTimer) clearTimeout(reviewTickTimer);
    reviewTickTimer = window.setTimeout(tick, 50);
  });
  function reloadForContextChange() {
    reviewGeneration += 1;
    reviewProjectId = "";
    reviewProjectName = "";
    reviewBranch = "";
    reviewFile = "";
    reviewRows = [];
    reviewChanges = [];
    reviewCurrent = -1;
    if (reviewProjectTimer) {
      clearTimeout(reviewProjectTimer);
      reviewProjectTimer = null;
    }
    clearReviewView();
    reviewFileLabel("");
    if (!activeRoot() && !document.getElementById("vibeReviewAsk")) return;
    status(t("vibe-review-loading", "Loading changes…"), false);
    reviewProjectTimer = window.setTimeout(function () {
      reviewProjectTimer = null;
      loadReview();
    }, 120);
  }
  document.addEventListener("gb:vibe-project", reloadForContextChange);
  document.addEventListener("gb:vibe-branch", reloadForContextChange);
  document.addEventListener("gb:vibe-run", function () {
    if (reviewOutputTimer) clearTimeout(reviewOutputTimer);
    reviewOutputTimer = window.setTimeout(function () {
      reviewOutputTimer = null;
      updateOutput();
    }, 100);
  });
  document.addEventListener("gb:vibe-run-finished", function () {
    if (reviewTickTimer) clearTimeout(reviewTickTimer);
    reviewTickTimer = window.setTimeout(tick, 100);
  });
  document.addEventListener("gb-window-close", function (event) {
    var id = event && event.detail && event.detail.id;
    if (id !== "vibe-run" && id !== "vibe") return;
    unmount();
  });
  function init() {
    if (!document.getElementById("vibeRunDock") && !document.getElementById("vibeReviewAsk")) return;
    reviewRoot = newestRunDock();
    bindReview();
    if (!reviewRoot) return;
    armTick();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  window.VibeRunReview = {
    load: loadReview,
    mount: mount,
    unmount: unmount,
    bind: bindReview,
    next: function () { navigate(1, false); },
    prev: function () { navigate(-1, false); }
  };
})();
