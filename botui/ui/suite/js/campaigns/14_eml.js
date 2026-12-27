"use strict";

// #4659 — Campaign Studio EML snapshot viewer. Lists correlated snapshots
// (recipient, message id, run, template revision, asset manifest) and renders
// the archived MIME HTML with embedded assets in a sandboxed iframe.
(function (window, document) {
  var state = {
    campaignId: null,
    entries: [],
    selectedIndex: -1,
    lastRender: null,
    lastParams: {},
  };

  function label(key, fallback, params) {
    var text;
    if (typeof window.campaignsT === "function") {
      text = window.campaignsT(key, fallback, params);
    } else if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params);
    } else {
      text = fallback;
    }
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function setStatus(message, isError) {
    var node = byId("studio-eml-status");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", !!isError);
  }

  function queryForSnapshot(snapshot) {
    var params = {};
    if (snapshot.recipient_id) params.recipient_id = snapshot.recipient_id;
    else if (snapshot.contact_id) params.contact_id = snapshot.contact_id;
    else if (snapshot.recipient_email) params.email = snapshot.recipient_email;
    if (snapshot.provider_message_id) params.message_id = snapshot.provider_message_id;
    if (snapshot.run_id) params.run_id = snapshot.run_id;
    return params;
  }

  function snapshotOptionLabel(snapshot) {
    var parts = [];
    parts.push(snapshot.recipient_email || label("campaigns-email-filter", "Email"));
    if (snapshot.delivery_status) parts.push(snapshot.delivery_status);
    if (snapshot.timestamp) parts.push(snapshot.timestamp);
    if (snapshot.provider_message_id) parts.push(snapshot.provider_message_id);
    return parts.join(" · ");
  }

  function statusLabel(status) {
    var map = {
      archived: ["campaigns-eml-asset-archived", "Archived"],
      not_archived: ["campaigns-eml-asset-not-archived", "Not archived"],
      skipped_policy: ["campaigns-eml-asset-skipped-policy", "Skipped (policy)"],
      skipped_size: ["campaigns-eml-asset-skipped-size", "Skipped (size limit)"],
      fetch_failed: ["campaigns-eml-asset-fetch-failed", "Fetch failed"],
    };
    var pair = map[status] || ["campaigns-eml-asset-not-archived", status || "Not archived"];
    return label(pair[0], pair[1]);
  }

  function retentionLabel(snapshot) {
    var retention = (snapshot && snapshot.retention) || {};
    if (retention.legal_hold) {
      return label("campaigns-eml-legal-hold", "Legal hold");
    }
    if (retention.retention_days) {
      return label("campaigns-eml-retention-days", "{days} days", { days: retention.retention_days });
    }
    return label("campaigns-eml-retention-never", "Until campaign deletion");
  }

  function metaRow(name, value) {
    return '<div class="studio-eml-meta-row"><dt>' + esc(name) + "</dt><dd>" +
      esc(value == null || value === "" ? "—" : value) + "</dd></div>";
  }

  function renderMeta(snapshot, entry) {
    var node = byId("studio-eml-meta");
    if (!node) return;
    var data = snapshot || entry || {};
    var template = data.template_id
      ? data.template_id + (data.template_revision != null ? " · r" + data.template_revision : "")
      : (data.template_revision != null ? "r" + data.template_revision : "");
    var hash = data.eml_sha256 ? String(data.eml_sha256).slice(0, 16) : "";
    var rows = [
      [label("campaigns-eml-recipient", "Recipient"), data.recipient_email],
      [label("campaigns-eml-contact", "Contact"), data.contact_id],
      [label("campaigns-eml-message-id", "Provider message ID"), data.provider_message_id],
      [label("campaigns-eml-status", "Delivery status"), data.delivery_status],
      [label("campaigns-eml-timestamp", "Captured at"), data.timestamp],
      [label("campaigns-eml-template", "Template revision"), template],
      [label("campaigns-eml-run", "Run ID"), data.run_id],
      [label("campaigns-eml-sha256", "Content SHA-256"), hash],
      [label("campaigns-eml-size", "Size"), data.eml_size_bytes ? data.eml_size_bytes + " B" : ""],
      [label("campaigns-eml-retention", "Retention"), retentionLabel(data)],
    ];
    node.innerHTML = rows.map(function (row) { return metaRow(row[0], row[1]); }).join("");
  }

  function renderAssets(manifest) {
    var node = byId("studio-eml-assets");
    if (!node) return;
    var items = Array.isArray(manifest) ? manifest : [];
    if (items.length === 0) {
      node.innerHTML = "<p>" + esc(label("campaigns-eml-assets-empty", "No external assets referenced.")) + "</p>";
      return;
    }
    var header = "<tr>" +
      "<th>" + esc(label("campaigns-eml-asset-url", "URL")) + "</th>" +
      "<th>" + esc(label("campaigns-eml-asset-kind", "Kind")) + "</th>" +
      "<th>" + esc(label("campaigns-eml-asset-status", "Archive status")) + "</th>" +
      "<th>" + esc(label("campaigns-eml-asset-type", "Content type")) + "</th>" +
      "<th>" + esc(label("campaigns-eml-asset-hash", "Hash")) + "</th>" +
      "<th>" + esc(label("campaigns-eml-asset-fetched", "Captured at")) + "</th>" +
      "</tr>";
    var body = items.map(function (item) {
      var reason = item.reason ? "<br><small>" + esc(item.reason) + "</small>" : "";
      var hash = item.sha256 ? String(item.sha256).slice(0, 16) : "";
      return "<tr>" +
        "<td class=\"studio-eml-asset-url\">" + esc(item.url) + "</td>" +
        "<td>" + esc(item.kind) + "</td>" +
        "<td>" + esc(statusLabel(item.fetch_status)) + reason + "</td>" +
        "<td>" + esc(item.content_type || "") + "</td>" +
        "<td>" + esc(hash) + "</td>" +
        "<td>" + esc(item.fetched_at || item.archived_at || "") + "</td>" +
        "</tr>";
    }).join("");
    node.innerHTML = '<table class="studio-eml-assets-table"><thead>' + header + "</thead><tbody>" + body + "</tbody></table>";
  }

  function selectedEntry() {
    if (state.selectedIndex < 0 || state.selectedIndex >= state.entries.length) return null;
    return state.entries[state.selectedIndex];
  }

  function renderList() {
    var select = byId("studio-eml-snapshot-select");
    if (!select) return;
    select.innerHTML = state.entries.map(function (entry, index) {
      return '<option value="' + index + '">' + esc(entry.label) + "</option>";
    }).join("");
    select.disabled = state.entries.length < 2;
  }

  function loadEntry(index) {
    var entry = state.entries[index];
    if (!entry) return Promise.resolve();
    state.selectedIndex = index;
    var params = entry.campaignLevel ? {} : queryForSnapshot(entry.snapshot);
    setStatus(label("campaigns-eml-loading", "Loading EML snapshots…"), false);
    return window.CampStudio.api.emlRender(state.campaignId, params).then(function (render) {
      state.lastRender = render;
      state.lastParams = params;
      var iframe = byId("studio-eml-preview");
      if (iframe) iframe.srcdoc = render && typeof render.html === "string" ? render.html : "";
      renderMeta(render && render.snapshot ? render.snapshot : entry.snapshot, entry);
      var manifest = render && render.snapshot && Array.isArray(render.snapshot.asset_manifest)
        ? render.snapshot.asset_manifest
        : (entry.snapshot && entry.snapshot.asset_manifest) || [];
      renderAssets(manifest);
      setStatus("", false);
    }).catch(function (error) {
      console.error("EML snapshot render failed:", error);
      setStatus(label("campaigns-eml-error", "Could not load the EML snapshot."), true);
    });
  }

  function close() {
    var dialog = byId("studio-eml-dialog");
    if (dialog) dialog.style.display = "none";
    var iframe = byId("studio-eml-preview");
    if (iframe) iframe.srcdoc = "";
    state.entries = [];
    state.selectedIndex = -1;
    state.lastRender = null;
  }

  function open(campaignId) {
    var dialog = byId("studio-eml-dialog");
    if (!dialog || !campaignId) return Promise.resolve();
    state.campaignId = campaignId;
    state.entries = [];
    state.selectedIndex = -1;
    state.lastRender = null;
    dialog.style.display = "flex";
    var table = byId("studio-eml-meta");
    if (table) table.innerHTML = "";
    renderAssets([]);
    var iframe = byId("studio-eml-preview");
    if (iframe) iframe.srcdoc = "";
    setStatus(label("campaigns-eml-loading", "Loading EML snapshots…"), false);
    return window.CampStudio.api.emlSnapshots(campaignId).then(function (data) {
      var snapshots = data && Array.isArray(data.snapshots) ? data.snapshots : [];
      state.entries = snapshots.map(function (snapshot) {
        return { snapshot: snapshot, label: snapshotOptionLabel(snapshot) };
      });
      if (state.entries.length === 0 && data && data.has_campaign_level_snapshot) {
        state.entries = [{
          campaignLevel: true,
          label: label("campaigns-eml-campaign-snapshot", "Campaign snapshot"),
        }];
      }
      if (state.entries.length === 0) {
        renderList();
        setStatus(label("campaigns-eml-empty", "No EML snapshots stored for this campaign."), false);
        return;
      }
      renderList();
      return loadEntry(0);
    }).catch(function (error) {
      console.error("EML snapshot list failed:", error);
      setStatus(label("campaigns-eml-error", "Could not load the EML snapshot."), true);
    });
  }

  async function downloadSelected() {
    var entry = selectedEntry();
    if (!state.campaignId || !entry) {
      setStatus(label("campaigns-eml-empty-selected", "Select a snapshot to download."), true);
      return;
    }
    try {
      var params = state.lastParams || {};
      var blob = await window.CampStudio.api.eml(state.campaignId, params);
      var url = URL.createObjectURL(blob);
      var link = document.createElement("a");
      link.href = url;
      link.download = "campaign-" + state.campaignId + ".eml";
      document.body.appendChild(link);
      link.click();
      link.remove();
      window.setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
    } catch (error) {
      console.error("EML snapshot download failed:", error);
      setStatus(label("campaigns-eml-download-failed", "Could not download the EML snapshot."), true);
    }
  }

  function bind() {
    var dialog = byId("studio-eml-dialog");
    if (!dialog) return;
    var closeBtn = dialog.querySelector("[data-eml-close]");
    if (closeBtn) closeBtn.addEventListener("click", close);
    var select = byId("studio-eml-snapshot-select");
    if (select) {
      select.addEventListener("change", function () {
        loadEntry(Number(select.value));
      });
    }
    var download = byId("studio-eml-download");
    if (download) download.addEventListener("click", downloadSelected);
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && dialog.style.display !== "none") {
        event.preventDefault();
        close();
      }
    });
  }

  window.CampStudio = window.CampStudio || {};
  window.CampStudio.actions = window.CampStudio.actions || {};
  window.CampStudio.eml = {
    open: open,
    close: close,
    loadEntry: loadEntry,
    renderMeta: renderMeta,
    renderAssets: renderAssets,
    queryForSnapshot: queryForSnapshot,
    statusLabel: statusLabel,
    state: state,
  };
  window.CampStudio.actions.viewEml = function (id) {
    return open(decodeURIComponent(String(id || "")));
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})(window, document);
