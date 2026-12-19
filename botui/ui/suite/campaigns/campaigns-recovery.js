"use strict";

// #3363 — Campaigns recovery and publish idempotency.
//
// Two audit defects lived in the monitor/publish path:
//  1. a failed /api/xrm/campaigns?list call was swallowed and painted the
//     "No campaigns yet" empty state, while the app-level loading banner stayed
//     visible next to the unavailable banner;
//  2. Publish had no in-flight guard, so a second tap on Publish (or a retry
//     after a slow response) sent the fan-out twice.
//
// The app modules under js/campaigns own rendering; this controller keeps that
// code untouched and upgrades the two entry points it exposes.

(function (window, document) {
  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  }

  function appRoot() {
    return document.querySelector('[data-gb-app="campaigns"]');
  }

  function setState(state) {
    var root = appRoot();
    if (!root) return;
    if (state) root.setAttribute("data-gb-state", state);
    else root.removeAttribute("data-gb-state");
  }

  function monitorBody() {
    return document.getElementById("studio-monitor-body");
  }

  function messageRow(text, withRetry) {
    var body = monitorBody();
    if (!body) return;
    body.textContent = "";
    var row = document.createElement("tr");
    var cell = document.createElement("td");
    cell.colSpan = 11;
    cell.setAttribute("role", "status");
    cell.setAttribute("aria-live", "polite");
    cell.style.cssText = "padding:40px;text-align:center;color:var(--text-secondary,var(--id-muted));";
    var label = document.createElement("span");
    label.textContent = text;
    cell.appendChild(label);
    if (withRetry) {
      var retry = document.createElement("button");
      retry.type = "button";
      retry.className = "btn-secondary";
      retry.style.marginLeft = "8px";
      retry.textContent = t("action-retry", "Try again");
      retry.addEventListener("click", function () { window.CampStudio.monitor.load(); });
      cell.appendChild(retry);
    }
    row.appendChild(cell);
    body.appendChild(row);
  }

  // #3363 — a denied account is not a dead service: 401/403 gets its own
  // permission surface so the user is not told to retry something only an
  // administrator can fix.
  function failure(error) {
    var status = error && error.status;
    if (!status && error && error.message) {
      var match = /(?:API error:|:)\s*(401|403)\b/.exec(String(error.message));
      if (match) status = Number(match[1]);
    }
    if (status === 401 || status === 403) {
      return {
        state: "permission",
        text: t("error-permission-denied", "You don't have permission to perform this action.")
      };
    }
    return {
      state: "error",
      text: t("campaigns-service-unavailable", "Campaigns are unavailable right now. Nothing was sent.")
    };
  }

  function install(studio) {
    if (!studio.monitor || studio.monitor.__gbRecovery) return;
    if (!studio.api || typeof studio.api.list !== "function") return;

    var originalLoad = studio.monitor.load;
    var loadInFlight = null;
    var listFailure = null;

    studio.monitor.load = function () {
      var api = studio.api;
      if (loadInFlight) return loadInFlight;

      listFailure = null;
      var originalList = api.list;
      api.list = function () {
        return originalList.apply(api, arguments).catch(function (error) {
          listFailure = error;
          throw error;
        });
      };

      setState(null);
      messageRow(t("campaigns-loading", "Loading campaigns…"), false);
      loadInFlight = Promise.resolve()
        .then(function () { return originalLoad.call(studio.monitor); })
        .then(function () {
          api.list = originalList;
          if (listFailure) {
            var denied = failure(listFailure);
            setState(denied.state);
            // Only a recoverable outage offers Retry; a permission denial needs
            // an administrator, not another request.
            messageRow(denied.text, denied.state !== "permission");
          } else {
            setState(null);
          }
          loadInFlight = null;
        }, function (error) {
          // The list call succeeded but the Instagram call rejected: keep the
          // list on screen and announce the partial failure instead of leaving
          // the loading row behind.
          api.list = originalList;
          if (listFailure) {
            // #4310 — never paint old campaign data or Instagram rows behind a
            // permission denial; clear both collections before rendering.
            studio.state.campaigns = [];
            studio.state.igCampaigns = [];
          }
          if (typeof studio.monitor.render === "function") studio.monitor.render();
          if (listFailure) {
            var denied = failure(listFailure);
            setState(denied.state);
            messageRow(denied.text, denied.state !== "permission");
          } else {
            setState(null);
            console.warn("Campaigns: Instagram feed unavailable", error);
          }
          loadInFlight = null;
        });
      return loadInFlight;
    };
    studio.monitor.__gbRecovery = true;

    var actions = studio.actions;
    if (actions && typeof actions.doPublish === "function") {
      var originalPublish = actions.doPublish;
      var publishPending = false;

      function setPending(pending) {
        publishPending = pending;
        var button = document.getElementById("studio-publish-btn");
        if (!button) return;
        button.disabled = pending;
        button.setAttribute("aria-busy", pending ? "true" : "false");
      }

      actions.doPublish = function () {
        // Double tap or a retry while the first request is still open must not
        // fan out twice. The server also stores the result under the client's
        // idempotency key, so a retry after a lost response is replayed rather
        // than sent again; this guard stops the duplicate request at the source.
        if (publishPending) return Promise.resolve();
        setPending(true);
        var status = document.getElementById("studio-publish-status");
        if (status) {
          status.style.display = "block";
          status.textContent = t("campaigns-publishing", "Publishing…");
        }
        return Promise.resolve(originalPublish.apply(actions, arguments))
          .then(function (value) {
            setPending(false);
            return value;
          }, function (error) {
            setPending(false);
            if (status) {
              status.style.display = "block";
              status.textContent = t("campaigns-publish-failed", "Publish failed: {error}", {
                error: (error && error.message) || String(error)
              });
            }
            throw error;
          });
      };
    }
  }

  // The fragment's external modules are injected asynchronously, so this
  // controller can run first. Wait for the studio namespace like the fragment's
  // own helpers do (bounded, no unbounded polling).
  var attempts = 0;
  (function wait() {
    if (window.CampStudio && window.CampStudio.monitor && window.CampStudio.api) {
      install(window.CampStudio);
      return;
    }
    attempts += 1;
    if (attempts > 100) return;
    window.setTimeout(wait, 50);
  })();
})(window, document);
