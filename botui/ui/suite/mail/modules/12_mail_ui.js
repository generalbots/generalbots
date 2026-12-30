"use strict";

/*
 * Mail shell state (#3466).
 *
 * The rail collapses, the list has two densities and the reading pane can be
 * hidden without losing the list. Widths, density, the reading-pane choice
 * and the focused conversation are stored per mailbox, so switching accounts
 * never carries one mailbox's layout into another. Presentation only: no
 * message state lives in localStorage.
 */
(function (window, document) {
  if (window.GBMailUI) return;

  var PREFIX = "gb-mail-ui:";
  var state = { account: "" };
  var DEFAULTS = {
    rail: true,
    density: "comfortable",
    reader: true,
    pane: "",
    thread: "",
    categories: [],
  };

  function t(key, fallback, params) {
    if (window.GBMailTriage) return window.GBMailTriage.t(key, fallback, params);
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function layout() {
    return document.querySelector(".mail-layout");
  }

  function accountKey() {
    var select = document.getElementById("mail-account-select");
    return PREFIX + ((select && select.value) || state.account || "primary");
  }

  function readPrefs() {
    var prefs = Object.assign({}, DEFAULTS);
    try {
      var raw = window.localStorage.getItem(accountKey());
      var stored = raw ? JSON.parse(raw) : null;
      if (stored && typeof stored === "object") Object.assign(prefs, stored);
    } catch (error) {
      if (window.console) console.debug("[mail] layout preferences unavailable", error);
    }
    return prefs;
  }

  function writePrefs(patch) {
    var prefs = Object.assign(readPrefs(), patch || {});
    try {
      window.localStorage.setItem(accountKey(), JSON.stringify(prefs));
    } catch (error) {
      if (window.console) console.debug("[mail] layout preferences not stored", error);
    }
    return prefs;
  }

  function mobile() {
    var shell = document.getElementById("mailTplSlot1") || layout();
    if (shell && shell.clientWidth && shell.clientWidth <= 720) return true;
    return !!(window.matchMedia && window.matchMedia("(max-width: 720px)").matches);
  }

  /* #3814 — two owners for one drawer: the in-rail toggle on wide screens and
   * the toolbar toggle that stays visible while the rail is off-canvas. */
  function railToggles() {
    return ["mail-rail-toggle", "mail-drawer-toggle"].map(function (id) {
      return document.getElementById(id);
    }).filter(Boolean);
  }

  function markRailExpanded(expanded) {
    railToggles().forEach(function (toggle) {
      toggle.setAttribute("aria-expanded", expanded ? "true" : "false");
      toggle.setAttribute("data-i18n-title", expanded ? "mail-rail-collapse" : "mail-rail-expand");
      toggle.title = expanded
        ? t("mail-rail-collapse", "Collapse mailboxes")
        : t("mail-rail-expand", "Expand mailboxes");
    });
  }

  /* #3814 — the off-canvas drawer is only a visual translation: while closed
   * the <aside> must also leave the tab order and the accessibility tree, so
   * a hidden folder can never receive focus. `inert` blocks Tab and
   * programmatic focus alike; aria-hidden mirrors the state for assistive
   * technology. On wide screens the rail stays visible and focusable. */
  function setDrawerInert(inert) {
    var sidebar = document.getElementById("mail-sidebar");
    if (!sidebar) return;
    if (inert) {
      sidebar.setAttribute("inert", "");
      sidebar.setAttribute("aria-hidden", "true");
      return;
    }
    sidebar.removeAttribute("inert");
    sidebar.removeAttribute("aria-hidden");
  }

  function applyRail(collapsed) {
    var root = layout();
    if (!root) return;
    var phone = mobile();
    root.classList.toggle("is-rail-collapsed", phone ? false : !!collapsed);
    root.classList.toggle("is-rail-open", phone ? !collapsed : false);
    setDrawerInert(phone && !!collapsed);
    markRailExpanded(!collapsed);
  }

  function applyDensity(mode) {
    var root = layout();
    var compact = mode === "compact";
    if (root) root.classList.toggle("is-compact", compact);
    var toggle = document.getElementById("mail-density-toggle");
    if (!toggle) return;
    toggle.setAttribute("aria-pressed", compact ? "true" : "false");
    toggle.setAttribute("data-i18n-aria-label", "mail-density-toggle");
    toggle.setAttribute("aria-label", t("mail-density-toggle", "Compact view"));
    var next = compact ? "comfortable" : "compact";
    toggle.setAttribute("data-i18n-title", next === "compact" ? "mail-density-compact" : "mail-density-comfortable");
    toggle.title = next === "compact"
      ? t("mail-density-compact", "Compact")
      : t("mail-density-comfortable", "Comfortable");
  }

  function applyReader(visible) {
    var root = layout();
    if (root) root.classList.toggle("is-reader-hidden", !visible);
    var toggle = document.getElementById("mail-reader-toggle");
    if (!toggle) return;
    var actionKey = visible ? "mail-reading-pane-hide" : "mail-reading-pane-show";
    var actionLabel = visible
      ? t("mail-reading-pane-hide", "Hide reading pane")
      : t("mail-reading-pane-show", "Show reading pane");
    toggle.setAttribute("aria-expanded", visible ? "true" : "false");
    toggle.setAttribute("data-i18n-title", actionKey);
    toggle.setAttribute("data-i18n-aria-label", actionKey);
    toggle.title = actionLabel;
    toggle.setAttribute("aria-label", actionLabel);
  }

  function restorePaneSize(pane) {
    var root = document.querySelector(".mail-panes");
    if (!root || !pane) return;
    root.style.setProperty("--gb-pane-primary-size", pane);
    var handle = root.querySelector(".gb-panes-resize");
    if (!handle) return;
    var size = parseFloat(root.style.getPropertyValue("--gb-pane-primary-size"));
    if (!Number.isNaN(size)) handle.setAttribute("aria-valuenow", String(Math.round(size)));
  }

  function savePaneSize() {
    var root = document.querySelector(".mail-panes");
    if (!root) return;
    var size = root.style.getPropertyValue("--gb-pane-primary-size");
    if (size) writePrefs({ pane: size });
  }

  function applyPrefs() {
    var prefs = readPrefs();
    applyRail(mobile() ? true : prefs.rail === false);
    applyDensity(prefs.density === "compact" ? "compact" : "comfortable");
    applyReader(prefs.reader !== false);
    restorePaneSize(prefs.pane);
    if (window.GBMailRailResize && typeof window.GBMailRailResize.applyFromPrefs === "function") {
      window.GBMailRailResize.applyFromPrefs();
    }
    if (Array.isArray(prefs.categories) && prefs.categories.length && window.mailFilterByCategory) {
      window.mailFilterByCategory(prefs.categories);
    }
    if (prefs.thread && window.GBMailTriage) {
      var match = window.GBMailTriage.rows().filter(function (row) {
        return row.getAttribute("data-thread-id") === prefs.thread;
      })[0];
      if (match) window.GBMailTriage.focusRow(match);
    }
    return prefs;
  }

  function fillAccountSelect() {
    var select = document.getElementById("mail-account-select");
    if (!select) return;
    var accounts = window.MailAccounts || [];
    if (!accounts.length) {
      accounts = Array.prototype.slice
        .call(document.querySelectorAll("#accounts-list .account-item[data-account-id]"))
        .map(function (item) {
          return {
            id: item.getAttribute("data-account-id"),
            email: (item.querySelector(".account-email") || {}).textContent || "",
            display_name: (item.querySelector(".account-name") || {}).textContent || "",
            is_primary: item.classList.contains("is-primary"),
          };
        });
    }
    var previous = select.value || state.account;
    while (select.firstChild) select.removeChild(select.firstChild);
    var all = document.createElement("option");
    all.value = "";
    all.textContent = t("mail-account-all", "All mailboxes");
    select.appendChild(all);
    accounts.forEach(function (account) {
      var option = document.createElement("option");
      option.value = String(account.id || "");
      option.textContent = account.display_name || account.email || String(account.id || "");
      select.appendChild(option);
    });
    var chosen = accounts.filter(function (account) { return account.is_primary; })[0] || accounts[0];
    var wanted = previous || (chosen ? String(chosen.id || "") : "");
    if (accounts.some(function (account) { return String(account.id || "") === wanted; })) {
      select.value = wanted;
    }
    state.account = select.value;
    select.setAttribute("title", t("mail-account-label", "Mailbox"));
  }

  function folderUrl() {
    var folder = window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
    var params = ["folder=" + encodeURIComponent(folder)];
    if (state.account) params.push("account=" + encodeURIComponent(state.account));
    var active = window.mailActiveCategories ? window.mailActiveCategories() : [];
    if (active.length) params.push("label=" + encodeURIComponent(active.join(",")));
    return "/api/ui/email/list?" + params.join("&");
  }

  function refreshView() {
    var root = document.getElementById("mail-list");
    if (!root || !window.htmx) return;
    window.htmx.ajax("GET", folderUrl(), { target: "#mail-list", swap: "innerHTML" });
    if (window.GBMailTriage) {
      window.htmx.ajax("GET", "/api/ui/email/folders?folder=" +
        encodeURIComponent(window.GBMailTriage.currentFolder()) +
        (state.account ? "&account=" + encodeURIComponent(state.account) : ""), {
        target: "#mail-folders",
        swap: "innerHTML",
      });
    }
  }

  function accountChanged() {
    var select = document.getElementById("mail-account-select");
    state.account = select ? select.value : "";
    applyPrefs();
    refreshView();
  }

  function bindWideResize(handle) {
    handle.addEventListener("pointerdown", function (event) {
      var root = document.querySelector(".mail-panes");
      if (!root || !window.matchMedia || !window.matchMedia("(min-width: 1025px)").matches) return;
      var rect = root.getBoundingClientRect();
      if (!rect.width) return;
      handle.setPointerCapture(event.pointerId);
      function move(moveEvent) {
        var percent = Math.max(24, Math.min(72, ((moveEvent.clientX - rect.left) / rect.width) * 100));
        root.style.setProperty("--gb-pane-primary-size", percent.toFixed(1) + "%");
        handle.setAttribute("aria-valuenow", String(Math.round(percent)));
      }
      function stop() {
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", stop);
        handle.removeEventListener("pointercancel", stop);
        savePaneSize();
      }
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", stop);
      handle.addEventListener("pointercancel", stop);
    });
  }

  function flipRail() {
    var root = layout();
    if (!root) return;
    if (mobile()) {
      var open = root.classList.toggle("is-rail-open");
      setDrawerInert(!open);
      markRailExpanded(open);
      if (!open) {
        /* The pressed control is inside the drawer that just became inert;
         * move focus to the visible toolbar toggle instead of losing it. */
        var visibleToggle = document.getElementById("mail-drawer-toggle");
        if (visibleToggle) visibleToggle.focus();
      }
      return;
    }
    var next = !root.classList.contains("is-rail-collapsed");
    writePrefs({ rail: !next });
    applyRail(next);
  }

  var breakpointBound = false;
  function bindBreakpoint() {
    if (typeof ResizeObserver === "function" && !state.shellObserver) {
      var shell = document.getElementById("mailTplSlot1") || layout();
      if (shell) {
        var lastPhone = mobile();
        state.shellObserver = new ResizeObserver(function () {
          var phone = mobile();
          if (phone === lastPhone) return;
          lastPhone = phone;
          var prefs = readPrefs();
          applyRail(phone ? true : prefs.rail === false);
        });
        state.shellObserver.observe(shell);
      }
    }
    if (!window.matchMedia) return;
    var query = window.matchMedia("(max-width: 720px)");
    if (!query || typeof query.addEventListener !== "function") return;
    query.addEventListener("change", function () {
      var prefs = readPrefs();
      applyRail(mobile() ? true : prefs.rail === false);
    });
  }

  function bind() {
    railToggles().forEach(function (toggle) {
      if (toggle.dataset.mailBound) return;
      toggle.dataset.mailBound = "1";
      toggle.addEventListener("click", flipRail);
    });
    var density = document.getElementById("mail-density-toggle");
    if (density && !density.dataset.mailBound) {
      density.dataset.mailBound = "1";
      density.addEventListener("click", function () {
        var prefs = readPrefs();
        var next = prefs.density === "compact" ? "comfortable" : "compact";
        writePrefs({ density: next });
        applyDensity(next);
      });
    }
    var reader = document.getElementById("mail-reader-toggle");
    if (reader && !reader.dataset.mailBound) {
      reader.dataset.mailBound = "1";
      reader.addEventListener("click", function () {
        var prefs = readPrefs();
        var next = !(prefs.reader !== false);
        writePrefs({ reader: next });
        applyReader(next);
      });
    }
    var select = document.getElementById("mail-account-select");
    if (select && !select.dataset.mailBound) {
      select.dataset.mailBound = "1";
      select.addEventListener("change", accountChanged);
    }
    var accountList = document.getElementById("accounts-list");
    if (accountList && !accountList.dataset.mailBound) {
      accountList.dataset.mailBound = "1";
      accountList.addEventListener("click", function (event) {
        var item = event.target.closest ? event.target.closest(".account-item[data-account-id]") : null;
        if (!item || !select) return;
        select.value = item.getAttribute("data-account-id") || "";
        select.dispatchEvent(new Event("change", { bubbles: true }));
      });
    }
    var handle = document.querySelector(".mail-panes .gb-panes-resize");
    if (handle && !handle.dataset.mailBound) {
      handle.dataset.mailBound = "1";
      handle.addEventListener("pointerup", savePaneSize);
      handle.addEventListener("keyup", savePaneSize);
      bindWideResize(handle);
    }
    if (!breakpointBound) {
      breakpointBound = true;
      bindBreakpoint();
    }
  }

  var mountedRoot = null;
  function mount() {
    var root = layout();
    if (!root) return false;
    mountedRoot = root;
    fillAccountSelect();
    applyPrefs();
    bind();
    if (window.GBMailView && typeof window.GBMailView.init === "function") {
      window.GBMailView.init();
    }
    return true;
  }

  /* #4153 — the desktop injects mail.html after DOMContentLoaded, so the
   * old listener never ran for a launcher or restored window. Mount now and
   * let GBMailBoot remount the same controller on a reopened window body. */
  if (typeof document.addEventListener === "function" &&
      document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount);
  } else {
    mount();
  }
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (!target) return;
    if (target.id === "accounts-list") {
      fillAccountSelect();
      applyPrefs();
      bind();
    }
    if (target.id === "mail-list" && window.GBMailView) window.GBMailView.afterListSwap();
    if (target.id === "mail-folders" && window.GBMailView) window.GBMailView.afterRailSwap();
    if (target.id === "mail-content" && window.GBMailView) window.GBMailView.afterContentSwap();
  });

  window.GBMailUI = {
    readPrefs: readPrefs,
    writePrefs: writePrefs,
    applyPrefs: applyPrefs,
    applyReader: applyReader,
    refreshView: refreshView,
    accountKey: accountKey,
    bind: bind,
    mount: mount,
    mountedRoot: function () { return mountedRoot; },
  };
})(window, document);
