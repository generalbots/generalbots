"use strict";

window.CampStudio = window.CampStudio || {};

function campaignsT(key, fallback, params) {
  var text = typeof window.gbT === "function"
    ? window.gbT(key, fallback, params)
    : fallback;
  Object.keys(params || {}).forEach(function (name) {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

function campaignsIsValidEmail(raw) {
  var value = String(raw == null ? "" : raw).trim();
  if (!value || value.length > 255 || /[\s\u0000-\u001f\u007f]/.test(value)) return false;
  if (value.split("@").length !== 2) return false;
  var at = value.indexOf("@");
  var local = value.slice(0, at);
  var domain = value.slice(at + 1);
  if (!local || !domain || local.length > 64) return false;
  if (/^\.|\.$|\.\./.test(local) || !/^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+$/.test(local)) return false;
  if (!domain.includes(".") || /^\.|\.$|\.\./.test(domain) ||
      !/^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$/.test(domain)) return false;
  return domain.split(".").every(function (part) {
    return part && part.charAt(0) !== "-" && part.charAt(part.length - 1) !== "-";
  });
}

function campaignsParseEmails(raw) {
  var tokens = String(raw == null ? "" : raw)
    .split(/[\s,;]+/)
    .map(function (value) { return value.trim(); })
    .filter(function (value) { return value.length > 0; });
  var emails = [];
  var invalid = [];
  tokens.forEach(function (token) {
    if (campaignsIsValidEmail(token)) emails.push(token);
    else invalid.push(token);
  });
  return { emails: emails, invalid: invalid };
}

/* Inline guidance replaces blocking browser alerts inside the workspace. */
function campaignsModalStatus(message, isError) {
  var form = document.getElementById("campaign-form");
  if (!form) return;
  var el = document.getElementById("campaign-modal-status");
  if (!el) {
    el = document.createElement("p");
    el.id = "campaign-modal-status";
    el.className = "studio-modal-status";
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "polite");
    var actions = form.querySelector(".xrm-form-actions");
    if (actions) form.insertBefore(el, actions);
    else form.appendChild(el);
  }
  el.textContent = message || "";
  el.classList.toggle("is-error", !!isError);
}

function campaignsNotify(message, isError) {
  var el = document.getElementById("campaigns-status");
  if (el) {
    el.textContent = message || "";
    el.classList.toggle("is-error", !!isError);
  }
  if (isError && window.GBToasts && typeof window.GBToasts.show === "function") {
    window.GBToasts.show(campaignsT("campaigns-title", "Campaign Studio"), message, "error");
  }
}

/* The modal helper ships with the desktop shell, but Campaigns is also served
   as a standalone fragment. Keep confirmation/prompt available in both. */
function campaignsPrompt(message, defaultValue, options) {
  if (window.GBModal && typeof window.GBModal.prompt === "function") {
    if (options && typeof options === "object") {
      return window.GBModal.prompt(message, Object.assign({ defaultValue: defaultValue || "" }, options));
    }
    return window.GBModal.prompt(message, defaultValue || "");
  }
  if (typeof window.prompt === "function") {
    return Promise.resolve(window.prompt(message, defaultValue || ""));
  }
  return Promise.resolve(null);
}

function campaignsConfirm(message, onYes) {
  if (window.GBModal && typeof window.GBModal.confirm === "function") {
    return window.GBModal.confirm(message, onYes);
  }
  var accepted = typeof window.confirm === "function" ? window.confirm(message) : false;
  if (accepted && typeof onYes === "function") return Promise.resolve(onYes());
  return Promise.resolve(accepted);
}

/* #3363 — one key per logical publish. The server stores the result under it
   so a retry returns the first outcome instead of fanning out again. */
var campaignsPublishKeySeq = 0;
function campaignsPublishKey() {
  try {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      return window.crypto.randomUUID();
    }
  } catch (e) {
    console.error("CampStudio publish key:", e);
  }
  campaignsPublishKeySeq += 1;
  return "pk-" + Date.now().toString(36) + "-" + campaignsPublishKeySeq + "-" +
    Math.random().toString(36).slice(2, 10);
}

window.CampStudio.actions = {

  showModal(id) {
    var self = this, st = window.CampStudio.state;
    var modal = document.getElementById("campaign-modal");
    if (!modal) return;
    var requestSeq = this.editRequestSeq = (this.editRequestSeq || 0) + 1;
    this.lastFocus = document.activeElement;
    var title = document.getElementById("campaign-modal-title");
    st.editingId = id || null;
    st.templateId = null;
    if (title) {
      title.textContent = id
        ? campaignsT("campaigns-edit-title", "Edit Campaign")
        : campaignsT("campaigns-create-title", "Create Campaign");
    }
    modal.style.display = "flex";
    document.body.style.overflow = "hidden";
    campaignsModalStatus("");
    if (window.CampStudio.audience) window.CampStudio.audience.mount();
    if (window.CampStudio.experimentUi) window.CampStudio.experimentUi.mount();
    if (window.CampStudio.chat) window.CampStudio.chat.init();

    if (id) {
      window.CampStudio.api.get(decodeURIComponent(id)).then(function (c) {
        if (requestSeq !== self.editRequestSeq) return;
        var nameInput = document.getElementById("campaign-name");
        var channelSelect = document.getElementById("campaign-channel");
        var budgetInput = document.getElementById("campaign-budget");
        var scheduleInput = document.getElementById("campaign-schedule");
        var subjectInput = document.getElementById("campaign-subject");
        var metrics = c.metrics || {};
        if (nameInput) nameInput.value = c.name || "";
        if (channelSelect) { channelSelect.value = c.campaign_type || c.channel || "email"; st.channel = channelSelect.value; }
        if (budgetInput) budgetInput.value = c.budget || "";
        if (scheduleInput) scheduleInput.value = c.scheduled_at && c.scheduled_at.length > 16 ? c.scheduled_at.slice(0, 16) : (c.starts_at && c.starts_at.length > 16 ? c.starts_at.slice(0, 16) : "");
        if (subjectInput) subjectInput.value = metrics.subject || "";
        st.templateId = metrics.template_id || null;
        window.CampStudio.editor.setContent(metrics.body || "");
        window.CampStudio.state.channelImages = {};
        if (metrics.images && typeof metrics.images === "object") {
          Object.keys(metrics.images).forEach(function (ch) {
            if (Array.isArray(metrics.images[ch])) {
              window.CampStudio.state.channelImages[ch] = metrics.images[ch].slice();
            }
          });
        }
        window.CampStudio.events.emit("channel-changed", st.channel);
        if (window.CampStudio.audience) window.CampStudio.audience.openFromCampaign(c);
        if (window.CampStudio.experimentUi) window.CampStudio.experimentUi.openFromCampaign(c);
        if (window.CampStudio.chat) {
          window.CampStudio.chat.update({
            id: c.id, name: c.name, status: c.status || "draft",
            approval: (metrics.approval && metrics.approval.state) || "none"
          });
        }
      }).catch(function (err) {
        if (requestSeq !== self.editRequestSeq) return;
        console.error("Failed to load campaign for edit:", err);
        campaignsModalStatus(campaignsT("campaigns-load-failed",
          "This campaign could not be loaded. The draft is unchanged."), true);
      });
    } else {
      var form = document.getElementById("campaign-form");
      if (form) form.reset();
      window.CampStudio.editor.setContent("");
      window.CampStudio.state.channelImages = {};
      st.channel = "email";
      var ch = document.getElementById("campaign-channel");
      if (ch) ch.value = "email";
      window.CampStudio.events.emit("channel-changed", "email");
      if (window.CampStudio.audience) window.CampStudio.audience.openFromCampaign(null);
      if (window.CampStudio.experimentUi) window.CampStudio.experimentUi.openFromCampaign(null);
      if (window.CampStudio.chat) window.CampStudio.chat.update(null);
    }
  },

  hideModal() {
    this.editRequestSeq = (this.editRequestSeq || 0) + 1;
    var modal = document.getElementById("campaign-modal");
    if (!modal) return;
    modal.style.display = "none";
    document.body.style.overflow = "";
    var form = document.getElementById("campaign-form");
    if (form) form.reset();
    window.CampStudio.state.editingId = null;
    window.CampStudio.state.templateId = null;
    campaignsModalStatus("");
    if (window.CampStudio.audience) {
      window.CampStudio.audience.approvalState = "none";
      window.CampStudio.audience.approvalStale = false;
      window.CampStudio.audience.preview = null;
      window.CampStudio.audience.previewState = "idle";
      window.CampStudio.audience.selected = "";
    }
    if (window.CampStudio.experimentUi) window.CampStudio.experimentUi.reset();
    if (window.CampStudio.chat) window.CampStudio.chat.update(null);
    if (this.lastFocus && typeof this.lastFocus.focus === "function") {
      this.lastFocus.focus({ preventScroll: true });
    }
    this.lastFocus = null;
  },

  async save(e) {
    if (e) e.preventDefault();
    var st = window.CampStudio.state;
    var name = document.getElementById("campaign-name").value.trim();
    var channel = document.getElementById("campaign-channel").value;
    var budget = document.getElementById("campaign-budget").value;
    var scheduled = document.getElementById("campaign-schedule").value;
    var subject = document.getElementById("campaign-subject").value.trim();
    var body = window.CampStudio.editor.getContent();
    var audience = window.CampStudio.audience;

    if (!name) {
      campaignsModalStatus(campaignsT("campaigns-validation-name",
        "Give the campaign a name before saving."), true);
      document.getElementById("campaign-name").focus();
      return;
    }
    if (scheduled) {
      var check = audience ? audience.validate() : { ok: true, problems: [] };
      if (!check.ok) {
        campaignsModalStatus(check.problems.join(" "), true);
        document.getElementById("campaign-schedule").focus();
        return;
      }
    }

    // #4100 — a plan that was never previewed (or whose versions/roster moved)
    // must not be saved as if it had been reviewed. The split is only a plan:
    // nothing is published from this validation.
    var experimentUi = window.CampStudio.experimentUi;
    if (experimentUi) {
      var experimentCheck = experimentUi.validate();
      if (!experimentCheck.ok) {
        campaignsModalStatus(experimentCheck.problems.join(" "), true);
        return;
      }
    }

    var payload = {
      name: name,
      campaign_type: channel,
      metrics: { subject: subject, body: body },
    };
    if (experimentUi) payload.metrics.experiment = experimentUi.collect();
    if (st.channelImages) payload.metrics.images = st.channelImages;
    if (st.templateId) payload.metrics.template_id = st.templateId;
    if (audience && audience.selected) payload.metrics.list_id = audience.selected;
    if (audience && audience.preview) {
      var frequencyPreview = audience.frequency;
      payload.metrics.audience = {
        eligible: frequencyPreview ? frequencyPreview.eligible_count || 0
          : audience.preview.matched_count || 0,
        excluded: audience.preview.suppressed_count || 0
      };
      if (frequencyPreview) {
        payload.metrics.audience.held = frequencyPreview.held_count || 0;
      }
    }
    // #4099 — keep the policy that produced the preview; no slot is consumed.
    if (window.CampStudio.frequency && window.CampStudio.frequency.enabled()) {
      payload.metrics.frequency = window.CampStudio.frequency.policy();
    }
    if (budget) payload.budget = parseFloat(budget);
    if (scheduled) {
      var d = new Date(scheduled);
      payload.scheduled_at = d.toISOString();
    }

    campaignsModalStatus(campaignsT("campaigns-saving", "Saving…"));
    try {
      if (st.editingId) {
        await window.CampStudio.api.update(decodeURIComponent(st.editingId), payload);
      } else {
        await window.CampStudio.api.create(payload);
      }
      this.hideModal();
      window.CampStudio.monitor.load();
    } catch (err) {
      campaignsModalStatus(campaignsT("campaigns-save-failed",
        "Could not save this campaign: {message}. Your draft is still here.",
        { message: err.message }), true);
    }
  },

  run(id) {
    campaignsConfirm(campaignsT("campaigns-run-confirm", "Run this campaign now?"),
      function () { this.runConfirmed(id); }.bind(this));
  },

  async runConfirmed(id) {
    try {
      await window.CampStudio.api.update(decodeURIComponent(id), { status: "running" });
      campaignsModalStatus(campaignsT("campaigns-run-started", "Campaign is now running."));
      window.CampStudio.monitor.load();
    } catch (err) {
      campaignsModalStatus(campaignsT("campaigns-run-failed",
        "Could not start this campaign: {message}.", { message: err.message }), true);
    }
  },

  async openPublish(id) {
    var st = window.CampStudio.state;
    st.publishingId = id || null;
    var dialog = document.getElementById("studio-publish-dialog");
    var listSel = document.getElementById("studio-publish-list");
    var desc = document.getElementById("studio-publish-desc");
    if (!dialog || !listSel) return;

    try {
      var lists = await window.CampStudio.api.lists();
      listSel.innerHTML = lists.map(function (l) {
        return '<option value="' + l.id + '">' + escapeHtml(l.name) + " (" + (l.member_count || l.contact_count || 0) + ")</option>";
      }).join("") || '<option value="">' + escapeHtml(campaignsT("campaigns-no-lists", "No lists")) + "</option>";
    } catch (err) {
      listSel.innerHTML = '<option value="">' + escapeHtml(campaignsT("campaigns-lists-error", "Lists unavailable")) + "</option>";
      console.error("openPublish lists error:", err);
    }

    var campaign = st.campaigns.find(function (c) { return c.id === decodeURIComponent(id); });
    var savedList = campaign && campaign.metrics && campaign.metrics.list_id;
    if (savedList) listSel.value = savedList;
    var channel = campaign ? (campaign.campaign_type || campaign.channel || "email") : "email";
    if (desc) desc.textContent = campaignsT("campaigns-publish-desc",
      "Fan-out of {name} ({channel}). Test and live delivery stay separate.",
      { name: campaign ? campaign.name : "campaign", channel: channel });

    var chk = document.querySelectorAll('[data-publish-channel]');
    if (channel === "multi") {
      chk.forEach(function (x) { x.checked = true; });
    } else {
      chk.forEach(function (x) { x.checked = x.dataset.publishChannel === channel; });
    }

    var ack = document.getElementById("studio-publish-live-ack");
    if (ack) ack.checked = false;
    var publishStatus = document.getElementById("studio-publish-status");
    if (publishStatus) { publishStatus.style.display = "none"; publishStatus.textContent = ""; }

    dialog.style.display = "flex";
  },

  closePublish() {
    var dialog = document.getElementById("studio-publish-dialog");
    if (dialog) dialog.style.display = "none";
  },

  async doPublish() {
    var st = window.CampStudio.state;
    var listId = document.getElementById("studio-publish-list").value;
    var status = document.getElementById("studio-publish-status");
    function say(message) {
      if (!status) return;
      status.style.display = "block";
      status.textContent = message;
    }
    if (!listId) { say(campaignsT("campaigns-pick-list", "Pick a recipient list.")); return; }
    var experimentUi = window.CampStudio.experimentUi;
    var campaign = (st.campaigns || []).find(function (c) {
      return c.id === decodeURIComponent(st.publishingId);
    });
    var savedExperiment = campaign && campaign.metrics && campaign.metrics.experiment;
    // #4100 — an experiment-enabled campaign may only publish from a previewed,
    // reviewed plan for that same campaign. A monitor-row publish without the
    // editor loaded would otherwise fan out to the whole list.
    if (savedExperiment && savedExperiment.enabled) {
      var loaded = experimentUi && experimentUi.loadedCampaignId === String(campaign.id);
      if (!loaded || experimentUi.blocksPublish()) {
        say(experimentUi
          ? experimentUi.publishMessage()
          : campaignsT("campaigns-experiment-blocked-publish",
            "The A/B plan is not current. Refresh the preview and save the campaign before publishing."));
        return;
      }
    }
    var channels = [];
    document.querySelectorAll('[data-publish-channel]:checked').forEach(function (x) {
      channels.push(x.dataset.publishChannel);
    });
    if (channels.length === 0) {
      say(campaignsT("campaigns-pick-channel", "Pick at least one channel."));
      return;
    }
    var ack = document.getElementById("studio-publish-live-ack");
    if (ack && !ack.checked) {
      say(campaignsT("campaigns-live-ack-required",
        "Confirm this is a live delivery before publishing."));
      ack.focus();
      return;
    }

    say(campaignsT("campaigns-publishing", "Publishing…"));
    // #3363/#4310 — one key per publish intent: a retry after a failed or
    // lost response reuses it (the server replays the prior result). The
    // fingerprint binds the key to this campaign/list/channel choice, so a
    // deliberately changed publication never inherits a stale key; it rotates
    // only once the server accepted the publish.
    var intentFingerprint = [
      String(st.publishingId),
      String(listId),
      channels.slice().sort().join(","),
    ].join("|");
    if (!st.publishIdempotencyKey || st.publishIntentFingerprint !== intentFingerprint) {
      st.publishIdempotencyKey = campaignsPublishKey();
      st.publishIntentFingerprint = intentFingerprint;
    }
    var idempotencyKey = st.publishIdempotencyKey;
    try {
      var resp = await fetch("/api/xrm/campaigns/" + encodeURIComponent(st.publishingId) + "/publish", {
        method: "POST",
        headers: window.CampStudio.authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({
          list_id: listId,
          channels: channels,
          idempotency_key: idempotencyKey,
        }),
      });
      var data = await resp.json();
      if (!resp.ok) {
        var unavailable = Object.keys(data.channel_errors || {});
        if (unavailable.length) {
          throw new Error(campaignsT(
            "campaigns-published-unavailable",
            "Channel unavailable: {channels}. Nothing was sent on those channels. Configure the delivery transport and try again.",
            { channels: unavailable.join(", ") }
          ));
        }
        throw new Error(data.error || ("Publish failed: " + resp.status));
      }
      if (st.publishIdempotencyKey === idempotencyKey) {
        st.publishIdempotencyKey = null;
        st.publishIntentFingerprint = null;
      }
      if (status) status.style.display = "none";
      this.closePublish();
      var totals = { sent: 0, failed: 0, skipped: 0 };
      Object.keys(data.channels || {}).forEach(function (name) {
        var row = data.channels[name] || {};
        totals.sent += Number(row.sent) || 0;
        totals.failed += Number(row.failed) || 0;
        totals.skipped += Number(row.skipped) || 0;
      });
      var summary = campaignsT(
        "campaigns-published-totals",
        "Published: {sent} sent, {failed} failed, {skipped} skipped across {channels}.",
        { sent: totals.sent, failed: totals.failed, skipped: totals.skipped, channels: channels.join(", ") }
      );
      var failedChannels = Object.keys(data.channel_errors || {});
      if (failedChannels.length) {
        summary += "\n" + campaignsT(
          "campaigns-published-unavailable",
          "Channel unavailable: {channels}. Nothing was sent on those channels. Configure the delivery transport and try again.",
          { channels: failedChannels.join(", ") }
        );
      }
      campaignsNotify(summary);
      window.CampStudio.monitor.load();
    } catch (err) {
      console.error("Publish error:", err);
      if (status) {
        status.style.display = "block";
        status.textContent = campaignsT("campaigns-publish-failed",
          "Publish failed: {error}", { error: err.message });
      }
    }
  },

  requestApproval(id) {
    return this.decideApproval(id, "request");
  },

  async decideApproval(id, action) {
    var pending = this.pendingApprovals || (this.pendingApprovals = new Set());
    if (pending.has(id)) return;
    var row = Array.from(document.querySelectorAll("#studio-monitor-body tr[data-id]"))
      .find(function (item) { return item.dataset.id === id; });
    var cell = row && row.querySelector(".studio-m-recipients");
    var buttons = row ? row.querySelectorAll('[data-monitor-action="request"], [data-monitor-action="approve"], [data-monitor-action="reject"]') : [];
    pending.add(id);
    buttons.forEach(function (button) { button.disabled = true; });
    try {
      var conflict = null;
      try {
        await window.CampStudio.api.approval(decodeURIComponent(id), action,
          action !== "reject" && cell ? cell.dataset.fingerprint : undefined);
      } catch (err) {
        if (err.status !== 409) {
          campaignsNotify(action === "request"
            ? campaignsT("campaigns-failed-request-review", "Failed to request review: {message}", { message: err.message })
            : campaignsT("campaigns-failed-record-approval", "Failed to record approval: {message}", { message: err.message }), true);
          return;
        }
        conflict = err;
      }
      try {
        await window.CampStudio.monitor.load();
      } catch (loadError) {
        campaignsNotify(campaignsT("campaigns-load-failed", "This campaign could not be loaded. The draft is unchanged."), true);
        return;
      }
      if (conflict) {
        var reasons = {
          already_approved: ["campaigns-approval-already", "This campaign is already approved."],
          delivery_started: ["campaigns-approval-delivery", "Delivery has started. Approval can no longer change."],
          not_draft: ["campaigns-approval-draft", "Only drafts can be reviewed."],
          empty_audience: ["campaigns-approval-empty", "No eligible recipients. Check the audience before requesting review."],
          not_pending: ["campaigns-approval-ended", "The review is no longer pending. Check the latest decision."],
          stale_review: ["campaigns-approval-stale", "This revision no longer matches the recorded approval. Request a new review before scheduling."]
        };
        var reason = Object.hasOwn(reasons, conflict.reason) ? reasons[conflict.reason]
          : ["campaigns-approval-changed", "The campaign changed. Check the latest version before trying again."];
        campaignsNotify(campaignsT(reason[0], reason[1]), true);
      } else {
        campaignsNotify(action === "request"
          ? campaignsT("campaigns-review-requested", "Review requested.")
          : campaignsT("campaigns-approval-recorded", "Approval decision recorded."));
      }
    } finally {
      pending.delete(id);
      buttons.forEach(function (button) { button.disabled = false; });
    }
  },

  async controlCampaign(id, action) {
    try {
      await window.CampStudio.api.control(decodeURIComponent(id), action);
      var keys = {
        pause: ["campaigns-paused", "Campaign paused."],
        resume: ["campaigns-resumed", "Campaign resumed."],
        stop: ["campaigns-stopped", "Campaign stopped."]
      };
      var text = keys[action] || ["campaigns-control-done", "Campaign updated."];
      campaignsNotify(campaignsT(text[0], text[1]));
      await window.CampStudio.monitor.load();
    } catch (err) {
      campaignsNotify(campaignsT("campaigns-control-failed",
        "Could not update the campaign: {message}", { message: err.message }), true);
    }
  },

  async addRecipients(id) {
    var input = await campaignsPrompt(
      campaignsT("campaigns-add-recipients-prompt",
        "Add recipient e-mails separated by commas, semicolons or new lines"),
      "",
      {
        multiline: true,
        title: campaignsT("campaigns-add-recipients", "Add recipients"),
        confirmLabel: campaignsT("campaigns-add-recipients", "Add recipients")
      }
    );
    if (input == null) return;
    var parsed = campaignsParseEmails(input);
    if (!parsed.emails.length) {
      campaignsNotify(campaignsT("campaigns-add-recipients-empty",
        "Enter at least one e-mail address."), true);
      return;
    }
    if (parsed.invalid.length) {
      var shown = parsed.invalid.slice(0, 5).join(", ");
      if (parsed.invalid.length > 5) shown += "…";
      campaignsNotify(campaignsT("campaigns-add-recipients-invalid",
        "These e-mail addresses are not valid: {list}", { list: shown }), true);
      return;
    }
    try {
      var result = await window.CampStudio.api.addRecipients(decodeURIComponent(id), { emails: parsed.emails });
      campaignsNotify(campaignsT("campaigns-recipients-added",
        "Added {added} recipients; {skipped} duplicates skipped.",
        { added: result.added || 0, skipped: result.skipped || 0 }));
      await window.CampStudio.monitor.load();
    } catch (err) {
      campaignsNotify(campaignsT("campaigns-add-recipients-failed",
        "Could not add recipients: {message}", { message: err.message }), true);
    }
  },

  async downloadEml(id) {
    try {
      var blob = await window.CampStudio.api.eml(decodeURIComponent(id));
      var url = URL.createObjectURL(blob);
      var link = document.createElement("a");
      link.href = url;
      link.download = "campaign-" + decodeURIComponent(id) + ".eml";
      document.body.appendChild(link);
      link.click();
      link.remove();
      window.setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
    } catch (err) {
      console.error("Download EML failed:", err);
      campaignsNotify(campaignsT("campaigns-eml-unavailable",
        "No EML snapshot is stored for this campaign."), true);
    }
  },

  remove(id) {
    campaignsConfirm(campaignsT("campaigns-delete-confirm",
      "Delete this campaign permanently?"), function () { this.removeConfirmed(id); }.bind(this));
  },

  async removeConfirmed(id) {
    try {
      await window.CampStudio.api.remove(decodeURIComponent(id));
      campaignsNotify(campaignsT("campaigns-deleted", "Campaign deleted."));
      window.CampStudio.monitor.load();
    } catch (err) {
      campaignsNotify(campaignsT("campaigns-delete-failed",
        "Failed to delete campaign: {message}", { message: err.message }), true);
    }
  },
};

window.CampaignsAPI = window.CampStudio.api;
window.campaignsParseEmails = campaignsParseEmails;
window.campaignsIsValidEmail = campaignsIsValidEmail;
window.loadCampaigns = function () { window.CampStudio.monitor.load(); };
window.showCampaignModal = function (id) { window.CampStudio.actions.showModal(id); };
window.hideCampaignModal = function () { window.CampStudio.actions.hideModal(); };
window.editCampaign = function (id) { window.CampStudio.actions.showModal(id); };
window.runCampaign = function (id) { window.CampStudio.actions.run(id); };
window.deleteCampaign = function (id) { window.CampStudio.actions.remove(id); };
