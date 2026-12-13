"use strict";

// #3516 — inline post composer for the selected community feed.
//
// Destination and audience stay visible while writing, the preview is a
// compact rendering of the post, drafts are independent per community, and
// publishing requires an explicit action. Attachments are reported as
// unsupported instead of pretending an upload exists.
(function (window) {
  if (window.GBSocialInline) return;

  var DRAFT_PREFIX = "gb-social-draft:";

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function storeGet(key) {
    try { return localStorage.getItem(key) || ""; } catch (error) { return ""; }
  }

  function storeSet(key, value) {
    try {
      if (value) localStorage.setItem(key, value);
      else localStorage.removeItem(key);
    } catch (error) { /* blocked storage leaves the draft in the editor */ }
  }

  function mount(host) {
    if (!host) return null;
    var communities = [];
    var current = "";
    var attachments = [];
    var busy = false;

    host.innerHTML =
      '<section class="social-inline" aria-labelledby="socialInlineTitle">' +
        '<div class="social-inline-head">' +
          '<h3 id="socialInlineTitle" data-i18n="social-inline-title">Write in this community</h3>' +
          '<span class="social-inline-draft" id="socialInlineDraft" role="status" aria-live="polite"></span>' +
        "</div>" +
        '<div class="social-inline-destination">' +
          '<label for="socialInlineCommunity"><span data-i18n="social-destination">Destination</span>' +
            '<select id="socialInlineCommunity"></select></label>' +
          '<label for="socialInlineAudience"><span data-i18n="social-audience">Audience</span>' +
            '<select id="socialInlineAudience">' +
              '<option value="community" data-i18n="social-community-only">Community only</option>' +
              '<option value="organization" data-i18n="social-org-only">Organization</option>' +
              '<option value="public" data-i18n="social-public">Public</option>' +
            "</select></label>" +
        "</div>" +
        '<textarea id="socialInlineContent" rows="3" maxlength="4000" ' +
          'data-i18n-placeholder="social-whats-on-mind" placeholder="What is on your mind?"></textarea>' +
        '<div class="social-inline-row">' +
          '<button type="button" class="social-inline-attach" id="socialInlineAttach" disabled ' +
            'data-i18n-title="social-attach-unavailable" data-i18n="social-attach">Attach</button>' +
          '<span class="social-inline-note" id="socialInlineAttachNote" data-i18n="social-attach-unavailable">' +
            "Attachments are not supported by this server.</span>" +
          '<span class="social-inline-count" id="socialInlineCount">0 / 4000</span>' +
        "</div>" +
        '<div class="social-inline-preview" id="socialInlinePreview" hidden>' +
          '<span class="social-inline-preview-label" data-i18n="social-preview">Preview</span>' +
          '<div class="social-inline-preview-body"></div>' +
        "</div>" +
        '<div class="social-inline-actions">' +
          '<button type="button" class="social-inline-publish" id="socialInlinePublish" data-i18n="social-publish">Publish</button>' +
          '<span class="social-inline-status" id="socialInlineStatus" role="status" aria-live="polite"></span>' +
        "</div>" +
      "</section>";

    var communitySelect = document.getElementById("socialInlineCommunity");
    var audienceSelect = document.getElementById("socialInlineAudience");
    var content = document.getElementById("socialInlineContent");
    var preview = document.getElementById("socialInlinePreview");
    var previewBody = preview.querySelector(".social-inline-preview-body");
    var publish = document.getElementById("socialInlinePublish");
    var status = document.getElementById("socialInlineStatus");
    var draftState = document.getElementById("socialInlineDraft");
    var count = document.getElementById("socialInlineCount");

    function draftKey(id) { return DRAFT_PREFIX + (id || "organization"); }

    function saveCurrent() {
      if (!content) return;
      storeSet(draftKey(current), content.value);
    }

    function restoreDraft(id) {
      var saved = storeGet(draftKey(id));
      content.value = saved;
      updatePreview();
      draftState.textContent = saved
        ? t("social-draft-restored", "Draft restored")
        : t("social-draft-empty", "No draft yet");
    }

    function selectedCommunity() {
      return communities.find(function (item) { return String(item.id) === String(current); }) || null;
    }

    function canPublish() {
      var community = selectedCommunity();
      if (community && community.can_post === false) return false;
      if (community && community.permissions && community.permissions.can_post === false) return false;
      return true;
    }

    function updateDestination() {
      var community = selectedCommunity();
      publish.disabled = busy || !canPublish();
      publish.title = canPublish() ? "" : t("social-publish-denied", "You no longer have permission to publish here.");
      draftState.textContent = canPublish()
        ? draftState.textContent
        : t("social-publish-denied", "You no longer have permission to publish here.");
      if (window.__socialAssistant) {
        window.__socialAssistant.update({
          context: (community ? community.name : t("social-no-community", "No community")) + " · " +
            (audienceSelect ? audienceSelect.options[audienceSelect.selectedIndex].textContent : "")
        });
      }
    }

    function updatePreview() {
      var text = content.value.trim();
      count.textContent = content.value.length + " / 4000";
      if (!text) {
        preview.hidden = true;
        previewBody.textContent = "";
        return;
      }
      preview.hidden = false;
      var community = selectedCommunity();
      previewBody.innerHTML = '<div class="social-inline-preview-meta">' +
        esc(community ? community.name : t("social-no-community", "No community")) +
        " · " + esc(audienceSelect.options[audienceSelect.selectedIndex].textContent) +
        "</div><p>" + esc(text.slice(0, 280)) + (text.length > 280 ? "…" : "") + "</p>";
    }

    function fillCommunities(list) {
      communities = Array.isArray(list) ? list : [];
      communitySelect.innerHTML = communities.map(function (item) {
        return '<option value="' + esc(item.id) + '">' + esc(item.name || item.slug || item.id) + "</option>";
      }).join("");
      if (!communities.length) {
        communitySelect.innerHTML = '<option value="">' + esc(t("social-no-community", "No community")) + "</option>";
      }
      current = communities.length ? String(communities[0].id) : "";
      restoreDraft(current);
      updateDestination();
    }

    communitySelect.addEventListener("change", function () {
      saveCurrent();
      current = communitySelect.value;
      restoreDraft(current);
      updateDestination();
      updatePreview();
    });
    audienceSelect.addEventListener("change", updatePreview);
    content.addEventListener("input", function () {
      saveCurrent();
      if (!draftState.textContent || draftState.textContent === t("social-draft-empty", "No draft yet")) {
        draftState.textContent = t("social-draft-saving", "Saved locally");
      }
      updatePreview();
    });

    publish.addEventListener("click", async function () {
      if (busy) return;
      var text = content.value.trim();
      if (!text) {
        status.textContent = t("social-content-required", "Write something before publishing.");
        content.focus();
        return;
      }
      if (!canPublish()) {
        status.textContent = t("social-publish-denied", "You no longer have permission to publish here.");
        return;
      }
      busy = true;
      publish.disabled = true;
      status.textContent = t("social-publishing", "Publishing…");
      var body = new URLSearchParams();
      body.set("content", text);
      body.set("visibility", audienceSelect.value || "community");
      if (current) body.set("community_id", current);
      var scrollTop = window.scrollY || document.documentElement.scrollTop || 0;
      try {
        var response = await fetch("/api/social/posts", {
          method: "POST",
          headers: { "Content-Type": "application/x-www-form-urlencoded" },
          body: body.toString()
        });
        if (!response.ok) throw new Error("HTTP " + response.status);
        storeSet(draftKey(current), "");
        content.value = "";
        updatePreview();
        status.textContent = t("social-published", "Published.");
        if (typeof window.showFeed === "function") window.showFeed();
        window.setTimeout(function () { window.scrollTo(0, scrollTop); }, 0);
      } catch (error) {
        status.textContent = t("social-publish-failed", "Could not publish. Your text is still here.");
        content.focus();
      } finally {
        busy = false;
        updateDestination();
      }
    });

    fetch("/api/social/my-communities")
      .then(function (response) { return response.ok ? response.json() : []; })
      .then(fillCommunities)
      .catch(function () { fillCommunities([]); });

    updateDestination();
    updatePreview();
    return { element: host, refresh: function () { fillCommunities(communities); } };
  }

  window.GBSocialInline = { mount: mount };
})(window);
