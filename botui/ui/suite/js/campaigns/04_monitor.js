"use strict";

window.CampStudio = window.CampStudio || {};

// #4098 — delivery counters are measurements, not lifecycle guesses. Only a
// non-negative integer is a measured count; an absent, null or malformed value
// stays unknown, so a post that merely exists never contributes an implicit
// send. The same normalization feeds the table and the aggregate strip.
var TABLE_METRICS = ["queued", "pending", "sent", "delivered", "opened", "clicked", "replied", "failed", "suppressed"];
var TOTAL_METRICS = TABLE_METRICS;
var METRIC_LABELS = {
  queued: ["campaigns-table-queued", "Queued"],
  pending: ["campaigns-table-pending", "Pending"],
  sent: ["billing-quote-sent", "Sent"],
  delivered: ["campaigns-table-delivered", "Delivered"],
  opened: ["campaigns-table-opened", "Opened"],
  clicked: ["campaigns-table-clicked", "Clicked"],
  replied: ["campaigns-table-replied", "Replied"],
  failed: ["campaigns-table-failed", "Failed"],
  suppressed: ["campaigns-table-suppressed", "Suppressed"],
};
var ACTIVE_STATUSES = ["running", "scheduled", "paused", "needs_review", "approved"];
var MONITOR_ACTIONS = {
  request: ["requestApproval", "campaigns-approval-request", "Request review"],
  approve: ["decideApproval", "campaigns-approval-approve", "Approve", "approve"],
  reject: ["decideApproval", "campaigns-approval-reject", "Reject", "reject"],
  publish: ["openPublish", "campaigns-publish-btn", "Publish"],
  edit: ["showModal", "action-edit", "Edit"],
  remove: ["remove", "action-delete", "Delete"],
  pause: ["controlCampaign", "campaigns-action-pause", "Pause", "pause"],
  resume: ["controlCampaign", "campaigns-action-resume", "Resume", "resume"],
  stop: ["controlCampaign", "campaigns-action-stop", "Stop", "stop"],
  addRecipients: ["addRecipients", "campaigns-add-recipients", "Add recipients"],
  viewEml: ["viewEml", "campaigns-eml-view", "View EML"],
  downloadEml: ["downloadEml", "campaigns-action-download-eml", "Download EML"],
};

function label(key, fallback, params) {
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  Object.keys(params || {}).forEach(function (name) {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

function measuredCount(value) {
  return Number.isInteger(value) && value >= 0 ? value : null;
}

function metricCell(field, value) {
  var unknown = value === null;
  var title = "";
  if (unknown) {
    var text = escapeHtml(label("campaigns-metric-not-measured", "Not measured"));
    title = ' title="' + text + '" aria-label="' + text + '"';
  }
  return '<td class="studio-m-metric studio-m-' + field + (unknown ? " is-unmeasured" : "") + '"' +
    ' data-measured="' + (unknown ? "false" : "true") + '"' + title + ">" +
    (unknown ? "—" : String(value)) + "</td>";
}

function totalValue(count, measuredRows) {
  return measuredRows > 0 ? String(count) : "—";
}

function applyRecipientSummary(row, rowEl, summary) {
  if (!row || !rowEl || !summary || typeof summary !== "object") return;
  var sent = measuredCount(summary.sent);
  var delivered = measuredCount(summary.delivered);
  var values = {
    queued: summary.queued,
    pending: summary.pending,
    sent: summary.sent,
    delivered: sent !== null || delivered !== null ? (sent || 0) + (delivered || 0) : null,
    failed: summary.failed,
    suppressed: summary.suppressed
  };
  Object.keys(values).forEach(function (field) {
    var value = measuredCount(values[field]);
    if (value === null) return;
    row.metrics[field] = value;
    var cell = rowEl.querySelector(".studio-m-" + field);
    if (!cell) return;
    cell.textContent = String(value);
    if (cell.classList && typeof cell.classList.remove === "function") cell.classList.remove("is-unmeasured");
    if (cell.dataset) cell.dataset.measured = "true";
    if (typeof cell.removeAttribute === "function") {
      cell.removeAttribute("title");
      cell.removeAttribute("aria-label");
    }
  });
}

function monitorActionButton(command) {
  var action = MONITOR_ACTIONS[command];
  var variant = command === "publish" ? " primary" : "";
  var style = command === "remove" ? ' style="color:var(--id-danger-text)"' : "";
  return '<button type="button" class="campaign-action-btn' + variant + '" data-monitor-action="' + command + '"' + style + '>' +
    escapeHtml(label(action[1], action[2])) + "</button> ";
}

function isActiveStatus(status) {
  return ACTIVE_STATUSES.indexOf(String(status || "").toLowerCase()) !== -1;
}

function renderMonitorTotals(rows) {
  var monitor = window.CampStudio.monitor;
  var totalsEl = document.getElementById("studio-monitor-totals");
  if (!totalsEl || !monitor) return;
  var t = monitor.totals(rows);
  var parts = [label("campaigns-totals-summary", "{count} campaigns", { count: rows.length })];
  TOTAL_METRICS.forEach(function (field) {
    var pair = METRIC_LABELS[field];
    parts.push(totalValue(t.counts[field], t.measured[field]) + " " + label(pair[0], pair[1]));
  });
  if (t.unmeasured > 0) {
    parts.push(label("campaigns-totals-unmeasured", "{count} unmeasured — totals are partial", { count: t.unmeasured }));
  }
  totalsEl.textContent = parts.join(" · ");
}

function dispatchMonitorAction(event) {
  var button = event.target.closest("button[data-monitor-action]");
  if (!button || !event.currentTarget.contains(button)) return;
  var row = button.closest("tr[data-id]");
  var command = button.dataset.monitorAction;
  if (!row || !row.dataset.id || !Object.hasOwn(MONITOR_ACTIONS, command)) return;
  var action = MONITOR_ACTIONS[command];
  var actions = window.CampStudio.actions;
  if (action[3]) actions[action[0]](row.dataset.id, action[3]);
  else actions[action[0]](row.dataset.id);
}

window.CampStudio.monitor = {

  async load() {
    var st = window.CampStudio.state;
    try {
      st.campaigns = await window.CampStudio.api.list();
    } catch (e) {
      // #4310 — a denied/failed list must not leave old campaign data on
      // screen or fetch Instagram rows beside a permission denial.
      st.campaigns = [];
      st.igCampaigns = [];
      console.error("Monitor: failed to list campaigns", e);
      throw e;
    }
    // #4310 — clear the previous Instagram rows before reloading so a partial
    // failure cannot leave stale campaigns beside the fresh list.
    st.igCampaigns = [];
    var ig = await window.CampStudio.api.listInstagram();
    st.igCampaigns = Array.isArray(ig.campaigns) ? ig.campaigns : [];
    this.render();
  },

  normalizeMetrics: function (raw) {
    var source = raw && typeof raw === "object" ? raw : {};
    var out = {};
    TOTAL_METRICS.forEach(function (field) {
      out[field] = measuredCount(source[field]);
    });
    return out;
  },

  totals: function (rows) {
    var result = { counts: {}, measured: {}, unmeasured: 0 };
    TOTAL_METRICS.forEach(function (field) {
      result.counts[field] = 0;
      result.measured[field] = 0;
    });
    rows.forEach(function (row) {
      var metrics = row.metrics || {};
      var known = 0;
      TOTAL_METRICS.forEach(function (field) {
        var value = measuredCount(metrics[field]);
        if (value === null) return;
        result.counts[field] += value;
        result.measured[field] += 1;
        known += 1;
      });
      // A campaign with no measured counter at all is the one the strip warns
      // about; a partially measured row still shows "—" per missing column.
      if (known === 0) result.unmeasured += 1;
    });
    return result;
  },

  render() {
    var st = window.CampStudio.state;
    var tbody = document.getElementById("studio-monitor-body");
    var totalsEl = document.getElementById("studio-monitor-totals");
    if (!tbody) return;
    if (!tbody.dataset.monitorActionsBound) {
      tbody.addEventListener("click", dispatchMonitorAction);
      tbody.dataset.monitorActionsBound = "true";
    }

    var monitor = window.CampStudio.monitor;
    var normalize = monitor.normalizeMetrics;
    var rows = st.campaigns.map(function (c) {
      return {
        id: c.id,
        name: c.name,
        channel: c.campaign_type || c.channel || "email",
        status: c.status || "draft",
        metrics: normalize(c.metrics),
        approval: (c.metrics && c.metrics.approval && c.metrics.approval.state) || "none",
        created_at: c.created_at
      };
    });
    st.igCampaigns.forEach(function (c) {
      rows.push({
        id: c.id,
        name: c.title || c.name || "Instagram post",
        channel: "instagram",
        status: c.status || "draft",
        metrics: normalize(c.metrics),
        approval: (c.metrics && c.metrics.approval && c.metrics.approval.state) || "none",
        created_at: c.created_at
      });
    });
    rows.sort(function (a, b) {
      var aActive = isActiveStatus(a.status) ? 0 : 1;
      var bActive = isActiveStatus(b.status) ? 0 : 1;
      if (aActive !== bActive) return aActive - bActive;
      return String(b.created_at || "").localeCompare(String(a.created_at || ""));
    });

    var filter = st.monitorFilter;
    var visible = filter === "all" ? rows : rows.filter(function (r) { return r.channel === filter; });

    if (visible.length === 0) {
      tbody.innerHTML = '<tr><td colspan="15" style="padding:40px;text-align:center;color:var(--text-secondary,#888);">No campaigns yet — click <strong>New Campaign</strong> to create your first one.</td></tr>';
      if (totalsEl) totalsEl.textContent = "";
      return;
    }

    tbody.innerHTML = visible.map(function (r) {
      var m = r.metrics;
      var status = String(r.status).toLowerCase();
      var active = ["running", "scheduled"].indexOf(status) !== -1;
      var resumable = ["paused", "needs_review", "approved"].indexOf(status) !== -1;
      var controllable = active || resumable;
      return '<tr data-id="' + encodeURIComponent(r.id) + '"' + (isActiveStatus(r.status) ? ' class="is-active" data-active="true"' : "") + ">" +
        '<td class="studio-m-name">' + escapeHtml(r.name || "Untitled") + "</td>" +
        '<td><span class="campaign-channel-tag">' + escapeHtml(r.channel) + "</span></td>" +
        '<td><span class="campaign-status ' + escapeHtml(status) + '">' + escapeHtml(r.status) + "</span></td>" +
        TABLE_METRICS.map(function (field) { return metricCell(field, m[field]); }).join("") +
        '<td><span class="campaign-approval ' + escapeHtml(r.approval) + '">' + escapeHtml(label("campaigns-approval-" + r.approval, r.approval)) + "</span></td>" +
        '<td class="studio-m-recipients" data-campaign-id="' + encodeURIComponent(r.id) + '">…</td>' +
        '<td class="studio-m-actions">' +
        (r.approval === "none" || r.approval === "rejected" ? monitorActionButton("request") : "") +
        (r.approval === "pending" ? monitorActionButton("approve") + monitorActionButton("reject") : "") +
        (resumable ? monitorActionButton("resume") : "") +
        (active ? monitorActionButton("pause") : "") +
        (controllable ? monitorActionButton("stop") + monitorActionButton("addRecipients") : "") +
        (r.channel === "email" ? monitorActionButton("viewEml") + monitorActionButton("downloadEml") : "") +
        monitorActionButton("publish") + monitorActionButton("edit") + monitorActionButton("remove") +
        "</td></tr>";
    }).join("");

    visible.forEach(function (r) {
      var cell = tbody.querySelector('.studio-m-recipients[data-campaign-id="' + encodeURIComponent(r.id) + '"]');
      if (!cell) return;
      window.CampStudio.api.recipients(r.id).then(function (data) {
        var rowEl = (typeof cell.closest === "function" ? cell.closest("tr") : null) ||
          tbody.querySelector('tr[data-id="' + encodeURIComponent(r.id) + '"]');
        // Pin the fingerprint to the displayed preview, never a silent refetch on click.
        if (data.fingerprint) {
          cell.dataset.fingerprint = data.fingerprint;
          if (r.approval === "pending" && data.approval &&
              data.approval.fingerprint !== data.fingerprint) {
            var approve = rowEl && rowEl.querySelector('[data-monitor-action="approve"]');
            if (approve) approve.outerHTML = monitorActionButton("request");
          }
        }
        if (data.summary) {
          applyRecipientSummary(r, rowEl, data.summary);
          renderMonitorTotals(visible);
          var summaryParts = [
            label("campaigns-table-queued", "Queued") + " " + (data.summary.queued || 0),
            label("campaigns-table-pending", "Pending") + " " + (data.summary.pending || 0),
            label("campaigns-table-suppressed", "Suppressed") + " " + (data.summary.suppressed || 0),
            label("campaigns-table-failed", "Failed") + " " + (data.summary.failed || 0),
          ].join(" · ");
          cell.setAttribute("title", data.recipients + " eligible, " + data.excluded +
            " excluded by consent · " + summaryParts);
        } else {
          cell.setAttribute("title", data.recipients + " eligible, " + data.excluded + " excluded by consent");
        }
        cell.textContent = data.recipients + " / " + (data.recipients + data.excluded);
      }).catch(function () { cell.textContent = "—"; });
    });

    renderMonitorTotals(visible);
  },

  bindFilters() {
    var self = this;
    document.querySelectorAll("[data-monitor-filter]").forEach(function (chip) {
      chip.addEventListener("click", function () {
        document.querySelectorAll("[data-monitor-filter]").forEach(function (x) { x.classList.remove("active"); });
        chip.classList.add("active");
        window.CampStudio.state.monitorFilter = chip.dataset.monitorFilter;
        self.render();
      });
    });
    var refresh = document.getElementById("studio-monitor-refresh");
    if (refresh) refresh.addEventListener("click", function () { self.load(); });
  },
};
