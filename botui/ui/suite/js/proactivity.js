"use strict";

const Proactivity = (() => {
  const CARDS_API = "/api/vibe/proactivity/cards?include_seen=false";
  const POLL_MS = 60000;
  let timer = null;
  let seen = new Set();

  function request(url, method) {
    const init = {
      method, credentials: "same-origin", mode: "same-origin", cache: "no-store"
    };
    return window.GBSession?.fetch
      ? window.GBSession.fetch(url, init) : fetch(url, init);
  }

  // The server persists seen receipts. Keep only a bounded per-login
  // deduplication set here and retire pending responses on sign-out.
  function resetSeen() { seen = new Set(); }
  window.addEventListener("gb:session:cleared", resetSeen);
  window.addEventListener("gb:auth:login", resetSeen);

  function poll() {
    if (featureCompiled("vibe") === false) return;
    const pending = seen;
    const owner = window.__GB_SESSION__?.user_id;
    request(CARDS_API, "GET")
      .then((r) => {
        if (r.status === 404) {
          stop();
          return null;
        }
        if (!r.ok) return null;
        return r.json();
      })
      .then((data) => {
        if (!data || pending !== seen || owner !== window.__GB_SESSION__?.user_id) return;
        const cards = data.cards || [];
        for (const card of cards) {
          if (seen.has(card.card_id)) continue;
          seen.add(card.card_id);
          if (window.GBToasts && window.GBToasts.show) {
            window.GBToasts.show(card.title || "Suggestion", card.body || "", "info");
          } else {
            window.dispatchEvent(
              new CustomEvent("gb-proactivity-card", { detail: card })
            );
          }
          if (seen.size > 200) seen.delete(seen.values().next().value);
          const id = encodeURIComponent(card.card_id);
          request("/api/vibe/proactivity/cards/" + id + "/seen", "POST").catch(function () {
            console.debug("[gb-proactivity] Card seen beacon failed");
          });
        }
      })
      .catch(() => {
      });
  }

  function featureCompiled(name) {
    const cfg = window.productConfig;
    if (!cfg || !Array.isArray(cfg.compiled_features)) return null;
    return cfg.compiled_features.indexOf(name) !== -1;
  }

  function init() {
    if (window.__gbProactivityStarted) return;
    window.__gbProactivityStarted = true;
    timer = setTimeout(function tick() {
      poll();
      timer = setTimeout(tick, POLL_MS);
    }, 8000);
  }

  function stop() {
    if (timer) clearTimeout(timer);
    timer = null;
    window.__gbProactivityStarted = false;
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
  return { init, poll, stop };
})();

window.Proactivity = Proactivity;
