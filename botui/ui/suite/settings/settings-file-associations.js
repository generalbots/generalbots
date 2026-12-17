/* #4179 — Settings → File associations.
 *
 * Formats are listed from the shared desktop catalog. Checking a format is an
 * explicit opt-in to make the General Bots app the default handler; it does
 * not change Open With availability or any OS default until Apply is confirmed.
 */
"use strict";
(function (window, document) {
  var state = {
    loaded: false,
    hostAvailable: false,
    groups: [],
    applied: {},
    selected: {},
    status: {},
    pendingResult: null,
    unavailableReason: "",
  };
  var initialized = false;

  function t(key, fallback, vars) {
    if (window.gbT && typeof window.gbT === "function") {
      try {
        var value = window.gbT(key, fallback, vars);
        if (value) return value;
      } catch (e) {}
    }
    var text = fallback || key;
    if (vars) {
      Object.keys(vars).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(vars[name]));
      });
    }
    return text;
  }

  function catalog() {
    return window.GBDesktopCatalog || null;
  }

  function tauriInvoke(command, args) {
    var api = window.GBTAURI;
    if (!api || api.available === false || typeof api.invoke !== "function") {
      return Promise.reject(new Error("Desktop host unavailable"));
    }
    return api.invoke(command, args || {});
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function setText(id, text) {
    var el = byId(id);
    if (el) el.textContent = text;
  }

  function diff() {
    var add = [];
    var remove = [];
    var all = {};
    Object.keys(state.applied).forEach(function (ext) { if (state.applied[ext]) all[ext] = true; });
    Object.keys(state.selected).forEach(function (ext) { if (state.selected[ext]) all[ext] = true; });
    Object.keys(all).sort().forEach(function (ext) {
      if (state.selected[ext] && !state.applied[ext]) add.push(ext);
      else if (!state.selected[ext] && state.applied[ext]) remove.push(ext);
    });
    return { add: add, remove: remove };
  }

  function setStatus(text) {
    setText("file-assoc-status", text);
  }

  function handlerLabel(ext) {
    var info = state.status[ext];
    if (info && info.currentHandler) return info.currentHandler;
    if (state.applied[ext]) return t("file-assoc-handler-general-bots", "General Bots (current default)");
    if (info && info.state === "pending") return t("file-assoc-handler-pending", "Pending OS confirmation");
    if (info && info.state === "unknown") return t("file-assoc-handler-unknown", "Current handler unknown");
    return t("file-assoc-handler-other", "Not set to General Bots");
  }

  function capabilityLabel(capability) {
    if (capability === "editable") return t("file-assoc-capability-editable", "Editable");
    if (capability === "view-only") return t("file-assoc-capability-view-only", "View only");
    return t("file-assoc-capability-imported", "Imported");
  }

  function targetIcon(target) {
    var box = document.createElement("span");
    box.className = "file-assoc-target-icon";
    if (target && target.color) {
      box.style.background = target.color + "22";
      box.style.color = target.color;
    }
    if (target && target.icon) {
      var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      svg.setAttribute("viewBox", "0 0 24 24");
      svg.setAttribute("fill", "none");
      svg.setAttribute("stroke", "currentColor");
      svg.setAttribute("stroke-width", "2");
      svg.setAttribute("stroke-linecap", "round");
      svg.setAttribute("stroke-linejoin", "round");
      svg.innerHTML = target.icon;
      box.appendChild(svg);
    }
    return box;
  }

  function renderFamilies() {
    var root = byId("file-assoc-families");
    if (!root) return;
    root.textContent = "";
    state.groups.forEach(function (group) {
      var card = document.createElement("div");
      card.className = "file-assoc-family";
      card.setAttribute("data-family", group.id);

      var head = document.createElement("div");
      head.className = "file-assoc-family-head";
      var title = document.createElement("h3");
      title.className = "file-assoc-family-title";
      title.textContent = group.label;
      head.appendChild(title);

      if (group.target) {
        var target = document.createElement("span");
        target.className = "file-assoc-target";
        target.appendChild(targetIcon(group.target));
        var targetName = document.createElement("span");
        targetName.textContent = group.target.displayName || group.target.title;
        target.appendChild(targetName);
        head.appendChild(target);
      }
      card.appendChild(head);

      var grid = document.createElement("div");
      grid.className = "file-assoc-format-grid";
      group.formats.forEach(function (row) {
        var label = document.createElement("label");
        label.className = "file-assoc-format" + (row.available ? "" : " is-disabled");
        label.setAttribute("data-ext", row.ext);

        var input = document.createElement("input");
        input.type = "checkbox";
        input.value = row.ext;
        input.setAttribute("data-file-assoc-format", row.ext);
        input.disabled = row.available !== true || !state.hostAvailable;
        input.checked = !!(row.available && state.selected[row.ext]);
        input.setAttribute("aria-label", row.ext.toUpperCase() + " — " + capabilityLabel(row.capability));
        input.addEventListener("change", function () {
          if (input.checked) state.selected[row.ext] = true;
          else delete state.selected[row.ext];
          state.pendingResult = null;
          renderReview();
          paintSelectionState();
        });
        label.appendChild(input);

        var copy = document.createElement("span");
        copy.className = "file-assoc-format-copy";
        var name = document.createElement("span");
        name.className = "file-assoc-format-name";
        name.textContent = "." + row.ext;
        copy.appendChild(name);
        var meta = document.createElement("span");
        meta.className = "file-assoc-format-meta";
        meta.textContent = capabilityLabel(row.capability) + " · " + row.mime;
        copy.appendChild(meta);
        var current = document.createElement("span");
        current.className = "file-assoc-current";
        current.textContent = handlerLabel(row.ext);
        current.setAttribute("data-current-handler", row.ext);
        copy.appendChild(current);
        if (!row.available) {
          var reason = document.createElement("span");
          reason.className = "file-assoc-format-reason";
          reason.textContent = row.reason || t("file-assoc-error-unavailable", "Not available yet.");
          copy.appendChild(reason);
        }
        if (state.status[row.ext] && state.status[row.ext].reason) {
          var backendReason = document.createElement("span");
          backendReason.className = "file-assoc-format-reason";
          backendReason.textContent = state.status[row.ext].reason;
          copy.appendChild(backendReason);
        }
        label.appendChild(copy);
        grid.appendChild(label);
      });
      card.appendChild(grid);
      root.appendChild(card);
    });
  }

  function paintSelectionState() {
    var d = diff();
    var changed = d.add.length + d.remove.length;
    var applyBtn = byId("file-assoc-apply");
    if (applyBtn) applyBtn.disabled = !state.hostAvailable || changed === 0;
    var clearBtn = byId("file-assoc-clear-all");
    if (clearBtn) clearBtn.disabled = !state.hostAvailable;
    document.querySelectorAll("[data-current-handler]").forEach(function (el) {
      var ext = el.getAttribute("data-current-handler");
      el.textContent = handlerLabel(ext);
      if (state.applied[ext]) el.classList.add("is-ours");
      else el.classList.remove("is-ours");
    });
    if (!state.hostAvailable) {
      setStatus(t("file-assoc-host-unavailable", "Open the installed desktop app to change file associations."));
    } else if (state.pendingResult && state.pendingResult.summary) {
      setStatus(state.pendingResult.summary);
    } else if (changed) {
      setStatus(t("file-assoc-pending-count", "{count} unapplied change(s). Review before applying.", { count: changed }));
    } else {
      setStatus(t("file-assoc-in-sync", "Selections match the current system defaults."));
    }
  }

  function renderReview() {
    var review = byId("file-assoc-review");
    var list = byId("file-assoc-review-list");
    var summary = byId("file-assoc-review-summary");
    if (!review || !list || !summary) return;
    var d = diff();
    list.textContent = "";
    if (state.pendingResult && state.pendingResult.results) {
      var showResult = state.pendingResult.results.length > 0;
      review.hidden = !showResult;
      if (!showResult) return;
      summary.textContent = state.pendingResult.summary || t("file-assoc-apply-result", "Last apply result");
      state.pendingResult.results.forEach(function (row) {
        var li = document.createElement("li");
        var label = "." + row.extension + " — " + (row.status || "unknown");
        if (row.reason) label += ": " + row.reason;
        li.textContent = label;
        list.appendChild(li);
      });
      return;
    }
    if (!d.add.length && !d.remove.length) {
      review.hidden = true;
      return;
    }
    review.hidden = false;
    summary.textContent = t("file-assoc-review-summary", "{add} format(s) will be associated with General Bots; {remove} will be cleared. Your system may ask you to confirm.", { add: d.add.length, remove: d.remove.length });
    d.add.forEach(function (ext) {
      var li = document.createElement("li");
      var row = formatForExt(ext);
      li.textContent = t("file-assoc-review-add", "Associate .{ext} with {app}", { ext: ext, app: row && row.targetApp ? row.targetApp.displayName : ext });
      list.appendChild(li);
    });
    d.remove.forEach(function (ext) {
      var li = document.createElement("li");
      li.textContent = t("file-assoc-review-remove", "Clear General Bots association for .{ext} and restore the previous handler when still valid", { ext: ext });
      list.appendChild(li);
    });
  }

  function formatForExt(ext) {
    var groups = state.groups || [];
    for (var i = 0; i < groups.length; i += 1) {
      for (var j = 0; j < groups[i].formats.length; j += 1) {
        if (groups[i].formats[j].ext === ext) return groups[i].formats[j];
      }
    }
    return null;
  }

  function adoptBackendStatus(payload) {
    var rows = payload && (payload.formats || payload.associations) || [];
    if (Array.isArray(payload)) rows = payload;
    state.status = {};
    state.applied = {};
    rows.forEach(function (row) {
      if (!row || !row.extension && !row.ext) return;
      var ext = String(row.extension || row.ext).toLowerCase();
      state.status[ext] = row;
      if (row.ours === true || row.isDefault === true || row.state === "default") {
        state.applied[ext] = true;
      }
    });
    state.selected = {};
    Object.keys(state.applied).forEach(function (ext) { state.selected[ext] = true; });
  }

  function refresh() {
    if (!initialized) return Promise.resolve(state);
    var c = catalog();
    if (!c) {
      state.unavailableReason = "Desktop catalog unavailable";
      state.hostAvailable = false;
      renderAll();
      return Promise.resolve(state);
    }
    state.groups = c.formatGroups();
    var api = window.GBTAURI;
    if (!api || api.available === false) {
      state.hostAvailable = false;
      state.unavailableReason = t("file-assoc-unavailable-desc", "Open Settings from the installed General Bots desktop app to manage file associations.");
      renderAll();
      return Promise.resolve(state);
    }
    return tauriInvoke("desktop_file_association_status", {}).then(function (payload) {
      if (payload && payload.available === false) {
        state.hostAvailable = false;
        state.unavailableReason = payload.reason || t("file-assoc-unavailable-desc", "Open Settings from the installed General Bots desktop app to manage file associations.");
        renderAll();
        return state;
      }
      state.hostAvailable = true;
      state.unavailableReason = "";
      adoptBackendStatus(payload);
      state.pendingResult = null;
      renderAll();
      return state;
    }).catch(function (error) {
      state.hostAvailable = false;
      state.unavailableReason = (error && error.message) || t("file-assoc-unavailable-desc", "Open Settings from the installed General Bots desktop app to manage file associations.");
      renderAll();
      return state;
    });
  }

  function renderAll() {
    var unavailable = byId("file-assoc-unavailable-card");
    if (unavailable) {
      unavailable.hidden = state.hostAvailable;
      if (!state.hostAvailable) setText("file-assoc-unavailable-reason", state.unavailableReason || t("file-assoc-unavailable-desc", "Open Settings from the installed General Bots desktop app to manage file associations."));
    }
    renderFamilies();
    renderReview();
    paintSelectionState();
    var manage = byId("file-assoc-manage-system");
    if (manage) manage.disabled = !state.hostAvailable;
  }

  function setSelection(predicate, enabled) {
    state.groups.forEach(function (group) {
      group.formats.forEach(function (row) {
        if (row.available !== true) return;
        if (!predicate(group, row)) return;
        if (enabled) state.selected[row.ext] = true;
        else delete state.selected[row.ext];
      });
    });
    state.pendingResult = null;
    renderFamilies();
    renderReview();
    paintSelectionState();
  }

  function applyChanges() {
    if (!state.hostAvailable) return Promise.resolve(null);
    var d = diff();
    if (!d.add.length && !d.remove.length) return Promise.resolve(null);
    var payload = {
      add: d.add.slice(),
      remove: d.remove.slice(),
      extensions: Object.keys(state.selected).filter(function (ext) { return state.selected[ext]; }),
      requireConfirmation: true,
    };
    setStatus(t("file-assoc-applying", "Applying changes through the operating system…"));
    return tauriInvoke("desktop_set_file_associations", payload).then(function (result) {
      var rows = (result && result.results) || [];
      var ok = 0;
      var failed = 0;
      var pending = 0;
      rows.forEach(function (row) {
        if (row.status === "applied" || row.status === "removed" || row.status === "restored") ok += 1;
        else if (row.status === "pending") pending += 1;
        else failed += 1;
      });
      state.pendingResult = {
        summary: result && result.summary ? result.summary : t("file-assoc-applied-partial", "{ok} applied, {pending} pending, {failed} failed", { ok: ok, pending: pending, failed: failed }),
        results: rows,
      };
      return tauriInvoke("desktop_file_association_status", {}).then(function (statusPayload) {
        adoptBackendStatus(statusPayload);
        // Keep a failed/pending selection visible so the user can retry.
        rows.forEach(function (row) {
          var ext = row.extension || row.ext;
          if (!ext) return;
          if (row.status === "failed" || row.status === "restricted" || row.status === "pending") {
            state.selected[ext] = payload.add.indexOf(ext) !== -1;
            if (payload.remove.indexOf(ext) !== -1) delete state.selected[ext];
          }
        });
        renderAll();
        return result;
      });
    }).catch(function (error) {
      state.pendingResult = {
        summary: t("file-assoc-apply-failed", "Could not apply changes: {error}", { error: (error && error.message) || "unknown error" }),
        results: [],
      };
      renderAll();
      return null;
    });
  }

  function cancelPending() {
    state.selected = {};
    Object.keys(state.applied).forEach(function (ext) { state.selected[ext] = true; });
    state.pendingResult = null;
    renderFamilies();
    renderReview();
    paintSelectionState();
    setStatus(t("file-assoc-cancelled", "Unapplied choices were discarded."));
  }

  function bind() {
    if (initialized) return;
    initialized = true;
    var allOffice = byId("file-assoc-all-office");
    if (allOffice) allOffice.addEventListener("click", function () {
      setSelection(function (group) { return group.id !== "images"; }, true);
    });
    var allImages = byId("file-assoc-all-images");
    if (allImages) allImages.addEventListener("click", function () {
      setSelection(function (group) { return group.id === "images"; }, true);
    });
    var selectAll = byId("file-assoc-select-all");
    if (selectAll) selectAll.addEventListener("click", function () {
      setSelection(function () { return true; }, true);
    });
    var clearAll = byId("file-assoc-clear-all");
    if (clearAll) clearAll.addEventListener("click", function () {
      setSelection(function () { return true; }, false);
    });
    var apply = byId("file-assoc-apply");
    if (apply) apply.addEventListener("click", function () {
      var d = diff();
      if (!d.add.length && !d.remove.length) return;
      renderReview();
      var summary = byId("file-assoc-review-summary");
      var text = summary ? summary.textContent : t("file-assoc-apply-confirm", "Apply these changes through the operating system?");
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        window.GBModal.confirm(text, {
          title: t("file-assoc-review-title", "Review changes"),
          confirmLabel: t("file-assoc-apply", "Apply changes"),
          onYes: function () { applyChanges(); },
          onNo: function () { cancelPending(); },
        });
        return;
      }
      applyChanges();
    });
    var cancel = byId("file-assoc-cancel");
    if (cancel) cancel.addEventListener("click", cancelPending);
    var manage = byId("file-assoc-manage-system");
    if (manage) manage.addEventListener("click", function () {
      if (!state.hostAvailable) return;
      tauriInvoke("desktop_open_file_association_settings", {}).catch(function (error) {
        setStatus(t("file-assoc-manage-system-failed", "Could not open system settings: {error}", { error: (error && error.message) || "unavailable" }));
      });
    });
    var openLauncher = byId("file-assoc-open-launcher");
    if (openLauncher) openLauncher.addEventListener("click", function () {
      var api = window.GBTAURI;
      if (api && api.available && typeof api.invoke === "function") {
        api.invoke("desktop_open_launcher_window", {}).catch(function () {
          if (window.GBLauncher && typeof window.GBLauncher.open === "function") window.GBLauncher.open();
        });
        return;
      }
      if (window.GBLauncher && typeof window.GBLauncher.open === "function") window.GBLauncher.open();
    });
  }

  function activate() {
    if (!initialized) {
      bind();
      refresh();
      return;
    }
    renderAll();
  }

  window.addEventListener("gb:locale-changed", function () {
    if (!initialized) return;
    var c = catalog();
    if (c) state.groups = c.formatGroups();
    renderAll();
  });
  window.addEventListener("gb-settings-open-section", function (event) {
    var section = event && event.detail;
    if (section === "file-associations") activate();
  });

  function shouldAutoActivate() {
    if (window.location.hash === "#file-associations") return true;
    try {
      return new URLSearchParams(window.location.search || "").get("section") === "file-associations";
    } catch (e) {
      return false;
    }
  }

  function autoActivateAfterSwap() {
    if (shouldAutoActivate() && document.getElementById("file-associations-section")) {
      activate();
    }
  }
  document.addEventListener("htmx:afterSwap", autoActivateAfterSwap);
  document.addEventListener("htmx:load", autoActivateAfterSwap);

  window.GBFileAssociations = {
    activate: activate,
    refresh: refresh,
    cancelPending: cancelPending,
    applyChanges: applyChanges,
    diff: diff,
    state: function () { return state; },
    _setSelection: setSelection,
    _adoptBackendStatus: adoptBackendStatus,
  };
})(window, document);
