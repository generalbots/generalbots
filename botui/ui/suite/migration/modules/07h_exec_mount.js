"use strict";

/* Execution console — mount (#3135).
 *
 * The Migration app shell (#3134) owns tabs/toolbars for inventory, mapping and
 * dry run. This module adds the fourth view at run time instead of editing the
 * shell markup, so both issues can land independently: one tab button, one
 * panel, and the wiring that only this console needs.
 *
 * Activation starts the live stream; leaving the app (pagehide/htmx swap) stops
 * it. Nothing here polls: the stream is the only recurring source. */

(function (namespace) {
  var M = namespace;

  var TAB = "execution";

  var TEMPLATE = M.execTemplate || "";

  function q(selector, root) {
    return (root || document).querySelector(selector);
  }

  function panel() {
    return q('[data-panel="' + TAB + '"]');
  }

  function isPanelVisible() {
    var node = panel();
    return !!node && node.hidden === false;
  }

  function renderAll() {
    var bundle = q("[data-exec-bundle-form]");
    if (bundle) bundle.hidden = M.state.source === "preview";
    if (M.execRender) M.execRender.render();
    if (M.execControls) M.execControls.render();
    if (M.execErrors) M.execErrors.render();
    if (M.execReport) M.execReport.render();
    if (M.bundleImport) M.bundleImport.render();
  }

  /* --- markup ---------------------------------------------------------- */

  function buildTab() {
    var nav = q("[data-migration-app] .gb-mig-tabs");
    if (!nav || q('[data-tab="' + TAB + '"]')) return;
    var tab = document.createElement("button");
    tab.className = "gb-mig-tab";
    tab.type = "button";
    tab.id = "migTabExecution";
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", "migPanelExecution");
    tab.setAttribute("aria-selected", "false");
    tab.tabIndex = -1;
    tab.setAttribute("data-tab", TAB);
    tab.setAttribute("data-i18n", "migration-exec-tab");
    tab.textContent = M.t("migration-exec-tab", "Run");
    nav.appendChild(tab);
  }

  function buildPanel() {
    var main = q("[data-migration-app] .gb-mig-main");
    if (!main || panel()) return;
    var section = document.createElement("section");
    section.className = "gb-mig-panel";
    section.id = "migPanelExecution";
    section.setAttribute("role", "tabpanel");
    section.setAttribute("aria-labelledby", "migTabExecution");
    section.setAttribute("data-panel", TAB);
    section.hidden = true;
    section.innerHTML = '<div class="gb-mig-banner" data-exec-banner role="status" aria-live="polite" hidden></div>\n' + TEMPLATE;
    main.appendChild(section);
    if (window.__gbI18nShared && typeof window.__gbI18nShared.translatePage === "function") {
      window.__gbI18nShared.translatePage(section);
    }
    wire(section);
    fillSurfaceFilter(section);
  }

  function fillSurfaceFilter(root) {
    var select = q("[data-exec-log-surface]", root);
    if (!select || select.options.length > 1) return;
    (M.SURFACES || []).forEach(function (name) {
      var option = document.createElement("option");
      option.value = name;
      option.setAttribute("data-i18n", "migration-surface-" + name);
      option.textContent = M.surfaceLabel(name);
      select.appendChild(option);
    });
  }

  /* --- wiring ---------------------------------------------------------- */

  function handleBundleUpload(form) {
    var input = form.querySelector("[data-exec-bundle-file]");
    var status = form.querySelector("[data-exec-bundle-status]");
    var button = form.querySelector('button[type="submit"]');
    var file = input.files[0];
    if (M.state.source === "preview" || button.disabled || !file) return;
    if (file.size === 0 || file.size > 25 * 1024 * 1024) {
      status.textContent = M.t("migration-bundle-size", "Choose a ZIP file up to 25 MiB.");
      return;
    }
    var previous = M.state.jobId;
    button.disabled = true;
    status.textContent = M.t("migration-loading", "Reading the job from the server…");
    var reader = new FileReader();
    var encoded = new Promise(function (resolve, reject) {
      reader.onload = function () { resolve(String(reader.result).split(",")[1]); };
      reader.onerror = reader.onabort = reject;
      reader.readAsDataURL(file);
    });
    encoded.then(function (bundle) {
      if (!form.isConnected || M.state.source === "preview") return null;
      return M.api.request("/api/migration/import", { method: "POST", body: {
        bundle_base64: bundle, filename: file.name, resumable: true
      } });
    }).then(function (payload) {
      if (!payload || !form.isConnected) return;
      var counts = payload.dry_run && payload.dry_run.totals;
      if (!payload.job_id || !counts) throw new Error("missing bundle review");
      status.textContent = M.t("migration-bundle-reviewed",
        "Plan ready. {pending} to import, {skipped} already present, {rejected} rejected.", {
          pending: M.fmtInt(counts.new),
          skipped: M.fmtInt(counts.duplicate),
          rejected: M.fmtInt(counts.rejected)
        });
      if (M.state.jobId !== previous) return;
      M.resumeReview.close(false);
      M.state.jobId = payload.job_id;
      input.value = "";
      M.execStream.connect();
    }).catch(function (error) {
      status.textContent = error && error.status ? M.api.describe(error)
        : M.t("migration-bundle-read-failed", "The ZIP could not be read.");
    }).finally(function () { button.disabled = false; });
  }

  function wire(root) {
    var form = root.querySelector("[data-exec-bundle-form]");
    form.hidden = M.state.source === "preview";
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      handleBundleUpload(form);
    });
    if (M.bundleImport) M.bundleImport.wire(root);
    root.addEventListener("click", function (event) {
      var target = event.target;
      var action = target.closest("[data-exec-action]");
      if (action) {
        runAction(action.getAttribute("data-exec-action"));
        return;
      }
      var move = target.closest("[data-exec-move]");
      if (move) {
        M.execControls.movePriority(move.getAttribute("data-exec-move"), Number(move.getAttribute("data-exec-delta")));
        return;
      }
      var exporter = target.closest("[data-exec-export]");
      if (exporter) {
        M.execErrors.exportFile(exporter.getAttribute("data-exec-export"));
        return;
      }
      var download = target.closest("[data-exec-download]");
      if (download) {
        var kind = q("[data-exec-report-kind]", root);
        M.execReport.download(kind ? kind.value : "execution", download.getAttribute("data-exec-download"));
        return;
      }
      if (target.closest("[data-exec-report-load]")) {
        var select = q("[data-exec-report-kind]", root);
        M.execReport.load(select ? select.value : "execution");
        return;
      }
      if (target.closest("[data-exec-reconnect]")) {
        M.execStream.connect();
        return;
      }
      if (target.closest("[data-exec-log-copy]")) copyLog();
      if (target.closest("[data-exec-log-download]")) downloadLog();
    });

    root.addEventListener("change", function (event) {
      var target = event.target;
      if (target.matches("[data-exec-throttle-input]")) {
        M.execControls.applyThrottle();
        return;
      }
      if (target.matches("[data-exec-throttle-unit]")) {
        M.execControls.render();
        return;
      }
      if (target.matches("[data-exec-dead-item]")) {
        M.execErrors.toggle(target.getAttribute("data-exec-dead-item"), target.checked);
        return;
      }
      if (target.matches("[data-exec-log-level]")) {
        M.exec.filter.level = target.value;
        M.execRender.render();
        return;
      }
      if (target.matches("[data-exec-log-surface]")) {
        M.exec.filter.surface = target.value;
        M.execRender.render();
      }
    });

    root.addEventListener("input", function (event) {
      var target = event.target;
      if (target.matches("[data-exec-throttle-input]")) {
        M.execControls.throttleChanged();
        return;
      }
      if (target.matches("[data-exec-cancel-confirm]")) {
        M.execControls.render();
        return;
      }
      if (target.matches("[data-exec-log-search]")) {
        M.exec.filter.query = target.value.trim();
        M.execRender.render();
      }
    });
  }

  function runAction(name) {
    if (name === "start") { M.execControls.start(); return; }
    if (name === "pause") { M.execControls.pause(); return; }
    if (name === "resume") { M.resumeReview.open(); return; }
    if (name === "resume-refresh") { M.resumeReview.open(); return; }
    if (name === "resume-confirm") { M.resumeReview.confirm(); return; }
    if (name === "resume-close") { M.resumeReview.close(); return; }
    if (name === "retry") { M.execControls.retry(); return; }
    if (name === "cancel") { M.execControls.cancel(); return; }
    if (name === "skip") { M.execErrors.skipSelected(); }
  }

  function copyLog() {
    var text = M.execRender.logText();
    if (!text) {
      M.status(M.t("migration-exec-log-empty", "The log is empty for this filter."), "error");
      return;
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(function () {
        M.status(M.t("migration-exec-log-copied", "The filtered log is on the clipboard."), "ok");
      }).catch(function () {
        M.status(M.t("migration-exec-log-copy-failed", "The browser refused the clipboard. Use Download instead."), "error");
      });
      return;
    }
    M.status(M.t("migration-exec-log-copy-failed", "The browser refused the clipboard. Use Download instead."), "error");
  }

  function downloadLog() {
    var text = M.execRender.logText();
    var blob = new Blob([text], { type: "text/plain;charset=utf-8" });
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = "migration-log-" + String(M.state.jobId || "job") + ".txt";
    link.rel = "noopener";
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    setTimeout(function () { URL.revokeObjectURL(url); }, 2000);
    M.status(M.t("migration-exec-log-downloaded", "The filtered log was downloaded."), "ok");
  }

  /* --- lifecycle ------------------------------------------------------- */

  /* 06_events owns tab state in the real shell; when this console is the only
   * module that knows the tab (or the shell changes), apply the same state
   * here so the panel is never left hidden behind an active tab. */
  function activate() {
    if (M.events && typeof M.events.selectTab === "function") {
      M.events.selectTab(TAB);
    } else {
      Array.prototype.forEach.call(document.querySelectorAll("[data-tab]"), function (tab) {
        var active = tab.getAttribute("data-tab") === TAB;
        tab.setAttribute("aria-selected", String(active));
        tab.tabIndex = active ? 0 : -1;
      });
      Array.prototype.forEach.call(document.querySelectorAll("[data-panel]"), function (node) {
        node.hidden = node.getAttribute("data-panel") !== TAB;
      });
    }
    renderAll();
    if (!M.execStream.isLive()) M.execStream.connect();
  }

  function bridgeRefresh() {
    if (M._execRefreshBridged || !M.events || typeof M.events.refresh !== "function") return;
    M._execRefreshBridged = true;
    var original = M.events.refresh;
    M.events.refresh = function () {
      var result = original.apply(M.events, arguments);
      if (result && typeof result.then === "function") {
        result.then(function () {
          if (isPanelVisible() && !M.execStream.isLive()) M.execStream.connect();
        });
      }
      return result;
    };
  }

  /* Tab clicks arrive from 06_events (which owns selectTab); this listener only
   * notices that the execution panel became the visible one and starts the
   * stream then — a console nobody opened opens no connection. */
  function onDocumentClick(event) {
    var tab = event.target.closest ? event.target.closest("[data-tab]") : null;
    if (!tab || tab.getAttribute("data-tab") !== TAB) return;
    activate();
  }

  function onLocaleChanged() {
    var section = panel();
    if (section && window.__gbI18nShared && window.__gbI18nShared.translatePage) {
      window.__gbI18nShared.translatePage(section);
    }
    renderAll();
  }

  function boot() {
    if (!q("[data-migration-app]")) return;
    buildTab();
    buildPanel();
    bridgeRefresh();
    if (!M._execWired) {
      M._execWired = true;
      M.execStream.subscribe(renderAll);
      document.addEventListener("click", onDocumentClick);
      window.addEventListener("pagehide", function () { M.execStream.disconnect(); });
      window.addEventListener("localeChanged", onLocaleChanged);
    }
    renderAll();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }

  M.execMount = { boot: boot, activate: activate, panel: panel };
})(window.GBMigration = window.GBMigration || {});
