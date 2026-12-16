"use strict";

/* #4099 — rolling contact frequency preview.
   The panel only classifies the segment preview: it never reserves a slot and
   never sends. A preview, an edit and a cancel leave the delivery ledger
   untouched; the counts are recalculated when the list, date, channel or
   policy changes. */

window.CampStudio = window.CampStudio || {};

window.CampStudio.frequency = {
  active: false,
  preview: null,
  state: "idle",
  policyId: "rolling",

  t: function (key, fallback, params) {
    var text = typeof window.campaignsT === "function"
      ? window.campaignsT(key, fallback, params)
      : fallback;
    if (!params) return text;
    Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  },

  enabledBox: function () {
    return document.getElementById("campaign-frequency-enabled");
  },

  limitBox: function () {
    return document.getElementById("campaign-frequency-limit");
  },

  windowBox: function () {
    return document.getElementById("campaign-frequency-window");
  },

  fields: function () {
    return document.getElementById("campaign-frequency-fields");
  },

  audience: function () {
    return window.CampStudio.audience;
  },

  mount: function (form) {
    if (!form || document.getElementById("campaign-frequency")) return;
    var panel = this.buildPanel();
    var audience = document.getElementById("campaign-audience");
    if (audience && audience.parentNode === form) {
      form.insertBefore(panel, audience.nextSibling);
    } else {
      var editor = form.querySelector(".studio-editor-area");
      if (editor && editor.parentNode === form) form.insertBefore(panel, editor);
      else form.appendChild(panel);
    }
    this.bindPanel();
  },

  buildPanel: function () {
    var wrapper = document.createElement("div");
    wrapper.className = "studio-frequency";
    wrapper.id = "campaign-frequency";

    var head = document.createElement("div");
    head.className = "studio-frequency-head";
    var copy = document.createElement("div");
    var title = document.createElement("h3");
    title.className = "studio-frequency-title";
    title.id = "campaign-frequency-title";
    title.textContent = this.t("campaigns-frequency-title", "Contact frequency");
    var hint = document.createElement("p");
    hint.className = "studio-frequency-hint";
    hint.id = "campaign-frequency-hint";
    hint.textContent = this.t("campaigns-frequency-hint",
      "Counts qualifying deliveries across campaigns inside the rolling window. The preview reserves no sends.");
    copy.append(title, hint);

    var toggle = document.createElement("label");
    toggle.className = "studio-check";
    var checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    checkbox.id = "campaign-frequency-enabled";
    toggle.append(checkbox, document.createTextNode(" " +
      this.t("campaigns-frequency-enable", "Apply a rolling contact limit")));
    head.append(copy, toggle);

    var fields = document.createElement("fieldset");
    fields.className = "studio-frequency-fields";
    fields.id = "campaign-frequency-fields";
    fields.setAttribute("disabled", "");
    var legend = document.createElement("legend");
    legend.className = "studio-frequency-legend";
    legend.textContent = this.t("campaigns-frequency-legend", "Rolling policy");
    fields.appendChild(legend);

    var limit = document.createElement("label");
    limit.className = "studio-frequency-field";
    var limitLabel = document.createElement("span");
    limitLabel.textContent = this.t("campaigns-frequency-limit", "Messages per contact");
    var limitInput = document.createElement("input");
    limitInput.type = "number";
    limitInput.id = "campaign-frequency-limit";
    limitInput.value = "2";
    limitInput.setAttribute("min", "1");
    limitInput.setAttribute("max", "100");
    limitInput.setAttribute("inputmode", "numeric");
    limit.append(limitLabel, limitInput);

    var windowField = document.createElement("label");
    windowField.className = "studio-frequency-field";
    var windowLabel = document.createElement("span");
    windowLabel.textContent = this.t("campaigns-frequency-window", "Rolling window (days)");
    var windowInput = document.createElement("input");
    windowInput.type = "number";
    windowInput.id = "campaign-frequency-window";
    windowInput.value = "7";
    windowInput.setAttribute("min", "1");
    windowInput.setAttribute("max", "365");
    windowInput.setAttribute("inputmode", "numeric");
    windowField.append(windowLabel, windowInput);
    fields.append(limit, windowField);

    var stats = document.createElement("div");
    stats.className = "studio-frequency-stats";
    stats.append(
      this.stat("campaign-frequency-eligible",
        this.t("campaigns-frequency-eligible", "eligible")),
      this.stat("campaign-frequency-held",
        this.t("campaigns-frequency-held", "held by frequency")),
      this.stat("campaign-frequency-suppressed",
        this.t("campaigns-frequency-suppressed", "excluded by consent"))
    );

    var next = document.createElement("p");
    next.className = "studio-frequency-next";
    next.id = "campaign-frequency-next";
    next.textContent = "";

    var held = document.createElement("ul");
    held.className = "studio-frequency-held";
    held.id = "campaign-frequency-held-list";
    held.setAttribute("aria-label", this.t("campaigns-frequency-sample",
      "Contacts held by the frequency limit"));

    var status = document.createElement("p");
    status.className = "studio-frequency-status";
    status.id = "campaign-frequency-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    wrapper.append(head, fields, stats, next, held, status);
    return wrapper;
  },

  stat: function (id, label) {
    var wrap = document.createElement("span");
    var value = document.createElement("strong");
    value.id = id;
    value.textContent = "—";
    wrap.append(value, document.createTextNode(" " + label));
    return wrap;
  },

  bindPanel: function () {
    var self = this;
    var checkbox = this.enabledBox();
    if (checkbox) {
      checkbox.addEventListener("change", function () {
        self.setEnabled(!!checkbox.checked);
      });
    }
    [this.limitBox(), this.windowBox()].forEach(function (input) {
      if (!input) return;
      input.addEventListener("change", function () { self.changed(); });
    });
    window.CampStudio.events.on("channel-changed", function () {
      if (self.active) self.changed();
    });
  },

  enabled: function () {
    return !!this.active;
  },

  setEnabled: function (on) {
    this.active = !!on;
    var fields = this.fields();
    if (fields) {
      if (this.active) fields.removeAttribute("disabled");
      else fields.setAttribute("disabled", "");
    }
    if (!this.active) {
      this.preview = null;
      this.state = "idle";
      this.clear();
    } else {
      this.markStale();
    }
    if (this.audience()) this.audience().refresh();
  },

  changed: function () {
    if (!this.active) return;
    this.markStale();
    if (this.audience()) this.audience().refresh();
  },

  policy: function () {
    var limit = parseInt(this.limitBox() ? this.limitBox().value : "", 10);
    var days = parseInt(this.windowBox() ? this.windowBox().value : "", 10);
    if (!isFinite(limit) || limit < 1 || limit > 100) limit = 2;
    if (!isFinite(days) || days < 1 || days > 365) days = 7;
    var channelSelect = document.getElementById("campaign-channel");
    var channel = channelSelect ? channelSelect.value : "email";
    var channels = !channel || channel === "multi" ? [] : [channel];
    return {
      policy_id: "rolling:" + limit + "/" + days + "d",
      limit: limit,
      window_days: days,
      channels: channels,
      delivery_types: ["sent", "delivered"]
    };
  },

  restore: function (stored) {
    var checkbox = this.enabledBox();
    var policy = stored && typeof stored === "object" ? stored : null;
    this.active = !!policy;
    if (checkbox) checkbox.checked = this.active;
    var fields = this.fields();
    if (fields) {
      if (this.active) fields.removeAttribute("disabled");
      else fields.setAttribute("disabled", "");
    }
    if (policy) {
      if (this.limitBox()) this.limitBox().value = String(policy.limit || 2);
      if (this.windowBox()) this.windowBox().value = String(policy.window_days || 7);
      this.policyId = policy.policy_id || "rolling";
    }
    this.preview = null;
    this.state = this.active ? "stale" : "idle";
    this.clear();
  },

  loading: function () {
    this.state = "loading";
    this.setStatus(this.t("campaigns-frequency-calculating",
      "Recounting recent deliveries…"), false);
  },

  markStale: function () {
    this.state = "stale";
    this.stats("—");
    this.nextLine("");
    this.renderHeld([]);
    this.setStatus(this.t("campaigns-frequency-stale",
      "Frequency eligibility is out of date. Recalculate before scheduling."), true);
  },

  unavailable: function () {
    this.state = "stale";
    this.preview = null;
    this.stats("—");
    this.nextLine("");
    this.renderHeld([]);
    this.setStatus(this.t("campaigns-frequency-unavailable",
      "Frequency counts could not be calculated. Scheduling stays blocked until they return."), true);
  },

  reset: function () {
    this.preview = null;
    if (this.state !== "stale") this.state = "idle";
    this.stats("—");
    this.nextLine("");
    this.renderHeld([]);
    this.setStatus("", false);
  },

  clear: function () {
    this.stats("—");
    this.nextLine("");
    this.renderHeld([]);
    this.setStatus("", false);
  },

  stats: function (eligible, held, suppressed) {
    var values = {
      "campaign-frequency-eligible": eligible,
      "campaign-frequency-held": held,
      "campaign-frequency-suppressed": suppressed
    };
    Object.keys(values).forEach(function (id) {
      var el = document.getElementById(id);
      if (el) el.textContent = values[id] === undefined ? "—" : String(values[id]);
    });
  },

  nextLine: function (text) {
    var el = document.getElementById("campaign-frequency-next");
    if (el) el.textContent = text || "";
  },

  setStatus: function (message, isError) {
    var el = document.getElementById("campaign-frequency-status");
    if (!el) return;
    el.textContent = message || "";
    el.className = "studio-frequency-status" + (isError ? " is-error" : "");
  },

  format: function (iso) {
    if (!iso) return "";
    var at = new Date(iso);
    if (isNaN(at.getTime())) return iso;
    return at.toLocaleString();
  },

  render: function (frequency, matched) {
    if (!this.active) return;
    if (!frequency) {
      this.unavailable();
      return;
    }
    this.preview = frequency;
    this.state = "ready";
    this.stats(
      Number(frequency.eligible_count) || 0,
      Number(frequency.held_count) || 0,
      Number(frequency.suppressed_count) || 0
    );
    this.nextLine(frequency.next_eligible_at
      ? this.t("campaigns-frequency-next",
        "Next contact becomes eligible at {time}.",
        { time: this.format(frequency.next_eligible_at) })
      : this.t("campaigns-frequency-none-next",
        "No held contact has a later eligibility time."));
    this.renderHeld(frequency.held || []);
    this.setStatus(this.t("campaigns-frequency-ready",
      "{eligible} eligible, {held} held by the frequency limit, {suppressed} excluded by consent.",
      {
        eligible: Number(frequency.eligible_count) || 0,
        held: Number(frequency.held_count) || 0,
        suppressed: Number(frequency.suppressed_count) || 0
      }), false);
    if (matched !== undefined && Number(matched) !== Number(frequency.eligible_count) &&
        !frequency.next_eligible_at) {
      this.nextLine(this.t("campaigns-frequency-roster",
        "{matched} matched, {eligible} eligible after the frequency limit.",
        { matched: Number(matched) || 0, eligible: Number(frequency.eligible_count) || 0 }));
    }
  },

  renderHeld: function (held) {
    var list = document.getElementById("campaign-frequency-held-list");
    if (!list) return;
    list.textContent = "";
    if (!held.length) {
      var empty = document.createElement("li");
      empty.className = "studio-frequency-empty";
      empty.textContent = this.t("campaigns-frequency-none-held",
        "Every matched contact is still within the limit.");
      list.appendChild(empty);
      return;
    }
    var self = this;
    held.slice(0, 5).forEach(function (item) {
      var row = document.createElement("li");
      var name = document.createElement("span");
      name.className = "studio-frequency-name";
      name.textContent = item.name || item.email || "—";
      var time = document.createElement("time");
      time.className = "studio-frequency-time";
      time.setAttribute("datetime", item.next_eligible_at || "");
      time.textContent = self.t("campaigns-frequency-held-item",
        "{name} — held by frequency ({exposure} of {limit}), eligible again at {time}.",
        {
          name: item.name || item.email || "—",
          exposure: Number(item.exposure) || 0,
          limit: Number(item.limit) || 0,
          time: self.format(item.next_eligible_at)
        });
      row.append(name, time);
      list.appendChild(row);
    });
  }
};
