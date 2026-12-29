(function () {
  "use strict";

  if (window.GBSocialAnalytics) return;
  var requestGeneration = 0;
  var latest = new WeakMap();

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function escapeHtml(text) {
    var div = document.createElement("div");
    div.textContent = text == null ? "" : String(text);
    return div.innerHTML;
  }

  function escapeAttr(text) {
    return escapeHtml(text)
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function isNonNegativeInteger(value) {
    return typeof value === "number" && Number.isFinite(value) && value >= 0 && Math.floor(value) === value;
  }

  function isValidPoint(point) {
    return !!point && typeof point === "object"
      && typeof point.label === "string"
      && typeof point.value === "number" && Number.isFinite(point.value) && point.value >= 0;
  }

  function isValidPayload(data) {
    return !!data && typeof data === "object" && !Array.isArray(data)
      && isNonNegativeInteger(data.total_posts)
      && isNonNegativeInteger(data.total_reactions)
      && isNonNegativeInteger(data.total_comments)
      && (data.engagement_rate === null || typeof data.engagement_rate === "string")
      && (data.reach === null || isNonNegativeInteger(data.reach))
      && (data.followers === null || isNonNegativeInteger(data.followers))
      && (data.best_times === null || typeof data.best_times === "string")
      && Array.isArray(data.engagement_history)
      && data.engagement_history.every(isValidPoint);
  }

  function renderView(viewId) {
    return '<div class="analytics-dashboard" data-analytics-view="' + viewId + '">'
      + '<h3 style="margin-bottom:16px">' + escapeHtml(t("social-analytics-title", "Social Analytics")) + '</h3>'
      + '<div class="analytics-grid">'
      + '<div class="analytics-card"><div class="analytics-value" id="analytics-posts">--</div><div class="analytics-label">' + escapeHtml(t("social-analytics-posts", "Posts")) + '</div></div>'
      + '<div class="analytics-card"><div class="analytics-value" id="analytics-engagement">--</div><div class="analytics-label">' + escapeHtml(t("social-analytics-engagement", "Engagement")) + '</div></div>'
      + '<div class="analytics-card"><div class="analytics-value" id="analytics-reach">--</div><div class="analytics-label">' + escapeHtml(t("social-analytics-reach", "Reach")) + '</div></div>'
      + '<div class="analytics-card"><div class="analytics-value" id="analytics-followers">--</div><div class="analytics-label">' + escapeHtml(t("social-analytics-followers", "Followers")) + '</div></div>'
      + '</div>'
      + '<div class="analytics-chart" style="margin-top:20px;padding:20px;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-card)">'
      + '<h4 style="margin-bottom:12px">' + escapeHtml(t("social-analytics-history-title", "Engagement Over Time")) + '</h4>'
      + '<div id="engagement-chart" role="img" aria-label="' + escapeAttr(t("social-analytics-chart-label", "Daily engagement over the last seven days")) + '" style="height:200px;display:flex;align-items:end;gap:4px"></div>'
      + '</div>'
      + '<div class="analytics-chart" style="margin-top:16px;padding:20px;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-card)">'
      + '<h4 style="margin-bottom:12px">' + escapeHtml(t("social-analytics-best-times-title", "Best Posting Times")) + '</h4>'
      + '<div id="best-times" style="color:var(--id-muted)"></div>'
      + '</div>'
      + '<p id="analytics-status" role="status" aria-live="polite" style="margin-top:12px;color:var(--id-muted)"></p>'
      + '</div>';
  }

  function setStatus(view, key, fallback) {
    var status = view.querySelector("#analytics-status");
    if (status) status.textContent = key ? t(key, fallback) : fallback;
  }

  function setBestTimes(view, key, fallback) {
    var host = view.querySelector("#best-times");
    if (host) host.textContent = key ? t(key, fallback) : fallback;
  }

  function clearChart(view) {
    var chart = view.querySelector("#engagement-chart");
    if (chart) chart.innerHTML = "";
  }

  function clearValues(view) {
    ["#analytics-posts", "#analytics-engagement", "#analytics-reach", "#analytics-followers"].forEach(function (selector) {
      var el = view.querySelector(selector);
      if (el) {
        el.textContent = "--";
        el.removeAttribute("data-state");
      }
    });
  }

  function clearAnalyticsView(view, statusKey, statusFallback) {
    clearChart(view);
    clearValues(view);
    setBestTimes(view, "social-analytics-posting-times-unavailable", "Posting time suggestions are not available for this installation.");
    setStatus(view, statusKey, statusFallback);
  }

  function setValue(view, selector, value) {
    var el = view.querySelector(selector);
    if (!el) return;
    if (value === null) {
      el.textContent = t("social-analytics-unavailable", "Unavailable");
      el.setAttribute("data-state", "unavailable");
      return;
    }
    el.textContent = String(value);
    el.removeAttribute("data-state");
  }

  function renderChart(view, points) {
    var chart = view.querySelector("#engagement-chart");
    if (!chart) return;
    if (!points.length) {
      chart.innerHTML = '<p class="empty-state" data-state="empty">'
        + escapeHtml(t("social-analytics-history-empty", "No recorded engagement yet.")) + '</p>';
      return;
    }
    var values = points.map(function (point) { return Math.max(0, Number(point.value)); });
    var max = 0;
    values.forEach(function (value) { if (value > max) max = value; });
    chart.innerHTML = points.map(function (point, index) {
      var value = values[index];
      var percent = max > 0 ? Math.round((value / max) * 100) : 0;
      var accessible = String(point.label || "") + ": " + value;
      return '<div class="analytics-bar" role="img" aria-label="' + escapeAttr(accessible)
        + '" title="' + escapeAttr(accessible) + '" data-value="' + value
        + '" style="flex:1;background:var(--id-accent);height:' + percent + '%;border-radius:2px 2px 0 0"></div>';
    }).join("");
  }

  function showAnalytics(trigger) {
    var owner = trigger && trigger.closest ? trigger.closest("[data-gb-app=social]") : null;
    var content = (owner || document).querySelector("#social-content");
    if (!content) return;
    requestGeneration += 1;
    var generation = requestGeneration;
    latest.set(content, generation);
    var viewId = "analytics-" + generation;
    content.innerHTML = renderView(viewId);
    var view = content.querySelector('[data-analytics-view="' + viewId + '"]');
    if (!view) return;

    function owns() {
      return generation === latest.get(content)
        && view.isConnected
        && content.isConnected
        && content.contains(view);
    }

    setStatus(view, "social-analytics-loading", "Loading analytics…");
    fetch("/api/social/analytics", { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw Object.assign(new Error("analytics " + response.status), { status: response.status });
        return response.json();
      })
      .then(function (data) {
        if (!owns()) return;
        if (!isValidPayload(data)) throw new Error("invalid analytics payload");
        setValue(view, "#analytics-posts", data.total_posts);
        setValue(view, "#analytics-engagement", data.engagement_rate);
        setValue(view, "#analytics-reach", data.reach);
        setValue(view, "#analytics-followers", data.followers);
        renderChart(view, data.engagement_history);
        if (typeof data.best_times === "string" && data.best_times.trim()) {
          setBestTimes(view, null, data.best_times);
        } else {
          setBestTimes(view, "social-analytics-posting-times-unavailable", "Posting time suggestions are not available for this installation.");
        }
        setStatus(view, null, "");
      })
      .catch(function (error) {
        if (!owns()) return;
        if (error && (error.status === 401 || error.status === 403)) {
          clearAnalyticsView(view, "error-permission-denied", "You don't have permission to perform this action.");
          return;
        }
        console.debug("[gb-social] Analytics fetch failed:", error);
        clearAnalyticsView(view, "social-analytics-failed", "Could not load analytics. Try again.");
      });
  }

  window.addEventListener("gb:workspace-changed", function () {
    requestGeneration += 1;
    document.querySelectorAll("[data-gb-app=social] #social-content").forEach(function (content) {
      latest.delete(content);
      var view = content.querySelector(".analytics-dashboard");
      if (!view) return;
      clearAnalyticsView(
        view,
        "social-analytics-workspace-changed",
        "Workspace changed. Refresh analytics to see this workspace's data."
      );
    });
  });

  window.GBSocialAnalytics = { show: showAnalytics };
  window.showAnalytics = showAnalytics;
})();
