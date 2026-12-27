"use strict";


function vmSaveToDrive(conversationId, files) {
  if (!vmAgentDriveEnabled()) {
    var unavailable = new Error(
      "Saving to Drive needs the agent-vm feature, which this build does not include."
    );
    vmNotifyError(unavailable);
    return Promise.reject(unavailable);
  }
  var headers = { "Content-Type": "application/json" };
  var token = vmAttachmentsToken();
  if (token) headers.Authorization = "Bearer " + token;
  return fetch("/api/agent/drive/save", {
    method: "POST",
    headers: headers,
    body: JSON.stringify({ conversation_id: conversationId, files: files || [] }),
  }).then(function (res) {
    if (!res.ok) {
      var detail = (files || []).join(", ") || "unknown";
      throw new Error(
        res.status === 404
          ? "file not found in conversation output (" + detail + ")"
          : "HTTP " + res.status + " saving " + detail
      );
    }
    return res.json();
  });
}

function vmReportSaved(data) {
  var saved = (data && data.saved) || [];
  var message =
    "Saved " + saved.length + " file" + (saved.length === 1 ? "" : "s") +
    " to Drive (" + ((data && data.folder) || "conversations") + ")";
  var opts = null;
  if (saved.length) {
    var target = vmSplitDrivePath(saved[0].path);
    var app = vmOfficeAppFor(saved[0].path || "");
    if (target && app && vmOfficeAppAvailable(app)) {
      opts = { appId: app, params: { file: target.key, bucket: target.bucket }, label: "Open" };
    }
  }
  if (window.GBToasts && GBToasts.show) GBToasts.show("Saved", message, "success", opts);
  else if (window.showToast) window.showToast(message, "success");
  return message;
}

function vmOpenAttachment(conversationId, path) {
  var fileName = String(path || "").split("/").pop() || "file";
  var app = vmOfficeAppFor(fileName);
  if (!app) {
    throw new Error("this file has no editor app");
  }
  var canPublish = vmAgentDriveEnabled() && vmOfficeAppAvailable(app);
  if (!canPublish) {
    vmShowPreviewUrl(vmOfficePreviewUrl(conversationId, path), path);
    return Promise.resolve(null);
  }
  return vmSaveToDrive(conversationId, ["output/" + fileName]).then(function (data) {
    var saved = (data && data.saved) || [];
    if (!saved.length) throw new Error("file was not saved to Drive");
    vmOpenInOfficeApp(fileName, saved[0].path);
    vmReportSaved(data);
    return saved[0].path;
  });
}

function vmBindAttachment(card) {
  if (!card || card.dataset.bound === "1") return;
  card.dataset.bound = "1";
  var path = card.dataset.path;
  var image = vmInlineKind(path) === "image";
  var explicitConv = card.dataset.conversationId || "";
  var resolvedConvId = explicitConv;
  var resolve = function () {
    var owner = explicitConv || (image && vmConversationIdForElement(card));
    if (owner) {
      resolvedConvId = owner;
      return Promise.resolve(owner);
    }
    var conversation = image ? vmCurrentConversationId() : vmActiveConversationId();
    return conversation.then(function (convId) {
      resolvedConvId = convId || "";
      return convId;
    });
  };
  var nameLink = card.querySelector(".gb-attachment-name");
  var fileName = String(path || "").split("/").pop() || "file";
  var inlineViewable = /\.(png|jpe?g|gif|webp|svg|bmp|ico|pdf|txt|md|markdown|csv|tsv|json|xml|ya?ml|log|html?|mp3|wav|ogg|m4a|mp4|webm|mov)$/i.test(fileName);
  var officeDoc = /\.(docx?|xlsx?|pptx?|odt|ods|odp|rtf)$/i.test(fileName);
  var rawUrlFor = function () {
    return resolve().then(function (convId) {
      if (!convId) throw new Error("No active VM");
      return vmAttachmentUrl(convId, path);
    });
  };
  var urlFor = function () {
    return resolve().then(function (convId) {
      if (!convId) throw new Error("No active VM");
      var url = officeDoc && !inlineViewable
        ? vmOfficePreviewUrl(convId, path)
        : vmAttachmentUrl(convId, path);
      if (nameLink && nameLink.tagName === "A") {
        nameLink.href = url;
        nameLink.target = "_blank";
        nameLink.rel = "noopener";
        if (inlineViewable || officeDoc) {
          nameLink.removeAttribute("download");
        } else {
          nameLink.setAttribute("download", fileName);
        }
      }
      return url;
    });
  };
  urlFor().catch(function () {
  });
  if (/\.html?$/i.test(fileName)) {
    var message = card.closest(".message");
    var botMessages = document.querySelectorAll("#messages .message.bot");
    var newest = botMessages.length ? botMessages[botMessages.length - 1] : null;
    if (message && newest === message) {
      setTimeout(function () {
        var preview = card.querySelector(".gb-attachment-preview");
        if (preview && !card.querySelector(".gb-attachment-inline")) {
          preview.click();
        }
      }, 350);
    }
  }
  if (nameLink) {
    nameLink.addEventListener("click", function (e) {
      e.preventDefault();
      var openLink = function () {
        return urlFor()
          .then(function (url) {
            if (inlineViewable || officeDoc) {
              return vmFetchBlobUrl(url).then(function (blobUrl) {
                window.GBOpen.external(blobUrl);
                setTimeout(function () { URL.revokeObjectURL(blobUrl); }, 60000);
                return true;
              });
            }
            return vmDownload(url, fileName).then(function () { return true; });
          });
      };
      openLink().catch(function (err) { vmNotifyError(err, openLink); });
    });
  }

  var download = card.querySelector(".gb-attachment-download");
  var preview = card.querySelector(".gb-attachment-preview");
  var saveBtn = card.querySelector(".gb-attachment-save");
  if (saveBtn) {
    saveBtn.title = gbT("chat-save-to-general-bots-drive-or-a-connected-extern", "Save to General Bots Drive or a connected external drive");
    saveBtn.addEventListener("click", function (e) {
      e.preventDefault();
      var doSave = function () {
        return resolve()
          .then(function (convId) {
            if (!convId) throw new Error("No active VM");
            return vmSaveWithMenu(saveBtn, convId, ["output/" + fileName]);
          });
      };
      doSave().catch(function (err) { vmNotifyError(err, doSave); });
    });
  }
  var openBtn = card.querySelector(".gb-attachment-open");
  if (openBtn) {
    openBtn.addEventListener("click", function (e) {
      e.preventDefault();
      var doOpen = function () {
        return resolve()
          .then(function (convId) {
            if (!convId) throw new Error("No active VM");
            return vmSaveToDrive(convId, ["output/" + fileName])
              .then(function (data) {
                var saved = (data && data.saved) || [];
                if (!saved.length) throw new Error("file was not saved to Drive");
                vmOpenInOfficeApp(fileName, saved[0].path);
                vmReportSaved(data);
                return true;
              })
              .catch(function () {
                vmOpenInOfficeAppVm(fileName, convId, "output/" + fileName);
                return true;
              });
          });
      };
      doOpen().catch(function (err) { vmNotifyError(err, doOpen); });
    });
  }
  if (download) {
    download.addEventListener("click", function (e) {
      e.preventDefault();
      var doDownload = function () {
        return rawUrlFor()
          .then(function (url) {
            return vmDownload(url, fileName).then(function () { return true; });
          });
      };
      doDownload().catch(function (err) { vmNotifyError(err, doDownload); });
    });
  }
  if (preview) {
    preview.addEventListener("click", function (e) {
      e.preventDefault();
      var doPreview = function () {
        return urlFor()
          .then(function (url) {
            if (!resolvedConvId) throw new Error("No active VM");
            vmToggleInlinePreview(card, url, path, resolvedConvId);
            return true;
          });
      };
      doPreview().catch(function (err) { vmNotifyError(err, doPreview); });
    });
  }
}
