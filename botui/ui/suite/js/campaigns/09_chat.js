"use strict";

/* #3474 — contextual Chat handoff for a campaign.
   Only the revision, status and aggregate audience counts travel; recipient
   addresses never do, and nothing is sent from here. */

window.CampStudio = window.CampStudio || {};

window.CampStudio.chat = {
  mounted: false,
  bound: false,
  controller: null,
  campaign: null,

  t: function (key, fallback, params) {
    return typeof window.campaignsT === "function"
      ? window.campaignsT(key, fallback, params)
      : fallback;
  },

  mount: function () {
    var form = document.getElementById("campaign-form");
    if (!form || this.mounted) return;
    var host = document.createElement("div");
    host.id = "campaign-chat-context";
    var actions = form.querySelector(".xrm-form-actions");
    if (actions) form.insertBefore(host, actions);
    else form.appendChild(host);
    if (window.GBEntityChat && typeof window.GBEntityChat.attach === "function") {
      this.controller = window.GBEntityChat.attach(host, {
        id: "campaign",
        entity: { type: "campaign", id: "", name: "" },
        context: "",
        question: this.t("campaigns-chat-question",
          "Explain exclusions and suggest a clearer subject.")
      });
    }
    this.mounted = true;
  },

  context: function () {
    var campaign = this.campaign;
    if (!campaign || !campaign.id) {
      return this.t("campaigns-chat-save-first",
        "Save the campaign once so Chat receives a revision reference.");
    }
    var audience = window.CampStudio.audience || {};
    var preview = audience.preview || {};
    var parts = [
      this.t("campaigns-chat-campaign", "Campaign") + " " + (campaign.name || campaign.id) +
        " (" + campaign.id + ")",
      this.t("label-status", "Status") + " " + (campaign.status || "draft"),
      this.t("campaigns-col-approval", "Approval") + " " + (campaign.approval || "none")
    ];
    if (preview.matched_count !== undefined) {
      parts.push(this.t("campaigns-chat-audience",
        "Audience {eligible} eligible, {excluded} excluded by consent.", {
        eligible: preview.matched_count || 0,
        excluded: preview.suppressed_count || 0
      }));
    }
    return parts.join(" · ");
  },

  update: function (campaign) {
    if (campaign) this.campaign = campaign;
    if (!this.controller) return;
    var current = this.campaign || {};
    var context = this.context();
    this.controller.update({
      entity: {
        type: "campaign",
        id: current.id || "",
        name: current.name || ""
      },
      context: current.id ? context : "",
      question: this.t("campaigns-chat-question",
        "Explain exclusions and suggest a clearer subject.")
    });
  },

  init: function () {
    var self = this;
    this.mount();
    if (this.bound) return;
    this.bound = true;
    window.CampStudio.events.on("campaign-context", function (campaign) {
      self.update(campaign);
    });
    window.CampStudio.events.on("audience-changed", function () {
      self.update();
    });
    window.CampStudio.events.on("content-changed", function () {
      self.update();
    });
  }
};
