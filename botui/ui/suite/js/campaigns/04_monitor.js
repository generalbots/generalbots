"use strict";

window.CampStudio = window.CampStudio || {};

const monitorFields = ["sent", "delivered", "opened", "clicked", "replied", "failed"];

function label(key, fallback, params = {}) {
  return typeof window.gbT === "function" ? window.gbT(key, fallback, params)
    : fallback.replace(/\{(\w+)\}/g, (_, name) => params[name]);
}

function measuredMetrics(metrics) {
  return Object.fromEntries(monitorFields.map(function (field) {
    const count = metrics?.[field];
    return [field, Number.isSafeInteger(count) && count >= 0 ? count : null];
  }));
}

window.CampStudio.monitor = {
  async load() {
    const st = window.CampStudio.state;
    const sequence = (st.monitorLoadSequence || 0) + 1;
    st.monitorLoadSequence = sequence;
    const api = window.CampStudio.api;
    const [primary, instagram] = await Promise.allSettled([api.list(), api.listInstagram()]);
    if (st.monitorLoadSequence !== sequence || st !== window.CampStudio.state) return;
    const campaigns = primary.status === "fulfilled" && Array.isArray(primary.value) ? primary.value : null;
    const posts = instagram.status === "fulfilled" && Array.isArray(instagram.value?.campaigns)
      ? instagram.value.campaigns : null;
    st.campaigns = campaigns || [];
    st.igCampaigns = posts || [];
    st.monitorUnavailable = { primary: campaigns === null, instagram: posts === null };
    this.render();
  },

  totals(rows) {
    const result = Object.fromEntries(monitorFields.map(field => [field, { total: 0, measured: 0 }]));
    for (const row of rows) {
      for (const field of monitorFields) {
        const count = row.metrics[field];
        if (count !== null) {
          result[field].total += count;
          result[field].measured++;
        }
      }
    }
    return result;
  },

  render() {
    var st = window.CampStudio.state;
    var tbody = document.getElementById("studio-monitor-body");
    var totalsEl = document.getElementById("studio-monitor-totals");
    if (!tbody) return;

    var rows = st.campaigns.map(function (c) {
      return {
        id: c.id,
        name: c.name,
        channel: c.campaign_type || c.channel || "email",
        status: c.status || "draft",
        metrics: measuredMetrics(c.metrics),
        approval: (c.metrics && c.metrics.approval && c.metrics.approval.state) || "none",
        created_at: c.created_at
      };
    });
    st.igCampaigns.forEach(function (c) {
      rows.push({ id: c.id, name: c.title || c.name || "Instagram post", channel: "instagram", status: c.status || "draft", metrics: measuredMetrics(c.metrics), approval: "none", created_at: c.created_at });
    });
    rows.sort(function (a, b) { return String(b.created_at || "").localeCompare(String(a.created_at || "")); });

    var filter = st.monitorFilter || "all";
    var unavailable = st.monitorUnavailable &&
      (st.monitorUnavailable.primary || (st.monitorUnavailable.instagram && ["all", "instagram"].includes(filter)));
    var sourceMessage = unavailable ? label("campaigns-monitor-source-error", "Some campaign data is unavailable. Refresh to try again.") : "";
    var visible = filter === "all" ? rows : rows.filter(function (r) { return r.channel === filter; });

    if (visible.length === 0) {
      const empty = sourceMessage || label("campaigns-monitor-empty", "No campaigns match this filter.");
      tbody.innerHTML = '<tr><td colspan="11" class="studio-monitor-empty">' + escapeHtml(empty) + '</td></tr>';
      if (totalsEl) totalsEl.textContent = sourceMessage;
      return;
    }
    const unknown = label("campaigns-monitor-unmeasured", "Unavailable");

    tbody.innerHTML = visible.map(function (r) {
      var m = r.metrics;
      return '<tr data-id="' + encodeURIComponent(r.id) + '">' +
        '<td class="studio-m-name">' + escapeHtml(r.name || "Untitled") + "</td>" +
        '<td><span class="campaign-channel-tag">' + escapeHtml(r.channel) + "</span></td>" +
        '<td><span class="campaign-status ' + escapeHtml(String(r.status).toLowerCase()) + '">' + escapeHtml(r.status) + "</span></td>" +
        '<td>' + escapeHtml(m.sent === null ? unknown : String(m.sent)) + "</td>" +
        '<td>' + escapeHtml(m.delivered === null ? unknown : String(m.delivered)) + "</td>" +
        '<td>' + escapeHtml(m.opened === null ? unknown : String(m.opened)) + "</td>" +
        '<td>' + escapeHtml(m.clicked === null ? unknown : String(m.clicked)) + "</td>" +
        '<td>' + escapeHtml(m.replied === null ? unknown : String(m.replied)) + "</td>" +
        '<td><span class="campaign-approval ' + escapeHtml(r.approval) + '">' + escapeHtml(label("campaigns-approval-" + r.approval, r.approval)) + "</span></td>" +
        '<td class="studio-m-recipients" data-campaign-id="' + encodeURIComponent(r.id) + '">…</td>' +
        '<td class="studio-m-actions">' +
        (r.approval === "none" ? '<button class="campaign-action-btn" onclick="window.CampStudio.actions.requestApproval(\'' + encodeURIComponent(r.id) + '\')">' + escapeHtml(label("campaigns-approval-request", "Request review")) + '</button> ' : "") +
        (r.approval === "pending" ? '<button class="campaign-action-btn" onclick="window.CampStudio.actions.decideApproval(\'' + encodeURIComponent(r.id) + '\',\'approve\')">' + escapeHtml(label("campaigns-approval-approve", "Approve")) + '</button> ' +
          '<button class="campaign-action-btn" onclick="window.CampStudio.actions.decideApproval(\'' + encodeURIComponent(r.id) + '\',\'reject\')">' + escapeHtml(label("campaigns-approval-reject", "Reject")) + '</button> ' : "") +
        '<button class="campaign-action-btn primary" onclick="window.CampStudio.actions.openPublish(\'' + encodeURIComponent(r.id) + '\')">Publish ' + (window.GBIcons ? window.GBIcons.html("rocket", 14) : "") + '</button> ' +
        '<button class="campaign-action-btn" onclick="window.CampStudio.actions.edit(\'' + encodeURIComponent(r.id) + '\')">Edit</button> ' +
        '<button class="campaign-action-btn" onclick="window.CampStudio.actions.remove(\'' + encodeURIComponent(r.id) + '\')" style="color:var(--danger,#ef4444);">Delete</button>' +
        "</td></tr>";
    }).join("");

    visible.forEach(function (r) {
      var cell = tbody.querySelector('.studio-m-recipients[data-campaign-id="' + encodeURIComponent(r.id) + '"]');
      if (!cell) return;
      window.CampStudio.api.recipients(r.id).then(function (data) {
        cell.textContent = data.recipients + " / " + (data.recipients + data.excluded);
        cell.setAttribute("title", data.recipients + " eligible, " + data.excluded + " excluded by consent");
      }).catch(function () { cell.textContent = "—"; });
    });

    if (totalsEl) {
      const totals = this.totals(visible);
      const values = { campaigns: visible.length };
      let partial = false;
      for (const field of monitorFields) {
        values[field] = totals[field].measured ? totals[field].total : unknown;
        if (totals[field].measured < visible.length) partial = true;
      }
      const summary = label("campaigns-monitor-summary",
        "Campaigns {campaigns} · Sent {sent} · Delivered {delivered} · Opened {opened} · Clicked {clicked} · Failed {failed}", values);
      totalsEl.textContent = [
        summary,
        partial || unavailable ? label("campaigns-monitor-partial", "Totals include measured activity only.") : "",
        sourceMessage,
      ].filter(Boolean).join(" ");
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