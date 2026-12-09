"use strict";


(function () {
  if (window.GBSidebarHistory) return;

  var mo = null;
  var groupScheduled = false;

  function byId(id) {
    return window.GBSidebarBase.byId(id);
  }

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  var BUCKETS = [
    { id: "today", key: "sidebar-bucket-today", label: "Today" },
    { id: "yesterday", key: "sidebar-bucket-yesterday", label: "Yesterday" },
    { id: "last7", key: "sidebar-bucket-previous-7-days", label: "Previous 7 Days" },
    { id: "older", key: "sidebar-bucket-older", label: "Older" },
  ];

  function timeBucket(ts) {
    var then = new Date(ts).getTime();
    if (!then) return "older";
    var now = new Date();
    var startToday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate()
    ).getTime();
    var msDay = 86400000;
    if (then >= startToday) return "today";
    if (then >= startToday - msDay) return "yesterday";
    if (then >= startToday - 7 * msDay) return "last7";
    return "older";
  }

  function observeHost() {
    var host = byId("chatConversations");
    if (!host || !mo) return;
    mo.observe(host, { childList: true, subtree: true });
  }

  function scheduleGroup() {
    if (groupScheduled) return;
    groupScheduled = true;
    setTimeout(function () {
      groupScheduled = false;
      if (mo) mo.disconnect();
      try {
        group();
      } finally {
        observeHost();
      }
    }, 50);
  }

  function install() {
    var host = byId("chatConversations");
    if (!host || host.parentNode.querySelector(".gb-conv-search")) return;
    var search = document.createElement("div");
    search.className = "gb-conv-search";
    search.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="12" height="12" aria-hidden="true"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>';
    // Built node by node so a translated string can never break the markup, and
    // tagged with the catalog keys so the i18n runtime re-translates it when the
    // user switches language (the field is created long after the page loaded).
    var input = document.createElement("input");
    input.type = "search";
    input.id = "gbConvSearch";
    input.autocomplete = "off";
    input.placeholder = t("sidebar-conv-search", "Find a conversation…");
    input.setAttribute("aria-label", t("sidebar-conv-search", "Find a conversation…"));
    input.setAttribute("data-i18n-placeholder", "sidebar-conv-search");
    input.setAttribute("data-i18n-aria-label", "sidebar-conv-search");
    search.appendChild(input);
    host.parentNode.insertBefore(search, host);
    // The query lives in the input, not in a module variable: the paging module
    // reads the same field, so the two filters can never disagree about it.
    input.addEventListener("input", scheduleGroup);
    window.dispatchEvent(new CustomEvent("gb-sidebar-search-ready"));
    mo = new MutationObserver(scheduleGroup);
    observeHost();
    scheduleGroup();
  }

  function group() {
    var host = byId("chatConversations");
    if (!host) return;
    var items = Array.prototype.slice.call(
      host.querySelectorAll(".chat-sidebar-conv-item")
    );
    if (!items.length) {
      host._gbLastSig = "";
      return;
    }
    var source = host._gbItems || items;
    var stale = source.length && source.some(function (item) {
      return !host.contains(item);
    });
    if (!source.length || stale || items.length !== source.length) {
      host._gbItems = items;
      source = items;
    }
    source.forEach(function (item) {
      if (item._gbTs === undefined) {
        var raw = item.getAttribute && item.getAttribute("data-ts");
        if (!raw) {
          var timeEl = item.querySelector(".chat-sidebar-conv-time");
          if (timeEl) raw = timeEl.textContent.trim();
        }
        var ts = new Date(raw || "").getTime();
        item._gbTs = isNaN(ts) ? 0 : ts;
      }
    });
    var groups = {};
    BUCKETS.forEach(function (bucket) {
      groups[bucket.id] = [];
    });
    source.forEach(function (item) {
      var bucket = item._gbTs ? timeBucket(item._gbTs) : "older";
      groups[bucket].push(item);
    });
    var sig = signature(groups);
    if (sig === host._gbLastSig) {
      applyFilter(host);
      return;
    }
    host._gbLastSig = sig;
    var extras = Array.prototype.slice.call(host.children).filter(function (el) {
      return !el.classList.contains("chat-sidebar-conv-item") &&
             !el.classList.contains("gb-conv-group-title");
    });
    host.innerHTML = "";
    BUCKETS.forEach(function (bucket) {
      if (!groups[bucket.id].length) return;
      var label = document.createElement("div");
      label.className = "chat-sidebar-section-label gb-conv-group-title";
      label.textContent = t(bucket.key, bucket.label);
      host.appendChild(label);
      groups[bucket.id].forEach(function (item) {
        host.appendChild(item);
      });
    });
    extras.forEach(function (el) {
      if (el && el.parentNode !== host) host.appendChild(el);
    });
    applyFilter(host);
  }

  function signature(groups) {
    var parts = [];
    BUCKETS.forEach(function (bucket) {
      if (!groups[bucket.id].length) return;
      parts.push(
        bucket.id +
          ":" +
          groups[bucket.id].map(function (item) {
            return (
              (item.getAttribute && item.getAttribute("data-session-id")) ||
              item._gbTs
            );
          }).join(",")
      );
    });
    return parts.join("|");
  }

  // The conversation title, and nothing else: the row's time label ("5h") must
  // not match a query, and this is the same field the paging module filters on,
  // so a second pass over the same rows can never re-show a hidden one.
  function rowName(item) {
    var name = item.querySelector(".chat-sidebar-conv-name");
    return (name ? name.textContent : item.textContent) || "";
  }

  function applyFilter(host) {
    var input = byId("gbConvSearch");
    var query = (input && input.value ? String(input.value) : "").trim().toLowerCase();
    host.querySelectorAll(".chat-sidebar-conv-item").forEach(function (item) {
      item.style.display = !query || rowName(item).toLowerCase().indexOf(query) !== -1 ? "" : "none";
    });
    // A heading lives while one of its own rows is visible; the walk stops at
    // the next heading so a visible footer or a later group cannot keep it.
    host.querySelectorAll(".gb-conv-group-title").forEach(function (label) {
      var anyVisible = false;
      var node = label.nextSibling;
      while (node) {
        if (node.classList && node.classList.contains("gb-conv-group-title")) break;
        if (node.classList && node.classList.contains("chat-sidebar-conv-item") &&
            node.style.display !== "none") {
          anyVisible = true;
          break;
        }
        node = node.nextSibling;
      }
      label.style.display = anyVisible ? "" : "none";
    });
  }

  function resetForBot() {
    var host = byId("chatConversations");
    if (host) {
      delete host.dataset.grouped;
      host._gbItems = undefined;
      host._gbLastSig = undefined;
      scheduleGroup();
    }
  }

  window.addEventListener("localeChanged", function () {
    var host = byId("chatConversations");
    if (host) host._gbLastSig = undefined;
    scheduleGroup();
  });

  // A localized empty/status row with an optional action button; `id` keeps it
  // findable across the repaint that follows every page. Shared with
  // sidebar-convos.js, which supplies its own retry callback.
  function actionRow(list, id, text, label, run, disabled) {
    var row = document.createElement("div");
    row.className = "chat-sidebar-history-empty";
    row.id = id;
    row.textContent = text;
    list.appendChild(row);
    if (!label) return row;
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chat-sidebar-conv-back";
    btn.textContent = label;
    btn.disabled = !!disabled;
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (typeof run === "function") run();
    });
    row.appendChild(btn);
    return row;
  }

  var SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
    'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';
  var ICON_LOCK = SVG + ' width="13" height="13"><rect x="4" y="10" width="16" height="10" rx="2">' +
    '</rect><path d="M8 10V7a4 4 0 0 1 8 0v3"></path></svg>';
  var ICON_RENAME = SVG + ' width="14" height="14"><path d="M12 20h9"></path>' +
    '<path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"></path></svg>';
  var ICON_DELETE = SVG + ' width="14" height="14"><polyline points="3 6 5 6 21 6"></polyline>' +
    '<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"></path><path d="M10 11v6"></path>' +
    '<path d="M14 11v6"></path><path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"></path></svg>';
  // Row actions: the icon button, its catalogued name and the handler name.
  var ACTIONS = [
    ["lock", ICON_LOCK, "sidebar-conv-lock", "Lock conversation"],
    ["rename", ICON_RENAME, "sidebar-conv-rename", "Rename conversation"],
    ["delete", ICON_DELETE, "sidebar-conv-delete", "Delete conversation"],
  ];

  // One conversation row. It lives beside the other list markup (the action
  // row and the search chrome) so both sidebar modules stay inside the
  // 450-line budget; the click actions call back into the paging module.
  function item(session) {
    var convos = window.GBSidebarConvos || {};
    var row = document.createElement("div");
    row.className = "chat-sidebar-conv-item";
    row.setAttribute("data-session-id", session.session_id);
    if (session.updated_at) row.setAttribute("data-ts", session.updated_at);
    var info = document.createElement("button");
    info.type = "button";
    info.className = "chat-sidebar-conv-info chat-sidebar-conv-open";
    var name = document.createElement("span");
    name.className = "chat-sidebar-conv-name";
    name.textContent = session.title || "Conversation";
    info.appendChild(name);
    var time = document.createElement("span");
    time.className = "chat-sidebar-conv-time";
    time.textContent = convos.timeAgo ? convos.timeAgo(session.updated_at) : "";
    row.appendChild(info);
    row.appendChild(time);
    ACTIONS.forEach(function (action) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "chat-sidebar-conv-" + action[0];
      btn.innerHTML = action[1];
      btn.setAttribute("aria-label", t(action[2], action[3]));
      btn.setAttribute("title", t(action[2], action[3]));
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        if (action[0] === "lock" && convos.lockConversation) convos.lockConversation(session.session_id, row);
        else if (action[0] === "rename" && convos.renameConversation) convos.renameConversation(session.session_id, row);
        else if (convos.deleteConversation) convos.deleteConversation(session.session_id, row);
      });
      row.appendChild(btn);
    });
    row.addEventListener("click", function () {
      if (convos.openConversation) convos.openConversation(session.session_id);
    });
    return row;
  }

  // The 401 row: the list holds nothing but a button that starts the sign-in
  // round trip. The paging module decides when it shows; this owns the markup.
  function signIn(list) {
    list.innerHTML = "";
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chat-sidebar-signin-hint";
    btn.textContent = t("sidebar-sign-in-conversations", "Sign in to see your conversations");
    btn.addEventListener("click", function () {
      window.location.href = (window.GB_LOGIN_URL || "/login") +
        "?redirect=" + encodeURIComponent(window.location.href);
    });
    list.appendChild(btn);
  }

  // The "locked conversations" entry that closes the regular list.
  function lockedToggle() {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chat-sidebar-conv-locked-toggle";
    btn.innerHTML = ICON_LOCK +
      '<span>' + t("sidebar-locked-conversations", "Locked conversations") + '</span>';
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      var convos = window.GBSidebarConvos || {};
      if (convos.showLocked) convos.showLocked();
    });
    return btn;
  }

  window.GBSidebarHistory = {
    install: install,
    resetForBot: resetForBot,
    actionRow: actionRow,
    item: item,
    lockedToggle: lockedToggle,
    signIn: signIn,
  };
})();
