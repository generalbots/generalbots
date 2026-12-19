"use strict";

/* Wiring: tabs, toolbar controls, keyboard navigation and the bootstrap that
 * resolves the job, loads the inventory and renders the mapping. */

(function (namespace) {
  var M = namespace;
  var state = M.state;
  var TAB_ORDER = ["inventory", "mapping", "dryrun"];

  function selectTab(name) {
    var tabs = document.querySelectorAll("[data-tab]");
    Array.prototype.forEach.call(tabs, function (tab) {
      var active = tab.getAttribute("data-tab") === name;
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
    });
    var panels = document.querySelectorAll("[data-panel]");
    Array.prototype.forEach.call(panels, function (panel) {
      panel.hidden = panel.getAttribute("data-panel") !== name;
    });
  }

  function renderJobChip(job) {
    var chip = document.querySelector("[data-job-chip]");
    if (!chip) return;
    var label = state.jobId || "";
    var target = job ? M.pick(job, ["target_org", "target"], "") : "";
    if (!label) {
      chip.hidden = true;
      return;
    }
    chip.hidden = false;
    chip.textContent = target ? label + " → " + target : label;
  }

  function engineBanner(error) {
    var banner = document.querySelector("[data-engine-banner]");
    if (!banner) return;
    if (state.source === "preview") {
      banner.hidden = false;
      banner.setAttribute("data-tone", "info");
      banner.textContent = M.t("migration-preview-banner",
        "Preview data: the console is rendering a local fixture. Nothing here comes from a server and no job exists.");
      return;
    }
    if (!error) {
      banner.hidden = true;
      banner.textContent = "";
      return;
    }
    banner.hidden = false;
    banner.setAttribute("data-tone", "danger");
    banner.textContent = M.api.describe(error);
  }

  function setBusy(busy) {
    var buttons = document.querySelectorAll("[data-action]");
    Array.prototype.forEach.call(buttons, function (button) {
      if (button.getAttribute("data-action") === "refresh") return;
      if (button.getAttribute("data-preview-blocked") === "true") return;
      button.disabled = busy;
    });
  }

  /* Preview is a review fixture: every panel says so and only server writes
   * are disabled. The fixture itself stays isolated in 00_preview/07_exec_preview
   * and is never selected unless window.GB_MIGRATION_PREVIEW === true. */
  function applyPreviewState() {
    var preview = state.source === "preview";
    var app = document.querySelector("[data-migration-app]");
    if (app) app.setAttribute("data-preview", String(preview));
    if (!preview) return;
    Array.prototype.forEach.call(document.querySelectorAll("[data-panel]"), function (panel) {
      panel.setAttribute("data-preview", "true");
      if (panel.querySelector("[data-preview-label]")) return;
      var note = M.el("div", "gb-mig-banner gb-mig-preview-note",
        M.t("migration-preview-panel", "Preview fixture — no writes, no real job"));
      note.setAttribute("data-preview-label", "true");
      note.setAttribute("role", "status");
      note.setAttribute("aria-live", "polite");
      if (panel.firstChild && typeof panel.insertBefore === "function") {
        panel.insertBefore(note, panel.firstChild);
      } else {
        panel.appendChild(note);
      }
    });
    ["save-map", "import-map", "rescan"].forEach(function (action) {
      var button = document.querySelector('[data-action="' + action + '"]');
      if (!button) return;
      button.disabled = true;
      button.setAttribute("data-preview-blocked", "true");
      button.setAttribute("title",
        M.t("migration-preview-write-blocked", "Preview mode: writes are disabled."));
    });
  }

  function activeTab() {
    var tab = document.querySelector('[data-tab][aria-selected="true"]');
    return tab ? tab.getAttribute("data-tab") : "";
  }

  function isTyping(node) {
    if (!node) return false;
    var tag = String(node.tagName || "").toUpperCase();
    return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" ||
      node.isContentEditable === true;
  }

  function saveMap() {
    if (state.source === "preview") {
      M.status(M.t("migration-preview-write-blocked", "Preview mode: writes are disabled."), "error");
      return Promise.resolve(false);
    }
    setBusy(true);
    return M.mapping.save().then(function () {
      setBusy(false);
      return true;
    }).catch(function (error) {
      setBusy(false);
      M.status(M.api.describe(error), "error");
      return false;
    });
  }

  function refresh() {
    setBusy(true);
    M.status(M.t("migration-loading", "Reading the job from the server…"), "info");
    var jobs = Promise.resolve(null);
    if (state.source !== "preview") {
      jobs = M.api.listJobs().then(function (payload) {
        state.engine.available = true;
        state.engine.checked = true;
        var list = M.pick(payload, ["jobs", "migrations", "items"], []) || [];
        if (!state.jobId && list.length) {
          state.jobId = M.pick(list[0], ["id"], null);
        }
        return payload;
      }).catch(function (error) {
        state.engine.available = false;
        state.engine.checked = true;
        engineBanner(error);
        setBusy(false);
        M.status(M.api.describe(error), "error");
        return Promise.reject(error);
      });
    } else {
      state.engine.available = true;
      state.engine.checked = true;
      engineBanner(null);
    }
    return jobs.then(function () {
      if (!state.jobId && state.source !== "preview") {
        var missing = new Error("no_job");
        missing.code = "no_job";
        throw missing;
      }
      return M.api.getJob().then(function (payload) {
        state.job = M.pick(payload, ["job"], payload);
        if (!state.jobId && state.source === "preview") {
          state.jobId = M.pick(state.job, ["id"], null) || "job-preview";
        }
        renderJobChip(state.job);
        // The map is a separate job-scoped document. Read it together with the
        // inventory so one view can review source and destination; a map the
        // server cannot answer leaves the job payload untouched.
        return M.api.getMap().then(function (map) {
          return { job: state.job, map: map };
        }).catch(function () {
          return payload;
        });
      }).then(function (payload) {
        M.mapping.ingest(payload);
        return M.inventory.load();
      });
    }).then(function () {
      setBusy(false);
      applyPreviewState();
      if (M.mappingReview && typeof M.mappingReview.render === "function") M.mappingReview.render();
      M.status(M.t("migration-loaded", "Inventory and mapping loaded."), "ok");
      return true;
    }).catch(function (error) {
      setBusy(false);
      if (error && error.code === "engine_unavailable") return false;
      M.status(M.api.describe(error), "error");
      return false;
    });
  }

  function wireTabs() {
    var tabs = document.querySelectorAll("[data-tab]");
    Array.prototype.forEach.call(tabs, function (tab, index) {
      tab.addEventListener("click", function () {
        selectTab(tab.getAttribute("data-tab"));
      });
      tab.addEventListener("keydown", function (event) {
        var next = -1;
        if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
        if (event.key === "ArrowLeft") next = (index - 1 + tabs.length) % tabs.length;
        if (event.key === "Home") next = 0;
        if (event.key === "End") next = tabs.length - 1;
        if (next === -1) return;
        event.preventDefault();
        tabs[next].focus();
        selectTab(tabs[next].getAttribute("data-tab"));
      });
    });
  }

  function wireInventory() {
    var statusFilter = document.querySelector("[data-filter-status]");
    if (statusFilter) {
      statusFilter.addEventListener("change", function () {
        state.inventory.status = statusFilter.value;
        M.inventory.render();
      });
    }
    var search = document.querySelector("[data-filter-search]");
    if (search) {
      var timer = null;
      search.addEventListener("input", function () {
        clearTimeout(timer);
        timer = setTimeout(function () {
          state.inventory.query = search.value.trim();
          M.inventory.render();
        }, 150);
      });
    }
    var snapshot = document.querySelector("[data-snapshot]");
    if (snapshot) {
      snapshot.addEventListener("change", function () {
        state.inventory.snapshotId = snapshot.value;
        M.inventory.load(snapshot.value).then(function () {
          M.dryRun.invalidate("snapshot");
          M.status(M.t("migration-inventory-snapshot-loaded", "Snapshot loaded."), "ok");
        }).catch(function (error) {
          M.status(M.api.describe(error), "error");
        });
      });
    }
  }

  function wireMapping() {
    var filter = document.querySelector("[data-map-filter]");
    if (filter) filter.addEventListener("change", function () { M.mapping.render(); });
    var search = document.querySelector("[data-map-search]");
    if (search) {
      var timer = null;
      search.addEventListener("input", function () {
        clearTimeout(timer);
        timer = setTimeout(function () { M.mapping.render(); }, 150);
      });
    }
  }

  /* Frequent commands stay reachable without a mouse: R focuses the plan
   * review and Ctrl/Cmd+Enter saves the map while the Mapping view is active.
   * The shortcut is ignored inside a text field so typing is never hijacked. */
  function wireKeyboard() {
    document.addEventListener("keydown", function (event) {
      if (!document.querySelector("[data-migration-app]")) return;
      var typing = isTyping(event.target || document.activeElement);
      if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
        if (activeTab() !== "mapping" || state.source === "preview") return;
        event.preventDefault();
        saveMap();
        return;
      }
      if (typing || event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key === "r" || event.key === "R") {
        event.preventDefault();
        if (M.mappingReview && typeof M.mappingReview.focusReview === "function") {
          M.mappingReview.focusReview();
        }
      }
    });
  }

  function wireActions() {
    document.addEventListener("click", function (event) {
      var button = event.target.closest ? event.target.closest("[data-action]") : null;
      if (!button) return;
      var action = button.getAttribute("data-action");
      if (action === "refresh") {
        refresh();
        return;
      }
      if (action === "rescan") {
        if (state.source === "preview") {
          M.status(M.t("migration-preview-write-blocked", "Preview mode: writes are disabled."), "error");
          return;
        }
        setBusy(true);
        M.inventory.rescan().then(function () {
          setBusy(false);
          M.dryRun.invalidate("snapshot");
          M.status(M.t("migration-inventory-rescanned", "The source was rescanned; the dry run is stale."), "ok");
        }).catch(function (error) {
          setBusy(false);
          M.status(M.api.describe(error), "error");
        });
        return;
      }
      if (action === "export-inventory") {
        M.inventory.export(button.getAttribute("data-format"));
        return;
      }
      if (action === "map-selected") {
        M.mapping.bulkMap();
        return;
      }
      if (action === "skip-selected") {
        M.mapping.bulkSkip();
        return;
      }
      if (action === "save-map") {
        saveMap();
        return;
      }
      if (action === "export-map") {
        M.mapping.export();
        return;
      }
      if (action === "review-changes") {
        if (M.mappingReview && typeof M.mappingReview.focusReview === "function") {
          M.mappingReview.focusReview();
        }
        return;
      }
      if (action === "plan-explain") {
        var unresolved = M.mapping && typeof M.mapping.changes === "function"
          ? M.mapping.changes().unresolved.length
          : 0;
        if (M.mappingReview && typeof M.mappingReview.openExplain === "function") {
          M.mappingReview.openExplain("mapping", unresolved ? "warning" : "info");
        }
        return;
      }
      if (action === "import-map") {
        if (state.source === "preview") {
          M.status(M.t("migration-preview-write-blocked", "Preview mode: writes are disabled."), "error");
          return;
        }
        M.mapping.importFile();
        return;
      }
      if (action === "run-dryrun") {
        setBusy(true);
        M.dryRun.run().then(function () { setBusy(false); });
        return;
      }
      if (action === "download-report") {
        M.dryRun.download();
      }
    });
  }

  M.events = {
    selectTab: selectTab,
    refresh: refresh,
    init: function () {
      wireTabs();
      wireInventory();
      wireMapping();
      wireActions();
      wireKeyboard();
      applyPreviewState();
      selectTab("inventory");
      return refresh();
    },
    applyPreview: applyPreviewState
  };
})(window.GBMigration = window.GBMigration || {});
