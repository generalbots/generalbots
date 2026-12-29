"use strict";

// #3516 — per-community drafts, explicit publication and private Chat handoff.
(function (window) {
  if (window.GBSocialInline) return;

  var DRAFT_PREFIX = "gb-social-draft:";
  var MAX_LENGTH = 4000;
  var volatileDrafts = new Map();

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function storeGet(key) {
    if (volatileDrafts.has(key)) return volatileDrafts.get(key);
    try { return localStorage.getItem(key) || ""; } catch (error) { return ""; }
  }

  function storeSet(key, value) {
    try {
      if (value) localStorage.setItem(key, value);
      else localStorage.removeItem(key);
      volatileDrafts.delete(key);
    } catch (error) { volatileDrafts.set(key, value); }
  }

  function mount(host) {
    if (!host) return null;

    var communities = [];
    var current = "";
    var loaded = false;
    var busy = false;
    var assist = null;
    var draft = null;
    var viewRevision = 0;
    var receipts = [];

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
        '<p class="social-inline-note" id="socialInlinePublisherScope" role="note" ' +
          'data-i18n="social-publisher-scope">This composer publishes to General Bots communities. External social channels are not available here.</p>' +
        '<textarea id="socialInlineContent" rows="3" maxlength="' + MAX_LENGTH + '" ' +
          'aria-describedby="socialInlineAttachNote socialInlineCount" ' +
          'data-i18n-placeholder="social-whats-on-mind" placeholder="What is on your mind?"></textarea>' +
        '<div class="social-inline-row">' +
          '<button type="button" class="social-inline-attach" id="socialInlineAttach" disabled ' +
            'data-i18n-title="social-attach-unavailable" data-i18n="social-attach">Attach</button>' +
          '<span class="social-inline-note" id="socialInlineAttachNote" data-i18n="social-attach-unavailable">' +
            "Attachments are not supported by this server.</span>" +
          '<span class="social-inline-count" id="socialInlineCount">0 / ' + MAX_LENGTH + "</span>" +
        "</div>" +
        '<div class="social-inline-preview" id="socialInlinePreview" role="region" ' +
          'data-i18n-aria-label="social-preview" aria-label="Preview" hidden>' +
          '<span class="social-inline-preview-label" data-i18n="social-preview">Preview</span>' +
          '<div class="social-inline-preview-body"></div>' +
        "</div>" +
        '<div class="social-inline-actions">' +
          '<button type="button" class="social-inline-refine" id="socialInlineRefine" disabled ' +
            'aria-controls="socialInlineAssist" aria-expanded="false" ' +
            'data-i18n-title="social-refine-hint" title="Ask Chat for a private revision">' +
            '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
              'stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
              '<path d="M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 4V6a2 2 0 0 1 2-2Z"/>' +
              '<path d="m9 9 6 6M15 9l-6 6"/></svg>' +
            '<span data-i18n="social-refine">Help refine this post</span>' +
          "</button>" +
          '<button type="button" class="social-inline-publish" id="socialInlinePublish" ' +
            'data-i18n-title="social-publish-hint" title="Publish (Ctrl+Enter)">' +
            '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
              'stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
              '<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/></svg>' +
            '<span data-i18n="social-publish">Publish</span>' +
          "</button>" +
          '<span class="social-inline-status" id="socialInlineStatus" role="status" aria-live="polite"></span>' +
        "</div>" +
        '<div class="social-inline-receipt" id="socialInlineReceipt" role="status" aria-live="polite" hidden></div>' +
        '<div class="social-inline-assist" id="socialInlineAssist" hidden></div>' +
      "</section>";

    var control = function (name) { return host.querySelector("#socialInline" + name); };
    var communitySelect = control("Community");
    var audienceSelect = control("Audience");
    var content = control("Content");
    var preview = control("Preview");
    var previewBody = preview.querySelector(".social-inline-preview-body");
    var publish = control("Publish");
    var refine = control("Refine");
    var assistHost = control("Assist");
    var status = control("Status");
    var draftState = control("Draft");
    var count = control("Count");
    var receipt = control("Receipt");

    function draftKey(id) { return DRAFT_PREFIX + (id || "organization"); }

    function readDraft(id) {
      var raw = storeGet(draftKey(id));
      if (!raw) return { text: "", audience: "community", revision: "" };
      if (raw.charAt(0) === "{") {
        try {
          var saved = JSON.parse(raw);
          if (saved && typeof saved === "object") {
            return { text: String(saved.text || ""), audience: String(saved.audience || "community"), revision: saved.revision || "" };
          }
        } catch (error) { /* legacy plain-text draft */ }
      }
      return { text: raw, audience: "community", revision: "" };
    }

    function saveCurrent(forceRevision) {
      var audience = audienceSelect.value || "community";
      if (draft && draft.text === content.value && draft.audience === audience &&
          (!forceRevision || draft.revision)) return draft;
      draft = {
        text: content.value,
        audience: audience,
        revision: window.crypto?.randomUUID?.() || (Date.now() + ":" + Math.random())
      };
      storeSet(draftKey(current), JSON.stringify(draft));
      return draft;
    }

    function setAudience(value) {
      var wanted = value || "community";
      for (var i = 0; i < audienceSelect.options.length; i += 1) {
        if (audienceSelect.options[i].value === wanted) {
          audienceSelect.selectedIndex = i;
          return;
        }
      }
      audienceSelect.selectedIndex = 0;
    }

    function audienceLabel() {
      var option = audienceSelect.options[audienceSelect.selectedIndex];
      return option ? option.textContent : "";
    }

    function selectedCommunity() {
      return communities.find(function (item) { return String(item.id) === String(current); }) || null;
    }

    function communityName() {
      var community = selectedCommunity();
      return community ? (community.name || community.slug || community.id)
        : t("social-no-community", "No community");
    }

    function destinationLabel(id) {
      var community = communities.find(function (item) { return String(item.id) === String(id); });
      return community ? (community.name || community.slug || community.id)
        : (id ? String(id) : t("social-no-community", "No community"));
    }

    function destinationAllowed(id) {
      var community = communities.find(function (item) { return String(item.id) === String(id); });
      if (id && !community) return false;
      if (community && community.can_post === false) return false;
      if (community && community.permissions && community.permissions.can_post === false) return false;
      return true;
    }

    function canPublish() {
      return destinationAllowed(current);
    }

    function renderReceipts() {
      if (!receipts.length) {
        receipt.hidden = true;
        receipt.innerHTML = "";
        return;
      }
      receipt.hidden = false;
      var failures = 0;
      receipt.innerHTML = receipts.map(function (entry) {
        var outcome = entry.ok
          ? t("social-receipt-published", "Published to {community}", { community: entry.name })
          : t("social-receipt-failed", "Could not publish to {community}", { community: entry.name });
        var html = '<span class="social-inline-receipt-item ' +
          (entry.ok ? "is-ok" : "is-error") + '" data-receipt-destination="' +
          esc(entry.destination) + '">' + (entry.ok ? "✓ " : "✗ ") + esc(outcome) + "</span>";
        if (!entry.ok) {
          failures += 1;
          var retryId = failures === 1 ? "socialInlineRetry" : "socialInlineRetry" + failures;
          html += '<button type="button" class="social-inline-retry" id="' + retryId +
            '" data-retry-destination="' + esc(entry.destination) + '">' +
            esc(t("social-retry-destination", "Retry {community}", { community: entry.name })) + "</button>";
        }
        return html;
      }).join("");
      var buttons = receipt.querySelectorAll ? receipt.querySelectorAll(".social-inline-retry") : [];
      Array.prototype.forEach.call(buttons, function (button) {
        button.addEventListener("click", function () {
          retryDestination(button.getAttribute("data-retry-destination") || "");
        });
      });
    }

    function recordReceipt(destination, name, ok) {
      receipts = receipts.filter(function (entry) { return entry.destination !== destination; });
      receipts.push({ destination: destination, name: name, ok: ok });
      renderReceipts();
    }

    function clearReceipt(destination) {
      receipts = receipts.filter(function (entry) { return entry.destination !== destination; });
      renderReceipts();
    }

    function retryDestination(destination) {
      if (busy) return;
      var failed = receipts.find(function (entry) {
        return entry.destination === destination && !entry.ok;
      });
      if (!failed) return;
      publishDestination(destination);
    }

    function updateDestination() {
      var allowed = canPublish();
      publish.disabled = busy || !loaded || !allowed;
      publish.title = allowed
        ? t("social-publish-hint", "Publish (Ctrl+Enter)")
        : t("social-publish-denied", "You no longer have permission to publish here.");
      if (!allowed) {
        draftState.textContent = t("social-publish-denied", "You no longer have permission to publish here.");
      }
    }

    function updatePreview() {
      var text = content.value.trim();
      count.textContent = content.value.length + " / " + MAX_LENGTH;
      refine.disabled = busy || !loaded || !text;
      refine.title = refine.disabled
        ? t("social-refine-empty", "Write a draft before asking Chat to refine it.")
        : t("social-refine-hint", "Select part of the draft, or use all of it, to ask Chat for a private revision.");
      if (!text) {
        preview.hidden = true;
        previewBody.textContent = "";
        return;
      }
      preview.hidden = false;
      previewBody.innerHTML =
        '<div class="social-inline-preview-meta">' +
          '<span class="social-inline-preview-community">' + esc(communityName()) + "</span>" +
          '<span class="social-inline-preview-audience">' + esc(audienceLabel()) + "</span>" +
        "</div>" +
        "<p>" + esc(text.slice(0, 280)) + (text.length > 280 ? "…" : "") + "</p>";
    }

    function restoreDraft(id) {
      var saved = readDraft(id);
      draft = saved;
      viewRevision += 1;
      status.textContent = "";
      content.value = saved.text;
      audienceSelect.options[0].disabled = !id;
      setAudience(!id && saved.audience === "community" ? "organization" : saved.audience);
      updatePreview();
      draftState.textContent = saved.text
        ? t("social-draft-restored", "Draft restored")
        : t("social-draft-empty", "No draft yet");
    }

    function excerpt(value, limit) {
      var text = String(value || "").replace(/\s+/g, " ").trim();
      return text.length > limit ? text.slice(0, limit - 1) + "…" : text;
    }

    function selectedText() {
      var value = content.value;
      var start = content.selectionStart;
      var end = content.selectionEnd;
      if (typeof start === "number" && typeof end === "number" && end > start) {
        var picked = value.slice(start, end).trim();
        if (picked) return picked;
      }
      return value.trim();
    }

    function recheckPosting() {
      if (!current) return Promise.resolve({ allowed: true });
      return fetch("/api/social/my-communities")
        .then(function (response) { return response.ok ? response.json() : []; })
        .then(function (list) {
          var match = (Array.isArray(list) ? list : []).find(function (item) {
            return String(item.id) === String(current);
          });
          if (!match || match.can_post === false ||
              (match.permissions && match.permissions.can_post === false)) {
            return {
              allowed: false,
              message: t("social-publish-denied", "You no longer have permission to publish here.")
            };
          }
          return { allowed: true };
        })
        .catch(function () {
          return { allowed: false, message: t("app-service-unavailable", "Service unavailable") };
        });
    }

    function hideAssist() {
      if (!assistHost) return;
      assistHost.hidden = true;
      assistHost.textContent = "";
      refine.setAttribute("aria-expanded", "false");
      assist = null;
    }

    function openAssist() {
      var text = selectedText();
      if (!text) {
        status.textContent = t("social-refine-empty", "Write a draft before asking Chat to refine it.");
        content.focus();
        return;
      }
      if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
        status.textContent = t("app-service-unavailable", "Service unavailable");
        return;
      }
      var context = t("social-refine-context", "Post draft for {community} ({audience}): {excerpt}", {
        community: communityName(),
        audience: audienceLabel(),
        excerpt: excerpt(text, 160)
      });
      var entity = { type: "app", id: "social", name: excerpt(text, 60) || communityName() };
      assistHost.hidden = false;
      refine.setAttribute("aria-expanded", "true");
      if (assist) {
        assist.update({
          entity: entity,
          context: context,
          question: t("social-assistant-question", "Help refine this post")
        });
      } else {
        assist = window.GBEntityChat.attach(assistHost, {
          id: "social",
          entity: entity,
          context: context,
          question: t("social-assistant-question", "Help refine this post"),
          recheck: recheckPosting
        });
      }
      status.textContent = t("social-refine-private",
        "Chat keeps this revision private. Nothing is posted until you publish.");
      var question = assistHost.querySelector(".gb-entity-question");
      if (question) question.focus();
    }

    function fillCommunities(list, preserve) {
      var previous = preserve ? current : "";
      communities = Array.isArray(list) ? list : [];
      communitySelect.innerHTML = communities.map(function (item) {
        return '<option value="' + esc(item.id) + '">' + esc(item.name || item.slug || item.id) + "</option>";
      }).join("");
      if (!communities.length) {
        communitySelect.innerHTML = '<option value="">' + esc(t("social-no-community", "No community")) + "</option>";
      }
      var keep = communities.some(function (item) { return String(item.id) === String(previous); });
      current = keep ? previous : (communities.length ? String(communities[0].id) : "");
      if (communitySelect.value !== current) communitySelect.value = current;
      loaded = true;
      if (!keep) restoreDraft(current);
      updateDestination();
      updatePreview();
    }

    var membershipRevision = 0;
    function loadCommunities(preserve) {
      var revision = ++membershipRevision;
      return fetch("/api/social/my-communities")
        .then(function (response) {
          if (!response.ok) throw new Error("communities_unavailable");
          return response.json();
        })
        .then(function (list) {
          if (!Array.isArray(list)) throw new Error("invalid_communities");
          if (revision === membershipRevision) fillCommunities(list, preserve);
          return list;
        })
        .catch(function () {
          if (revision === membershipRevision) {
            loaded = false;
            updateDestination();
            status.textContent = t("social-communities-failed", "Could not load communities. Try again.");
          }
          return [];
        });
    }

    communitySelect.addEventListener("change", function () {
      saveCurrent();
      hideAssist();
      current = communitySelect.value;
      restoreDraft(current);
      updateDestination();
      updatePreview();
    });

    audienceSelect.addEventListener("change", function () {
      saveCurrent();
      status.textContent = "";
      updatePreview();
    });

    content.addEventListener("input", function () {
      saveCurrent();
      draftState.textContent = t("social-draft-saving", "Saved locally");
      status.textContent = "";
      updatePreview();
    });

    content.addEventListener("keydown", function (event) {
      if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
        event.preventDefault();
        if (!publish.disabled) publish.click();
      }
    });

    refine.addEventListener("click", openAssist);

    assistHost.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.stopPropagation();
        hideAssist();
        content.focus();
      }
    });

    async function publishDestination(destination) {
      if (busy || !loaded) return;
      var isCurrent = destination === current;
      var sent;
      var text;
      if (isCurrent) {
        text = content.value.trim();
        if (!text) {
          status.textContent = t("social-content-required", "Write something before publishing.");
          content.focus();
          return;
        }
        if (!canPublish()) {
          status.textContent = t("social-publish-denied", "You no longer have permission to publish here.");
          return;
        }
        sent = saveCurrent(true);
      } else {
        var saved = readDraft(destination);
        text = String(saved.text || "").trim();
        if (!text) {
          status.textContent = t("social-content-required", "Write something before publishing.");
          return;
        }
        if (!destinationAllowed(destination)) {
          status.textContent = t("social-publish-denied", "You no longer have permission to publish here.");
          return;
        }
        sent = {
          text: String(saved.text || ""),
          audience: saved.audience || "community",
          revision: saved.revision || (window.crypto?.randomUUID?.() || (Date.now() + ":" + Math.random()))
        };
        if (!saved.revision) storeSet(draftKey(destination), JSON.stringify(sent));
      }
      var destinationName = destinationLabel(destination);
      var revision = viewRevision;
      busy = true;
      updateDestination();
      if (isCurrent) status.textContent = t("social-publishing", "Publishing…");
      clearReceipt(destination);
      var ownsDraft = function () {
        var audience = audienceSelect.value || "community";
        return host.isConnected && host.contains(content) && current === destination &&
          draft && draft.revision === sent.revision && content.value === sent.text && audience === sent.audience;
      };
      var body = new URLSearchParams();
      body.set("content", text);
      body.set("visibility", sent.audience);
      if (destination) body.set("community_id", destination);
      try {
        var response = await fetch("/api/social/posts", {
          method: "POST",
          headers: { "Content-Type": "application/x-www-form-urlencoded" },
          body: body.toString()
        });
        if (!response.ok) throw new Error("HTTP " + response.status);
        if (readDraft(destination).revision !== sent.revision) {
          recordReceipt(destination, destinationName, true);
          return;
        }
        storeSet(draftKey(destination), "");
        if (!ownsDraft()) {
          recordReceipt(destination, destinationName, true);
          return;
        }
        content.value = "";
        draft = { text: "", audience: sent.audience, revision: "" };
        draftState.textContent = t("social-draft-empty", "No draft yet");
        hideAssist();
        recordReceipt(destination, destinationName, true);
        if (viewRevision !== revision) return;
        status.textContent = t("social-published", "Published.");
        var clearedDraft = draft;
        var stillOnFeed = function () {
          var tab = document.querySelector(".social-tab.active");
          return (!tab || tab.dataset.tab === "feed") && host.isConnected && draft === clearedDraft;
        };
        if (stillOnFeed() && typeof window.showFeed === "function") {
          var scrollTop = window.scrollY || document.documentElement.scrollTop || 0;
          window.showFeed(stillOnFeed);
          window.setTimeout(function () {
            if (stillOnFeed()) window.scrollTo(0, scrollTop);
          }, 0);
        }
      } catch (error) {
        recordReceipt(destination, destinationName, false);
        if (ownsDraft() && viewRevision === revision && current === destination) {
          status.textContent = t("social-publish-failed", "Could not publish. Your text is still here.");
        }
      } finally {
        busy = false;
        updateDestination();
        updatePreview();
      }
    }

    publish.addEventListener("click", function () {
      publishDestination(current);
    });

    loadCommunities(false);
    updateDestination();
    updatePreview();
    return {
      element: host,
      refresh: function () { return loadCommunities(true); }
    };
  }

  window.GBSocialInline = { mount: mount };
})(window);
