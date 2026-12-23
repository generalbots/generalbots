"use strict";


(function () {
  if (window.GBAutotasks) return;

  var POLL_MS = 60000;
  var AT = (window.GBAutotasks = {
    state: { bySession: Object.create(null), timer: null, lastError: null, refreshing: false },
  });

  function token() {
    return (
      (window.GBTabs && GBTabs.token && GBTabs.token()) ||
      (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
      (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
      ""
    );
  }

  function hasSession() {
    try {
      if (window.GBSession?.isAuthenticated?.() || window.__GB_COOKIE_SESSION__ === true) return true;
      return !!(typeof window.getGBAccessToken === "function" && window.getGBAccessToken());
    } catch (error) {
      return false;
    }
  }

  function activeSessionId() {
    var tab = window.GBTabs && GBTabs.activeTab ? GBTabs.activeTab() : null;
    if (tab && tab.sessionId) return tab.sessionId;
    if (window.ChatState && ChatState.currentSessionId) return ChatState.currentSessionId;
    return null;
  }

  function statusHost() {
    var host = document.getElementById("gbAutotaskStatus");
    if (host) return host;
    var strip = document.getElementById("gbTabStrip");
    if (!strip || !strip.parentElement) return null;
    host = document.createElement("div");
    host.id = "gbAutotaskStatus";
    host.className = "gb-autotask-status";
    host.hidden = true;
    strip.parentElement.insertBefore(host, strip.nextSibling);
    return host;
  }

  function scheduleText(job) {
    if (job.schedule_human) return job.schedule_human;
    return job.kind === "systemd" ? "Persistent service" : job.schedule;
  }

  function decorateTabs() {
    var summaries = AT.state.bySession;
    document.querySelectorAll(".gb-tab").forEach(function (el) {
      el.classList.remove("has-autotask", "has-autotask-persistent");
      if (el.hasAttribute("data-autotask-title") && el.title === el.dataset.autotaskTitle) {
        el.removeAttribute("title");
      }
      el.removeAttribute("data-autotask-title");
    });
    var tabs = window.GBTabs && GBTabs.state ? GBTabs.state.tabs || [] : [];
    tabs.forEach(function (tab) {
      if (!tab.sessionId) return;
      var summary = summaries[tab.sessionId];
      if (!summary || !summary.has_work) return;
      var el = document.querySelector('.gb-tab[data-tab-id="' + tab.id + '"]');
      if (!el) return;
      el.classList.add("has-autotask");
      if (summary.persistent > 0) el.classList.add("has-autotask-persistent");
      var label = summary.autotasks
        .filter(function (job) {
          return job.status === "running" || job.status === "scheduled";
        })
        .map(function (job) {
          return job.title + " — " + scheduleText(job);
        })
        .join("; ");
      el.setAttribute("data-autotask-title", label);
      el.title = label;
    });
  }

  function renderStatus(sessionId) {
    var host = statusHost();
    if (!host) return;
    var summary = AT.state.bySession[sessionId];
    if (!summary || !summary.has_work) {
      host.hidden = true;
      host.replaceChildren();
      return;
    }
    var jobs = summary.autotasks.filter(function (job) {
      return job.status === "running" || job.status === "scheduled";
    });
    if (!jobs.length) {
      host.hidden = true;
      host.replaceChildren();
      return;
    }
    var persistent = summary.persistent > 0;
    host.hidden = false;
    host.className = "gb-autotask-status" + (persistent ? " persistent" : "");
    var dot = document.createElement("span");
    dot.className = "gb-autotask-dot";
    dot.setAttribute("aria-hidden", "true");
    var label = document.createElement("span");
    label.className = "gb-autotask-text";
    label.textContent = jobs.length === 1
      ? jobs[0].title + " — " + scheduleText(jobs[0])
      : jobs.length + " background jobs running";
    host.replaceChildren(dot, label);
    jobs.forEach(function (job) {
      if (job.id == null || job.id === "") return;
      var id = String(job.id);
      var button = document.createElement("button");
      button.type = "button";
      button.className = "gb-autotask-cancel";
      button.dataset.autotaskId = id;
      var stopLabel = typeof window.gbT === "function"
        ? window.gbT("chat-stop", "Stop")
        : "Stop";
      button.title = stopLabel + " " + job.title;
      button.textContent = stopLabel;
      button.addEventListener("click", function () {
        if (sessionId === activeSessionId() && hasSession()) stop(id);
      });
      host.appendChild(button);
    });
  }

  function apply(sessionId, payload) {
    if (!sessionId) return;
    AT.state.bySession[sessionId] = payload;
    decorateTabs();
    if (sessionId === activeSessionId()) renderStatus(sessionId);
  }

  async function refresh(sessionId) {
    if (!sessionId || !hasSession()) return;
    var owner = AT.state.bySession;
    try {
      var t = token();
      var headers = t ? { Authorization: "Bearer " + t } : {};
      var response = await fetch("/api/conversations/" + encodeURIComponent(sessionId) + "/autotasks", {
        credentials: "same-origin", mode: "same-origin", cache: "no-store",
        headers: headers,
      });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var payload = await response.json();
      if (owner !== AT.state.bySession || !hasSession()) return;
      apply(sessionId, payload);
      AT.state.lastError = null;
    } catch (error) {
      if (owner === AT.state.bySession) AT.state.lastError = error && error.message ? error.message : "unavailable";
    }
  }

  async function stop(id) {
    if (!hasSession()) return;
    var owner = AT.state.bySession;
    try {
      var t = token();
      var headers = t ? { Authorization: "Bearer " + t } : {};
      if (window.GBSecurity?.buildAuthHeaders) headers = window.GBSecurity.buildAuthHeaders(headers);
      var response = await fetch("/api/conversation-autotasks/" + encodeURIComponent(id) + "/cancel", {
        method: "POST", credentials: "same-origin", mode: "same-origin", redirect: "error",
        headers: headers,
      });
      if (owner !== AT.state.bySession || !hasSession()) return;
      if (!response.ok) throw new Error("HTTP " + response.status);
      var sessionId = activeSessionId();
      await refresh(sessionId);
      if (owner !== AT.state.bySession) return;
      if (window.GBToasts) {
        window.GBToasts.show("Background job stopped", "The schedule was removed from the workspace.", "success");
      }
    } catch (error) {
      if (owner !== AT.state.bySession) return;
      if (window.GBToasts) {
        window.GBToasts.show(
          "Could not stop the job",
          "The workspace did not confirm the cancellation. Try again.",
          "error",
        );
      }
    }
  }

  function poll() {
    if (!hasSession()) return;
    if (document.hidden || AT.state.refreshing) return;
    var sessionId = activeSessionId();
    if (!sessionId) return;
    AT.state.refreshing = true;
    var owner = AT.state.bySession;
    refresh(sessionId).then(function () {
      if (owner === AT.state.bySession) AT.state.refreshing = false;
    });
  }

  function start() {
    if (AT.state.timer || !hasSession()) return;
    AT.state.timer = setInterval(poll, POLL_MS);
  }

  function clearJobs() {
    if (AT.state.timer) clearInterval(AT.state.timer);
    AT.state.timer = null;
    AT.state.bySession = Object.create(null);
    AT.state.refreshing = false;
    AT.state.lastError = null;
    decorateTabs();
    var host = document.getElementById("gbAutotaskStatus");
    if (host) {
      host.hidden = true;
      host.replaceChildren();
    }
  }

  window.addEventListener("gb:auth:login", function () {
    clearJobs();
    poll();
    start();
  });
  window.addEventListener("gb:session:ready", function (event) {
    if (!event.detail?.authenticated) clearJobs();
    else start();
  });
  window.addEventListener("gb:auth:logout", clearJobs);
  window.addEventListener("gb:session:cleared", clearJobs);

  window.addEventListener("gb-tab-focused", poll);
  window.addEventListener("gb-chat-session-changed", poll);
  window.addEventListener("gb-chat-ready", function () {
    poll();
    start();
  });
  function bootAutotasks() {
    setTimeout(poll, 1500);
    start();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootAutotasks);
  } else {
    bootAutotasks();
  }

  AT.refresh = refresh;
  AT.stop = stop;
})();
