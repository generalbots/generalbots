"use strict";

/*
 * Records table for the analytics brush (#3477).
 *
 * The brush selection already resolves to exact buckets, so the same indexes
 * produce a half-open UTC window and the server returns the rows behind that
 * metric. Rendering happens here, from data, with textContent only: record
 * identifiers and model names never pass through innerHTML.
 */
(function (window, document) {
  if (window.GBBrushRecords) return;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, fallback);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function clear(host) {
    if (!host) return;
    if (host.__gbRecordsTimer) {
      clearTimeout(host.__gbRecordsTimer);
      host.__gbRecordsTimer = null;
    }
    host.__gbRecordsToken = (host.__gbRecordsToken || 0) + 1;
    host.textContent = "";
    host.removeAttribute("aria-busy");
  }

  function status(host, text) {
    var node = el("p", "ab-records-status", text);
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    host.appendChild(node);
  }

  function load(host, series, from, to) {
    if (!host) return;
    var api = window.GBBrushChart;
    if (!api || typeof api.recordsUrl !== "function") return;
    var selectedDays = (to - from + 1) * api.bucketMilliseconds(series) / 86400000;
    if (selectedDays > 31) {
      clear(host);
      status(host, t("analytics-brush-records-reduce-range", "Select 31 days or less to see individual records."));
      return;
    }
    var url = api.recordsUrl(series, from, to);
    if (!url) return;

    if (host.__gbRecordsTimer) clearTimeout(host.__gbRecordsTimer);
    var token = (host.__gbRecordsToken || 0) + 1;
    host.__gbRecordsToken = token;
    host.textContent = "";
    host.setAttribute("aria-busy", "true");
    status(host, t("analytics-brush-records-loading", "Loading records…"));

    // Dragging emits many renders; wait for the selection to settle so the
    // endpoint sees one request per gesture, not one per pointermove.
    host.__gbRecordsTimer = setTimeout(function () {
      host.__gbRecordsTimer = null;
      fetch(url, { credentials: "same-origin", headers: { Accept: "application/json" } })
        .then(function (response) {
          if (!response.ok) throw new Error("HTTP " + response.status);
          return response.json();
        })
        .then(function (data) {
          if (host.__gbRecordsToken !== token) return;
          host.removeAttribute("aria-busy");
          render(host, series, from, to, data);
        })
        .catch(function () {
          if (host.__gbRecordsToken !== token) return;
          host.removeAttribute("aria-busy");
          host.textContent = "";
          status(host, t("analytics-brush-records-failed", "Records are unavailable right now."));
        });
    }, 120);
  }

  function roleLabel(role) {
    if (role === "user") return t("analytics-brush-role-user", "User");
    if (role === "assistant") return t("analytics-brush-role-assistant", "Assistant");
    return t("analytics-brush-role-system", "System");
  }

  function timeLabel(value) {
    var date = new Date(value);
    if (!isFinite(date.getTime())) return String(value || "");
    try {
      return date.toLocaleString();
    } catch (error) {
      return date.toISOString();
    }
  }

  function shortSession(value) {
    var text = String(value || "");
    return text.length > 8 ? text.slice(0, 8) : text;
  }

  function render(host, series, from, to, data) {
    host.textContent = "";
    var records = data && Array.isArray(data.records) ? data.records : [];
    var range = series.buckets[from].label + " – " + series.buckets[to].label;
    if (!records.length) {
      status(host, t("analytics-brush-records-empty", "No records in this interval."));
      return;
    }

    var table = el("table", "ab-table ab-records");
    var caption = el("caption", null, t("analytics-brush-records-caption",
      "Records behind {metric} ({range})", { metric: series.metric, range: range }));
    caption.appendChild(document.createTextNode(" · " + t(
      "analytics-brush-records-count", "{count} records", { count: records.length })));
    table.appendChild(caption);

    var head = el("tr");
    [
      t("analytics-brush-col-time", "Time"),
      t("analytics-brush-col-role", "Role"),
      t("analytics-brush-col-session", "Session"),
      t("analytics-brush-col-latency", "Latency"),
      t("analytics-brush-col-model", "Model"),
    ].forEach(function (label) {
      var th = el("th", null, label);
      th.setAttribute("scope", "col");
      head.appendChild(th);
    });
    var thead = el("thead");
    thead.appendChild(head);
    table.appendChild(thead);

    var tbody = el("tbody");
    records.forEach(function (record) {
      var row = el("tr");
      row.appendChild(el("td", null, timeLabel(record.created_at)));
      row.appendChild(el("td", null, roleLabel(record.role)));
      row.appendChild(el("td", "ab-mono", shortSession(record.session_id)));
      row.appendChild(el("td", null, record.latency_ms == null
        ? t("analytics-brush-none", "—")
        : record.latency_ms + " ms"));
      row.appendChild(el("td", null, record.model || t("analytics-brush-none", "—")));
      tbody.appendChild(row);
    });
    table.appendChild(tbody);
    host.appendChild(table);

    if (data.truncated) {
      var note = el("p", "ab-records-note", t("analytics-brush-records-truncated",
        "Showing the first {count} records.", { count: records.length }));
      host.appendChild(note);
    }
    var encrypted = el("p", "ab-records-note", t("analytics-brush-records-note",
      "Message text is encrypted at rest; this table lists the record metadata."));
    host.appendChild(encrypted);
  }

  window.GBBrushRecords = {
    load: load,
    clear: clear,
  };
})(window, document);
