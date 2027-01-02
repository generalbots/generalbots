"use strict";

// #4577 — Campaign Studio destination publishing through the shared
// provider-neutral UI client: capabilities/connections, idempotent outbox
// enqueue, per-destination receipts and retry-only-failed. The legacy
// recipient-list fan-out in doPublish stays untouched for email/WhatsApp.

(function () {
    var studio = window.CampStudio = window.CampStudio || {};

    function campaignFor(id) {
        var campaigns = studio.state && Array.isArray(studio.state.campaigns) ? studio.state.campaigns : [];
        return campaigns.find(function (campaign) {
            return String(campaign.id) === String(id);
        }) || null;
    }

    function stripHtml(html) {
        if (!html) return "";
        var holder = document.createElement("div");
        holder.innerHTML = String(html);
        return String(holder.textContent || "").replace(/\s+/g, " ").trim();
    }

    function captionFor(campaign) {
        if (!campaign || !campaign.metrics) return "";
        var subject = stripHtml(campaign.metrics.subject || "");
        var body = stripHtml(campaign.metrics.body || "");
        var combined = subject && body && subject !== body ? subject + "\n\n" + body : (subject || body);
        return combined || String(campaign.name || "");
    }

    function imageUrlFor(campaign) {
        var images = campaign && campaign.metrics ? campaign.metrics.images : null;
        if (!images || typeof images !== "object") return "";
        var candidates = [];
        Object.keys(images).forEach(function (channel) {
            var value = images[channel];
            if (Array.isArray(value)) candidates = candidates.concat(value);
            else if (typeof value === "string") candidates.push(value);
            else if (value && typeof value === "object") {
                if (typeof value.url === "string") candidates.push(value.url);
                if (Array.isArray(value.urls)) candidates = candidates.concat(value.urls);
            }
        });
        return candidates.find(function (url) {
            return typeof url === "string" && /^https?:\/\//.test(url.trim());
        }) || "";
    }

    function mediaKindFor(campaign) {
        return imageUrlFor(campaign) ? "image" : "text";
    }

    function ensureSection() {
        var dialog = document.getElementById("studio-publish-dialog");
        if (!dialog) return null;
        var existing = document.getElementById("studio-publish-destinations");
        if (existing) return existing;
        var content = dialog.querySelector(".xrm-modal-content");
        if (!content) return null;
        var actions = content.querySelector(".xrm-form-actions");
        var section = document.createElement("section");
        section.id = "studio-publish-destinations";
        section.className = "studio-publishing-destinations gb-publishing-panel";
        if (actions) content.insertBefore(section, actions);
        else content.appendChild(section);
        return section;
    }

    var controller = null;
    // Keep destination choices while the publish modal is closed. The shared
    // controller resets its selection during prepare(), so scope the snapshot
    // here by campaign to avoid carrying choices to a different campaign.
    var selectionByCampaign = Object.create(null);

    function campaignKey(sourceId) {
        return String(sourceId == null ? "" : sourceId).trim();
    }

    function rememberSelection(sourceId) {
        var key = campaignKey(sourceId);
        if (!key || !controller || controller.state.sourceId !== key) return;
        if (controller.state.botId) {
            selectionByCampaign[controller.state.botId + ":" + key] = Object.assign({}, controller.state.selection || {});
        }
    }

    if (window.GBPublishing) {
        controller = window.GBPublishing.create({
            prefix: "campaigns-publishing",
            sourceKind: "campaign",
            statusId: "studio-publishing-status",
            authHeaders: function (headers) {
                return studio.authHeaders ? studio.authHeaders(headers) : headers;
            },
            getContent: function () {
                var campaign = campaignFor(controller.state.sourceId);
                return {
                    media_kind: mediaKindFor(campaign),
                    asset_url: imageUrlFor(campaign) || null,
                    caption: captionFor(campaign) || null,
                    link: null,
                    metadata: { campaign_id: String(controller.state.sourceId || "") }
                };
            },
            mediaKind: function () {
                return mediaKindFor(campaignFor(controller.state.sourceId));
            }
        });
        studio.publishing = controller.state;
        studio.publishingController = controller;
    } else {
        studio.publishing = { botId: "", capabilities: null, connections: [], receipts: [], localErrors: {} };
    }

    async function preparePublishing(sourceId) {
        var section = ensureSection();
        if (!section || !controller) return;
        rememberSelection(controller.state.sourceId);
        var key = decodeURIComponent(campaignKey(sourceId));
        controller.mount(section);
        await controller.prepare(key);
        if (controller.state.botId && controller.state.sourceId === key) {
            controller.state.selection = Object.assign({}, selectionByCampaign[controller.state.botId + ":" + key] || {});
            controller.render();
        }
    }

    var actions = studio.actions || (studio.actions = {});
    var originalOpen = actions.openPublish;
    if (typeof originalOpen === "function") {
        actions.openPublish = async function (id) {
            var result = await originalOpen.apply(this, arguments);
            await preparePublishing(id);
            return result;
        };
    }
    studio.publishingController = controller;
    window.campaignsPreparePublishing = preparePublishing;
})();
