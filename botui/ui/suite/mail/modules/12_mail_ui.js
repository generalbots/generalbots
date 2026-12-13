"use strict";

/*
 * Mail shell state (#3466).
 *
 * The rail collapses, the list has two densities, and the reading pane can be
 * hidden without losing the list. Widths, density, the reading-pane choice,
 * the open category filter and the focused conversation are stored per
 * mailbox, so switching accounts never carries one mailbox's layout into
 * another. Anything stored here is presentation only; no message state lives
 * in localStorage.
 */
(function (window, document) {
  if (window.GBMailUI) return;

  var PREFIX = "gb-mail-ui:";
  var state = { account: "", scrollAt: 0, saveTimer: null };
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
    var value = (select && select.value) || state.account || "primary";
    return PREFIX + value;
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

  function setStatus(message, kind) {
    if (window.GBMailTriage) window.GBMailTriage.announce(message, kind);
  }

  function mobile() {
    return !!(window.matchMedia && window.matchMedia("(max-width: 720px)").matches);
  }

  function applyRail(collapsed) {
    var root = layout();
    if (!root) return;
    var phone = mobile();
    root.classList.toggle("is-rail-collapsed", phone ? false : !!collapsed);
    root.classList.toggle("is-rail-open", phone ? !collapsed : false);
    var toggle = document.getElementById("mail-rail-toggle");
    if (toggle) {
      toggle.setAttribute("aria-expanded", collapsed ? "false" : "true");
      toggle.setAttribute("aria-controls", "mail-rail-body");
      toggle.setAttribute("data-i18n-title", collapsed ? "mail-rail-expand" : "mail-rail-collapse");
      toggle.title = collapsed
        ? t("mail-rail-expand", "Expand mailboxes")
        : t("mail-rail-collapse", "Collapse mailboxes");
    }
  }

  function applyDensity(mode) {
    var root = layout();
    if (root) root.classList.toggle("is-compact", mode === "compact");
    var toggle = document.getElementById("mail-density-toggle");
    if (toggle) {
      var next = mode === "compact" ? "comfortable" : "compact";
      toggle.setAttribute("data-i18n-title", next === "compact" ? "mail-density-compact" : "mail-density-comfortable");
      toggle.title = next === "compact"
        ? t("mail-density-compact", "Compact")
        : t("mail-density-comfortable", "Comfortable");
      toggle.setAttribute("aria-pressed", mode === "compact" ? "true" : "false");
    }
  }

  function applyReader(visible) {
    var root = layout();
    if (root) root.classList.toggle("is-reader-hidden", !visible);
    var toggle = document.getElementById("mail-reader-toggle");
    if (toggle) {
      toggle.setAttribute("aria-expanded", visible ? "true" : "false");
      toggle.setAttribute("data-i18n-title", visible ? "mail-reading-pane-hide" : "mail-reading-pane-show");
      toggle.title = visible
        ? t("mail-reading-pane-hide", "Hide reading pane")
        : t("mail-reading-pane-show", "Show reading pane");
    }
  }

  function restorePaneSize(pane) {
    var root = document.querySelector(".mail-panes");
    if (!root) return;
    if (pane) root.style.setProperty("--gb-pane-primary-size", pane);
    var handle = root.querySelector(".gb-panes-resize");
    if (handle) {
      var size = parseFloat(root.style.getPropertyValue("--gb-pane-primary-size"));
      if (!Number.isNaN(size)) handle.setAttribute("aria-valuenow", String(Math.round(size)));
    }
  }

  function savePaneSize() {
    var root = document.querySelector(".mail-panes");
    if (!root) return;
    var size = root.style.getPropertyValue("--gb-pane-primary-size");
    if (size) writePrefs({ pane: size });
  }

  function applyPrefs() {
    var prefs = readPrefs();
    state.account = accountKey();
    applyRail(mobile() ? true : prefs.rail === false);
    applyDensity(prefs.density === "compact" ? "compact" : "comfortable");
    applyReader(prefs.reader !== false);
    restorePaneSize(prefs.pane);
    if (Array.isArray(prefs.categories) && prefs.categories.length && window.mailFilterByCategory) {
      window.mailFilterByCategory(prefs.categories);
    }
    var rows = window.GBMailTriage ? window.GBMailTriage.rows() : [];
    if (prefs.thread) {
      var match = rows.filter(function (row) {
        return row.getAttribute("data-thread-id") === prefs.thread;
      })[0];
      if (match && window.GBMailTriage) window.GBMailTriage.focusRow(match);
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

  /* The list column is scrolled, not the page: remember it per mailbox so a
   * reading-pane change and an account switch both land where they left. */
  function bindScroll() {
    var list = document.getElementById("mail-list");
    if (!list || list.dataset.mailScrollState) return;
    list.dataset.mailScrollState = "1";
    list.addEventListener("scroll", function () {
      state.scrollAt = list.scrollTop;
      if (state.saveTimer) window.clearTimeout(state.saveTimer);
      state.saveTimer = window.setTimeout(function () {
        writePrefs({ scroll: state.scrollAt });
      }, 250);
    });
  }

  function restoreScroll() {
    var list = document.getElementById("mail-list");
    if (!list) return;
    var prefs = readPrefs();
    if (typeof prefs.scroll === "number") list.scrollTop = prefs.scroll;
  }

  function trackSelection() {
    var view = document.querySelector("#mail-content .thread-view");
    if (view) writePrefs({ thread: view.getAttribute("data-thread-id") || "" });
    savePaneSize();
  }

  function updateFolderTitle() {
    var active = document.querySelector("#mail-folders .nav-item.active");
    var title = document.getElementById("folder-title");
    if (active && title) {
      var label = active.querySelector(".nav-label");
      var key = label ? label.getAttribute("data-i18n") : "";
      if (label && label.textContent.trim()) title.textContent = label.textContent.trim();
      if (key) title.setAttribute("data-i18n", key);
    }
    var count = document.getElementById("folder-count");
    if (count && window.GBMailTriage) {
      var rows = window.GBMailTriage.rows();
      var total = rows.length;
      var unread = rows.filter(function (row) {
        return row.classList.contains("unread");
      }).length;
      var label = total === 1
        ? t("mail-count-one", "1 conversation")
        : t("mail-count-messages", "{count} conversations", { count: total });
      if (unread > 0) {
        // #3466 — the current mailbox shows its unread count even when the
        // rail is collapsed.
        label += " \u00b7 " + t("mail-thread-unread-count", "{count} unread", { count: unread });
      }
      count.textContent = label;
    }
  }

  function offline() {
    setStatus(t("mail-offline-desc", "Showing the messages already downloaded. Sending and filing need a connection."), "warning");
  }

  function online() {
    setStatus(t("mail-online-resumed", "Back online."), "success");
    refreshView();
  }

  function bind() {
    var rail = document.getElementById("mail-rail-toggle");
    if (rail && !rail.dataset.mailBound) {
      rail.dataset.mailBound = "1";
      rail.addEventListener("click", function () {
        var prefs = readPrefs();
        var next = !(prefs.rail === false);
        writePrefs({ rail: next });
        applyRail(mobile() ? true : prefs.rail === false);
      });
    }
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
    var accountList = document.getElementById("accounts-list");
    if (accountList && !accountList.dataset.mailBound) {
      accountList.dataset.mailBound = "1";
      accountList.addEventListener("click", function (event) {
        var item = event.target.closest ? event.target.closest(".account-item[data-account-id]") : null;
        if (!item) return;
        var select = document.getElementById("mail-account-select");
        if (select) {
          select.value = item.getAttribute("data-account-id") || "";
          select.dispatchEvent(new Event("change", { bubbles: true }));
        }
      });
    }
    var select = document.getElementById("mail-account-select");
    if (select && !select.dataset.mailBound) {
      select.dataset.mailBound = "1";
      select.addEventListener("change", accountChanged);
    }
    var handle = document.querySelector(".mail-panes .gb-panes-resize");
    if (handle && !handle.dataset.mailBound) {
      handle.dataset.mailBound = "1";
      handle.addEventListener("pointerup", savePaneSize);
      handle.addEventListener("keyup", savePaneSize);
      // #3466 — panes stay adjustable on a wide window too, not only at the
      // shared contract's medium width.
      handle.addEventListener("pointerdown", function (event) {
        var root = document.querySelector(".mail-panes");
        if (!root || (window.matchMedia && window.matchMedia("(min-width: 1025px)").matches === false)) return;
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
    // The rail is re-rendered by htmx, so a listener on the old buttons would
    // miss every folder after the first swap. One delegated listener keeps the
    // current folder, the highlight and the title in step with the list.
    if (!document.documentElement.dataset.mailNavBound) {
      document.documentElement.dataset.mailNavBound = "1";
      document.addEventListener("click", function (event) {
        var item = event.target.closest
          ? event.target.closest("#mail-folders .nav-item[data-folder]")
          : null;
        if (!item) return;
        var folder = item.getAttribute("data-folder") || "inbox";
        window.currentFolder = folder;
        Array.prototype.slice.call(document.querySelectorAll("#mail-folders .nav-item")).forEach(function (node) {
          var on = node === item;
          node.classList.toggle("active", on);
          if (on) node.setAttribute("aria-current", "page");
          else node.removeAttribute("aria-current");
        });
        updateFolderTitle();
      }, true);
    }
    var list = document.getElementById("mail-list");
    if (list && !list.dataset.mailReaderBound) {
      list.dataset.mailReaderBound = "1";
      // #3502 — choosing a conversation while the reading pane is hidden
      // brings the pane back instead of loading into an invisible column.
      list.addEventListener("click", function (event) {
        if (!event.target.closest || !event.target.closest(".mail-item")) return;
        var prefs = readPrefs();
        if (prefs.reader === false) {
          writePrefs({ reader: true });
          applyReader(true);
        }
      });
    }
    window.addEventListener("offline", offline);
    window.addEventListener("online", online);
  }

  function init() {
    bind();
    bindScroll();
    restoreScroll();
    updateFolderTitle();
  }

  function boot() {
    fillAccountSelect();
    applyPrefs();
    init();
  }
  // Mail is injected as a fragment after the shell's DOMContentLoaded, so the
  // module must also boot when it is already loaded (#3466).
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (!target) return;
    if (target.id === "accounts-list") {
      fillAccountSelect();
      applyPrefs();
    }
    if (target.id === "mail-list") {
      bindScroll();
      updateFolderTitle();
      restoreScroll();
    }
    if (target.id === "mail-folders") {
      updateFolderTitle();
      if (!document.querySelector("#mail-folders .nav-item.active") && window.GBMailTriage) {
        var inbox = document.querySelector('#mail-folders [data-folder="inbox"]');
        if (inbox) inbox.classList.add("active");
      }
    }
    if (target.id === "mail-content") trackSelection();
  });
  document.addEventListener("htmx:afterRequest", function (event) {
    var target = event.detail && event.detail.target;
    if (target && target.id === "mail-content") trackSelection();
  });
  document.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event.detail || {};
    var target = detail.target;
    if (!target || target.id !== "mail-list" || !detail.xhr) return;
    if (detail.xhr.status === 401 || detail.xhr.status === 403) {
      setStatus(t("mail-archive-denied", "Your session expired. Sign in again to archive mail."), "error");
    } else if (detail.xhr.status >= 400) {
      setStatus(t("mail-list-error-desc", "There was an error. Please try again later."), "error");
    }
  });

  window.GBMailUI = {
    readPrefs: readPrefs,
    writePrefs: writePrefs,
    applyPrefs: applyPrefs,
    refreshView: refreshView,
    accountKey: accountKey,
  };
})(window, document);
