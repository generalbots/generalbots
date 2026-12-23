"use strict";
/* #3472 — Vibe run context: project/branch/active file beside Run, a quick
   project switcher and an explicit inline Deploy confirmation. */
(function () {
  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (value == null) value = fallback == null ? key : fallback;
    if (!params) return String(value);
    return Object.keys(params).reduce(function (out, name) {
      var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
      return out.replace(pattern, String(params[name] == null ? "" : params[name]));
    }, String(value));
  }

  function projectName() {
    var name = String(window.currentProject || "").trim();
    if (name) return name;
    if (window.VibeShell && typeof window.VibeShell.projectName === "function") {
      var shellName = String(window.VibeShell.projectName() || "").trim();
      if (shellName && shellName !== "vibe") return shellName;
      if (window.VibeShell.toolbar) return "";
    }
    try {
      return String(sessionStorage.getItem("gb-vibe-project-name") || "").trim();
    } catch (e) {
      return "";
    }
  }

  function projectId() {
    if (window.currentProjectId) return String(window.currentProjectId);
    if (window.VibeShell && typeof window.VibeShell.projectId === "function") {
      var shellId = window.VibeShell.projectId();
      if (shellId) return String(shellId);
      if (window.VibeShell.toolbar) return "";
    }
    try {
      return String(sessionStorage.getItem("gb-vibe-project-id") || "");
    } catch (e) {
      return "";
    }
  }

  function selectionLoading() {
    var tb = window.VibeShell && window.VibeShell.toolbar;
    return !!(tb && typeof tb.selectionPending === "function" && tb.selectionPending());
  }

  function branchName() {
    var select = document.getElementById("vibeShellBranchSelect");
    return select && !select.disabled && select.value ? String(select.value) : "main";
  }

  function activeFile() {
    var code = window.VibeDialogs && window.VibeDialogs.__code;
    var current = code && code.state && code.state.current;
    return current ? String(current) : "";
  }

  function selectedProjectKind() {
    var kind = String(window.currentProjectKind || "").toLowerCase();
    if (kind) return kind;
    try {
      var pid = projectId();
      if (pid && typeof knownProjects !== "undefined" && Array.isArray(knownProjects)) {
        var match = knownProjects.find(function (project) {
          var id = project && (project.project_id || project.id);
          return id != null && String(id) === pid;
        });
        if (match && match.project_type) return String(match.project_type).toLowerCase();
      }
    } catch (e) { /* project kind is optional guidance context */ }
    return "";
  }

  function publishGuidanceText() {
    var kind = selectedProjectKind();
    var guidance = window.VibePublishGuidance;
    if (guidance && typeof guidance.summary === "function") {
      return guidance.summary(kind || "website");
    }
    return "Static website publish limits: 256 MiB total, 4,000 files, " +
      "25 MiB per file (the generalbots.org websites fit these limits). " +
      "If a site exceeds a limit, trim the largest files/directories, " +
      "set Publish directory to the static root (for example site), or " +
      "offload large media to object storage/CDN, reference its URL in the " +
      "site, and remove it from the published directory (git-backed repos " +
      "can also mark large assets export-ignore in .gitattributes). Only " +
      "files under Publish directory are published; rejection errors list " +
      "actual bytes/files and the largest directories and files.";
  }

  var deployTargetRevision = 0;

  function deployTarget() {
    return {
      projectId: String(projectId() || ""),
      projectName: projectName(),
      branch: branchName(),
      environment: String(window.vibeEnvironment || window.currentEnvironment || "production"),
      revision: deployTargetRevision
    };
  }

  function sameDeployTarget(a, b) {
    return a && b && a.revision === b.revision &&
      a.projectId === b.projectId && a.branch === b.branch && a.environment === b.environment;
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

  function sameProjectOptions(quick, main) {
    if (quick.options.length !== main.options.length) return false;
    for (var i = 0; i < main.options.length; i++) {
      var left = quick.options[i];
      var right = main.options[i];
      if (!left || !right) return false;
      if (String(left.value) !== String(right.value)) return false;
      if (String(left.textContent) !== String(right.textContent)) return false;
    }
    return true;
  }

  function syncQuickProjects() {
    var quick = document.getElementById("vibeRunQuickProject");
    var main = document.getElementById("vibeShellProjectSelect");
    if (!quick || !main) return;
    if (!sameProjectOptions(quick, main)) {
      quick.textContent = "";
      Array.prototype.forEach.call(main.options, function (option) {
        var copy = document.createElement("option");
        copy.value = option.value;
        copy.textContent = option.textContent;
        quick.appendChild(copy);
      });
    }
    quick.disabled = main.disabled || !main.options.length || !projectId() || selectionLoading();
    quick.value = main.value || "";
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
    if (quick) {
      var main = document.getElementById("vibeShellProjectSelect");
      quick.disabled = !projectId() || selectionLoading() ||
        !!(main && (main.disabled || !main.options.length));
    }
  }

  function deployConfirmation(button) {
    var tb = window.VibeShell && window.VibeShell.toolbar;
    if (button.disabled || (tb && typeof tb.selectionReady === "function" && !tb.selectionReady())) {
      return false;
    }
    if (button.dataset.vibeDeployConfirmed === "1") {
      delete button.dataset.vibeDeployConfirmed;
      return true;
    }
    var existing = document.getElementById("vibeDeployConfirm");
    if (existing) existing.remove();
    var snapshot = deployTarget();
    var parent = button.closest(".vibe-shell-tb-group") || button.parentNode;
    var row = document.createElement("div");
    row.className = "vibe-deploy-confirm";
    row.id = "vibeDeployConfirm";
    row.setAttribute("role", "group");
    var label = document.createElement("span");
    label.textContent = t("vibe-review-deploy-confirm",
      "Deploy {project} to production?", { project: snapshot.projectName || t("vibe-projects-unnamed", "Unnamed project") }) +
      " · " + snapshot.branch;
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
      var ready = !window.VibeShell || !window.VibeShell.toolbar ||
        typeof window.VibeShell.toolbar.selectionReady !== "function" ||
        window.VibeShell.toolbar.selectionReady();
      if (!ready || !sameDeployTarget(snapshot, deployTarget())) {
        delete button.dataset.vibeDeployConfirmed;
        button.focus();
        return;
      }
      button.dataset.vibeDeployConfirmed = "1";
      button.click();
    });
    cancel.addEventListener("click", function () {
      row.remove();
      button.focus();
    });
    var guidance = document.createElement("div");
    guidance.className = "vibe-deploy-guidance";
    guidance.id = "vibeDeployGuidance";
    guidance.setAttribute("role", "note");
    guidance.textContent = publishGuidanceText();
    row.appendChild(label);
    row.appendChild(confirm);
    row.appendChild(cancel);
    row.appendChild(guidance);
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
        deployTargetRevision += 1;
        syncQuickProjects();
        updateContext();
      });
    }
    var branch = document.getElementById("vibeShellBranchSelect");
    if (branch && branch.dataset.runContextBound !== "1") {
      branch.dataset.runContextBound = "1";
      branch.addEventListener("change", function () {
        deployTargetRevision += 1;
        updateContext();
      });
    }
    var runBtn = document.querySelector(".vibe-shell-tb-run .vibe-shell-tb-label");
    if (runBtn) runBtn.textContent = t("vibe-review-run-project", "Run project");
    var deployBtn = document.querySelector(".vibe-shell-tb-deploy .vibe-shell-tb-label");
    if (deployBtn) deployBtn.textContent = t("vibe-review-deploy-project", "Deploy…");
  }

  function tick() {
    ensureContextBar();
    syncQuickProjects();
    updateContext();
  }

  document.addEventListener("htmx:load", function () { window.setTimeout(tick, 50); });
  document.addEventListener("htmx:afterSwap", function () { window.setTimeout(tick, 50); });
  document.addEventListener("gb:vibe-project", function () {
    deployTargetRevision += 1;
    syncQuickProjects();
    updateContext();
  });
  document.addEventListener("gb:vibe-branch", updateContext);

  function init() {
    bindDeploy();
    bindToolbar();
    tick();
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.interval === "function") {
      window.GBAppLifecycle.interval("vibe", tick, 1500);
    } else {
      window.setInterval(tick, 1500);
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  window.VibeRunContext = {
    projectName: projectName,
    projectId: projectId,
    branchName: branchName,
    activeFile: activeFile,
    syncProjects: syncQuickProjects,
    refresh: tick
  };
})();
