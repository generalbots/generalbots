"use strict";
(function () {
  if (window.GBIntakeSheet) return;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  var els = {};
  var opener = null;
  var pickerSeq = 0;

  function nodes() {
    if (els.messageFile && !els.messageFile.isConnected) els = {};
    els.sheet = els.sheet || document.getElementById("gbIntakeSheet");
    els.plus = els.plus || document.getElementById("gbIntakeBtn");
    els.status = els.status || document.getElementById("gbIntakeStatus");
    els.consent = els.consent || document.getElementById("gbIntakeConsent");
    els.consentTitle = els.consentTitle || document.getElementById("gbIntakeConsentTitle");
    els.consentDetail = els.consentDetail || document.getElementById("gbIntakeConsentDetail");
    els.consentKind = els.consentKind || document.getElementById("gbIntakeConsentKind");
    els.camera = els.camera || document.getElementById("cameraFileInput");
    els.messageFile = els.messageFile || document.getElementById("messageFile");
    if (!els.photos) {
      els.photos = document.getElementById("gbIntakePhotosInput");
    }
    if (!els.photos) {
      els.photos = document.createElement("input");
      els.photos.type = "file";
      els.photos.accept = "image/*";
      els.photos.id = "gbIntakePhotosInput";
      els.photos.style.display = "none";
      (document.body || document.documentElement).appendChild(els.photos);
    }
    return els;
  }

  function setStatus(text) {
    nodes();
    if (els.status) els.status.textContent = text || "";
  }

  var grants = Object.create(null);
  var pendingOwner = "";
  function owner() {
    return JSON.stringify([window.GBSession?.credentialVersion?.(),
      window.__GB_SESSION__?.user_id || window.ChatState?.currentUserId,
      window.GBSessionIsolation?.currentScope?.()]);
  }

  function consentStored(kind) {
    return grants[kind] === owner();
  }

  function rememberConsent(kind) {
    if (kind === "camera" || kind === "mic") grants[kind] = owner();
  }

  function hideConsent() {
    pendingOwner = "";
    nodes();
    if (els.consent) els.consent.hidden = true;
  }

  function showConsent(kind) {
    nodes();
    if (!els.consent || !els.consentKind) return false;
    pendingOwner = owner();
    els.consentKind.value = kind;
    if (els.consentTitle) {
      els.consentTitle.textContent = kind === "camera"
        ? t("gb-intake-camera-title", "Allow camera access?")
        : t("gb-intake-mic-title", "Allow microphone access?");
    }
    if (els.consentDetail) {
      els.consentDetail.textContent = kind === "camera"
        ? t("gb-intake-camera-detail", "Chat needs your camera to take a photo.")
        : t("gb-intake-mic-detail", "Chat needs your microphone to record a voice message.");
    }
    els.consent.hidden = false;
    var allow = els.consent.querySelector("[data-gb-intake-allow]");
    if (allow && allow.focus) allow.focus({ preventScroll: true });
    return true;
  }

  function withConsent(kind, action) {
    nodes();
    if (consentStored(kind)) {
      action();
      return;
    }
    if (!showConsent(kind)) setStatus(t("gb-intake-denied", "Permission denied."));
  }

  function appendFile(file) {
    nodes();
    if (!file || !els.messageFile) return false;
    try {
      var transfer = new DataTransfer();
      Array.prototype.slice.call(els.messageFile.files || []).forEach(function (existing) {
        transfer.items.add(existing);
      });
      transfer.items.add(file);
      els.messageFile.files = transfer.files;
      els.messageFile.dispatchEvent(new Event("change", { bubbles: true }));
      setStatus(t("gb-intake-attached", "Attachment added."));
      return true;
    } catch (e) {
      setStatus(t("gb-intake-error", "Could not attach the file."));
      return false;
    }
  }

  function bindPicker(input) {
    if (!input || input.dataset.gbIntakeBound === "1") return;
    input.dataset.gbIntakeBound = "1";
    var selection = null;
    input.addEventListener("click", function () { selection = pickerContext(); });
    input.addEventListener("change", function () {
      var file = input.files && input.files[0];
      input.value = "";
      if (file && isCurrent(selection)) appendFile(file);
      selection = null;
    });
  }

  function pickerContext() {
    return { seq: pickerSeq, owner: owner(), target: document.getElementById("messageFile") };
  }

  function isCurrent(selection) {
    return !!selection && selection.seq === pickerSeq && selection.owner === owner() &&
      selection.target && selection.target === document.getElementById("messageFile");
  }

  function openCamera() {
    nodes();
    var trigger = document.getElementById("cameraBtn");
    if (trigger) {
      close();
      trigger.click();
      return;
    }
    if (window.GBWebcam && typeof window.GBWebcam.open === "function") {
      close();
      window.GBWebcam.open();
      return;
    }
    if (els.camera) {
      close();
      bindPicker(els.camera);
      els.camera.click();
      return;
    }
    setStatus(t("gb-intake-camera-unavailable", "Camera is not available in this workspace."));
  }

  function openPhotos() {
    nodes();
    bindPicker(els.photos);
    close();
    els.photos.click();
  }

  function openFile() {
    nodes();
    if (!els.messageFile) {
      setStatus(t("gb-intake-unsupported", "This option is not available on this device."));
      return;
    }
    close();
    els.messageFile.click();
  }

  function openDrive() {
    var button = document.getElementById("driveAttachBtn");
    if (button) {
      close();
      button.click();
      return;
    }
    if (window.GBDrivePicker && typeof window.GBDrivePicker.open === "function") {
      close();
      window.GBDrivePicker.open();
      return;
    }
    setStatus(t("gb-intake-drive-unavailable", "Drive is not available in this workspace."));
  }

  function open() {
    nodes();
    if (!els.sheet || !els.sheet.hidden) return;
    opener = document.activeElement;
    hideConsent();
    setStatus("");
    els.sheet.hidden = false;
    var first = els.sheet.querySelector('.gb-intake-row[data-gb-intake="camera"]');
    if (first && first.focus) first.focus({ preventScroll: true });
  }

  function close() {
    nodes();
    if (!els.sheet) return;
    els.sheet.hidden = true;
    hideConsent();
    setStatus("");
    if (opener && opener.focus) opener.focus({ preventScroll: true });
    opener = null;
  }

  function closest(target, selector) {
    return target && typeof target.closest === "function" ? target.closest(selector) : null;
  }

  function onDocumentClick(event) {
    var target = event.target;
    if (!target) return;
    if (closest(target, "#gbIntakeBtn")) {
      event.preventDefault();
      open();
      return;
    }
    nodes();
    if (!els.sheet || els.sheet.hidden || !els.sheet.contains(target)) return;
    if (closest(target, "[data-gb-intake-close]")) {
      event.preventDefault();
      close();
      return;
    }
    if (closest(target, "[data-gb-intake-allow]")) {
      event.preventDefault();
      if (!els.consent || els.consent.hidden || !els.consent.contains(target) ||
          pendingOwner !== owner() || els.consentKind?.value !== "camera") return;
      rememberConsent("camera");
      hideConsent();
      openCamera();
      return;
    }
    if (closest(target, "[data-gb-intake-deny]")) {
      event.preventDefault();
      hideConsent();
      setStatus(t("gb-intake-denied", "Permission denied. Enable it in your browser settings to use this option."));
      return;
    }
    var row = closest(target, ".gb-intake-row[data-gb-intake]");
    if (!row) return;
    event.preventDefault();
    var action = row.getAttribute("data-gb-intake");
    if (action === "camera") withConsent("camera", openCamera);
    else if (action === "photos") openPhotos();
    else if (action === "file") openFile();
    else if (action === "drive") openDrive();
  }

  /* The desktop Add control is a label for the hidden file input. Open the
     chooser instead, without disabling the existing input or its handlers. */
  function interceptAdd(event) {
    var target = event.target;
    if (!target || target.id === "messageFile" || !closest(target, "#fileBtn")) return;
    event.preventDefault();
    event.stopPropagation();
    open();
  }

  function onKeydown(event) {
    nodes();
    if (event.key === "Escape" && els.sheet && !els.sheet.hidden) {
      event.preventDefault();
      close();
    }
  }

  function invalidateSelection() {
    pickerSeq++;
    pendingOwner = "";
    if (els.sheet && !els.sheet.hidden) close();
  }
  function clearConsent() {
    grants = Object.create(null);
    invalidateSelection();
  }
  ["gb-chat-session-changed", "gb-tab-focused", "gb-bot-changed"]
    .forEach(function (name) { window.addEventListener(name, invalidateSelection); });
  document.addEventListener("gb-window-close", function (event) {
    if (event.detail?.id === "chat") invalidateSelection();
  });
  ["gb:auth:login", "gb:auth:logout", "gb:session:cleared", "pagehide"]
    .forEach(function (name) { window.addEventListener(name, clearConsent); });

  // The native chooser can return long after the calling chat disappeared.
  var chooser = null;
  document.addEventListener("click", function (event) {
    if (event.target?.id === "messageFile") chooser = pickerContext();
  }, true);
  document.addEventListener("change", function (event) {
    if (!event.isTrusted || event.target?.id !== "messageFile" || !chooser) return;
    if (!isCurrent(chooser)) {
      event.target.value = "";
      event.stopImmediatePropagation();
    }
    chooser = null;
  }, true);
  document.addEventListener("click", interceptAdd, true);
  document.addEventListener("click", onDocumentClick, false);
  document.addEventListener("keydown", onKeydown, false);
  window.addEventListener("gb-chat-ready", function () {
    els = {};
    nodes();
  });

  window.GBMediaInputs = {
    open: open,
    close: close,
    t: t,
    status: setStatus,
    appendFile: appendFile,
    bindPicker: bindPicker,
    consentOwner: owner,
    consentStored: consentStored,
    rememberConsent: rememberConsent,
    showConsent: showConsent,
    hideConsent: hideConsent,
    openCamera: openCamera,
  };
  window.GBIntakeSheet = { open: open, close: close };
})();
