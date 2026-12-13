"use strict";
/*
 * #3542 — a retired Concierge shortcut lands on Chat with an optional goal
 * prompt. The query only says "show the planning control"; no goal text, plan
 * history or personal detail travels in the URL.
 *
 * The empty conversation opens the inline panel. A conversation with messages
 * keeps its transcript and adds the same reviewed prompt to the composer.
 */
(function (window, document) {
  var DONE = false;
  var TRIES = 0;

  function planRequested() {
    try {
      return new URLSearchParams(window.location.search).get("plan") === "goal";
    } catch (error) {
      return /[?&]plan=goal(?:[&#]|$)/.test(String(window.location.search || ""));
    }
  }

  function clearRequest() {
    try {
      var url = new URL(window.location.href);
      if (url.searchParams.get("plan") !== "goal") return;
      url.searchParams.delete("plan");
      window.history.replaceState(null, "", url.pathname + url.search + url.hash);
    } catch (error) { /* the prompt already opened; the URL is only cosmetic */ }
  }

  function openInline() {
    var button = document.getElementById("gb-chat-empty-plan");
    if (!button) return false;
    button.click();
    return true;
  }

  function openComposer() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.planGoal !== "function") {
      return false;
    }
    return window.GBEntityChat.planGoal() !== false;
  }

  function resolve() {
    if (DONE || !planRequested()) return true;
    var card = document.getElementById("gb-chat-empty");
    if (card && openInline()) {
      DONE = true;
      clearRequest();
      return true;
    }
    var input = document.getElementById("messageInput");
    if (input && openComposer()) {
      DONE = true;
      clearRequest();
      return true;
    }
    TRIES += 1;
    if (TRIES < 40) window.setTimeout(resolve, 250);
    return false;
  }

  window.GBChatGoalPlan = {
    resolve: resolve,
    requested: planRequested
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { resolve(); });
  } else {
    resolve();
  }
  window.setTimeout(resolve, 0);
})(window, document);
