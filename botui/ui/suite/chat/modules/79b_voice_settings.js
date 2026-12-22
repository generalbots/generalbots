"use strict";

/* #3708 — one Voice entry point. The microphone still records through
   76_voice.js, while continuous voice and read-aloud move into this labeled
   settings surface. Recording stays visible in the composer, and the privacy
   note stays on screen. */
(function () {
  if (window.GBVoiceSettings) return;

  var els = {};
  var opener = null;
  var pendingAction = null;
  var pendingOwner = "";
  var timer = null;
  var startedAt = 0;
  var wasActive = false;
  var recordingHome = null;
  var recordingAnchor = null;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function el(tag, className, text, id) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    if (id) node.id = id;
    return node;
  }

  function nodes() {
    els.voice = els.voice || document.getElementById("gbVoiceSettings");
    els.list = els.list || document.getElementById("gbVoiceSettingsList");
    els.consent = els.consent || document.getElementById("gbVoiceConsent");
    els.consentTitle = els.consentTitle || document.getElementById("gbVoiceConsentTitle");
    els.consentDetail = els.consentDetail || document.getElementById("gbVoiceConsentDetail");
    els.status = els.status || document.getElementById("gbVoiceSettingsStatus");
    els.recording = els.recording || document.getElementById("gbVoiceRecording");
    els.recordingLabel = els.recordingLabel || document.getElementById("gbVoiceRecordingLabel");
    els.recordingTimer = els.recordingTimer || document.getElementById("gbVoiceRecordingTimer");
    els.recordingLive = els.recordingLive || document.getElementById("gbVoiceRecordingLive");
    return els;
  }

  function setStatus(text) {
    nodes();
    if (els.status) els.status.textContent = text || "";
  }

  function build() {
    if (document.getElementById("gbVoiceSettings")) return;
    var overlay = el("div", "gb-voice-settings");
    overlay.id = "gbVoiceSettings";
    overlay.hidden = true;
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-labelledby", "gbVoiceSettingsTitle");
    overlay.setAttribute("aria-describedby", "gbVoicePrivacy");

    var backdrop = el("div", "gb-voice-settings-backdrop");
    backdrop.setAttribute("data-gb-voice-close", "");
    overlay.appendChild(backdrop);

    var panel = el("div", "gb-voice-settings-panel");
    panel.appendChild(el("div", "gb-voice-settings-grab"));
    panel.lastChild.setAttribute("aria-hidden", "true");
    panel.appendChild(el("div", "gb-voice-settings-title", t("gb-voice-settings-title", "Voice"), "gbVoiceSettingsTitle"));

    var consent = el("div", "gb-voice-settings-consent");
    consent.id = "gbVoiceConsent";
    consent.hidden = true;
    consent.appendChild(el("div", "gb-voice-settings-consent-title", "", "gbVoiceConsentTitle"));
    consent.appendChild(el("div", "gb-voice-settings-consent-detail", "", "gbVoiceConsentDetail"));
    var consentActions = el("div", "gb-voice-settings-consent-actions");
    var allow = el("button", "gb-voice-settings-allow", t("gb-intake-allow", "Allow"));
    allow.type = "button";
    allow.setAttribute("data-gb-voice-allow", "");
    var deny = el("button", "", t("gb-intake-deny", "Deny"));
    deny.type = "button";
    deny.setAttribute("data-gb-voice-deny", "");
    consentActions.appendChild(allow);
    consentActions.appendChild(deny);
    consent.appendChild(consentActions);
    panel.appendChild(consent);

    var list = el("div", "gb-voice-settings-list");
    list.id = "gbVoiceSettingsList";
    panel.appendChild(list);

    var recording = el("div", "gb-voice-settings-recording");
    recording.id = "gbVoiceSettingsRecording";
    panel.appendChild(recording);

    var status = el("div", "gb-voice-settings-status");
    status.id = "gbVoiceSettingsStatus";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    panel.appendChild(status);

    panel.appendChild(el(
      "div",
      "gb-voice-settings-privacy",
      t("gb-voice-privacy", "Voice messages stay in your draft until you press Send. Live voice streams microphone audio and sends transcribed messages automatically."),
      "gbVoicePrivacy",
    ));

    var done = el("button", "gb-intake-cancel", t("gb-intake-cancel", "Cancel"));
    done.type = "button";
    done.setAttribute("data-gb-voice-close", "");
    panel.appendChild(done);

    overlay.appendChild(panel);
    document.body.appendChild(overlay);
    els = {};
  }

  function moveTools() {
    build();
    nodes();
    if (!els.list) return;
    ["ttsToggle", "voiceDuplexBtn"].forEach(function (id) {
      var button = document.getElementById(id);
      if (!button || button.parentNode === els.list) return;
      button.classList.add("gb-voice-settings-row");
      els.list.appendChild(button);
    });
  }

  function rememberMic() {
    if (window.GBMediaInputs && typeof window.GBMediaInputs.rememberConsent === "function") {
      window.GBMediaInputs.rememberConsent("mic");
      return;
    }
  }

  function micAllowed() {
    if (window.GBMediaInputs && typeof window.GBMediaInputs.consentStored === "function") {
      return window.GBMediaInputs.consentStored("mic");
    }
    return false;
  }

  function showConsent(action) {
    nodes();
    pendingAction = action || null;
    pendingOwner = window.GBMediaInputs?.consentOwner?.();
    if (!els.consent) {
      pendingAction = null;
      setStatus(t("gb-intake-denied", "Permission denied."));
      return;
    }
    if (els.consentTitle) els.consentTitle.textContent = t("gb-intake-mic-title", "Allow microphone access?");
    if (els.consentDetail) els.consentDetail.textContent = action === startDuplex
      ? t("gb-intake-live-detail", "Start live voice? Microphone audio will stream to the server and transcribed messages will be sent automatically until you stop.")
      : t("gb-intake-mic-detail", "Chat needs your microphone to record a voice message.");
    els.consent.hidden = false;
    setStatus("");
    var allow = els.consent.querySelector("[data-gb-voice-allow]");
    if (allow && allow.focus) allow.focus({ preventScroll: true });
  }

  function hideConsent() {
    nodes();
    if (els.consent) els.consent.hidden = true;
    pendingOwner = "";
    pendingAction = null;
  }

  function rememberHome() {
    nodes();
    if (recordingHome || !els.recording) return;
    recordingHome = els.recording.parentNode;
    recordingAnchor = els.recording.nextSibling;
  }

  function open() {
    build();
    nodes();
    if (!els.voice) return;
    if (els.voice.hidden) opener = document.activeElement;
    els.voice.hidden = false;
    rememberHome();
    var slot = document.getElementById("gbVoiceSettingsRecording");
    if (slot && els.recording && els.recording.parentNode !== slot) slot.appendChild(els.recording);
    moveTools();
    var first = els.list && els.list.querySelector(".gb-voice-settings-row");
    if (first && first.focus) first.focus({ preventScroll: true });
  }

  function close() {
    nodes();
    if (!els.voice) return;
    els.voice.hidden = true;
    if (recordingHome && els.recording && els.recording.parentNode !== recordingHome) {
      recordingHome.insertBefore(els.recording, recordingAnchor);
    }
    hideConsent();
    setStatus("");
    if (opener && opener.focus) opener.focus({ preventScroll: true });
    opener = null;
  }

  function startDictation() {
    if (window.GBVoice && typeof window.GBVoice.start === "function") window.GBVoice.start();
    sync();
  }

  function startDuplex() {
    if (window.GBVoice && typeof window.GBVoice.setDuplex === "function") window.GBVoice.setDuplex(true);
    sync();
  }

  function formatTime(ms) {
    var total = Math.max(0, Math.floor((Number(ms) || 0) / 1000));
    var minutes = Math.floor(total / 60);
    var seconds = total % 60;
    return minutes + ":" + (seconds < 10 ? "0" : "") + seconds;
  }

  function tick() {
    nodes();
    if (els.recordingTimer) els.recordingTimer.textContent = formatTime(Date.now() - startedAt);
  }

  function announce(text) {
    nodes();
    if (els.recordingLive) els.recordingLive.textContent = text;
  }

  function activeMode() {
    var voice = window.GBVoice;
    if (!voice) return "";
    if (typeof voice.isDuplex === "function" && voice.isDuplex()) return "duplex";
    if (typeof voice.isRecording === "function" && voice.isRecording()) return "one-shot";
    return "";
  }

  function sync() {
    nodes();
    var mode = activeMode();
    var active = !!mode;
    if (els.recording) els.recording.hidden = !active;
    if (active) {
      if (els.recordingLabel) {
        els.recordingLabel.textContent = mode === "duplex"
          ? t("gb-voice-recording-live", "Live voice")
          : t("gb-voice-recording", "Recording");
      }
      if (!wasActive) {
        startedAt = Date.now();
        tick();
        if (timer) clearInterval(timer);
        timer = setInterval(tick, 1000);
        announce(t("gb-voice-recording-started", "Recording started. Use Stop to finish."));
      }
    } else {
      if (wasActive) {
        announce(t("gb-voice-recording-stopped", "Recording stopped."));
        if (timer) clearInterval(timer);
        timer = null;
        if (els.recordingTimer) els.recordingTimer.textContent = "0:00";
      }
    }
    wasActive = active;
    return mode;
  }

  function closest(target, selector) {
    return target && typeof target.closest === "function" ? target.closest(selector) : null;
  }

  function onDocumentClick(event) {
    var target = event.target;
    if (!target) return;
    if (closest(target, "#voiceBtn")) {
      open();
      if (!micAllowed()) {
        event.preventDefault();
        event.stopPropagation();
        showConsent(startDictation);
      }
      return;
    }
    if (closest(target, "#voiceDuplexBtn")) {
      open();
      if (!window.GBVoice?.isDuplex?.()) {
        event.preventDefault();
        event.stopPropagation();
        showConsent(startDuplex);
      }
      return;
    }
    if (closest(target, "[data-gb-voice-close]")) {
      event.preventDefault();
      close();
      return;
    }
    if (closest(target, "[data-gb-voice-allow]")) {
      event.preventDefault();
      if (!pendingAction || els.voice?.hidden || !els.consent || els.consent.hidden ||
          !els.consent.contains(target) || pendingOwner !== window.GBMediaInputs?.consentOwner?.()) return;
      var action = pendingAction;
      if (action === startDictation) rememberMic();
      hideConsent();
      if (action) action();
      return;
    }
    if (closest(target, "[data-gb-voice-deny]")) {
      event.preventDefault();
      hideConsent();
      setStatus(t("gb-intake-denied", "Permission denied. Enable it in your browser settings to use this option."));
    }
  }

  function onKeydown(event) {
    nodes();
    if (event.key === "Escape" && els.voice && !els.voice.hidden) {
      event.preventDefault();
      close();
    }
  }

  function stopButton() {
    var voice = window.GBVoice;
    if (!voice) return;
    if (typeof voice.isDuplex === "function" && voice.isDuplex()) {
      if (typeof voice.setDuplex === "function") voice.setDuplex(false);
    } else if (typeof voice.stop === "function") {
      voice.stop();
    }
    sync();
  }

  function bind() {
    build();
    moveTools();
    nodes();
    if (els.voice && !els.voice.dataset.gbVoiceBound) {
      els.voice.dataset.gbVoiceBound = "1";
      var stop = document.getElementById("gbVoiceRecordingStop");
      if (stop) stop.addEventListener("click", stopButton);
    }
    sync();
  }

  ["gb:auth:login", "gb:auth:logout", "gb:session:cleared", "pagehide", "gb-chat-session-changed", "gb-tab-focused"]
    .forEach(function (name) { window.addEventListener(name, close); });
  document.addEventListener("gb-window-close", function (event) {
    if (event.detail?.id === "chat") close();
  });
  document.addEventListener("click", onDocumentClick, true);
  document.addEventListener("keydown", onKeydown, false);
  window.addEventListener("gb-voice-state", sync);
  window.addEventListener("gb-voice-duplex", sync);
  window.addEventListener("gb-chat-ready", bind);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }

  window.GBVoiceSettings = { open: open, close: close, sync: sync };
})();
