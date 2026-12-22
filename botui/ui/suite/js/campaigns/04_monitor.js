"use strict";

window.CampStudio = window.CampStudio || {};

// #4098 — delivery counters are measurements, not lifecycle guesses. Only a
// non-negative integer is a measured count; an absent, null or malformed value
// stays unknown, so a post that merely exists never contributes an implicit
// send. The same normalization feeds the table and the aggregate strip.
var TABLE_METRICS = ["sent", "delivered", "opened", "clicked", "replied"];
var TOTAL_METRICS = TABLE_METRICS.concat(["failed"]);
var METRIC_LABELS = {
  sent: ["billing-quote-sent", "Sent"],
  delivered: ["campaigns-table-delivered", "Delivered"],
  opened: ["campaigns-table-opened", "Opened"],
  clicked: ["campaigns-table-clicked", "Clicked"],
  replied: ["campaigns-table-replied", "Replied"],
  failed: ["status-failed", "Failed"],
};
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

function monitorActionButton(command) {
  var action = MONITOR_ACTIONS[command];
  var variant = command === "publish" ? " primary" : "";
  var style = command === "remove" ? ' style="color:var(--id-danger-text)"' : "";
  return '<button type="button" class="campaign-action-btn' + variant + '" data-monitor-action="' + command + '"' + style + '>' +
    escapeHtml(label(action[1], action[2])) + "</button> ";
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
    rows.sort(function (a, b) { return String(b.created_at || "").localeCompare(String(a.created_at || "")); });

    var filter = st.monitorFilter;
    var visible = filter === "all" ? rows : rows.filter(function (r) { return r.channel === filter; });

    if (visible.length === 0) {
      tbody.innerHTML = '<tr><td colspan="11" style="padding:40px;text-align:center;color:var(--text-secondary,#888);">No campaigns yet — click <strong>New Campaign</strong> to create your first one.</td></tr>';
      if (totalsEl) totalsEl.textContent = "";
      return;
    }

    tbody.innerHTML = visible.map(function (r) {
      var m = r.metrics;
      return '<tr data-id="' + encodeURIComponent(r.id) + '">' +
        '<td class="studio-m-name">' + escapeHtml(r.name || "Untitled") + "</td>" +
        '<td><span class="campaign-channel-tag">' + escapeHtml(r.channel) + "</span></td>" +
        '<td><span class="campaign-status ' + escapeHtml(String(r.status).toLowerCase()) + '">' + escapeHtml(r.status) + "</span></td>" +
        TABLE_METRICS.map(function (field) { return metricCell(field, m[field]); }).join("") +
        '<td><span class="campaign-approval ' + escapeHtml(r.approval) + '">' + escapeHtml(label("campaigns-approval-" + r.approval, r.approval)) + "</span></td>" +
        '<td class="studio-m-recipients" data-campaign-id="' + encodeURIComponent(r.id) + '">…</td>' +
        '<td class="studio-m-actions">' +
        (r.approval === "none" || r.approval === "rejected" ? monitorActionButton("request") : "") +
        (r.approval === "pending" ? monitorActionButton("approve") + monitorActionButton("reject") : "") +
        (String(r.status).toLowerCase() === "paused" ? monitorActionButton("resume") : "") +
        (["running", "scheduled"].indexOf(String(r.status).toLowerCase()) !== -1 ? monitorActionButton("pause") : "") +
        (["running", "scheduled", "paused"].indexOf(String(r.status).toLowerCase()) !== -1 ? monitorActionButton("stop") + monitorActionButton("addRecipients") : "") +
        (r.channel === "email" ? monitorActionButton("downloadEml") : "") +
        monitorActionButton("publish") + monitorActionButton("edit") + monitorActionButton("remove") +
        "</td></tr>";
    }).join("");

    visible.forEach(function (r) {
      var cell = tbody.querySelector('.studio-m-recipients[data-campaign-id="' + encodeURIComponent(r.id) + '"]');
      if (!cell) return;
      window.CampStudio.api.recipients(r.id).then(function (data) {
        // Pin the fingerprint to the displayed preview, never a silent refetch on click.
        if (data.fingerprint) {
          cell.dataset.fingerprint = data.fingerprint;
          if (r.approval === "pending" && data.approval &&
              data.approval.fingerprint !== data.fingerprint) {
            var approve = cell.closest("tr").querySelector('[data-monitor-action="approve"]');
            if (approve) approve.outerHTML = monitorActionButton("request");
          }
        }
        cell.textContent = data.recipients + " / " + (data.recipients + data.excluded);
        cell.setAttribute("title", data.recipients + " eligible, " + data.excluded + " excluded by consent");
      }).catch(function () { cell.textContent = "—"; });
    });

    var t = monitor.totals(visible);
    if (totalsEl) {
      var parts = [label("campaigns-totals-summary", "{count} campaigns", { count: visible.length })];
      TOTAL_METRICS.forEach(function (field) {
        var pair = METRIC_LABELS[field];
        parts.push(totalValue(t.counts[field], t.measured[field]) + " " + label(pair[0], pair[1]));
      });
      if (t.unmeasured > 0) {
        parts.push(label("campaigns-totals-unmeasured", "{count} unmeasured — totals are partial", { count: t.unmeasured }));
      }
      totalsEl.textContent = parts.join(" · ");
    }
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
