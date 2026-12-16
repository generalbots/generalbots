"use strict";

/* #4100 — Campaign Studio controller for the versioned A/B + holdout plan.
   The model lives in 10_experiment.js, the panel markup and painters in
   12_experiment_panel.js. This module only reads the frozen list membership
   and keeps the plan state; it never sends, publishes or calls a model. */

window.CampStudio = window.CampStudio || {};

(function () {
  var GROUPS = [
    { key: "a", keyName: "campaigns-experiment-group-a", fallback: "Group A" },
    { key: "b", keyName: "campaigns-experiment-group-b", fallback: "Group B" },
    { key: "holdout", keyName: "campaigns-experiment-group-holdout", fallback: "No contact" }
  ];

  function t(key, fallback, params) {
    return window.CampStudio.experiment
      ? window.CampStudio.experiment.t(key, fallback, params)
      : fallback;
  }

  function valueOf(id) {
    var input = document.getElementById(id);
    return input ? String(input.value === undefined || input.value === null ? "" : input.value) : "";
  }

  function numberValue(id, fallback) {
    var raw = valueOf(id);
    if (raw === "") return fallback;
    var number = Number(raw);
    return isFinite(number) ? number : fallback;
  }

  function percent(value) {
    if (value === null || value === undefined || !isFinite(value)) return "—";
    return (value * 100).toFixed(1) + "%";
  }

  function intervalText(interval) {
    if (!interval) return "—";
    return percent(interval.low) + " – " + percent(interval.high);
  }

  function escapeHtml(value) {
    var node = document.createElement("div");
    node.textContent = value === undefined || value === null ? "" : String(value);
    return node.innerHTML;
  }

  window.CampStudio.experimentUi = {
    mounted: false,
    enabled: false,
    weights: { a: 45, b: 45, holdout: 10 },
    variantB: { subject: "", body: "" },
    metric: { event: "external-conversion", windowHours: 72 },
    plan: null,
    planState: "off",
    requestId: 0,
    loadingList: "",
    recheck: null,
    outcomes: null,
    comparison: null,
    reviewedVersion: "",
    reviewedRoster: "",
    loadedCampaignId: "",
    helpers: { groups: GROUPS, t: t, percent: percent, intervalText: intervalText, escapeHtml: escapeHtml },

    mount: function () {
      var form = document.getElementById("campaign-form");
      if (!form) return;
      if (this.mounted && document.getElementById("campaign-experiment")) {
        this.render();
        return;
      }
      var panel = this.buildPanel();
      var actions = form.querySelector(".xrm-form-actions");
      if (actions && actions.parentNode === form) form.insertBefore(panel, actions);
      else form.appendChild(panel);
      this.bindPanel();
      this.mounted = true;
      this.render();
    },

    bindPanel: function () {
      var self = this;
      var enabled = document.getElementById("campaign-experiment-enabled");
      if (enabled) {
        enabled.addEventListener("change", function () {
          self.enabled = !!enabled.checked;
          self.plan = null;
          self.recheck = null;
          if (self.enabled) self.refresh();
          else { self.planState = "off"; self.render(); }
        });
      }
      ["campaign-experiment-weight-a", "campaign-experiment-weight-b",
        "campaign-experiment-weight-holdout"].forEach(function (id) {
        var input = document.getElementById(id);
        if (input) input.addEventListener("input", function () { self.definitionChanged(); });
      });
      ["campaign-experiment-subject-b", "campaign-experiment-body-b",
        "campaign-experiment-metric", "campaign-experiment-window"].forEach(function (id) {
        var input = document.getElementById(id);
        if (input) input.addEventListener("change", function () { self.definitionChanged(); });
      });
      var refresh = document.getElementById("campaign-experiment-refresh");
      if (refresh) refresh.addEventListener("click", function () { self.refresh(); });
      window.CampStudio.events.on("content-changed", function () { self.definitionChanged(); });
      window.CampStudio.events.on("subject-changed", function () { self.definitionChanged(); });
      window.CampStudio.events.on("audience-changed", function () {
        if (!self.enabled) return;
        if (self.plan && self.plan.definition.list === self.listId()) { self.recheckPlan(); return; }
        self.refresh();
      });
    },

    listId: function () {
      var audience = window.CampStudio.audience;
      return String((audience && audience.selected) || "");
    },

    variantA: function () {
      var subject = document.getElementById("campaign-subject");
      var editor = window.CampStudio.editor;
      var body = editor && typeof editor.getContent === "function"
        ? editor.getContent()
        : ((window.CampStudio.state && window.CampStudio.state.content) || "");
      return { subject: subject ? String(subject.value || "") : "", body: String(body || "") };
    },

    definition: function () {
      return {
        listId: this.listId(),
        weights: {
          a: numberValue("campaign-experiment-weight-a", this.weights.a),
          b: numberValue("campaign-experiment-weight-b", this.weights.b),
          holdout: numberValue("campaign-experiment-weight-holdout", this.weights.holdout)
        },
        variants: { a: this.variantA(), b: this.variantB },
        metric: {
          event: valueOf("campaign-experiment-metric") || this.metric.event,
          windowHours: numberValue("campaign-experiment-window", this.metric.windowHours)
        }
      };
    },

    currentVersion: function () {
      return window.CampStudio.experiment.versionOf(this.definition());
    },

    syncInputs: function () {
      if (!document.getElementById("campaign-experiment")) return;
      this.enabled = !!(document.getElementById("campaign-experiment-enabled") || {}).checked;
      this.weights = this.definition().weights;
      this.variantB = {
        subject: valueOf("campaign-experiment-subject-b"),
        body: valueOf("campaign-experiment-body-b")
      };
      this.metric = this.definition().metric;
    },

    definitionChanged: function () {
      this.syncInputs();
      if (!this.enabled) { this.planState = "off"; this.render(); return; }
      var check = window.CampStudio.experiment.validateWeights(this.weights);
      if (!check.ok) { this.planState = "weights"; this.render(); return; }
      if (this.plan && this.plan.version !== this.currentVersion()) {
        this.planState = "stale";
        this.outcomes = null;
        this.comparison = null;
      } else if (!this.plan && this.planState !== "loading") this.planState = "idle";
      this.render();
    },

    refresh: function () {
      var self = this;
      this.syncInputs();
      if (!this.enabled) { this.plan = null; this.planState = "off"; this.render(); return; }
      var check = window.CampStudio.experiment.validateWeights(this.weights);
      if (!check.ok) { this.planState = "weights"; this.render(); return; }
      var listId = this.listId();
      if (!listId) { this.plan = null; this.planState = "needs-list"; this.render(); return; }
      if (this.planState === "loading" && this.loadingList === listId) return;
      var request = ++this.requestId;
      this.loadingList = listId;
      this.planState = "loading";
      this.render();
      this.loadMembers(listId).then(function (snapshot) {
        if (request !== self.requestId || listId !== self.listId()) return;
        var previous = self.plan;
        var plan = window.CampStudio.experiment.buildPlan({
          ids: snapshot.ids,
          excluded: snapshot.excluded,
          listId: listId,
          weights: self.weights,
          variants: { a: self.variantA(), b: self.variantB },
          metric: self.metric
        });
        if (previous && previous.version !== plan.version) {
          self.outcomes = null;
          self.comparison = null;
        }
        self.plan = plan;
        self.planState = "ready";
        self.recheckPlan();
      }).catch(function (error) {
        if (request !== self.requestId) return;
        self.plan = null;
        self.planState = error && (error.status === 401 || error.status === 403) ? "denied" : "unavailable";
        self.render();
        console.error("Campaign experiment members:", error);
      });
    },

    recheckPlan: function () {
      if (!this.plan) { this.recheck = null; return; }
      var preview = window.CampStudio.audience && window.CampStudio.audience.preview;
      this.recheck = window.CampStudio.experiment.recheckEligible(
        this.plan.eligible,
        preview && preview.matched_count
      );
      this.render();
    },

    loadMembers: function (listId) {
      var headers = typeof window.CampStudio.authHeaders === "function"
        ? window.CampStudio.authHeaders() : {};
      return fetch("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", { headers: headers })
        .then(function (response) {
          if (!response.ok) {
            var failure = new Error("List membership failed: " + response.status);
            failure.status = response.status;
            throw failure;
          }
          return response.json();
        })
        .then(function (data) {
          var members = Array.isArray(data && data.members) ? data.members : [];
          var ids = [];
          var excluded = 0;
          var eligibility = {};
          // Duplicate memberships and reordered rows must not change the
          // denominator: a contact counts once and stays eligible if any row
          // says it is subscribed (#4100).
          members.forEach(function (member) {
            if (!member || !member.id) return;
            var id = String(member.id);
            eligibility[id] = eligibility[id] === true || member.subscribed !== false;
          });
          Object.keys(eligibility).forEach(function (id) {
            if (eligibility[id]) ids.push(id);
            else excluded += 1;
          });
          return { ids: ids, excluded: excluded, unique: Number(data && data.unique_count) || members.length };
        });
    },

    openFromCampaign: function (campaign) {
      var saved = campaign && campaign.metrics ? campaign.metrics.experiment : null;
      var defaults = window.CampStudio.experiment.defaults;
      var weights = (saved && saved.weights) || defaults.weights;
      var metric = (saved && saved.metric) || {};
      this.requestId += 1;
      this.enabled = !!(saved && saved.enabled);
      this.weights = {
        a: Number(weights.a) || defaults.weights.a,
        b: Number(weights.b) || defaults.weights.b,
        holdout: Number(weights.holdout) || defaults.weights.holdout
      };
      this.variantB = {
        subject: String((saved && saved.variant_b && saved.variant_b.subject) || ""),
        body: String((saved && saved.variant_b && saved.variant_b.body) || "")
      };
      this.metric = {
        event: String(metric.event || defaults.metric),
        windowHours: Number(metric.window_hours) || defaults.windowHours
      };
      this.reviewedVersion = String((saved && saved.reviewed_version) || "");
      this.reviewedRoster = String((saved && saved.roster_hash) || "");
      this.loadedCampaignId = campaign && campaign.id ? String(campaign.id) : "";
      this.outcomes = (saved && saved.outcomes) || null;
      this.plan = null;
      this.recheck = null;
      this.comparison = null;
      this.planState = this.enabled ? "idle" : "off";
      this.render();
      if (this.outcomes) this.setOutcomes(this.outcomes);
      if (this.enabled) this.refresh();
    },

    reset: function () {
      var defaults = window.CampStudio.experiment.defaults;
      this.requestId += 1;
      this.enabled = false;
      this.weights = { a: defaults.weights.a, b: defaults.weights.b, holdout: defaults.weights.holdout };
      this.variantB = { subject: "", body: "" };
      this.metric = { event: defaults.metric, windowHours: defaults.windowHours };
      this.plan = null;
      this.planState = "off";
      this.recheck = null;
      this.outcomes = null;
      this.comparison = null;
      this.reviewedVersion = "";
      this.reviewedRoster = "";
      this.loadedCampaignId = "";
      this.render();
    },

    setOutcomes: function (outcomes) {
      this.outcomes = outcomes || null;
      this.comparison = this.plan && this.outcomes
        ? window.CampStudio.experiment.compare(this.plan, this.outcomes)
        : null;
      this.render();
    },

    collect: function () {
      this.syncInputs();
      if (!this.enabled) return { enabled: false };
      var plan = this.plan;
      return {
        enabled: true,
        version: plan ? plan.version : this.currentVersion(),
        reviewed_version: plan ? plan.version : this.reviewedVersion,
        roster_hash: plan ? plan.roster_hash : "",
        weights: { a: this.weights.a, b: this.weights.b, holdout: this.weights.holdout },
        variant_b: { subject: this.variantB.subject, body: this.variantB.body },
        metric: { event: this.metric.event, window_hours: this.metric.windowHours },
        allocation: plan ? {
          eligible: plan.eligible,
          excluded: plan.excluded,
          counts: { a: plan.counts.a, b: plan.counts.b, holdout: plan.counts.holdout },
          remainder_rule: plan.remainder_rule
        } : null,
        outcomes: this.outcomes || null
      };
    },

    validate: function () {
      this.syncInputs();
      var problems = [];
      if (!this.enabled) return { ok: true, problems: problems };
      var check = window.CampStudio.experiment.validateWeights(this.weights);
      if (!check.ok) {
        problems.push(t("campaigns-experiment-status-weights",
          "Weights must add up to 100 with all three groups above zero."));
      }
      if (!this.variantB.subject.trim() && !this.variantB.body.trim()) {
        problems.push(t("campaigns-experiment-status-variant",
          "Add variant B content before saving the experiment."));
      }
      if (!this.plan) {
        problems.push(t("campaigns-experiment-status-refresh", "Refresh the A/B preview before saving."));
      } else if (this.plan.version !== this.currentVersion()) {
        problems.push(t("campaigns-experiment-status-stale",
          "A variant, weight or metric changed. Refresh the preview to re-allocate."));
      } else if (this.recheck && !this.recheck.ok) {
        problems.push(t("campaigns-experiment-status-drift",
          "The frozen list has {frozen} eligible contacts but the live preview has {preview}. Refresh the list before allocating.",
          { frozen: this.recheck.frozen, preview: this.recheck.preview }));
      }
      return { ok: problems.length === 0, problems: problems };
    },

    blocksPublish: function () {
      this.syncInputs();
      if (!this.enabled) return false;
      if (!this.plan || this.plan.version !== this.currentVersion()) return true;
      if (this.recheck && !this.recheck.ok) return true;
      if (this.reviewedRoster && this.plan.roster_hash !== this.reviewedRoster) return true;
      return !!(this.reviewedVersion && this.plan.version !== this.reviewedVersion);
    },

    publishMessage: function () {
      var check = this.validate();
      return check.problems.length
        ? check.problems[0]
        : t("campaigns-experiment-blocked-publish",
          "The A/B plan is not current. Refresh the preview and save the campaign before publishing.");
    }
  };
})();
