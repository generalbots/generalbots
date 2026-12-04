"use strict";


(function () {
  if (window.GBSidebarSections) return;
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }


  var base = function () {
    return window.GBSidebarBase;
  };

  function tr(key, fallback) {
    var helpers = base();
    return helpers && typeof helpers.tr === "function"
      ? helpers.tr(key, fallback)
      : fallback;
  }

  function isAppAvailable(id) {
    if (!id) return true;
    if (typeof window.isAppEnabled !== "function") return true;
    return window.isAppEnabled(id);
  }


  function renderPins() {
    var host = base().byId("gbSidePins");
    if (!host) return;
    var state = base().state;
    host.innerHTML = "";
    var strip = document.createElement("div");
    strip.className = "gb-side-pins";
    state.pinned.forEach(function (id) {
      var app = base().findApp(id);
      if (!app) return;
      if (!isAppAvailable(id)) return;
      var item = document.createElement("div");
      item.className = "gb-side-pin";
      item.setAttribute("data-app-id", id);
      item.setAttribute("draggable", "true");
      item.title = app.title;
      item.innerHTML = '<span class="gb-side-pin-icon">' + base().iconOf(app) + "</span>";
      item.addEventListener("click", function () {
        if (window.openDeepLink) window.openDeepLink(id, {});
      });
      item.addEventListener("contextmenu", function (e) {
        e.preventDefault();
        openUnpinMenu(id, e.clientX, e.clientY);
      });
      item.addEventListener("dragstart", function (e) {
        e.dataTransfer.setData("text/plain", id);
        e.dataTransfer.effectAllowed = "move";
        item.classList.add("dragging");
      });
      item.addEventListener("dragend", function () {
        item.classList.remove("dragging");
      });
      strip.appendChild(item);
    });
    var plus = document.createElement("div");
    plus.className = "gb-side-pin gb-side-pin-plus";
    plus.innerHTML = '<span class="gb-side-pin-icon">+</span>';
    plus.title = t("sidebar-add-pin", "Add pin");
    plus.addEventListener("click", function (e) {
      e.stopPropagation();
      openPinPicker(plus, e.clientX, e.clientY);
    });
    strip.appendChild(plus);
    host.appendChild(strip);
  }

  function openPinPicker(anchor, x, y) {
    closeExistingMenus();
    var state = base().state;
    var reg = window.APPS_REGISTRY || [];
    reg = reg.filter(function (a) { return !a.toolwindow && String(a.id).indexOf("vibe-") !== 0; });
    reg = reg.filter(function (a) { return isAppAvailable(a.id); });
    var menu = document.createElement("div");
    menu.className = "desktop-context-menu gb-launcher-menu";
    menu.style.maxHeight = "320px";
    menu.style.overflowY = "auto";
    var pinned = state.pinned.slice();
    var added = 0;
    reg.forEach(function (app) {
      if (pinned.indexOf(app.id) !== -1) return;
      added++;
      var entry = document.createElement("div");
      entry.className = "desktop-context-item";
      entry.textContent = app.title || app.id;
      entry.addEventListener("click", function () {
        state.pinned.push(app.id);
        base().savePins();
        renderPins();
        menu.remove();
      });
      menu.appendChild(entry);
    });
    if (!added) {
      var empty = document.createElement("div");
      empty.className = "desktop-context-item";
      empty.style.opacity = "0.6";
      empty.textContent = tr("sidebar-no-apps", "All apps are already pinned");
      menu.appendChild(empty);
    }
    document.body.appendChild(menu);
    var mw = menu.offsetWidth || 210;
    var mh = menu.offsetHeight || 200;
    var left = Math.max(8, Math.min(x, window.innerWidth - mw - 8));
    var top = Math.max(8, Math.min(y, window.innerHeight - mh - 8));
    menu.style.left = left + "px";
    menu.style.top = top + "px";
    document.addEventListener("click", function dismiss() { menu.remove(); }, { once: true });
  }

  function closeExistingMenus() {
    var menus = document.querySelectorAll(".gb-launcher-menu");
    for (var i = 0; i < menus.length; i++) menus[i].remove();
  }

  function openUnpinMenu(appId, x, y) {
    var menu = document.createElement("div");
    menu.className = "desktop-context-menu gb-launcher-menu";
    menu.style.left = Math.min(x, window.innerWidth - 200) + "px";
    menu.style.top = Math.min(y, window.innerHeight - 130) + "px";
    var unpin = document.createElement("div");
    unpin.className = "desktop-context-item";
    unpin.textContent = tr("sidebar-unpin", "Unpin from sidebar");
    unpin.addEventListener("click", function () {
      base().state.pinned = base().state.pinned.filter(function (id) {
        return id !== appId;
      });
      base().savePins();
      renderPins();
      menu.remove();
    });
    menu.appendChild(unpin);
    document.body.appendChild(menu);
    document.addEventListener(
      "click",
      function dismiss() {
        menu.remove();
      },
      { once: true }
    );
  }

  function bindPinReorder() {
    var host = base().byId("gbSidePins");
    if (!host) return;
    host.addEventListener("dragover", function (e) {
      e.preventDefault();
      var dragged = e.dataTransfer.getData("text/plain");
      var target = e.target.closest(".gb-side-pin");
      if (!dragged || !target) return;
      var toId = target.getAttribute("data-app-id");
      if (!toId || dragged === toId) return;
      var state = base().state;
      var from = state.pinned.indexOf(dragged);
      var to = state.pinned.indexOf(toId);
      if (from < 0 || to < 0) return;
      state.pinned.splice(from, 1);
      state.pinned.splice(to, 0, dragged);
      base().savePins();
      renderPins();
    });
  }


  function renderQuickFiles() {
    var host = base().byId("gbQuickFiles");
    if (!host) return;
    fetch("/api/files/recent", { headers: base().authHeaders() })
      .then(function (r) {
        if (!r.ok) throw new Error("recent files");
        return r.json();
      })
      .then(function (data) {
        host.innerHTML = "";
        var files = Array.isArray(data)
          ? data
          : data && Array.isArray(data.files)
            ? data.files
            : [];
        files.slice(0, 5).forEach(function (f) {
          var filePath = String(f.path || f.name || "");
          var fileName = filePath.split("/").pop() || filePath;
          var appId = appForFile(fileName);
          var item = document.createElement("div");
          item.className = "gb-file-item";
          item.title = filePath;
          item.innerHTML =
            '<span class="gb-file-icon">' + fileIcon(fileName) + "</span>" +
            '<span class="gb-file-name"></span>';
          item.querySelector(".gb-file-name").textContent = fileName;
          item.addEventListener("click", function () {
            if (window.openDeepLink) {
              window.openDeepLink(appId, { path: filePath, file: filePath, bucket: f.bucket || undefined });
            }
          });
          host.appendChild(item);
        });
        if (!files.length) hideSection(host);
      })
      .catch(function () {
        hideSection(host);
      });
  }

  function hideSection(host) {
    var sec = host.closest(".gb-side-sec");
    if (sec) sec.style.display = "none";
  }

  function appForFile(name) {
    var lower = name.toLowerCase();
    if (/\.(xlsx?|csv)$/.test(lower)) return "sheet";
    if (/\.(docx?|odt|pdf|txt)$/.test(lower)) return "docs";
    if (/\.bas$/.test(lower)) return "vibe";
    if (/\.(mp4|mp3|wav|webm|avi)$/.test(lower)) return "player";
    return "drive";
  }

  function fileIcon(name) {
    var app = appForFile(name);
    var glyph =
      app === "sheet" ? "▦" : app === "docs" ? "▧" : app === "vibe" ? "▶" : app === "player" ? "▶" : "▧";
    return glyph;
  }


  function renderActions() {
    var host = base().byId("gbQuickActions");
    if (!host) return;
    var actions = [
      {
        label: tr("chat-new-conversation", "New conversation"),
        run: function () {
          var btn = base().byId("sidebarNewChatBtn");
          if (btn) btn.click();
        },
      },
      {
        label: tr("sidebar-explorer", "Explorer"),
        app: "drive",
        run: function () {
          if (window.openDeepLink) window.openDeepLink("drive", {});
        },
      },
      {
        label: tr("sidebar-settings", "Settings"),
        run: function () {
          if (window.openDeepLink) window.openDeepLink("settings", {});
        },
      },
    ];
    actions = actions.filter(function (action) {
      if (!action.app) return true;
      if (typeof window.isAppEnabled !== "function") {
        return (window.APPS_REGISTRY || []).some(function (a) { return a.id === action.app; });
      }
      return window.isAppEnabled(action.app);
    });
    host.innerHTML = "";
    var row = document.createElement("div");
    row.className = "gb-side-actions";
    host.appendChild(row);
    actions.forEach(function (action) {
      var chip = document.createElement("button");
      chip.className = "gb-side-action";
      chip.textContent = action.label;
      chip.addEventListener("click", action.run);
      row.appendChild(chip);
    });
  }


  window.GBSidebarSections = {
    renderPins: renderPins,
    bindPinReorder: bindPinReorder,
    renderQuickFiles: renderQuickFiles,
    renderActions: renderActions,
  };
})();