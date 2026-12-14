"use strict";

/*
 * #3614 — draft capture for the shared template editor. Campaigns asks this
 * module to suspend the open editor when its Templates view closes, and hands
 * the snapshot back to resume the same selection and unsaved fields later.
 * The return link names the campaign that sent the person here and the pinned
 * template revision it still sends, so focusing that row never loses the draft.
 */
(function (window) {
    if (window.GBTemplatesEditorDraft) return;

    function create(host) {
        var t = host.t;
        var deps = host.deps;
        var state = host.state;
        var campaign = null;

        function campaignFor(row) {
            if (!row) return campaign;
            return {
                id: row.campaign_id || row.id || (campaign && campaign.id) || null,
                name: row.name || (campaign && campaign.name) || "",
                status: row.status || (campaign && campaign.status) || null,
                pinnedVersion: row.pinned_version || row.pinnedVersion || null,
            };
        }

        function snapshot() {
            var modal = host.modal();
            if (!modal) return null;
            var current = host.current() || {};
            var templateId = current.id || current.template_id || state.editingId || null;
            var savedCampaign = campaign ? {
                id: campaign.id || null,
                name: campaign.name || "",
                status: campaign.status || null,
                pinnedVersion: campaign.pinnedVersion || null,
            } : null;
            return {
                templateId: templateId,
                template: {
                    id: templateId,
                    name: host.field("name").value,
                    channel: host.channel(),
                    subject: host.field("subject").value,
                    body: host.field("body").value,
                    ai_prompt: host.field("ai").value,
                    updated_at: current.updated_at || null,
                    created_at: current.created_at || null,
                },
                revision: current.updated_at || current.created_at || null,
                loadedHash: state.loadedHash,
                contentHash: host.contentHash(),
                dirty: host.contentHash() !== state.loadedHash,
                campaign: savedCampaign,
                capturedAt: new Date().toISOString(),
            };
        }

        function updateBackControl() {
            var modal = host.modal();
            var button = modal && modal.querySelector('[data-role="back-to-campaign"]');
            if (!button) return;
            button.hidden = !campaign;
            if (!campaign) return;
            var label = t("templates-impact-back-to-campaign", "Back to campaign");
            button.textContent = label;
            if (campaign.id) button.setAttribute("data-campaign-id", String(campaign.id));
            button.title = campaign.pinnedVersion
                ? label + " — " + t("templates-impact-pinned", "Pinned content {version}", {
                    version: campaign.pinnedVersion,
                })
                : label;
        }

        /* Restore the selection and unsaved fields captured by Campaigns when
           the Templates view closed. The stored hash keeps "Unsaved changes"
           honest even though the catalog row still holds the old content. */
        function resume(snap) {
            if (!snap || !snap.template) return false;
            var saved = snap.template;
            var id = snap.templateId || saved.id || null;
            host.open({
                id: id,
                template_id: id,
                name: saved.name || "",
                channel: saved.channel || "email",
                subject: saved.subject || "",
                body: saved.body || "",
                ai_prompt: saved.ai_prompt || "",
                updated_at: saved.updated_at || null,
                created_at: saved.created_at || null,
            }, {
                loadedHash: snap.loadedHash,
                campaign: snap.campaign || null,
            });
            return true;
        }

        function suspend() {
            var modal = host.modal();
            if (!modal || modal.style.display === "none") return null;
            var snap = snapshot();
            if (snap && typeof deps.onSuspend === "function") deps.onSuspend(snap);
            modal.style.display = "none";
            return snap;
        }

        function returnToCampaign(row) {
            campaign = campaignFor(row);
            var snap = snapshot();
            if (typeof deps.onBackToCampaign === "function") {
                deps.onBackToCampaign(row || campaign, snap);
            } else if (snap && typeof deps.onSuspend === "function") {
                deps.onSuspend(snap);
            }
            host.hide();
            return snap;
        }

        return {
            campaign: function () { return campaign; },
            reset: function (value) { campaign = value || null; },
            snapshot: snapshot,
            suspend: suspend,
            resume: resume,
            returnToCampaign: returnToCampaign,
            updateBackControl: updateBackControl,
        };
    }

    window.GBTemplatesEditorDraft = { create: create };
})(window);
