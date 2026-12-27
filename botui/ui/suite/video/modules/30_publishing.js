"use strict";

// #4577 — Video review publishing through the shared publishing contract.
// A completed image-to-video clip becomes a source_kind=video_asset outbox
// item with destination capabilities, idempotency keys and receipts.

(function (window) {
  "use strict";

  var panel = document.getElementById("videoPublishingPanel");
  var host = document.getElementById("videoPublishingHost");
  var clipLabel = document.getElementById("videoPublishingClip");
  if (!panel || !host) return;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!window.gbT && params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function downloadUrl(exportId) {
    var path = "/api/video/exports/" + encodeURIComponent(exportId) + "/download";
    try {
      if (window.location && window.location.origin && window.location.origin !== "null") {
        return window.location.origin + path;
      }
    } catch (ignore) { /* offline fallback below */ }
    return path;
  }

  if (!window.GBPublishing) {
    panel.hidden = false;
    host.innerHTML = '<p class="gb-publishing-hint" role="alert">' +
      String(t("video-publishing-load-error-extra", "Publishing destinations are unavailable."))
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") + "</p>";
    window.GBVideoPublishing = { show: function () {} };
    return;
  }

  var current = null;
  var controller = window.GBPublishing.create({
    prefix: "video-publishing",
    sourceKind: "video_asset",
    statusId: "videoPublishingStatus",
    container: host,
    getContent: function () {
      var id = current ? current.exportId : "";
      var caption = (current && (current.prompt || current.name)) ||
        t("video-publishing-default-caption", "Generated video clip");
      return {
        media_kind: "video",
        asset_url: id ? downloadUrl(id) : null,
        caption: caption,
        link: null,
        metadata: {
          filename: id ? "clip-" + id + ".mp4" : "clip.mp4",
          template_id: (current && current.templateId) || "motion"
        }
      };
    },
    mediaKind: function () { return "video"; }
  });
  controller.mount(host);

  function show(exportId, meta) {
    var id = String(exportId == null ? "" : exportId).trim();
    if (!id) return null;
    var info = meta && typeof meta === "object" ? meta : {};
    current = {
      exportId: id,
      prompt: info.prompt || "",
      templateId: info.template_id || info.templateId || "",
      name: info.name || ""
    };
    panel.hidden = false;
    if (clipLabel) {
      var label = t("video-publishing-review-clip-label", "Clip {id}", { id: id });
      if (current.templateId) label += " · " + current.templateId;
      clipLabel.textContent = label;
    }
    controller.prepare(id);
    return controller;
  }

  window.addEventListener("gb:video-publish-ready", function (event) {
    var detail = event && event.detail ? event.detail : {};
    show(detail.exportId || detail.export_id, detail);
  });

  window.GBVideoPublishing = { controller: controller, show: show };
})(window);
