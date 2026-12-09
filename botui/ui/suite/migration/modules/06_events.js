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
      button.disabled = busy;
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
      if (!state.jobId) {
        if (state.source !== "preview") {
          var missing = new Error("no_job");
          missing.code = "no_job";
          throw missing;
        }
        state.jobId = "job-preview";
      }
      return M.api.getJob().then(function (job) {
        renderJobChip(job);
        M.mapping.ingest(job);
        return M.inventory.load();
      });
    }).then(function () {
      setBusy(false);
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
        setBusy(true);
        M.mapping.save().then(function () {
          setBusy(false);
        }).catch(function (error) {
          setBusy(false);
          M.status(M.api.describe(error), "error");
        });
        return;
      }
      if (action === "export-map") {
        M.mapping.export();
        return;
      }
      if (action === "import-map") {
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
      selectTab("inventory");
      return refresh();
    }
  };
})(window.GBMigration = window.GBMigration || {});
