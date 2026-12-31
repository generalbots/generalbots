"use strict";
/* #4270 — Project entry point for the shared milestone link picker.
 * The picker is mounted in the project workspace and follows the selected
 * project revision; the Goals page mounts the same component in its modal. */
(function (window) {
  var mountedProject = "";
  var SECTION_ID = "project-milestone-acceptance";

  function ensureSection() {
    var section = document.getElementById(SECTION_ID);
    if (section) return section;
    var main = document.querySelector(".project-main");
    if (!main) return null;
    section = document.createElement("section");
    section.id = SECTION_ID;
    section.className = "project-milestone-acceptance";
    section.hidden = true;
    section.setAttribute("role", "region");
    section.setAttribute("aria-label", typeof window.gbT === "function"
      ? window.gbT("goals-milestone-title", "Acceptance milestones")
      : "Acceptance milestones");
    section.innerHTML = '<div class="project-milestone-picker-host"></div>';
    // #4828 — after the Gantt view like the status panel, so the primary
    // canvas keeps its height and secondary panels scroll below it.
    main.appendChild(section);
    return section;
  }

  function refresh() {
    if (typeof window.projectIsLoaded !== "function" || !window.projectIsLoaded()) return;
    var projectId = window.currentProjectId ? String(window.currentProjectId) : "";
    if (!projectId) return;
    var section = ensureSection();
    if (!section) return;
    section.hidden = false;
    if (mountedProject === projectId) return;
    mountedProject = projectId;
    var host = section.querySelector(".project-milestone-picker-host");
    if (!host) return;
    if (window.GBMilestoneLinks && typeof window.GBMilestoneLinks.mount === "function") {
      window.GBMilestoneLinks.mount(host, { projectId: projectId });
    }
  }

  function wrapStatusPanel() {
    var panel = window.ProjectStatusPanel;
    if (!panel || panel.__gbMilestoneWrapped || typeof panel.render !== "function") return;
    var original = panel.render;
    panel.render = function () {
      var result = original.apply(this, arguments);
      refresh();
      return result;
    };
    panel.__gbMilestoneWrapped = true;
  }

  wrapStatusPanel();
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () {
      wrapStatusPanel();
      refresh();
    });
  } else {
    wrapStatusPanel();
    refresh();
  }
  window.ProjectMilestones = { refresh: refresh };
})(window);
