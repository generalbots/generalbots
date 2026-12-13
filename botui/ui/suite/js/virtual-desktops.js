"use strict";


window.GBVirtualDesktops = window.GBVirtualDesktops || {};

(function (mod) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  var STORAGE_KEY = "gb-desktops";
  var state = { desktops: [], current: 0 };
  var strip = null;
  var syncTimer = null;

  function wm() {
    return window.WindowManager || null;
  }

  function read() {
    try {
      var raw = gbStoreGet(STORAGE_KEY, null);
      if (raw && Array.isArray(raw.desktops) && raw.desktops.length) {
        state.desktops = raw.desktops;
        state.current = Math.min(raw.current || 0, state.desktops.length - 1);
        return;
      }
    } catch (e) {   }
    state.desktops = [{ id: "desk-1", name: T("vdesk-default-name", "Desktop 1", { n: 1 }) }];
    state.current = 0;
  }

  function persist() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch (e) { window.gbLogError ? gbLogError(e, "persist") : console.error("persist", e); }
    mirrorToProfile();
    window.dispatchEvent(new CustomEvent("gb-desktops-changed", { detail: { desktops: state.desktops.slice(), current: state.current } }));
  }

  function profileAuth() {
    var token = null;
    try {
      if (window.GBSession && typeof window.GBSession.token === "function") {
        token = window.GBSession.token() || null;
      }
      if (!token && window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        token = window.GBSecurity.getToken() || null;
      }
    } catch (e) { token = null; }
    /* Cookie-only sessions have no readable token; the HttpOnly cookie rides
     * along with same-origin requests, so proceed and let a 401 decide. */
    var authed = !!(token || window.__GB_COOKIE_SESSION__);
    return { token: token, authed: authed };
  }

  function mirrorToProfile() {
    if (syncTimer) clearTimeout(syncTimer);
    syncTimer = setTimeout(function () {
      try {
        var auth = profileAuth();
        if (!auth.authed) return;
        var headers = { "Content-Type": "application/json" };
        if (auth.token) headers.Authorization = "Bearer " + auth.token;
        fetch("/api/user/desktops", {
          method: "PUT",
          credentials: "same-origin",
          headers: headers,
          body: JSON.stringify({
            desktops: state.desktops,
            current: state.current,
          }),
        }).catch(function (err) {
          console.debug("[gb-virtual-desktops] Persist failed:", err);
        });
      } catch (e) { window.gbLogError ? gbLogError(e, "mirrorToProfile") : console.error("mirrorToProfile", e); }
    }, 1200);
  }

  function restoreFromProfile(done) {
    try {
      var auth = profileAuth();
      if (!auth.authed) {
        done(false);
        return;
      }
      var headers = {};
      if (auth.token) headers.Authorization = "Bearer " + auth.token;
      fetch("/api/user/desktops", {
        credentials: "same-origin",
        headers: headers,
      })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (data) {
          var saved = data && data.found && data.state;
          if (!saved || !Array.isArray(saved.desktops) || !saved.desktops.length) {
            done(false);
            return;
          }
          state.desktops = saved.desktops;
          state.current = Math.min(saved.current || 0, state.desktops.length - 1);
          try {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
          } catch (e) { window.gbLogError ? gbLogError(e, "restoreFromProfile") : console.error("restoreFromProfile", e); }
          done(true);
        })
        .catch(function () { done(false); });
    } catch (e) {
      done(false);
    }
  }

  function desktopForWindow(id) {
    for (var i = 0; i < state.desktops.length; i++) {
      var list = state.desktops[i].windows || [];
      if (list.indexOf(id) !== -1) return i;
    }
    return -1;
  }

  function visibleOn(desktopIdx, id) {
    var d = state.desktops[desktopIdx];
    return !d || !d.windows || d.windows.indexOf(id) !== -1;
  }

  function applyVisibility() {
    var manager = wm();
    if (!manager) return;
    manager.openWindows.forEach(function (w) {
      var el = document.getElementById("window-" + w.id);
      if (!el) return;
      var show = visibleOn(state.current, w.id) || w.id === "chat";
      el.style.display = show && !w.isMinimized ? "flex" : "none";
      if (!show && !w.isMinimized) {
        var dock = document.getElementById("dock-item-" + w.id);
        if (dock) dock.classList.remove("hidden-by-desktop");
      }
    });
    window.dispatchEvent(new CustomEvent("gb-desktop-switched", { detail: { current: state.current } }));
  }

  function switchTo(idx) {
    if (idx < 0 || idx >= state.desktops.length || idx === state.current) return;
    state.current = idx;
    persist();
    applyVisibility();
  }

  function addDesktop(name) {
    var n = state.desktops.length + 1;
    state.desktops.push({
      id: "desk-" + Date.now(),
      name: name || T("vdesk-default-name", "Desktop " + n, { n: n }),
      windows: [],
    });
    state.current = state.desktops.length - 1;
    persist();
    applyVisibility();
    return state.desktops.length - 1;
  }

  function removeDesktop(idx) {
    if (state.desktops.length <= 1) return;
    var removed = state.desktops[idx];
    var target = state.desktops[idx === 0 ? 1 : idx - 1];
    (removed.windows || []).forEach(function (id) {
      if (target.windows.indexOf(id) === -1) target.windows.push(id);
    });
    state.desktops.splice(idx, 1);
    if (state.current >= state.desktops.length) state.current = state.desktops.length - 1;
    persist();
    applyVisibility();
  }

  function renameDesktop(idx, name) {
    if (idx < 0 || idx >= state.desktops.length) return;
    state.desktops[idx].name = name || state.desktops[idx].name;
    persist();
  }


  function toggleStrip(anchor) {
    if (strip) { closeStrip(); return; }
    strip = document.createElement("div");
    strip.className = "gb-desktops-strip";
    strip.setAttribute("role", "menu");
    renderStrip();
    var rect = anchor.getBoundingClientRect();
    strip.style.left = Math.max(8, rect.left) + "px";
    strip.style.bottom = (window.innerHeight - rect.top) + 8 + "px";
    document.body.appendChild(strip);
    document.addEventListener("click", closeStrip, { once: true });
  }

  function renderStrip() {
    if (!strip) return;
    strip.innerHTML =
      '<div class="gb-desktops-strip-title">' +
        esc(T("vdesk-title", "Virtual Desktops")) + '</div>' +
      '<div class="gb-desktops-strip-add" title="' +
        esc(T("vdesk-new", "New desktop")) + '">+ ' +
        esc(T("vdesk-new", "New desktop")) + '</div>' +
      '<div class="gb-desktops-strip-list"></div>';
    var list = strip.querySelector(".gb-desktops-strip-list");
    state.desktops.forEach(function (d, i) {
      var item = document.createElement("div");
      item.className = "gb-desktop-chip" + (i === state.current ? " active" : "");
      item.innerHTML =
        '<span class="gb-desktop-chip-name"></span>' +
        '<span class="gb-desktop-chip-x" title="' +
          esc(T("action-remove", "Remove")) + '">\u00d7</span>';
      item.querySelector(".gb-desktop-chip-name").textContent = d.name;
      item.querySelector(".gb-desktop-chip-name").addEventListener("dblclick", async function () {
        var doRename = function (name) {
          if (name) renameDesktop(i, name);
          renderStrip();
        };
        if (window.WindowManager && window.WindowManager.promptFloating) {
          window.WindowManager.promptFloating(
            T("vdesk-rename-title", "Rename desktop"),
            T("vdesk-name-prompt", "Desktop name:"),
            d.name,
            doRename
          );
        } else {
          doRename(await (window.GBModal || { prompt: prompt }).prompt(
            T("vdesk-name-prompt", "Desktop name:"), d.name));
        }
      });
      item.addEventListener("click", function (e) {
        if (e.target.classList.contains("gb-desktop-chip-x")) {
          removeDesktop(i);
          renderStrip();
        } else {
          switchTo(i);
          closeStrip();
        }
      });
      list.appendChild(item);
    });
    strip.querySelector(".gb-desktops-strip-add").addEventListener("click", function () {
      addDesktop();
      renderStrip();
    });
  }

  function closeStrip() {
    if (strip) { strip.remove(); strip = null; }
  }


  function onKeyDown(e) {
    if (!e.ctrlKey || !e.shiftKey || e.altKey || e.metaKey) return;
    if (e.key === "ArrowRight") { e.preventDefault(); switchTo(state.current + 1); }
    else if (e.key === "ArrowLeft") { e.preventDefault(); switchTo(state.current - 1); }
    else {
      var n = parseInt(e.key, 10);
      if (n >= 1 && n <= 9) { e.preventDefault(); switchTo(n - 1); }
    }
  }


  function baseAppId(id) {
    var m = /^(.+?)-[0-9a-z]+-[0-9a-z]+$/.exec(id);
    return m ? m[1] : id;
  }

  function trackWindow(id, params) {
    var d = state.desktops[state.current];
    if (!d.windows) d.windows = [];
    if (desktopForWindow(id) === -1 && d.windows.indexOf(id) === -1) {
      d.windows.push(id);
      if (params && Object.keys(params).length) {
        state.windowParams = state.windowParams || {};
        state.windowParams[id] = { appId: baseAppId(id), params: params };
      }
      persist();
    }
  }


  async function restoreSessionWindows() {
    var d = state.desktops[state.current];
    var ids = (d && d.windows) || [];
    if (!ids.length) return;
    var manager = wm();
    if (!manager || typeof manager.openDeepLink !== "function") return;
    var doRestore = function () {
      ids.forEach(function (id) {
        var meta = (state.windowParams || {})[id] || {};
        manager.openDeepLink(meta.appId || baseAppId(id), meta.params || {});
      });
    };
    if (window.WindowManager && window.WindowManager.confirmFloating) {
      window.WindowManager.confirmFloating(
        T("vdesk-restore-title", "Restore session"),
        T("vdesk-restore-body",
          "Reopen the " + ids.length + " window(s) from your last session on this desktop?",
          { count: ids.length }),
        doRestore,
        null,
        T("action-restore", "Restore")
      );
    } else if (await (window.GBModal || { confirm: confirm }).confirm(T("vdesk-restore-body-short",
      "Restore your last session (" + ids.length + " window(s))?", { count: ids.length }))) {
      doRestore();
    }
  }


  mod.init = function () {
    if (mod.initialized) return;
    mod.initialized = true;
    read();
    persist();

    if (!state.desktops.length || (state.desktops.length === 1 && state.desktops[0].id === "desk-1")) {
      restoreFromProfile(function (restored) {
        if (restored) applyVisibility();
      });
    }

    window.addEventListener("gb-window-changed", function (e) {
      if (e.detail && e.detail.action === "open") {
        trackWindow(e.detail.id, e.detail.params);
      }
    });

    if (state.desktops.length) {
      var cur = state.desktops[Math.min(state.current, state.desktops.length - 1)];
      if (cur && (cur.windows || []).length) {
        setTimeout(restoreSessionWindows, 2500);
      }
    }

    mod.toggleStrip = toggleStrip;
    mod.switchTo = switchTo;
    mod.add = addDesktop;
    mod.list = function () { return state.desktops.slice(); };
    mod.current = function () { return state.current; };

    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("gb-window-changed", applyVisibility);
    window.addEventListener("gb-window-closed", function (e) {
      var id = e.detail && e.detail.id;
      if (!id) {
        applyVisibility();
        return;
      }
      var touched = false;
      state.desktops.forEach(function (d) {
        var list = d.windows || [];
        var idx = list.indexOf(id);
        if (idx !== -1) {
          list.splice(idx, 1);
          touched = true;
        }
      });
      if (state.windowParams && state.windowParams[id]) {
        delete state.windowParams[id];
        touched = true;
      }
      if (touched) persist();
      applyVisibility();
    });
  };
})(window.GBVirtualDesktops);

window.VirtualDesktops = window.VirtualDesktops || (function () {
  function module() { return window.GBVirtualDesktops; }
  return {
    init: function () { module().init(); },
    toggleSwitcher: function () {
      module().toggleStrip(document.getElementById("trayVirtualDesktops"));
    },
    list: function () { return module().list(); },
    activeId: function () {
      var list = module().list();
      var cur = module().current();
      return (list[cur] ? list[cur].id : (list[0] ? list[0].id : "desk-1"));
    },
    switchTo: function (id) {
      var list = module().list();
      for (var i = 0; i < list.length; i++) {
        if (list[i].id === id) { module().switchTo(i); return; }
      }
    },
  };
})();
