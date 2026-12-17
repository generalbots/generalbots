"use strict";
/* #3471/#3692 — About: compact product summary (build, edition, update
   channel and last verified check), update status, expandable component list
   and an allowlisted diagnostics copy. The searchable licence record lives in
   about-licenses-search.js. Build lookup failures stay separate from the
   offline help links, and no device identifier or diagnostic dump is ever
   handed to Chat or the clipboard. */
(function () {
  var LAST_VERIFIED_KEY = "gb-about-last-verified-update";
  var DEFAULT_CHANNEL = "stable";
  var state = {
    config: null,
    version: "",
    channel: DEFAULT_CHANNEL,
    storedChannel: "",
    osChannel: "",
    lastVerified: "",
  };

  function t(key, fallback, params) {
    var value = typeof window.gbT === 'function'
      ? window.gbT(key, fallback, params)
      : fallback;
    if (!params) return value;
    Object.keys(params).forEach(function (name) {
      value = String(value).replace(
        new RegExp('\\{\\s*\\$?' + name + '\\s*\\}', 'g'),
        String(params[name])
      );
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

  function storageGet(key, fallback) {
    try {
      var value = window.localStorage ? window.localStorage.getItem(key) : null;
      return value === null || value === undefined ? fallback : value;
    } catch (error) {
      return fallback;
    }
  }

  function storageSet(key, value) {
    try {
      if (window.localStorage) window.localStorage.setItem(key, String(value));
    } catch (error) {
    }
  }

  function formatTimestamp(value) {
    if (!usable(value)) return t("about-update-never", "Never");
    var date = new Date(value);
    if (!isFinite(date.getTime())) return String(value);
    if (typeof window.gbFormatDateTime === "function") {
      try {
        var formatted = window.gbFormatDateTime(date);
        if (usable(formatted)) return formatted;
      } catch (error) {
      }
    }
    return date.toISOString();
  }

  function normalizeChannel(value) {
    if (!usable(value)) return DEFAULT_CHANNEL;
    var channel = String(value).trim().toLowerCase();
    return channel || DEFAULT_CHANNEL;
  }

  function channelLabel(value) {
    var channel = normalizeChannel(value);
    if (channel === "beta") return t("about-update-channel-beta", "Beta");
    if (channel === "stable") return t("about-update-channel-stable", "Stable");
    return channel;
  }

  function resolveChannel(info, config) {
    var candidates = [
      info && info.channel,
      info && info.build_channel,
      window.GBUpdate && window.GBUpdate.channel,
      state.osChannel,
      window.GBUpdate && window.GBUpdate.lastInfo &&
        (window.GBUpdate.lastInfo.channel || window.GBUpdate.lastInfo.build_channel),
      config && (config.update_channel || config.release_channel || config.channel),
      state.storedChannel,
    ];
    for (var i = 0; i < candidates.length; i += 1) {
      if (usable(candidates[i])) return normalizeChannel(candidates[i]);
    }
    return DEFAULT_CHANNEL;
  }

  function readLastVerified() {
    var raw = storageGet(LAST_VERIFIED_KEY, "");
    if (!usable(raw)) return null;
    try {
      var parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && usable(parsed.at)) return parsed;
      if (typeof parsed === "string" && usable(parsed)) return { at: parsed };
    } catch (error) {
      return { at: String(raw) };
    }
    return null;
  }

  function refreshDiagnostics() {
    var box = $("about-diagnostics");
    var pre = $("about-diagnostics-text");
    if (!box || !pre || box.hidden) return;
    pre.textContent = summaryText(state.config, state.version);
  }

  function renderUpdateMeta() {
    var channel = $("about-summary-channel");
    if (channel) {
      channel.textContent = channelLabel(state.channel);
      channel.dataset.channel = normalizeChannel(state.channel);
    }
    var last = $("about-summary-last-check");
    if (last) {
      last.textContent = formatTimestamp(state.lastVerified);
      if (usable(state.lastVerified)) last.dataset.verified = String(state.lastVerified);
      else last.removeAttribute("data-verified");
    }
    refreshDiagnostics();
  }

  function verifiedTimestamp(info) {
    if (!info) return "";
    return info.checked_at || info.last_verified_at || info.last_checked || "";
  }

  function syncUpdateMeta(info) {
    var stored = readLastVerified();
    state.storedChannel = stored && stored.channel ? stored.channel : "";
    var lastInfo = info || (window.GBUpdate && window.GBUpdate.lastInfo) || null;
    state.channel = resolveChannel(lastInfo, state.config);
    state.lastVerified = verifiedTimestamp(lastInfo) ||
      (stored && stored.at) || state.lastVerified || "";
    renderUpdateMeta();
  }

  function rememberVerified(info) {
    var at = verifiedTimestamp(info) || new Date().toISOString();
    var channel = resolveChannel(info, state.config);
    state.channel = channel;
    state.storedChannel = channel;
    state.lastVerified = at;
    storageSet(LAST_VERIFIED_KEY, JSON.stringify({ at: at, channel: channel }));
    renderUpdateMeta();
  }

  function summaryEdition(config) {
    if (config && usable(config.edition)) return config.edition;
    if (config && usable(config.product)) return config.product;
    return "";
  }

  function summaryBuild(config) {
    var parts = [];
    if (config && usable(config.build_date)) parts.push(config.build_date);
    if (config && usable(config.commit)) parts.push(config.commit);
    return parts.join(" · ");
  }

  function summaryText(config, version) {
    var lines = [t("about-summary-product", "Product") + ": " + ((config && config.name) || "General Bots")];
    lines.push(t("about-version", "Version") + ": " + (usable(version) ? version : t("about-version-unavailable-short", "unavailable")));
    lines.push(t("about-summary-build", "Build") + ": " + (summaryBuild(config) || "—"));
    if (config && usable(config.commit)) {
      lines.push(t("about-commit", "commit {hash}", { hash: config.commit }));
    }
    lines.push(t("about-summary-edition", "Edition") + ": " + (summaryEdition(config) || "—"));
    lines.push(t("about-update-channel", "Update channel") + ": " + normalizeChannel(state.channel));
    lines.push(t("about-update-last-check", "Last verified update check") + ": " + formatTimestamp(state.lastVerified));
    return lines.join("\n");
  }

  function fillSummary(config, version) {
    state.config = config || null;
    state.version = version || "";
    text("about-summary-product", (config && config.name) || "General Bots");
    text("about-summary-version", usable(version) ? version : t("about-version-unavailable-short", "unavailable"));
    var build = summaryBuild(config);
    text("about-summary-build", build || "—");
    var edition = summaryEdition(config);
    text("about-summary-edition", edition || "—");
    var product = $("about-product-name");
    if (product && config && config.name) product.textContent = config.name;
    syncUpdateMeta();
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
    var verified = t("about-update-last-verified", "Last verified: {date}.", {
      date: formatTimestamp(state.lastVerified),
    });
    node.textContent = message ? message + " " + verified : verified;
    node.dataset.state = message ? "unavailable" : "info";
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
    status.dataset.state = "checking";
    status.textContent = t("about-update-checking", "Checking for updates…");
    window.GBUpdate.checkNow().then(function (info) {
      if (!info) {
        updateFailed(t("about-update-failed",
          "Could not check for updates right now. Help and documentation stay available below."));
        return;
      }
      rememberVerified(info);
      if (info.update_available) {
        status.dataset.state = "available";
        status.textContent = t("about-update-available", "Update v{version} is available.", { version: info.latest_version });
        var link = $("about-releases-link");
        if (link && info.release_url) link.href = info.release_url;
      } else {
        status.dataset.state = "current";
        status.textContent = t("about-update-current", "This build is up to date.");
      }
    }).catch(function () {
      updateFailed(t("about-update-failed",
        "Could not check for updates right now. Help and documentation stay available below."));
    });
  }

  function loadChannel() {
    if (typeof window.fetch !== "function") return;
    window.fetch("/api/os/update/status", {
      cache: "no-store",
      credentials: "same-origin",
    }).then(function (response) {
      return response && response.ok ? response.json() : null;
    }).then(function (data) {
      var channel = data && (data.channel || data.build_channel);
      if (usable(channel)) {
        state.osChannel = normalizeChannel(channel);
        syncUpdateMeta();
      }
    }).catch(function () {
    });
  }

  function loadAbout() {
    return fetch("/api/product", { cache: "no-store" }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function (config) {
      var version = (window.GBAboutState && window.GBAboutState.version) || config.version || "";
      fillSummary(config, version);
      var versionError = !usable(version);
      if (versionError) {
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
        if (window.GBAboutLicenses) window.GBAboutLicenses.open(item.name);
      });
      actions.appendChild(ask);
      actions.appendChild(licenses);
      body.appendChild(desc);
      body.appendChild(actions);
      details.appendChild(body);
      list.appendChild(details);
    });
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
      "Only the version summary above is copied — no device identifiers or logs. Paths, credentials and customer content are never included.");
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
      pre.focus();
      var range = document.createRange();
      range.selectNodeContents(pre);
      var selection = window.getSelection();
      if (selection) {
        selection.removeAllRanges();
        selection.addRange(range);
      }
    }
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      try {
        navigator.clipboard.writeText(payload).then(function () {
          if (status) status.textContent = t("about-diagnostics-copied", "Copied the version summary.");
        }).catch(fallback);
      } catch (error) {
        fallback();
      }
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
  }

  document.addEventListener("gb-about-loaded", function (event) {
    var detail = (event && event.detail) || {};
    var version = detail.version || "";
    fillSummary(detail.config || null, version);
    if (detail.buildError) {
      buildFailed(t("about-build-unavailable",
        "Build details could not be loaded. Retry, or use Help & documentation below."));
    } else if (!usable(version)) {
      buildFailed(t("about-build-version-missing",
        "The build did not report a version. Retry, or use Help & documentation below."));
    } else {
      buildFailed("");
    }
    renderComponents(detail.config || null);
  });
  window.addEventListener("localeChanged", function () {
    if (window.GBAboutLicenses) window.GBAboutLicenses.refresh();
  });

  function init() {
    bind();
    syncUpdateMeta();
    loadChannel();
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

  window.GBAboutUpdate = { check: checkUpdates, load: loadAbout };
})();
