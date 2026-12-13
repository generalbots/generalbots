"use strict";

(function () {
  if (window.GBConcierge) return;

  const HISTORY_KEY = "gb-concierge-history";

  function userScope() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.getUser === "function") {
        const u = window.GBAuthGuard.getUser();
        if (u && u.id) return String(u.id);
      }
      const raw = localStorage.getItem("gb-user-data");
      if (raw) {
        const data = JSON.parse(raw);
        const id = data && (data.id || data.sub || data.user_id);
        if (id) return String(id);
      }
    } catch (e) {   }
    return "anonymous";
  }

  function historyKey() {
    return HISTORY_KEY + ":" + userScope();
  }

  function readHistory() {
    try {
      return gbStoreGet(historyKey(), []);
    } catch (e) {
      return [];
    }
  }

  function pushHistory(goal) {
    const list = readHistory();
    list.unshift({ goal: goal, ts: Date.now() });
    writeHistory(list.slice(0, 12));
  }

  function writeHistory(list) {
    try {
      localStorage.setItem(historyKey(), JSON.stringify(list));
    } catch (e) { window.gbLogError ? gbLogError(e, "writeHistory") : console.error("writeHistory", e); }
  }

  function run(goal) {
    goal = (goal || "").trim();
    if (!goal) return;
    pushHistory(goal);
    const stepsBox = document.getElementById("conciergeSteps");
    if (stepsBox) {
      stepsBox.innerHTML = '<div class="concierge-empty">Planning…</div>';
    }
    fetch("/api/agent/plan", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ goal: goal }),
    })
      .then(function (r) {
        if (!r.ok) {
          return r.json().catch(function(){return {};}).then(function(body){
            var msg = (body && (body.error || body.message)) ? String(body.error || body.message) : ('HTTP ' + r.status);
            throw new Error(msg);
          });
        }
        return r.json();
      })
      .then(function (plan) {
        const steps = (plan && plan.steps) || [];
        if (stepsBox) {
          if (!steps.length) {
            stepsBox.innerHTML = '<div class="concierge-empty">No steps found.</div>';
          } else {
            stepsBox.innerHTML = steps
              .map(function (s, i) {
                return '<div class="concierge-step"><span class="step-num">' + (i + 1) + '</span><span>' + escapeHtml(s.action || s.title || s.app) + '</span><span class="step-app">' + escapeHtml(s.app || "") + "</span></div>";
              })
              .join("");
          }
        }
        renderHistory();
        if (window.AgentExecutor && steps.length) {
          var message = (typeof window.gbT === "function" ? window.gbT("concierge-open-apps", "Open { $count } app(s) suggested by the plan?", { count: steps.length }) : "Open { $count } app(s) suggested by the plan?").replace("{ $count }", String(steps.length));
          function openSteps() {
            steps.forEach(function (s, i) {
              setTimeout(function () {
                if (!s || !s.app) return;
                window.AgentExecutor.openApp(s.app, s.title || s.action || s.app, s.params || "");
              }, i * 700);
            });
          }
          if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, function () { openSteps(); });
          } else {
            openSteps();
          }
        }
      })
      .catch(function (err) {
        if (stepsBox) stepsBox.innerHTML = '<div class="concierge-empty">' + (typeof window.gbT === "function" ? window.gbT("concierge-planning-failed", "Planning failed:") : "Planning failed:") + ' ' + escapeHtml((err && err.message) ? err.message : 'check the API.') + '</div>';
      });
  }

  function renderHistory() {
    const box = document.getElementById("conciergeHistory");
    if (!box) return;
    const list = readHistory();
    if (!list.length) return;
    box.innerHTML =
      '<div class="concierge-history-title">Recent goals</div>' +
      list
        .map(function (h) {
          return '<div class="concierge-step" data-goal="' + escapeHtml(h.goal) + '"><span class="step-num" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("history", 14) : "") + '</span><span>' + escapeHtml(h.goal) + "</span></div>";
        })
        .join("");
    Array.from(box.querySelectorAll("[data-goal]")).forEach(function (el) {
      el.addEventListener("click", function () {
        const input = document.getElementById("conciergeGoal");
        if (input) input.value = el.dataset.goal;
        run(el.dataset.goal);
      });
    });
  }

  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function bootConcierge() {
    const input = document.getElementById("conciergeGoal");
    const btn = document.getElementById("conciergeRun");
    if (input) {
      input.addEventListener("keydown", function (e) {
        if (e.key === "Enter") run(input.value);
      });
    }
    if (btn) btn.addEventListener("click", function () { if (input) run(input.value); });
    renderHistory();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootConcierge, { once: true });
  } else {
    bootConcierge();
  }

  window.GBConcierge = { run: run };
})();