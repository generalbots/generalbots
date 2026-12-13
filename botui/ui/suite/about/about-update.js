"use strict";
/* #3471 — About: compact product summary, update status, expandable component
   list, searchable licenses and an allowlisted diagnostics copy. Build lookup
   failures stay separate from the offline help links, and no device identifier
   or diagnostic dump is ever handed to Chat or the clipboard. */
(function () {
  var state = { config: null, version: "", licenseRecord: "", licenses: [], licenseTrigger: null, component: null };
  var recordsLoaded = false;

  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback) : fallback;
    if (!params) return value;
    Object.keys(params).forEach(function (name) {
      value = value.split("{" + name + "}").join(String(params[name]));
    });
    return value;
  }

  function $(id) {
    return document.getElementById(id);
  }

  function text(selector, value) {
    var node = typeof selector === "string" ? $(selector) : selector;
    if (node) node.textContent = value;
  }

  function show(node, visible) {
    if (!node) return;
    node.hidden = !visible;
  }

  function usable(value) {
    return value !== null && value !== undefined && String(value).trim() !== "" && String(value).toLowerCase() !== "unknown";
  }

  function summaryText(config, version) {
    var lines = [t("about-summary-product", "Product") + ": " + ((config && config.name) || "General Bots")];
    lines.push(t("about-version", "Version") + ": " + (usable(version) ? version : t("about-version-unavailable-short", "unavailable")));
    if (config && usable(config.build_date)) {
      lines.push(t("about-summary-build", "Build") + ": " + config.build_date);
    }
    if (config && usable(config.commit)) {
      lines.push(t("about-commit", "commit {hash}", { hash: config.commit }));
    }
    if (config && usable(config.edition)) {
      lines.push(t("about-summary-edition", "Edition") + ": " + config.edition);
    }
    return lines.join("\n");
  }

  function fillSummary(config, version) {
    state.config = config || null;
    state.version = version || "";
    text("about-summary-product", (config && config.name) || "General Bots");
    text("about-summary-version", usable(version) ? version : t("about-version-unavailable-short", "unavailable"));
    var build = [];
    if (config && usable(config.build_date)) build.push(config.build_date);
    if (config && usable(config.commit)) build.push(config.commit);
    text("about-summary-build", build.length ? build.join(" · ") : "—");
    text("about-summary-edition", (config && (config.edition || config.product)) || "—");
    var product = $("about-product-name");
    if (product && config && config.name) product.textContent = config.name;
  }

  function buildFailed(message) {
    var node = $("about-build-status");
    if (!node) return;
    node.hidden = !message;
    node.textContent = message || "";
    var retry = $("about-summary-retry");
    show(retry, !!message);
  }

  function updateFailed(message) {
    var node = $("about-update-status");
    if (!node) return;
    node.textContent = message || "";
    node.dataset.state = message ? "error" : "info";
  }

  function checkUpdates() {
    var status = $("about-update-status");
    if (!status) return;
    if (!window.GBUpdate || typeof window.GBUpdate.checkNow !== "function") {
      updateFailed(t("about-update-unavailable",
        "Update status is not available in this window. Help and documentation stay available below."));
      return;
    }
    if (!window.GBUpdate.isDesktop || !window.GBUpdate.isDesktop()) {
      updateFailed(t("about-update-desktop-only",
        "Updates are checked by the desktop app. Help and documentation stay available below."));
      return;
    }
    status.dataset.state = "info";
    status.textContent = t("about-update-checking", "Checking for updates…");
    window.GBUpdate.checkNow().then(function (info) {
      if (!info) {
        updateFailed(t("about-update-failed",
          "Could not check for updates right now. Help and documentation stay available below."));
        return;
      }
      if (info.update_available) {
        status.dataset.state = "info";
        status.textContent = t("about-update-available", "Update v{version} is available.", { version: info.latest_version });
        var link = $("about-releases-link");
        if (link && info.release_url) link.href = info.release_url;
      } else {
        status.dataset.state = "info";
        status.textContent = t("about-update-current", "This build is up to date.");
      }
    }).catch(function () {
      updateFailed(t("about-update-failed",
        "Could not check for updates right now. Help and documentation stay available below."));
    });
  }

  function loadAbout() {
    return fetch("/api/product", { cache: "no-store" }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function (config) {
      fillSummary(config, (window.GBAboutState && window.GBAboutState.version) || config.version || "");
      if (window.GBAboutState && window.GBAboutState.versionError) {
        buildFailed(t("about-build-version-missing",
          "The build did not report a version. Retry, or use Help & documentation below."));
      } else {
        buildFailed("");
      }
      renderComponents(config);
      return config;
    }).catch(function () {
      fillSummary(null, (window.GBAboutState && window.GBAboutState.version) || "");
      buildFailed(t("about-build-unavailable",
        "Build details could not be loaded. Retry, or use Help & documentation below."));
      renderComponents(null);
    });
  }

  function componentItems(config) {
    var items = [];
    var seen = {};
    function add(kind, name) {
      var key = kind + ":" + name;
      if (!name || seen[key]) return;
      seen[key] = true;
      items.push({ kind: kind, name: name, key: key });
    }
    if (config && Array.isArray(config.compiled_features)) {
      config.compiled_features.forEach(function (name) { add("feature", String(name)); });
    }
    if (config && Array.isArray(config.apps)) {
      config.apps.forEach(function (name) { add("app", String(name)); });
    }
    items.sort(function (a, b) {
      if (a.kind !== b.kind) return a.kind === "app" ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
    return items;
  }

  function renderComponents(config) {
    var list = $("about-components-list");
    if (!list) return;
    var items = componentItems(config);
    list.textContent = "";
    if (!items.length) {
      var empty = document.createElement("p");
      empty.className = "text-muted";
      empty.textContent = t("about-components-empty", "This build did not report any components.");
      list.appendChild(empty);
      return;
    }
    items.forEach(function (item) {
      var details = document.createElement("details");
      details.className = "about-component";
      details.dataset.component = item.key;
      var summary = document.createElement("summary");
      var name = document.createElement("span");
      name.textContent = item.name;
      var badge = document.createElement("span");
      badge.className = "about-component-kind";
      badge.textContent = item.kind === "app"
        ? t("about-components-app", "App")
        : t("about-components-feature", "Feature");
      summary.appendChild(name);
      summary.appendChild(badge);
      details.appendChild(summary);
      var body = document.createElement("div");
      body.className = "about-component-body";
      var desc = document.createElement("p");
      desc.textContent = item.kind === "app"
        ? t("about-component-app-desc", "An application available in this workspace.")
        : t("about-component-feature-desc", "A capability compiled into this build.");
      var actions = document.createElement("div");
      actions.className = "about-component-actions";
      var ask = document.createElement("button");
      ask.type = "button";
      ask.className = "btn-secondary btn-sm";
      ask.textContent = t("about-component-ask", "Ask what this component does");
      ask.addEventListener("click", function () {
        if (!window.GBContextChat) return;
        window.GBContextChat.open({
          section: t("about-components-title", "Components"),
          key: item.name,
          question: t("about-component-question", "What does this component do?")
        });
      });
      var licenses = document.createElement("button");
      licenses.type = "button";
      licenses.className = "btn-secondary btn-sm";
      licenses.textContent = t("about-component-licenses", "View license");
      licenses.addEventListener("click", function () {
        state.component = details;
        state.licenseTrigger = licenses;
        openLicenses(item.name);
      });
      actions.appendChild(ask);
      actions.appendChild(licenses);
      body.appendChild(desc);
      body.appendChild(actions);
      details.appendChild(body);
      list.appendChild(details);
    });
  }

  function parseLicenses(record) {
    var lines = String(record || "").split(/\r?\n/);
    var entries = [];
    var currentEntry = null;
    lines.forEach(function (line) {
      var heading = line.match(/^#{2,4}\s+(.+?)\s*$/);
      if (heading) {
        currentEntry = { title: heading[1], body: [] };
        entries.push(currentEntry);
        return;
      }
      if (!currentEntry) {
        if (!line.trim()) return;
        currentEntry = { title: t("about-licenses-other", "Other notices"), body: [] };
        entries.push(currentEntry);
      }
      currentEntry.body.push(line);
    });
    if (!entries.length && String(record || "").trim()) {
      entries.push({ title: t("about-licenses-record-title", "Component record"), body: lines });
    }
    return entries.map(function (entry) {
      return {
        title: entry.title,
        body: entry.body.join("\n").trim(),
        haystack: (entry.title + " " + entry.body.join(" ")).toLowerCase()
      };
    });
  }

  function ensureLicenseData() {
    if (recordsLoaded) return Promise.resolve(state.licenses);
    recordsLoaded = true;
    return Promise.all([
      fetch("/suite/about/licenses/NOTICE", { cache: "no-store" }).then(function (r) { return r.ok ? r.text() : ""; }).catch(function () { return ""; }),
      fetch("/suite/about/licenses/LICENSES-desktop.md", { cache: "no-store" }).then(function (r) { return r.ok ? r.text() : ""; }).catch(function () { return ""; })
    ]).then(function (result) {
      state.licenseRecord = result[1] || "";
      var notice = $("gb-licenses-notice");
      var record = $("gb-licenses-record");
      if (notice && result[0]) notice.textContent = result[0];
      if (record && state.licenseRecord) record.textContent = state.licenseRecord;
      state.licenses = parseLicenses(state.licenseRecord);
      state.licensesLoaded = true;
      return state.licenses;
    });
  }

  function renderLicenseEntries(query) {
    var list = $("gb-licenses-list");
    var empty = $("gb-licenses-empty");
    if (!list) return;
    var q = String(query || "").trim().toLowerCase();
    var matches = state.licenses.filter(function (entry) {
      return !q || entry.haystack.indexOf(q) !== -1;
    });
    list.textContent = "";
    show(empty, matches.length === 0 && !!q);
    matches.forEach(function (entry, index) {
      var details = document.createElement("details");
      details.className = "gb-license-entry";
      if (index === 0 && q) details.open = true;
      var summary = document.createElement("summary");
      summary.textContent = entry.title;
      details.appendChild(summary);
      var body = document.createElement("pre");
      body.className = "gb-licenses-text";
      body.tabIndex = 0;
      body.textContent = entry.body;
      details.appendChild(body);
      list.appendChild(details);
    });
  }

  function openLicenses(query) {
    var panel = $("gb-licenses-panel");
    if (!panel) return;
    state.licenseTrigger = state.licenseTrigger || document.activeElement;
    panel.hidden = false;
    ensureLicenseData().then(function () {
      var search = $("gb-licenses-search");
      if (search && query) search.value = query;
      renderLicenseEntries(search ? search.value : "");
      var heading = $("gb-licenses-heading");
      if (heading) {
        heading.setAttribute("tabindex", "-1");
        heading.focus({ preventScroll: false });
      }
    });
  }

  function closeLicenses() {
    var panel = $("gb-licenses-panel");
    if (!panel) return;
    panel.hidden = true;
    var target = state.licenseTrigger;
    state.licenseTrigger = null;
    if (target && target.isConnected && typeof target.focus === "function") {
      var details = target.closest ? target.closest("details") : null;
      if (details) details.open = true;
      target.focus({ preventScroll: false });
    }
  }

  function showDiagnostics() {
    var box = $("about-diagnostics");
    var pre = $("about-diagnostics-text");
    if (!box || !pre) return;
    pre.textContent = summaryText(state.config, state.version);
    box.hidden = false;
    var copy = $("about-diagnostics-copy");
    if (copy) copy.focus({ preventScroll: true });
    var status = $("about-diagnostics-status");
    if (status) status.textContent = t("about-diagnostics-preview",
      "Only the version summary above is copied — no device identifiers or logs.");
  }

  function copyDiagnostics() {
    var pre = $("about-diagnostics-text");
    var status = $("about-diagnostics-status");
    if (!pre) return;
    var payload = pre.textContent || "";
    function fallback() {
      if (status) {
        status.textContent = t("about-diagnostics-manual",
          "This browser blocked the clipboard. Select the text above and copy it manually.");
      }
      var range = document.createRange();
      range.selectNodeContents(pre);
      var selection = window.getSelection();
      if (selection) {
        selection.removeAllRanges();
        selection.addRange(range);
      }
      pre.focus();
    }
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(payload).then(function () {
        if (status) status.textContent = t("about-diagnostics-copied", "Copied the version summary.");
      }).catch(fallback);
    } else {
      fallback();
    }
  }

  function bind() {
    var check = $("about-check-update");
    if (check && check.dataset.bound !== "1") {
      check.dataset.bound = "1";
      check.addEventListener("click", checkUpdates);
    }
    var retry = $("about-summary-retry");
    if (retry && retry.dataset.bound !== "1") {
      retry.dataset.bound = "1";
      retry.addEventListener("click", function () {
        if (window.GBAboutLoad) window.GBAboutLoad();
        loadAbout();
      });
    }
    var copy = $("about-copy-diagnostics");
    if (copy && copy.dataset.bound !== "1") {
      copy.dataset.bound = "1";
      copy.addEventListener("click", showDiagnostics);
    }
    var copyNow = $("about-diagnostics-copy");
    if (copyNow && copyNow.dataset.bound !== "1") {
      copyNow.dataset.bound = "1";
      copyNow.addEventListener("click", copyDiagnostics);
    }
    var close = $("about-diagnostics-close");
    if (close && close.dataset.bound !== "1") {
      close.dataset.bound = "1";
      close.addEventListener("click", function () {
        var box = $("about-diagnostics");
        if (box) box.hidden = true;
        var trigger = $("about-copy-diagnostics");
        if (trigger) trigger.focus();
      });
    }
    var licenseClose = $("gb-licenses-close");
    if (licenseClose && licenseClose.dataset.bound !== "1") {
      licenseClose.dataset.bound = "1";
      licenseClose.addEventListener("click", closeLicenses);
    }
    var search = $("gb-licenses-search");
    if (search && search.dataset.bound !== "1") {
      search.dataset.bound = "1";
      search.addEventListener("input", function () { renderLicenseEntries(search.value); });
    }
  }

  document.addEventListener("gb-about-loaded", function (event) {
    var detail = (event && event.detail) || {};
    fillSummary(detail.config || null, detail.version || "");
    if (detail.buildError) {
      buildFailed(t("about-build-unavailable",
        "Build details could not be loaded. Retry, or use Help & documentation below."));
    }
    renderComponents(detail.config || null);
  });
  window.addEventListener("localeChanged", function () {
    renderLicenseEntries($("gb-licenses-search") ? $("gb-licenses-search").value : "");
  });

  // Any caller can open the licence panel (the existing Resources button does);
  // this wrapper keeps the component focus to restore it on close.
  function wrapLicenseOpener() {
    var original = window.gbOpenLicenses;
    window.gbOpenLicenses = function () {
      state.licenseTrigger = document.activeElement;
      if (typeof original === "function") {
        Promise.resolve(original()).then(function () {
          ensureLicenseData().then(function () { renderLicenseEntries(""); });
        });
        return Promise.resolve(true);
      }
      openLicenses("");
      return Promise.resolve(true);
    };
  }

  function init() {
    bind();
    wrapLicenseOpener();
    if (window.GBAboutState && window.GBAboutState.loaded) {
      fillSummary(window.GBAboutState.config, window.GBAboutState.version);
      renderComponents(window.GBAboutState.config);
    } else {
      loadAbout();
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }

  window.GBAboutUpdate = { check: checkUpdates, load: loadAbout, openLicenses: openLicenses };
})();
