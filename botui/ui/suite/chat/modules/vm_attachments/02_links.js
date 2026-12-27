"use strict";


function vmOfficeAppAvailable(app) {
  if (!app) return false;
  var cfg = window.productConfig;
  if (!cfg || !Array.isArray(cfg.apps)) return true;
  var apps = cfg.apps.map(function (entry) {
    return String(entry).toLowerCase();
  });
  return apps.indexOf(String(app).toLowerCase()) !== -1;
}

function vmAttachmentButtons(path) {
  var app = vmOfficeAppFor(path);
  var t = function (k, fb) { return (typeof gbT === "function") ? gbT(k, fb) : fb; };
  var esc = (typeof vmEscapeHtml === "function") ? vmEscapeHtml : function (x) { return String(x == null ? "" : x); };
  var openLabel = t("chat-open-in-app", "Open in app");
  var previewLabel = t("chat-preview", "Preview");
  var downloadLabel = t("action-download", "Download");
  var saveLabel = t("action-save", "Save");
  var open =
    app && vmOfficeAppAvailable(app)
      ? '<button type="button" class="gb-attachment-btn gb-attachment-open" title="' + esc(openLabel) + '">' + esc(openLabel) + '</button>'
      : "";
  return (
    '<button type="button" class="gb-attachment-btn gb-attachment-preview">' + esc(previewLabel) + '</button>' +
    open +
    '<button type="button" class="gb-attachment-btn gb-attachment-download">' + esc(downloadLabel) + '</button>' +
    (vmAgentDriveEnabled()
      ? '<button type="button" class="gb-attachment-btn gb-attachment-save">' + esc(saveLabel) + '</button>'
      : "")
  );
}

function renderVmFileLinks(html) {
  if (!html || html.indexOf("vmfile:") === -1) return html;
  var pattern = /<a\s+[^>]*href="vmfile:([^"]+)"[^>]*>([\s\S]*?)<\/a>/gi;
  return html.replace(pattern, function (match, target, label) {
    var parts = vmSplitTarget(target);
    if (parts.path) {
      window.__gbLastArtifact = {
        conversation: parts.conversationId || "",
        path: parts.path,
      };
    }
    var text = String(label || "").replace(/<[^>]*>/g, "").trim();
    var name = text || parts.path.split("/").pop();
    var convAttr = parts.conversationId
      ? ' data-conversation-id="' + vmEscapeHtml(parts.conversationId) + '"'
      : "";
    return (
      '<span class="gb-attachment" data-path="' +
      vmEscapeHtml(parts.path) +
      '"' +
      convAttr +
      ' data-content-type="' +
      vmEscapeHtml(vmFileMimeType(parts.path)) +
      '" data-order="0">' +
      '<span class="gb-attachment-icon">' +
      vmFileIcon(parts.path) +
      "</span>" +
      '<span class="gb-attachment-order">0</span>' +
      '<a class="gb-attachment-name" href="#" target="_blank" rel="noopener noreferrer">' +
      vmEscapeHtml(name) +
      "</a>" +
      '<span class="gb-content-type-badge gb-type-badge">' +
      vmEscapeHtml(vmContentTypeBadge(parts.path)) +
      "</span>" +
      '<span class="gb-attachment-desc gb-attachment-minor">' +
      vmEscapeHtml(vmAttachmentDescription(parts.path)) +
      "</span>" +
      '<span class="gb-latest-chip gb-attachment-latest">Latest</span>' +
      vmAttachmentButtons(parts.path) +
      "</span>"
    );
  });
}

function enforceNoVmFileLinks(root) {
  if (!root || !root.querySelectorAll) return 0;
  var anchors = root.querySelectorAll('a[href^="vmfile:"]');
  var fixed = 0;
  for (var i = 0; i < anchors.length; i++) {
    var anchor = anchors[i];
    var wrapper = document.createElement("div");
    wrapper.innerHTML = renderVmFileLinks(anchor.outerHTML);
    if (wrapper.firstElementChild) {
      anchor.replaceWith(wrapper.firstElementChild);
      fixed++;
    }
  }
  if (fixed && window.console && console.warn) {
    console.warn(
      "[vmfile] converted " + fixed + " raw vmfile anchor(s) at DOM insertion;" +
        " the renderer should have called renderVmFileLinks",
    );
  }
  return fixed;
}
window.enforceNoVmFileLinks = enforceNoVmFileLinks;

function vmAttachmentUrl(conversationId, path) {
  return (
    "/api/agent/vm/file?conversation_id=" +
    encodeURIComponent(conversationId) +
    "&path=" +
    encodeURIComponent(path) +
    "&raw=1"
  );
}

function vmOfficePreviewUrl(conversationId, path) {
  return (
    "/api/agent/vm/file?conversation_id=" +
    encodeURIComponent(conversationId) +
    "&path=" +
    encodeURIComponent(path) +
    "&preview=1"
  );
}

function vmAttachmentText(key, fallback, params) {
  var text = (typeof gbT === "function") ? gbT(key, fallback, params) : fallback;
  if (text == null) text = fallback == null ? key : fallback;
  text = String(text);
  if (!params) return text;
  Object.keys(params).forEach(function (name) {
    var pattern = new RegExp("\\{\\s*\\$?\\s*" +
      String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
    text = text.replace(pattern, function () { return String(params[name]); });
  });
  return text;
}

function vmNotifyError(err, retry) {
  var reason = err && err.message ? String(err.message) : "unknown error";
  var title = vmAttachmentText("chat-ask-attachment-title", "Attachment");
  var message = vmAttachmentText("chat-ask-attachment-failed",
    "Attachment failed: {reason}", { reason: reason });
  var options = typeof retry === "function" ? {
    retry: retry,
    retryLabel: vmAttachmentText("action-retry", "Retry")
  } : undefined;
  if (window.GBToasts && GBToasts.show) GBToasts.show(title, message, "error", options);
  else if (window.showToast) window.showToast(message, "error");
  else console.error(message);
}

function vmFetchAuthenticated(url, init) {
  var token = vmAttachmentsToken();
  var opts = Object.assign({}, init || {});
  opts.credentials = opts.credentials || "same-origin";
  opts.headers = Object.assign({}, opts.headers || {});
  if (token && !opts.headers.Authorization) {
    opts.headers.Authorization = "Bearer " + token;
  }
  return fetch(url, opts);
}

function vmDownload(url, fileName) {
  if (window.GBShared && typeof window.GBShared.download === "function") {
    return window.GBShared.download(url, fileName);
  }
  return vmFetchAuthenticated(url)
    .then(function (res) {
      if (!res.ok) throw new Error("HTTP " + res.status);
      return res.blob();
    })
    .then(function (blob) {
      var blobUrl = URL.createObjectURL(blob);
      var link = document.createElement("a");
      link.href = blobUrl;
      link.download = fileName || "";
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(function () { URL.revokeObjectURL(blobUrl); }, 15000);
      return null;
    });
}
