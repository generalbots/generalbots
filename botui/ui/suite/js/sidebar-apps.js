"use strict";


window.GBSidebarApps = window.GBSidebarApps || {};

(function (mod) {
  var SWITCH_KEY = "gb-sidebar-apps-on";

  function tr(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  mod.applyCollapsed = function () {
    var p = window.GBLauncherAppsPrefs;
    document
      .querySelectorAll(".chat-sidebar-collapsed-icons [data-app]")
      .forEach(function (el) {
        el.hidden = !!(p && !p.isEnabled(el.getAttribute("data-app")));
      });
  };

  function appsOn() {
    try {
      return localStorage.getItem(SWITCH_KEY) === "1";
    } catch (e) {
      return true;
    }
  }

  function appIcon(app) {
    return (
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' +
      (app.icon || "") +
      "</svg>"
    );
  }

  mod.railApps = function () {
    var previewOn = !!(window.GBPreviewMode && window.GBPreviewMode.isOn());
    var WM = window.__GBWindowManager || {};
    return (window.APPS_REGISTRY || [])
      .filter(function (a) {
        // #3377/#3378/#3436 — internal and admin-only entries never appear.
        if (a.internal === true || a.launcher_visibility === "internal") return false;
        if (a.admin === true || a.launcher_visibility === "admin") {
          return !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
        }
        if (a.launcher_visibility === "always") return true;
        if ((a.preview || a.launcher_visibility === "preview") && !previewOn) return false;
        return true;
      })
      .slice()
      .sort(function (a, b) {
        return String(a.title || a.id).localeCompare(String(b.title || b.id));
      });
  };

  function visibleApps() {
    var p = window.GBLauncherAppsPrefs;
    return mod.railApps().filter(function (a) {
      return !p || p.isEnabled(a.id);
    });
  }

  mod.render = function () {
    var nav = document.getElementById("sidebarAppsNav");
    if (!nav || nav.dataset.gbAppsBound === "1") return;

    nav.innerHTML = "";
    var wrap = document.createElement("div");
    wrap.className = "gb-side-apps";

    var head = document.createElement("div");
    head.className = "gb-side-apps-head";
    var title = document.createElement("span");
    title.className = "gb-side-apps-title";
    var count = document.createElement("span");
    count.className = "gb-side-apps-count";
    var swLabel = document.createElement("label");
    swLabel.className = "gb-side-switch";
    swLabel.title = tr("sidebar-apps-toggle", "Show/hide apps");
    var sw = document.createElement("input");
    sw.type = "checkbox";
    sw.checked = appsOn();
    sw.setAttribute("aria-label", tr("sidebar-apps-toggle-aria", "Toggle apps panel"));
    var slider = document.createElement("span");
    slider.className = "gb-side-switch-slider";
    swLabel.appendChild(sw);
    swLabel.appendChild(slider);
    head.appendChild(title);
    head.appendChild(count);
    head.appendChild(swLabel);

    var body = document.createElement("div");
    body.className = "gb-side-apps-body";
    if (!sw.checked) body.hidden = true;

    var search = document.createElement("input");
    search.type = "search";
    search.className = "gb-side-apps-search";
    search.placeholder = tr("sidebar-apps-filter", "Filter apps…");
    search.setAttribute("aria-label", tr("sidebar-apps-filter-aria", "Filter apps"));

    var grid = document.createElement("div");
    grid.className = "gb-side-apps-grid";

    var previewRow = document.createElement("div");
    previewRow.className = "gb-side-preview";
    var previewLabel = document.createElement("span");
    previewLabel.className = "gb-side-preview-label";
    previewLabel.textContent = tr("sidebar-preview", "Preview mode");
    var previewSwitchLabel = document.createElement("label");
    previewSwitchLabel.className = "gb-side-switch";
    previewSwitchLabel.title = tr("sidebar-preview-hint", "Show the applications that are still in preview");
    var previewSwitch = document.createElement("input");
    previewSwitch.type = "checkbox";
    previewSwitch.checked = !!(window.GBPreviewMode && window.GBPreviewMode.isOn());
    previewSwitch.setAttribute("aria-label", tr("sidebar-preview-toggle", "Toggle preview mode"));
    var previewSlider = document.createElement("span");
    previewSlider.className = "gb-side-switch-slider";
    previewSwitchLabel.appendChild(previewSwitch);
    previewSwitchLabel.appendChild(previewSlider);
    previewRow.appendChild(previewLabel);
    previewRow.appendChild(previewSwitchLabel);

    body.appendChild(search);
    body.appendChild(grid);

    var manageBar = document.createElement("div");
    manageBar.className = "gb-side-apps-manage";
    var manageBtn = document.createElement("button");
    manageBtn.type = "button";
    manageBtn.className = "gb-side-manage-btn";
    manageBtn.title = tr("sidebar-apps-manage", "Manage apps");
    manageBtn.setAttribute("aria-label", manageBtn.title);
    manageBtn.setAttribute("aria-expanded", "false");
    manageBtn.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' +
      '<circle cx="12" cy="12" r="3"/>' +
      '<path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.09a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.09a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>' +
      "</svg>";
    var manageLabel = document.createElement("span");
    manageLabel.className = "gb-side-manage-btn-label";
    manageLabel.textContent = tr("sidebar-apps-manage", "Manage apps");
    manageBtn.appendChild(manageLabel);
    manageBtn.addEventListener("click", function () {
      if (window.GBLauncherAppsManage) window.GBLauncherAppsManage.toggle(nav);
    });
    manageBar.appendChild(manageBtn);

    wrap.appendChild(head);
    wrap.appendChild(previewRow);
    wrap.appendChild(body);
    wrap.appendChild(manageBar);
    nav.appendChild(wrap);

    function fill() {
      var reg = visibleApps();
      var allowed = mod.railApps().length;
      title.textContent = tr("sidebar-apps", "Apps");
      grid.innerHTML = "";
      var previewCount = 0;
      reg.forEach(function (app) {
        if (app.preview) previewCount += 1;
        var tile = document.createElement("div");
        tile.className = app.preview
          ? "gb-side-app-tile gb-side-app-tile-preview"
          : "gb-side-app-tile";
        tile.setAttribute("data-app-id", app.id);
        var unavailable = !!app.unavailable_reason;
        if (unavailable) {
          tile.classList.add("gb-side-app-tile-unavailable");
          tile.setAttribute("aria-disabled", "true");
          tile.setAttribute("title", app.unavailable_reason);
        } else {
          tile.setAttribute("title", app.preview ? tr("sidebar-app-preview-title", "{app} (preview)", { app: app.title }) : app.title);
        }
        if (app.preview) tile.setAttribute("data-preview", "1");
        tile.innerHTML =
          '<span class="gb-side-app-icon" style="color:' +
          (app.color || "#88ccff") +
          '">' +
          appIcon(app) +
          "</span>" +
          '<span class="gb-side-app-label"></span>' +
          '<button type="button" class="gb-side-app-hide">×</button>';
        tile.querySelector(".gb-side-app-label").textContent = unavailable
          ? app.title + " — " + app.unavailable_reason
          : app.title;

        var hide = tile.querySelector(".gb-side-app-hide");
        var hideTitle = tr("sidebar-app-hide", "Hide {app} from this bar", { app: app.title });
        hide.title = hideTitle;
        hide.setAttribute("aria-label", hideTitle);
        hide.addEventListener("click", function (ev) {
          ev.stopPropagation();
          if (window.GBLauncherAppsPrefs) window.GBLauncherAppsPrefs.setEnabled(app.id, false);
        });

        tile.addEventListener("click", function () {
          if (unavailable) return;
          if (window.openDeepLink) window.openDeepLink(app.id, {});
        });
        tile.addEventListener("contextmenu", function (ev) {
          ev.preventDefault();
          if (window.GBLauncherAppsPrefs) window.GBLauncherAppsPrefs.setEnabled(app.id, false);
        });
        grid.appendChild(tile);
      });

      if (!reg.length) {
        var empty = document.createElement("div");
        empty.className = "gb-side-apps-empty";
        empty.textContent = allowed
          ? tr("sidebar-apps-empty", "All apps are turned off — use Manage apps below.")
          : tr("sidebar-apps-none", "No apps available");
        grid.appendChild(empty);
      }

      var hidden = allowed - reg.length;
      count.textContent = previewCount
        ? tr("sidebar-apps-count-preview", "{count} (+ {preview} preview)", {
            count: reg.length,
            preview: previewCount,
          })
        : tr("sidebar-apps-count", "{count} apps", { count: reg.length });
      if (hidden > 0) {
        count.textContent +=
          " · " + tr("sidebar-apps-count-off", "{count} off", { count: hidden });
      }
      filter();
    }

    function filter() {
      var q = (search.value || "").toLowerCase().trim();
      grid.querySelectorAll(".gb-side-app-tile").forEach(function (tile) {
        var label = tile.querySelector(".gb-side-app-label");
        var hit =
          !q ||
          (label && label.textContent.toLowerCase().includes(q)) ||
          (tile.getAttribute("data-app-id") || "").includes(q);
        tile.style.display = hit ? "" : "none";
      });
      var hint = grid.querySelector(".gb-side-apps-empty");
      if (hint) hint.style.display = q ? "none" : "";
    }

    sw.addEventListener("change", function () {
      body.hidden = !sw.checked;
      try {
        localStorage.setItem(SWITCH_KEY, sw.checked ? "1" : "0");
      } catch (e) { window.gbLogError ? gbLogError(e, "filter") : console.error("filter", e); }
    });
    previewSwitch.addEventListener("change", function () {
      if (window.GBPreviewMode) window.GBPreviewMode.set(previewSwitch.checked);
      else fill();
    });
    window.addEventListener("gb-preview-changed", function (e) {
      var on = !!(e && e.detail && e.detail.preview);
      if (window.GBPreviewMode) on = window.GBPreviewMode.isOn();
      previewSwitch.checked = on;
    });
    search.addEventListener("input", filter);

    nav.dataset.gbAppsBound = "1";
    fill();
    mod.fillRail = fill;
    mod.applyCollapsed();

    window.addEventListener("gb-apps-catalog-loaded", fill);
  };

  window.addEventListener("gb-launcher-apps-changed", function () {
    if (typeof mod.fillRail === "function") mod.fillRail();
    mod.applyCollapsed();
  });

  window.addEventListener("localeChanged", function () {
    var nav = document.getElementById("sidebarAppsNav");
    if (nav) nav.dataset.gbAppsBound = "";
    mod.render();
  });
})(window.GBSidebarApps);
