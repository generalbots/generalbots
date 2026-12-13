"use strict";
/* #3472 — Vibe: project/branch/file context near Run, a quick project
   switcher, a split review with change navigation, a collapsible output pane
   and inline (non-blocking) recovery. Run and Deploy stay separate, and Deploy
   always needs an explicit confirmation. */
(function () {
  var reviewRows = [];
  var reviewChanges = [];
  var reviewCurrent = -1;
  var lastCollapseFocus = null;
  var collapsedReview = false;

  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback) : fallback;
    if (!params) return value;
    Object.keys(params).forEach(function (name) {
      value = value.split("{" + name + "}").join(String(params[name]));
    });
    return value;
  }

  function projectName() {
    return String(window.currentProject || "").trim();
  }

  function projectId() {
    return window.currentProjectId || "";
  }

  function branchName() {
    var select = document.getElementById("vibeShellBranchSelect");
    return select && select.value ? String(select.value) : "main";
  }

  function activeFile() {
    var code = window.VibeDialogs && window.VibeDialogs.__code;
    var current = code && code.state && code.state.current;
    return current ? String(current) : "";
  }

  function api(path) {
    if (typeof window.vibeApi === "function") return window.vibeApi(path);
    return fetch(path, { credentials: "same-origin" }).then(function (response) {
      return response.json().catch(function () { return { success: false, error: "HTTP " + response.status }; });
    });
  }

  function toolbar() {
    return document.getElementById("vibeShellToolbar");
  }

  function ensureContextBar() {
    var bar = toolbar();
    if (!bar || document.getElementById("vibeRunContext")) return;
    var runGroup = bar.querySelector(".vibe-shell-tb-run-group");
    if (!runGroup) return;
    var box = document.createElement("div");
    box.className = "vibe-run-context";
    box.id = "vibeRunContext";
    var select = document.createElement("select");
    select.id = "vibeRunQuickProject";
    select.setAttribute("aria-label", t("vibe-review-quick-switch", "Switch project"));
    select.title = t("vibe-review-quick-switch", "Switch project");
    select.addEventListener("change", function () {
      var main = document.getElementById("vibeShellProjectSelect");
      if (!main || !select.value) return;
      main.value = select.value;
      main.dispatchEvent(new Event("change", { bubbles: true }));
      updateContext();
    });
    var text = document.createElement("span");
    text.className = "vibe-run-context-text";
    text.id = "vibeRunContextText";
    text.title = t("vibe-review-context", "Project, branch and active file");
    box.appendChild(select);
    box.appendChild(text);
    runGroup.appendChild(box);
    syncQuickProjects();
  }

  function syncQuickProjects() {
    var quick = document.getElementById("vibeRunQuickProject");
    var main = document.getElementById("vibeShellProjectSelect");
    if (!quick || !main) return;
    var previous = quick.value;
    quick.textContent = "";
    Array.prototype.forEach.call(main.options, function (option) {
      var copy = document.createElement("option");
      copy.value = option.value;
      copy.textContent = option.textContent;
      quick.appendChild(copy);
    });
    quick.disabled = main.disabled || !main.options.length;
    if (previous && main.querySelector('option[value="' + previous.replace(/"/g, '\\"') + '"]')) quick.value = previous;
    else quick.value = main.value || "";
  }

  function updateContext() {
    var text = document.getElementById("vibeRunContextText");
    var quick = document.getElementById("vibeRunQuickProject");
    if (!text) return;
    var file = activeFile();
    text.textContent = "";
    var projectSpan = document.createElement("span");
    projectSpan.textContent = projectName() || t("vibe-projects-unnamed", "Unnamed project");
    var branchSpan = document.createElement("span");
    branchSpan.textContent = " · " + branchName();
    var fileSpan = document.createElement("span");
    fileSpan.className = "vibe-run-context-file";
    fileSpan.textContent = file ? " · " + file : "";
    text.appendChild(projectSpan);
    text.appendChild(branchSpan);
    text.appendChild(fileSpan);
    text.title = projectSpan.textContent + branchSpan.textContent + fileSpan.textContent;
    if (quick) quick.disabled = !projectId();
  }

  function status(message, isError) {
    var node = document.getElementById("vibeReviewStatus");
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
    var before = document.getElementById("vibeReviewBefore");
    var after = document.getElementById("vibeReviewAfter");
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
    var empty = document.getElementById("vibeReviewEmpty");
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
    document.querySelectorAll(".vibe-review-line.is-current").forEach(function (node) {
      node.classList.remove("is-current");
    });
    Array.prototype.forEach.call(document.querySelectorAll('.vibe-review-line[data-row="' + row + '"]'), function (node) {
      node.classList.add("is-current");
      if (!silent) node.scrollIntoView({ block: "nearest", behavior: "smooth" });
    });
    status(t("vibe-review-change-count", "Change {current} of {total}", {
      current: reviewCurrent + 1,
      total: reviewChanges.length
    }), false);
  }

  function reviewFileLabel(file) {
    var node = document.getElementById("vibeReviewFile");
    if (node) node.textContent = file || t("vibe-review-no-file", "No file selected");
  }

  function retryButton(handler) {
    var bar = document.getElementById("vibeReviewStatus");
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

  function loadReview() {
    var project = projectName();
    reviewFileLabel("");
    if (!project || !projectId()) {
      status(t("vibe-review-select-project", "Select a project to review its changes."), false);
      return;
    }
    status(t("vibe-review-loading", "Loading changes…"), false);
    var repo = encodeURIComponent(project);
    api("/api/git/status?repo=" + repo).then(function (data) {
      if (!data || data.http_status >= 400 || data.success === false) throw new Error((data && data.error) || "status");
      var files = (data && data.files) || [];
      if (!files.length) {
        status(t("vibe-review-clean", "No uncommitted changes in this project."), false);
        reviewRows = [];
        paintReview();
        reviewFileLabel("");
        return null;
      }
      var wanted = activeFile();
      var match = files.find(function (file) {
        return wanted && String(file.file || file).indexOf(wanted) !== -1;
      }) || files[0];
      var file = match && (match.file || match) || "";
      reviewFileLabel(file + " · " + branchName());
      return api("/api/git/diff/" + encodeURIComponent(file) + "?repo=" + repo).then(function (diffData) {
        if (!diffData || diffData.http_status >= 400 || diffData.success === false) throw new Error((diffData && diffData.error) || "diff");
        var diff = diffData && diffData.diff != null ? String(diffData.diff) : "";
        reviewRows = pairDiff(diff);
        paintReview();
        status(t("vibe-review-lines", "{count} line(s) in the diff", { count: lineCount(diff) }), false);
      });
    }).catch(function () {
      retryButton(function () { loadReview(); });
    });
  }

  function toggleCollapse(button, bodyId, arrowSelector) {
    var body = document.getElementById(bodyId);
    if (!body) return;
    var expanded = button.getAttribute("aria-expanded") !== "false";
    var scroll = body.scrollTop;
    var hadFocus = body.contains(document.activeElement);
    lastCollapseFocus = document.activeElement;
    button.setAttribute("aria-expanded", expanded ? "false" : "true");
    body.hidden = expanded;
    if (bodyId === "vibeReviewWrap") collapsedReview = expanded;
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
    var snippet = document.getElementById("vibeReviewSnippet");
    var includeSnippet = !!(snippet && snippet.checked);
    var file = activeFile();
    var context = t("vibe-review-ask-context", "{project} · {branch} · {file}", {
      project: projectName() || t("vibe-projects-unnamed", "Unnamed project"),
      branch: branchName(),
      file: file || t("vibe-review-no-file", "No file selected")
    });
    if (includeSnippet) {
      var code = [row.left, row.right].filter(Boolean).join("\n").slice(0, 600);
      if (code) {
        context += " · " + t("vibe-review-snippet-context", "selected change: {code}", { code: code });
      }
    }
    var question = t("vibe-review-ask-question", "Explain the selected change and suggest a test.");
    var askedProject = String(projectId() || "");
    var id = ("vibe-" + (projectName() || "project") + "-" + (file || "file"))
      .toLowerCase().replace(/[^a-z0-9_.:-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 118);
    var stillThere = function () {
      return {
        allowed: String(window.currentProjectId || "") === askedProject,
        message: t("vibe-review-reference-gone", "That project or file is no longer selected. Pick it again.")
      };
    };
    if (window.GBEntityChat && typeof window.GBEntityChat.mount === "function") {
      window.GBEntityChat.mount({
        title: t("vibe-review-ask-title", "Ask about this change"),
        entity: { type: "app", id: id || "vibe-change", name: file || projectName() || "vibe" },
        context: context,
        question: question,
        recheck: stillThere
      });
      return;
    }
    if (window.GBContextChat) {
      window.GBContextChat.open({
        section: projectName() || "vibe",
        key: file || "vibe",
        context: includeSnippet ? context : "",
        question: question
      });
    }
  }

  function bindReview() {
    var toggle = document.getElementById("vibeReviewToggle");
    if (toggle && toggle.dataset.bound !== "1") {
      toggle.dataset.bound = "1";
      function act(event) {
        if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        toggleCollapse(toggle, "vibeReviewWrap");
      }
      toggle.addEventListener("click", act);
      toggle.addEventListener("keydown", act);
    }
    var outputToggle = document.getElementById("vibeOutputToggle");
    if (outputToggle && outputToggle.dataset.bound !== "1") {
      outputToggle.dataset.bound = "1";
      function actOutput(event) {
        if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        toggleCollapse(outputToggle, "vibeOutputWrap");
      }
      outputToggle.addEventListener("click", actOutput);
      outputToggle.addEventListener("keydown", actOutput);
    }
    var prev = document.getElementById("vibeReviewPrev");
    if (prev && prev.dataset.bound !== "1") {
      prev.dataset.bound = "1";
      prev.addEventListener("click", function () { navigate(-1, false); });
    }
    var next = document.getElementById("vibeReviewNext");
    if (next && next.dataset.bound !== "1") {
      next.dataset.bound = "1";
      next.addEventListener("click", function () { navigate(1, false); });
    }
    var reload = document.getElementById("vibeReviewReload");
    if (reload && reload.dataset.bound !== "1") {
      reload.dataset.bound = "1";
      reload.addEventListener("click", loadReview);
    }
    var ask = document.getElementById("vibeReviewAsk");
    if (ask && ask.dataset.bound !== "1") {
      ask.dataset.bound = "1";
      ask.addEventListener("click", askAboutChange);
    }
    var retry = document.getElementById("vibeRunRetry");
    if (retry && retry.dataset.bound !== "1") {
      retry.dataset.bound = "1";
      retry.addEventListener("click", function () {
        var recovery = document.getElementById("vibeRunRecovery");
        if (recovery) recovery.hidden = true;
        if (window.VibeTransport && typeof window.VibeTransport.play === "function") window.VibeTransport.play();
      });
    }
    var openLog = document.getElementById("vibeRunOpenLog");
    if (openLog && openLog.dataset.bound !== "1") {
      openLog.dataset.bound = "1";
      openLog.addEventListener("click", function () {
        if (window.VibeWindows && window.VibeWindows.openRunDock) window.VibeWindows.openRunDock();
        var log = document.getElementById("vibeRunnerLogList");
        if (log) log.focus();
      });
    }
  }

  function reviewPanelExists() {
    return !!document.getElementById("vibeReviewSection");
  }

  function updateOutput() {
    var pre = document.getElementById("vibeRunOutputText");
    if (!pre) return;
    var lines = [];
    var runId = document.getElementById("vibeRunId");
    var state = document.getElementById("vibeRunState");
    var outcome = document.getElementById("vibeRunOutcome");
    if (runId) lines.push(runId.textContent || "—");
    if (state) lines.push(t("vibe-review-state", "State: {state}", { state: state.textContent || "—" }));
    if (outcome && outcome.textContent) lines.push(outcome.textContent);
    var log = document.getElementById("vibeRunnerLogList");
    if (log) {
      var entries = log.querySelectorAll(".vibe-runner-log-line");
      Array.prototype.slice.call(entries, -20).forEach(function (line) {
        lines.push(String(line.textContent || "").trim());
      });
    }
    pre.textContent = lines.join("\n");
  }

  function monitorRecovery() {
    var stateEl = document.getElementById("vibeRunState");
    var recovery = document.getElementById("vibeRunRecovery");
    if (!stateEl || !recovery) return;
    var value = String(stateEl.textContent || "").toUpperCase();
    var failed = value === "FAILED" || value === "CANCELLED" || value === "EXPIRED";
    if (!failed) {
      recovery.hidden = true;
      return;
    }
    var text = document.getElementById("vibeRunRecoveryText");
    if (text) {
      text.textContent = t("vibe-review-recovery", "The run did not finish. Its output is preserved — retry or open the log.");
    }
    recovery.hidden = false;
  }

  function deployConfirmation(button) {
    if (button.dataset.vibeDeployConfirmed === "1") {
      delete button.dataset.vibeDeployConfirmed;
      return true;
    }
    var existing = document.getElementById("vibeDeployConfirm");
    if (existing) existing.remove();
    var parent = button.closest(".vibe-shell-tb-group") || button.parentNode;
    var row = document.createElement("div");
    row.className = "vibe-deploy-confirm";
    row.id = "vibeDeployConfirm";
    row.setAttribute("role", "group");
    var label = document.createElement("span");
    label.textContent = t("vibe-review-deploy-confirm",
      "Deploy {project} to production?", { project: projectName() || t("vibe-projects-unnamed", "Unnamed project") });
    var confirm = document.createElement("button");
    confirm.type = "button";
    confirm.className = "btn-primary btn-sm";
    confirm.textContent = t("vibe-review-deploy", "Deploy");
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-secondary btn-sm";
    cancel.textContent = t("action-cancel", "Cancel");
    confirm.addEventListener("click", function () {
      row.remove();
      button.dataset.vibeDeployConfirmed = "1";
      button.click();
    });
    cancel.addEventListener("click", function () {
      row.remove();
      button.focus();
    });
    row.appendChild(label);
    row.appendChild(confirm);
    row.appendChild(cancel);
    parent.appendChild(row);
    confirm.focus({ preventScroll: true });
    return false;
  }

  function bindDeploy() {
    if (document.documentElement.dataset.vibeDeployBound === "1") return;
    document.documentElement.dataset.vibeDeployBound = "1";
    document.addEventListener("click", function (event) {
      var button = event.target && event.target.closest && event.target.closest(".vibe-shell-tb-deploy");
      if (!button) return;
      if (!deployConfirmation(button)) {
        event.preventDefault();
        event.stopPropagation();
      }
    }, true);
  }

  function bindToolbar() {
    var main = document.getElementById("vibeShellProjectSelect");
    if (main && main.dataset.runContextBound !== "1") {
      main.dataset.runContextBound = "1";
      main.addEventListener("change", function () {
        syncQuickProjects();
        updateContext();
      });
    }
    var branch = document.getElementById("vibeShellBranchSelect");
    if (branch && branch.dataset.runContextBound !== "1") {
      branch.dataset.runContextBound = "1";
      branch.addEventListener("change", updateContext);
    }
    var runBtn = document.querySelector(".vibe-shell-tb-run .vibe-shell-tb-label");
    if (runBtn) runBtn.textContent = t("vibe-review-run-project", "Run project");
    var deployBtn = document.querySelector(".vibe-shell-tb-deploy .vibe-shell-tb-label");
    if (deployBtn) deployBtn.textContent = t("vibe-review-deploy-project", "Deploy…");
  }

  function tick() {
    ensureContextBar();
    if (reviewPanelExists()) bindReview();
    monitorRecovery();
    updateOutput();
  }

  document.addEventListener("htmx:load", function () { window.setTimeout(tick, 50); });
  document.addEventListener("htmx:afterSwap", function () { window.setTimeout(tick, 50); });
  document.addEventListener("gb:vibe-project", function () {
    syncQuickProjects();
    updateContext();
    window.setTimeout(loadReview, 120);
  });
  document.addEventListener("gb:vibe-run", function () { window.setTimeout(updateOutput, 100); });
  document.addEventListener("gb:vibe-run-finished", function () { window.setTimeout(tick, 100); });
  window.addEventListener("resize", function () { if (!collapsedReview) updateOutput(); });

  function init() {
    bindDeploy();
    bindToolbar();
    ensureContextBar();
    tick();
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.interval === "function") {
      window.GBAppLifecycle.interval("vibe", tick, 1500);
    } else {
      window.setInterval(tick, 1500);
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  window.VibeRunReview = { load: loadReview, next: function () { navigate(1, false); }, prev: function () { navigate(-1, false); } };
})();
