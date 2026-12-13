"use strict";

/* #3542 — the Concierge wrapper and its retired `/api/agent/plan` call are
 * gone. A goal is now handed to Chat as an editable draft; this module only
 * keeps the old `gb-agent-execute` event and `openApp` entry point working. */
const AgentExecutor = (() => {
  function execute(goal) {
    if (!goal) return;
    if (window.GBEntityChat && typeof window.GBEntityChat.planGoal === "function") {
      window.GBEntityChat.planGoal(goal);
      return;
    }
    notify(t("chat-plan-goal-unavailable",
      "Goal planning is unavailable in Chat right now. Your draft was kept."), "warning");
  }

  function openApp(appId, title, params) {
    const app = (window.APPS_REGISTRY || []).find((a) => a.id === appId);
    if (!app) {
      notify(t("app-not-installed", "That app is not installed."), "warning");
      return;
    }
    if (window.WindowManager) {
      window.WindowManager.open(app.id, title || app.title, "");
      const qs = params ? encodeURIComponent(params) + "&" : "";
      const sep = app.hxGet.indexOf("?") === -1 ? "?" : "&";
      fetch(app.hxGet + sep + qs + "_=" + Date.now())
        .then((resp) => resp.text())
        .then((html) => {
          const body = document.getElementById("window-body-" + app.id);
          if (body && window.WindowManager._injectBodyContent) {
            window.WindowManager._injectBodyContent(app.id, html);
          }
        })
        .catch((err) => {
          console.error("[gb-agent-executor] Failed to open app content:", err);
        });
    }
  }

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function notify(message, kind) {
    if (window.GBToasts) window.GBToasts.show(t("chat-title", "Chat"), message, kind);
    else if (window.gbLogError) window.gbLogError(new Error(message), "agent-executor");
  }

  function init() {
    window.addEventListener("gb-agent-execute", (event) => {
      if (event.detail && event.detail.goal) execute(event.detail.goal);
    });
  }

  return { init, execute, openApp };
})();

window.AgentExecutor = AgentExecutor;
