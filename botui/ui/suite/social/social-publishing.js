"use strict";

// #4577 — Social composer external publishing through the shared contract.
// The internal/community composer in social-inline.js keeps its own publish
// flow; this module mounts the shared capability/receipt panel beside it and
// scopes one stable source id per community draft.

(function (window) {
  var SOURCE_PREFIX = "gb-social-publish-source:";

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function readSource(community) {
    var key = SOURCE_PREFIX + (community || "organization");
    try {
      var raw = localStorage.getItem(key) || "";
      if (window.GBPublishing && window.GBPublishing.isUuid(raw)) return raw.trim();
    } catch (ignore) { /* storage unavailable */ }
    var id = window.GBPublishing ? window.GBPublishing.randomUuid() : "";
    if (!id) return "";
    try { localStorage.setItem(key, id); } catch (ignore) { /* volatile fallback below */ }
    return id;
  }

  function ensureHost() {
    var host = document.getElementById("socialInlinePublishing");
    if (host) return host;
    var inline = document.querySelector("#socialInlineComposer .social-inline") ||
      document.querySelector(".social-inline");
    if (!inline) return null;
    host = document.createElement("div");
    host.id = "socialInlinePublishing";
    host.className = "social-inline-publishing";
    var assist = inline.querySelector("#socialInlineAssist");
    if (assist && assist.parentNode) assist.parentNode.insertBefore(host, assist);
    else inline.appendChild(host);
    return host;
  }

  function init() {
    var host = ensureHost();
    if (!host) return null;
    if (!window.GBPublishing || !window.GBPublishingRender) {
      host.innerHTML = '<p class="gb-publishing-hint" role="alert">' +
        String(t("social-publishing-load-error", "Publishing destinations are unavailable."))
          .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") + "</p>";
      return null;
    }
    var content = document.getElementById("socialInlineContent");
    var community = document.getElementById("socialInlineCommunity");
    var audience = document.getElementById("socialInlineAudience");
    if (!content || !community) return null;

    var controller = window.GBPublishing.create({
      prefix: "social-publishing",
      permissionDeniedMessage: t("social-publish-denied", "You no longer have permission to publish here."),
      sourceKind: "social_post",
      statusId: "socialInlinePublishingStatus",
      container: host,
      getContent: function () {
        var communityId = community.value || "organization";
        return {
          media_kind: "text",
          asset_url: null,
          caption: content.value,
          link: null,
          metadata: {
            community_id: communityId,
            audience: (audience && audience.value) || "community"
          }
        };
      },
      mediaKind: function () { return "text"; }
    });
    controller.mount(host);

    function sync() {
      var sourceId = readSource(community.value || "organization");
      if (sourceId && sourceId !== controller.state.sourceId) controller.prepare(sourceId);
    }
    community.addEventListener("change", sync);
    sync();

    window.GBSocialPublishing = { controller: controller, sync: sync, readSource: readSource };
    return controller;
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(window);
