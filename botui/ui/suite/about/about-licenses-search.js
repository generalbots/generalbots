"use strict";
/* #3471 — searchable third-party licence record for About. It keeps the last
   trigger so closing the panel returns to the same component, and it never
   copies or sends anything from here. */
(function () {
  var state = { licenseRecord: "", licenses: [], trigger: null, loaded: false };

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

  function show(node, visible) {
    if (node) node.hidden = !visible;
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
      if (!currentEntry) return;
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

  function ensureData() {
    if (state.loaded) return Promise.resolve(state.licenses);
    if (state.pending) return state.pending;
    var retry = $("gb-licenses-retry");
    show(retry, false);
    var status = $("gb-licenses-status");
    if (status) status.textContent = t("about-licenses-loading", "Loading license record...");
    state.pending = Promise.all([
      fetch("/suite/about/licenses/NOTICE", { cache: "no-store" }).then(function (r) { return r.ok ? r.text() : ""; }).catch(function () { return ""; }),
      fetch("/suite/about/licenses/LICENSES-desktop.md", { cache: "no-store" }).then(function (r) { return r.ok ? r.text() : ""; }).catch(function () { return ""; })
    ]).then(function (result) {
      state.loaded = Boolean(result[0].trim() && result[1].trim());
      if (result[1]) state.licenseRecord = result[1];
      var notice = $("gb-licenses-notice");
      var record = $("gb-licenses-record");
      if (notice && result[0]) notice.textContent = result[0];
      if (record && state.licenseRecord) record.textContent = state.licenseRecord;
      state.licenses = parseLicenses(state.licenseRecord);
      if (status) {
        status.textContent = state.loaded
          ? ""
          : t("about-licenses-unavailable", "The license record is not available in this build.");
      }
      show(retry, !state.loaded);
      return state.licenses;
    }).finally(function () { state.pending = null; });
    return state.pending;
  }

  function render(query) {
    var list = $("gb-licenses-list");
    var empty = $("gb-licenses-empty");
    if (!list) return;
    var q = String(query || "").trim().toLowerCase();
    var matches = state.licenses.filter(function (entry) {
      return !q || entry.haystack.indexOf(q) !== -1;
    });
    list.textContent = "";
    show(empty, matches.length === 0 && (!!q || state.licenses.length === 0));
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

  function open(query) {
    var panel = $("gb-licenses-panel");
    if (!panel) return;
    if (panel.hidden) state.trigger = state.trigger || document.activeElement;
    panel.hidden = false;
    var search = $("gb-licenses-search");
    if (search) search.value = query || "";
    ensureData().then(function () {
      if (panel.hidden) return;
      refresh();
      var heading = $("gb-licenses-heading");
      if (heading) {
        heading.setAttribute("tabindex", "-1");
        heading.focus({ preventScroll: false });
      }
    });
  }

  function close() {
    var panel = $("gb-licenses-panel");
    if (!panel) return;
    panel.hidden = true;
    var target = state.trigger;
    state.trigger = null;
    if (target && target.isConnected && typeof target.focus === "function") {
      var details = target.closest ? target.closest("details") : null;
      if (details) details.open = true;
      target.focus({ preventScroll: false });
    }
  }

  function refresh() {
    render($("gb-licenses-search") ? $("gb-licenses-search").value : "");
  }

  function bind() {
    var retry = $("gb-licenses-retry");
    if (retry && retry.dataset.bound !== "1") {
      retry.dataset.bound = "1";
      retry.addEventListener("click", function () {
        ensureData().then(function () {
          refresh();
          var target = retry.hidden ? $("gb-licenses-search") : retry;
          var panel = $("gb-licenses-panel");
          if (target && panel && !panel.hidden) target.focus();
        });
      });
    }
    var closeButton = $("gb-licenses-close");
    if (closeButton && closeButton.dataset.bound !== "1") {
      closeButton.dataset.bound = "1";
      closeButton.addEventListener("click", close);
    }
    var search = $("gb-licenses-search");
    if (search && search.dataset.bound !== "1") {
      search.dataset.bound = "1";
      search.addEventListener("input", function () { render(search.value); });
    }
  }

  function wrapOpener() {
    var original = window.gbOpenLicenses;
    window.gbOpenLicenses = function () {
      state.trigger = document.activeElement;
      if (typeof original === "function") {
        Promise.resolve(original()).then(function () {
          var panel = $("gb-licenses-panel");
          var search = $("gb-licenses-search");
          if (search) search.value = "";
          ensureData().then(function () {
            if (panel && !panel.hidden) render("");
          });
        });
        return Promise.resolve(true);
      }
      open("");
      return Promise.resolve(true);
    };
  }

  function init() {
    bind();
    wrapOpener();
    var panel = $("gb-licenses-panel");
    if (panel && !panel.hidden) {
      ensureData().then(function () {
        if (!panel.hidden) refresh();
      });
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.addEventListener("localeChanged", refresh);
  window.GBAboutLicenses = { open: open, close: close, refresh: refresh };
})();
