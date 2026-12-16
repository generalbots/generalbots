"use strict";

/* #3474 — live audience + validation inside the campaign workspace.
   The count comes from the same server segment evaluator the send uses, so a
   filter change is reflected without saving the campaign first. */

window.CampStudio = window.CampStudio || {};

window.CampStudio.audience = {
  lists: [],
  selected: "",
  preview: null,
  previewState: "idle",
  frequency: null,
  requestId: 0,
  mounted: false,
  approvalState: "none",
  approvalBase: "",
  approvalStale: false,

  t: function (key, fallback, params) {
    return typeof window.campaignsT === "function"
      ? window.campaignsT(key, fallback, params)
      : fallback;
  },

  host: function () {
    return document.getElementById("campaign-form");
  },

  mount: function () {
    var form = this.host();
    if (!form) return;
    if (!this.mounted || !document.getElementById("campaign-audience")) {
      var panel = this.buildPanel();
      var editor = form.querySelector(".studio-editor-area");
      if (editor && editor.parentNode === form) form.insertBefore(panel, editor);
      else form.insertBefore(panel, form.firstChild);
      this.bindPanel();
      this.mounted = true;
    }
    if (window.CampStudio.frequency) window.CampStudio.frequency.mount(form);
    this.loadLists();
  },

  buildPanel: function () {
    var wrapper = document.createElement("div");
    wrapper.className = "studio-audience";
    wrapper.id = "campaign-audience";

    var head = document.createElement("div");
    head.className = "studio-audience-head";
    var label = document.createElement("label");
    label.setAttribute("for", "campaign-audience-list");
    label.textContent = this.t("campaigns-audience-title", "Audience");
    var select = document.createElement("select");
    select.id = "campaign-audience-list";
    var option = document.createElement("option");
    option.value = "";
    option.textContent = this.t("campaigns-audience-all", "All eligible contacts");
    select.appendChild(option);
    head.append(label, select);

    var stats = document.createElement("div");
    stats.className = "studio-audience-stats";
    var countWrap = document.createElement("span");
    var count = document.createElement("strong");
    count.id = "campaign-audience-count";
    count.textContent = "—";
    countWrap.append(count, document.createTextNode(" " +
      this.t("campaigns-audience-eligible", "eligible")));
    var excludedWrap = document.createElement("span");
    var excluded = document.createElement("strong");
    excluded.id = "campaign-audience-excluded";
    excluded.textContent = "—";
    excludedWrap.append(excluded, document.createTextNode(" " +
      this.t("campaigns-audience-suppressed", "excluded by consent")));
    var source = document.createElement("span");
    source.id = "campaign-audience-list-name";
    source.className = "studio-audience-source";
    stats.append(countWrap, excludedWrap, source);

    var sample = document.createElement("ul");
    sample.className = "studio-audience-sample";
    sample.id = "campaign-audience-sample";
    sample.setAttribute("aria-label", this.t("campaigns-audience-sample", "Recipient preview"));

    var status = document.createElement("p");
    status.className = "studio-audience-status";
    status.id = "campaign-audience-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    var validation = document.createElement("div");
    validation.className = "studio-validation";
    validation.id = "campaign-validation";
    validation.setAttribute("role", "status");
    validation.setAttribute("aria-live", "polite");

    var stale = document.createElement("div");
    stale.className = "studio-approval-stale";
    stale.id = "campaign-approval-stale";
    stale.setAttribute("role", "alert");
    stale.hidden = true;

    wrapper.append(head, stats, sample, status, validation, stale);
    return wrapper;
  },

  bindPanel: function () {
    var self = this;
    var select = document.getElementById("campaign-audience-list");
    if (select) {
      select.addEventListener("change", function () {
        self.selected = select.value;
        self.refresh();
        self.markApprovalStale();
      });
    }
    window.CampStudio.events.on("content-changed", function () {
      self.markApprovalStale();
      self.validate();
    });
    window.CampStudio.events.on("subject-changed", function () {
      self.markApprovalStale();
      self.validate();
    });
    var subject = document.getElementById("campaign-subject");
    if (subject) subject.addEventListener("input", function () {
      self.markApprovalStale();
      self.validate();
    });
    var schedule = document.getElementById("campaign-schedule");
    if (schedule) schedule.addEventListener("change", function () {
      self.refresh();
      self.validate();
    });
  },

  loadLists: function () {
    var self = this;
    var select = document.getElementById("campaign-audience-list");
    if (!select) return;
    window.CampStudio.api.lists().then(function (lists) {
      self.lists = Array.isArray(lists) ? lists : [];
      var keep = self.selected;
      select.textContent = "";
      var all = document.createElement("option");
      all.value = "";
      all.textContent = self.t("campaigns-audience-all", "All eligible contacts");
      select.appendChild(all);
      self.lists.forEach(function (list) {
        var option = document.createElement("option");
        option.value = list.id;
        var size = list.member_count || list.contact_count || 0;
        option.textContent = list.name + " (" + size + ")";
        select.appendChild(option);
      });
      var exists = self.lists.some(function (list) { return list.id === keep; });
      select.value = exists ? keep : "";
      self.selected = select.value;
      self.refresh();
    }).catch(function (error) {
      self.setStatus(self.t("campaigns-audience-load-failed",
        "Lists are unavailable. Audience counts cannot be shown."), true);
      console.error("Campaigns audience lists:", error);
    });
  },

  openFromCampaign: function (campaign) {
    var self = this;
    var metrics = (campaign && campaign.metrics) || {};
    var approval = (metrics.approval && metrics.approval.state) || "none";
    this.approvalState = approval;
    this.selected = metrics.list_id || "";
    var select = document.getElementById("campaign-audience-list");
    if (select) select.value = this.selected;
    this.approvalBase = this.snapshot();
    this.approvalStale = false;
    this.renderStale();
    if (window.CampStudio.frequency) window.CampStudio.frequency.restore(metrics.frequency);
    this.refresh();
    window.CampStudio.events.emit("campaign-context", {
      id: campaign ? campaign.id : "",
      name: campaign ? campaign.name : "",
      status: campaign ? (campaign.status || "draft") : "draft",
      approval: approval
    });
    self.validate();
  },

  snapshot: function () {
    var subject = document.getElementById("campaign-subject");
    return JSON.stringify({
      subject: subject ? subject.value.trim() : "",
      body: window.CampStudio.editor.getContent(),
      list: this.selected
    });
  },

  markApprovalStale: function () {
    if (this.approvalState !== "approved" && this.approvalState !== "pending") {
      this.approvalStale = false;
    } else {
      this.approvalStale = this.snapshot() !== this.approvalBase;
    }
    this.renderStale();
    this.validate();
  },

  renderStale: function () {
    var el = document.getElementById("campaign-approval-stale");
    if (!el) return;
    el.hidden = !this.approvalStale;
    el.textContent = this.approvalStale
      ? this.t("campaigns-approval-stale",
        "This revision no longer matches the recorded approval. Request a new review before scheduling.")
      : "";
  },

  setStatus: function (message, isError) {
    var el = document.getElementById("campaign-audience-status");
    if (!el) return;
    el.textContent = message || "";
    el.className = "studio-audience-status" + (isError ? " is-error" : "");
  },

  previewRequest: function () {
    var request = {};
    var frequency = window.CampStudio.frequency;
    if (!frequency || !frequency.enabled()) return request;
    request.frequency = frequency.policy();
    var schedule = document.getElementById("campaign-schedule");
    if (schedule && schedule.value) {
      var at = new Date(schedule.value);
      if (!isNaN(at.getTime())) request.scheduled_at = at.toISOString();
    }
    return request;
  },

  refresh: function () {
    var self = this;
    var id = this.selected;
    var current = ++this.requestId;
    var frequency = window.CampStudio.frequency;
    var count = document.getElementById("campaign-audience-count");
    var excluded = document.getElementById("campaign-audience-excluded");
    var source = document.getElementById("campaign-audience-list-name");
    var sample = document.getElementById("campaign-audience-sample");
    if (source) {
      var list = this.lists.find(function (item) { return item.id === id; });
      source.textContent = list ? list.name : this.t("campaigns-audience-all-source", "All contacts");
    }
    if (sample) sample.textContent = "";
    if (!id) {
      this.preview = null;
      this.frequency = null;
      this.previewState = "all";
      if (count) count.textContent = "—";
      if (excluded) excluded.textContent = "—";
      if (frequency) frequency.reset();
      this.setStatus(this.t("campaigns-audience-pick-list",
        "Pick a list to calculate exclusions exactly."));
      window.CampStudio.events.emit("audience-changed", null);
      this.validate();
      return;
    }
    this.previewState = "loading";
    if (frequency && frequency.enabled()) frequency.loading();
    this.setStatus(this.t("campaigns-audience-calculating", "Calculating audience…"));
    window.CampStudio.api.previewList(id, this.previewRequest()).then(function (payload) {
      if (current !== self.requestId) return;
      var preview = (payload && payload.preview) || {};
      self.preview = preview;
      self.previewState = "ready";
      self.frequency = preview.frequency || null;
      var eligible = self.frequency
        ? Number(self.frequency.eligible_count) || 0
        : Number(preview.matched_count) || 0;
      if (count) count.textContent = String(eligible);
      if (excluded) excluded.textContent = String(preview.suppressed_count || 0);
      self.renderSample(preview.first_matches || []);
      if (frequency) frequency.render(self.frequency, preview.matched_count || 0);
      self.setStatus(self.frequency
        ? self.t("campaigns-audience-ready-frequency",
          "Eligibility recalculated: {eligible} eligible, {held} held by the frequency limit, {excluded} suppressed.",
          {
            eligible: eligible,
            held: self.frequency.held_count || 0,
            excluded: preview.suppressed_count || 0
          })
        : self.t("campaigns-audience-ready",
          "Eligibility recalculated: {eligible} eligible, {excluded} suppressed.",
          { eligible: eligible, excluded: preview.suppressed_count || 0 }));
      window.CampStudio.events.emit("audience-changed", preview);
      self.validate();
    }).catch(function (error) {
      if (current !== self.requestId) return;
      self.preview = null;
      self.frequency = null;
      self.previewState = error && (error.status === 401 || error.status === 403)
        ? "denied" : "unavailable";
      if (count) count.textContent = "—";
      if (excluded) excluded.textContent = "—";
      if (frequency) frequency.unavailable();
      self.setStatus(self.previewState === "denied"
        ? self.t("campaigns-audience-denied",
          "Not authorized to preview this audience. Scheduling stays blocked.")
        : self.t("campaigns-audience-unavailable",
          "Audience preview is unavailable. Scheduling stays blocked until it returns."), true);
      window.CampStudio.events.emit("audience-changed", null);
      self.validate();
    });
  },

  renderSample: function (matches) {
    var sample = document.getElementById("campaign-audience-sample");
    if (!sample) return;
    sample.textContent = "";
    if (!matches.length) {
      var empty = document.createElement("li");
      empty.className = "studio-audience-empty";
      empty.textContent = this.t("campaigns-audience-no-matches",
        "No eligible recipients match this audience.");
      sample.appendChild(empty);
      return;
    }
    matches.slice(0, 5).forEach(function (match) {
      var item = document.createElement("li");
      var name = document.createElement("span");
      name.className = "studio-audience-name";
      name.textContent = match.name || match.email || "—";
      var status = document.createElement("span");
      status.className = "studio-audience-tag";
      status.textContent = match.status || "";
      item.append(name, status);
      sample.appendChild(item);
    });
  },

  // Missing content, a denied/unavailable preview, or an outdated approval
  // block scheduling (the draft can still be saved).
  validate: function () {
    var el = document.getElementById("campaign-validation");
    var schedule = document.getElementById("campaign-schedule");
    var body = window.CampStudio.editor ? window.CampStudio.editor.getContent() : "";
    var text = window.CampStudio.preview.plainText(body).trim();
    var scheduled = schedule && schedule.value;
    var problems = [];
    if (!text) problems.push(this.t("campaigns-validation-content",
      "Add message content before scheduling."));
    if (this.previewState === "denied") problems.push(this.t("campaigns-validation-denied",
      "Audience preview was denied; scheduling is not allowed."));
    if (this.previewState === "unavailable") problems.push(this.t("campaigns-validation-unavailable",
      "Audience eligibility could not be verified; scheduling is not allowed."));
    if (this.approvalStale) problems.push(this.t("campaigns-validation-approval",
      "The approval is out of date for this revision."));
    var frequency = window.CampStudio.frequency;
    if (frequency && frequency.enabled() && frequency.state === "stale" &&
        this.previewState !== "all") {
      problems.push(this.t("campaigns-frequency-validation-stale",
        "Frequency eligibility is out of date. Recalculate before scheduling."));
    }
    var blocked = problems.length > 0;
    if (el) {
      el.textContent = blocked ? problems.join(" ") : "";
      el.className = "studio-validation" + (blocked ? " is-blocked" : "");
    }
    if (schedule) schedule.setAttribute("aria-invalid", scheduled && blocked ? "true" : "false");
    var result = { ok: !blocked, problems: problems };
    window.CampStudio.state.validation = result;
    return result;
  }
};
