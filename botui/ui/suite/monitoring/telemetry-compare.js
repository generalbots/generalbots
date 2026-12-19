"use strict";

/* #3972 — compare the paused dashboard with the latest sample.
 *
 * The paused view keeps its frozen tiles. While paused, live-telemetry offers
 * newer snapshots here; the panel pairs measurements by component/metric id
 * and unit and shows Before, Latest and Change with both sample times.
 * Missing values, changed units and vanished services stay unavailable — no
 * fabricated zero or trend. Resuming or closing discards the comparison. */
(function (window) {
  if (window.GBTelemetryCompare) return;

  function findNode(root, id) {
    var host = root && typeof root.closest === "function"
      ? root.closest(".window-element, .window-element-glass, .window, .monitoring-container")
      : null;
    var scope = host || document;
    var node = scope && typeof scope.querySelector === "function" ? scope.querySelector("#" + id) : null;
    if (node) return node;
    if (typeof document.getElementById === "function") {
      node = document.getElementById(id);
      if (node) return node;
    }
    return root && typeof root.querySelector === "function" ? root.querySelector("#" + id) : null;
  }

  function create(opts) {
    var root = opts.root || null;
    var t = opts.t || function (key, fallback) { return fallback; };
    var formatSample = opts.formatSample || function (sample) { return String(sample && sample.value); };
    var formatTime = opts.formatTime || function (value) { return String(value || ""); };
    var openBtn = findNode(root, "telemetry-compare-open");
    var panel = findNode(root, "telemetry-compare");
    var timesEl = findNode(root, "telemetry-compare-times");
    var bodyEl = findNode(root, "telemetry-compare-body");
    var closeBtn = findNode(root, "telemetry-compare-close");
    var state = { baseline: null, latest: null, unavailable: false, open: false };

    if (!openBtn || !panel || !bodyEl) return null;

    function tpl(key, fallback, params) {
      var text = t(key, fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    }

    function escape(value) {
      return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;")
        .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function clone(snapshot) {
      if (!snapshot) return null;
      try { return JSON.parse(JSON.stringify(snapshot)); }
      catch (error) { return Object.assign({}, snapshot); }
    }

    function stamp(value) {
      if (!value) return t("monitoring-telemetry-never", "never");
      var parsed = new Date(value);
      if (isNaN(parsed.getTime())) return String(value);
      try {
        return parsed.toLocaleString([], {
          year: "numeric", month: "2-digit", day: "2-digit",
          hour: "2-digit", minute: "2-digit", second: "2-digit",
        });
      } catch (error) { return String(value); }
    }

    function metricLabel(id) {
      var known = {
        sessions: "monitoring-telemetry-sessions",
        messages: "monitoring-telemetry-messages",
        response_time: "monitoring-telemetry-avg-response",
        cpu: "monitoring-telemetry-cpu",
        memory: "monitoring-telemetry-memory",
        gpu: "monitoring-telemetry-gpu",
        disk: "monitoring-telemetry-disk",
      };
      if (known[id]) return t(known[id], id);
      return t("monitoring-metric-" + String(id).replace(/_/g, "-"), id);
    }

    function serviceLabel(id) {
      var map = { postgresql: "PostgreSQL", cache: "Valkey", drive: "OtterIO", botmodels: "BotModels" };
      return map[id] || String(id);
    }

    function statusLabel(value) {
      var text = String(value || "");
      if (!text) return "—";
      return t("monitoring-telemetry-" + text, text);
    }

    function entries(snapshot) {
      var map = {};
      if (!snapshot) return map;
      (snapshot.metrics || []).forEach(function (sample) {
        if (!sample || !sample.id) return;
        map["metric:" + sample.id] = {
          key: "metric:" + sample.id,
          kind: "metric",
          id: sample.id,
          label: metricLabel(sample.id),
          value: sample.value,
          unit: sample.unit == null ? "" : String(sample.unit),
          sample: sample,
        };
      });
      (snapshot.services || []).forEach(function (sample) {
        if (!sample || !sample.id) return;
        map["service:" + sample.id] = {
          key: "service:" + sample.id,
          kind: "service",
          id: sample.id,
          label: serviceLabel(sample.id),
          value: sample.text == null ? "" : String(sample.text),
          unit: "status",
          sample: sample,
        };
      });
      return map;
    }

    function valueOf(entry) {
      if (!entry) return null;
      if (entry.kind === "service") {
        return entry.value ? statusLabel(entry.value) : null;
      }
      var sample = entry.sample || {};
      if (sample.status === "unknown") return null;
      if (sample.value === null || sample.value === undefined) return null;
      if (typeof sample.value === "number" && !isFinite(sample.value)) return null;
      return formatSample(sample);
    }

    function numeric(entry) {
      if (!entry || entry.kind !== "metric") return null;
      var sample = entry.sample || {};
      if (sample.status === "unknown") return null;
      if (typeof sample.value !== "number" || !isFinite(sample.value)) return null;
      return sample.value;
    }

    function deltaText(diff, unit) {
      var sign = diff > 0 ? "+" : diff < 0 ? "-" : "";
      var abs = Math.abs(diff);
      if (unit === "%") return sign + abs.toFixed(1) + "%";
      if (unit === "ms") return sign + String(Math.round(abs)) + " ms";
      if (unit === "count") return sign + String(Math.round(abs));
      var base = unit ? abs.toFixed(2).replace(/\.?0+$/, "") + " " + unit : abs.toFixed(2).replace(/\.?0+$/, "");
      return sign + base;
    }

    function rowHtml(key, before, latest) {
      var label = (before && before.label) || (latest && latest.label) || key;
      var beforeValue = before ? valueOf(before) : null;
      var latestValue = latest ? valueOf(latest) : null;
      var stateName = "ok";
      var change = "—";
      var note = "";
      if (!latest) {
        stateName = "unavailable";
        note = t("monitoring-compare-missing", "Missing in latest sample");
      } else if (!before) {
        stateName = "unavailable";
        note = t("monitoring-compare-new", "Not in paused sample");
      } else if (before.unit !== latest.unit) {
        stateName = "unavailable";
        note = tpl("monitoring-compare-unit-changed",
          "Units changed ({from} → {to})", { from: before.unit || "—", to: latest.unit || "—" });
      } else if (beforeValue === null || latestValue === null) {
        stateName = "unavailable";
        note = t("monitoring-compare-unavailable", "Unavailable");
      } else if (before.kind === "service") {
        change = before.value === latest.value
          ? t("monitoring-compare-unchanged", "Unchanged")
          : t("monitoring-compare-changed", "Changed");
      } else {
        var beforeNum = numeric(before);
        var latestNum = numeric(latest);
        if (beforeNum === null || latestNum === null) {
          stateName = "unavailable";
          note = t("monitoring-compare-unavailable", "Unavailable");
        } else {
          change = deltaText(latestNum - beforeNum, before.unit);
        }
      }
      return '<div class="telemetry-compare-row" data-compare-key="' + escape(key) +
        '" data-compare-state="' + stateName + '">' +
        '<span class="telemetry-compare-label">' + escape(label) + "</span>" +
        '<span class="telemetry-compare-cell"><span class="telemetry-compare-caption">' +
        escape(t("monitoring-compare-before", "Before")) + '</span> <span data-compare-before>' +
        escape(beforeValue === null ? "—" : beforeValue) + "</span></span>" +
        '<span class="telemetry-compare-cell"><span class="telemetry-compare-caption">' +
        escape(t("monitoring-compare-latest", "Latest")) + '</span> <span data-compare-latest>' +
        escape(latestValue === null ? "—" : latestValue) + "</span></span>" +
        '<span class="telemetry-compare-cell"><span class="telemetry-compare-caption">' +
        escape(t("monitoring-compare-change", "Change")) + '</span> <span data-compare-change>' +
        escape(change) + "</span></span>" +
        (note ? '<span class="telemetry-compare-note" data-compare-note>' + escape(note) + "</span>" : "") +
        "</div>";
    }

    function render() {
      if (!panel) return;
      panel.hidden = !state.open;
      openBtn.setAttribute("aria-expanded", state.open ? "true" : "false");
      if (!state.open) return;
      if (!state.baseline) {
        if (timesEl) timesEl.textContent = "";
        bodyEl.innerHTML = '<p class="telemetry-compare-empty" role="status">' +
          escape(t("monitoring-compare-empty", "No comparable measurements in these samples.")) + "</p>";
        return;
      }
      if (state.unavailable) {
        if (timesEl) timesEl.textContent = tpl("monitoring-compare-times",
          "Paused sample: {before} · Latest sample: {latest}", {
            before: stamp(state.baseline.generated_at),
            latest: t("monitoring-compare-unavailable", "Unavailable"),
          });
        bodyEl.innerHTML = '<p class="telemetry-compare-empty" role="status" data-compare-offline>' +
          escape(t("monitoring-compare-offline", "Latest sample unavailable — telemetry is offline.")) + "</p>";
        return;
      }
      if (!state.latest) {
        bodyEl.innerHTML = "";
        return;
      }
      if (timesEl) {
        timesEl.textContent = tpl("monitoring-compare-times",
          "Paused sample: {before} · Latest sample: {latest}", {
            before: stamp(state.baseline.generated_at),
            latest: stamp(state.latest.generated_at),
          });
      }
      var beforeMap = entries(state.baseline);
      var latestMap = entries(state.latest);
      var keys = [];
      Object.keys(beforeMap).forEach(function (key) {
        if (keys.indexOf(key) === -1) keys.push(key);
      });
      Object.keys(latestMap).forEach(function (key) {
        if (keys.indexOf(key) === -1) keys.push(key);
      });
      if (!keys.length) {
        bodyEl.innerHTML = '<p class="telemetry-compare-empty" role="status">' +
          escape(t("monitoring-compare-empty", "No comparable measurements in these samples.")) + "</p>";
        return;
      }
      bodyEl.innerHTML = keys.map(function (key) {
        return rowHtml(key, beforeMap[key], latestMap[key]);
      }).join("");
    }

    function controls() {
      var ready = !!(state.baseline && (state.latest || state.unavailable));
      openBtn.hidden = !ready;
      if (!ready) {
        state.open = false;
        render();
        return;
      }
      if (!state.open) openBtn.setAttribute("aria-expanded", "false");
      render();
    }

    function captureBaseline(snapshot) {
      state.baseline = clone(snapshot);
      state.latest = null;
      state.unavailable = false;
      state.open = false;
      controls();
    }

    function offer(snapshot) {
      state.latest = clone(snapshot);
      state.unavailable = false;
      if (!state.open) render();
      else render();
      controls();
    }

    function markUnavailable() {
      state.latest = null;
      state.unavailable = true;
      if (state.open) render();
      controls();
    }

    function clear() {
      state.baseline = null;
      state.latest = null;
      state.unavailable = false;
      state.open = false;
      if (openBtn) openBtn.hidden = true;
      render();
    }

    function onOpen() {
      if (!state.baseline || !(state.latest || state.unavailable)) return;
      state.open = !state.open;
      render();
    }

    function onClose() {
      state.open = false;
      render();
      if (openBtn && typeof openBtn.focus === "function") openBtn.focus();
    }

    if (openBtn) openBtn.addEventListener("click", onOpen);
    if (closeBtn) closeBtn.addEventListener("click", onClose);
    render();

    function destroy() {
      if (openBtn) {
        if (typeof openBtn.removeEventListener === "function") openBtn.removeEventListener("click", onOpen);
        openBtn.hidden = true;
        openBtn.setAttribute("aria-expanded", "false");
      }
      if (closeBtn && typeof closeBtn.removeEventListener === "function") closeBtn.removeEventListener("click", onClose);
      if (panel) panel.hidden = true;
      if (bodyEl) bodyEl.innerHTML = "";
      if (timesEl) timesEl.textContent = "";
      state.baseline = null;
      state.latest = null;
      state.unavailable = false;
      state.open = false;
      openBtn = null;
      panel = null;
      timesEl = null;
      bodyEl = null;
      closeBtn = null;
      root = null;
    }

    return {
      captureBaseline: captureBaseline,
      offer: offer,
      markUnavailable: markUnavailable,
      clear: clear,
      render: render,
      destroy: destroy,
      state: state,
    };
  }

  window.GBTelemetryCompare = { create: create };
})(window);
