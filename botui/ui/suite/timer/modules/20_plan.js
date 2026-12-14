"use strict";

/* #3547 — "Plan a focus block" contextual handoff. Only the selected mode and
 * duration leave the Timer; the activity history and the running end time do
 * not. The shared component only seeds an editable Chat draft. */
(function (window) {
  if (window.GBTimerPlan) return;

  function t(key, fallback, params) {
    if (!window.gbT) return fallback;
    var value = window.gbT(key, fallback, params || {});
    return value == null ? fallback : String(value);
  }

  function open(ctx) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      return false;
    }
    window.GBEntityChat.open({
      app: "timer",
      title: t("timer-plan-title", "Plan a focus block"),
      question: t("timer-plan-question", "Help me plan a focus block and the breaks around it."),
      context: { label: t("timer-plan-context", "{mode} · {minutes} min", {
        mode: ctx.mode || "",
        minutes: ctx.minutes || 25
      }) },
      resolve: function () {
        return { allowed: !!document.getElementById(ctx.anchorId || "gb-timer") };
      }
    });
    return true;
  }

  window.GBTimerPlan = { open: open };
})(window);
