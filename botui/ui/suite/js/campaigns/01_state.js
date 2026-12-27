"use strict";

window.CampStudio = window.CampStudio || {};

window.CampStudio.accessToken = function () {
  try {
    if (typeof window.getGBAccessToken === "function") {
      var sessionToken = window.getGBAccessToken();
      if (sessionToken) return sessionToken;
    }
  } catch (e) {
    console.error("CampStudio accessToken:", e);
  }
  var keys = ["gb-access-token", "gb-ws-token", "token", "id_token", "gb_token"];
  var stores = [window.localStorage, window.sessionStorage];
  for (var s = 0; s < stores.length; s++) {
    for (var k = 0; k < keys.length; k++) {
      var value = stores[s].getItem(keys[k]);
      if (value) return value;
    }
  }
  return "";
};

window.CampStudio.authHeaders = function (extra) {
  var headers = extra || {};
  var token = window.CampStudio.accessToken();
  if (token && !headers["Authorization"]) headers["Authorization"] = "Bearer " + token;
  return headers;
};

function campaignApiError(message, status) {
  var error = new Error(message);
  error.status = status;
  return error;
}

window.CampStudio.state = {
  channel: "email",
  device: "desktop",
  editingId: null,
  templateId: null,
  content: "",
  campaigns: [],
  igCampaigns: [],
  monitorFilter: "all",
  validation: { ok: true, problems: [] },
  // #3363 — idempotency of the current publish intent. Kept across a retry
  // after a failed/lost response and rotated once the server accepted it.
  publishIdempotencyKey: null,
  publishIntentFingerprint: null,
};

window.CampStudio.api = {
  baseUrl: "/api/xrm/campaigns",
  instagramUrl: "/api/instagram/campaigns",

  async lists() {
    const resp = await fetch("/api/xrm/lists", { headers: window.CampStudio.authHeaders() });
    if (!resp.ok) throw campaignApiError("Failed to list audiences: " + resp.status, resp.status);
    return resp.json();
  },

  async previewList(id, request) {
    var body = request && typeof request === "object" ? request : {};
    const resp = await fetch("/api/xrm/lists/" + encodeURIComponent(id) + "/preview", {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(body),
    });
    if (!resp.ok) {
      const error = new Error("Audience preview failed: " + resp.status);
      error.status = resp.status;
      throw error;
    }
    return resp.json();
  },

  async list() {
    const resp = await fetch(this.baseUrl, { headers: window.CampStudio.authHeaders() });
    // #4310 — keep the HTTP status on the error so recovery can distinguish a
    // 401/403 permission denial from a temporary outage.
    if (!resp.ok) throw campaignApiError("Failed to list campaigns: " + resp.status, resp.status);
    return resp.json();
  },

  async get(id) {
    const resp = await fetch(this.baseUrl + "/" + id, { headers: window.CampStudio.authHeaders() });
    if (!resp.ok) throw campaignApiError("Failed to get campaign: " + resp.status, resp.status);
    return resp.json();
  },

  async create(data) {
    const resp = await fetch(this.baseUrl, {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(data),
    });
    if (!resp.ok) throw campaignApiError("Failed to create campaign: " + resp.status, resp.status);
    return resp.json();
  },

  async update(id, data) {
    const resp = await fetch(this.baseUrl + "/" + id, {
      method: "PUT",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(data),
    });
    if (!resp.ok) throw campaignApiError("Failed to update campaign: " + resp.status, resp.status);
    return resp.json();
  },

  async remove(id) {
    const resp = await fetch(this.baseUrl + "/" + id, {
      method: "DELETE",
      headers: window.CampStudio.authHeaders(),
    });
    if (!resp.ok) throw campaignApiError("Failed to delete campaign: " + resp.status, resp.status);
  },

  async approval(id, action, fingerprint) {
    const resp = await fetch(this.baseUrl + "/" + id + "/approval", {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ action: action, fingerprint: fingerprint }),
    });
    if (!resp.ok) {
      var error = campaignApiError("Approval failed: " + resp.status, resp.status);
      if (resp.status === 409) {
        var conflict = await resp.json().catch(function () { return null; });
        error.reason = conflict && conflict.reason;
      }
      throw error;
    }
    return resp.json();
  },

  async recipients(id) {
    const resp = await fetch(this.baseUrl + "/" + id + "/recipients", {
      headers: window.CampStudio.authHeaders(),
    });
    if (!resp.ok) throw campaignApiError("Recipient preview failed: " + resp.status, resp.status);
    return resp.json();
  },

  async eml(id, params) {
    const query = this.apiQuery ? this.apiQuery(params) : "";
    const resp = await fetch(this.baseUrl + "/" + encodeURIComponent(id) + "/eml" + query, {
      headers: window.CampStudio.authHeaders(),
    });
    if (!resp.ok) throw campaignApiError("EML download failed: " + resp.status, resp.status);
    return resp.blob();
  },

  apiQuery(params) {
    var query = new URLSearchParams();
    Object.keys(params || {}).forEach(function (key) {
      var value = params[key];
      if (value !== undefined && value !== null && String(value) !== "") {
        query.set(key, String(value));
      }
    });
    var text = query.toString();
    return text ? "?" + text : "";
  },

  async emlSnapshots(id, params) {
    const query = this.apiQuery(params);
    const resp = await fetch(this.baseUrl + "/" + encodeURIComponent(id) + "/eml/snapshots" + query, {
      headers: window.CampStudio.authHeaders(),
    });
    if (!resp.ok) throw campaignApiError("EML snapshots failed: " + resp.status, resp.status);
    return resp.json();
  },

  async emlRender(id, params) {
    const query = this.apiQuery(params);
    const resp = await fetch(this.baseUrl + "/" + encodeURIComponent(id) + "/eml/render" + query, {
      headers: window.CampStudio.authHeaders(),
    });
    if (!resp.ok) throw campaignApiError("EML render failed: " + resp.status, resp.status);
    return resp.json();
  },

  async addRecipients(id, payload) {
    const resp = await fetch(this.baseUrl + "/" + id + "/recipients", {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(payload || {}),
    });
    if (!resp.ok) {
      var data = await resp.json().catch(function () { return {}; });
      throw campaignApiError(data.error || ("Could not add recipients: " + resp.status), resp.status);
    }
    return resp.json();
  },

  async control(id, action) {
    const resp = await fetch(this.baseUrl + "/" + id + "/control/" + encodeURIComponent(action), {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: "{}",
    });
    if (!resp.ok) throw campaignApiError("Control failed: " + resp.status, resp.status);
    return resp.json();
  },

  async listInstagram() {
    const response = await fetch(this.instagramUrl, { headers: window.CampStudio.authHeaders() });
    if (!response.ok) throw campaignApiError("Instagram campaigns unavailable", response.status);
    const body = await response.json();
    const campaigns = Array.isArray(body) ? body : body?.campaigns;
    if (!Array.isArray(campaigns)) throw new Error("Invalid Instagram campaign list");
    return { campaigns };
  },

  async createInstagram(prompt, numImages, schedule) {
    const resp = await fetch(this.instagramUrl + "/create", {
      method: "POST",
      headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ prompt: prompt, num_images: numImages, scheduled_at: schedule }),
    });
    if (!resp.ok) throw campaignApiError("Failed to create Instagram campaign: " + resp.status, resp.status);
    return resp.json();
  },
};

window.CampStudio.channels = {
  email: { label: "Email", icon: "mail" },
  whatsapp: { label: "WhatsApp", icon: "message" },
  instagram: { label: "Instagram", icon: "camera" },
  facebook: { label: "Facebook", icon: "globe" },
  sms: { label: "SMS", icon: "mail" },
  multi: { label: "Multi-Channel", icon: "repeat" },
};

window.CampStudio.events = {
  listeners: {},
  on: function (name, cb) {
    if (!this.listeners[name]) this.listeners[name] = [];
    this.listeners[name].push(cb);
  },
  emit: function (name, data) {
    (this.listeners[name] || []).forEach(function (cb) {
      try { cb(data); } catch (e) { console.error("CampStudio listener error:", e); }
    });
  },
};
