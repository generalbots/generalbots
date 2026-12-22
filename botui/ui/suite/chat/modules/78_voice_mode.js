"use strict";

(function () {
  var BAR_COUNT = 32;
  var frame = null;
  var bars = [];
  var built = false;
  var transcript = "";

  function tr(key, fallback) {
    if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key);
      return value === key ? fallback : value;
    }
    return fallback;
  }

  function mode() {
    if (window.GBVoice && typeof GBVoice.getMode === "function") {
      return GBVoice.getMode() === "duplex" ? "duplex" : "turn_based";
    }
    return "turn_based";
  }

  function phase() {
    if (window.GBVoice && typeof GBVoice.getPhase === "function") {
      var p = GBVoice.getPhase();
      if (p && p !== "idle") return p;
    }
    if (window.speechSynthesis && window.speechSynthesis.speaking) return "speaking";
    return "idle";
  }

  function labelFor(p, currentMode) {
    if (p === "connecting") return tr("voice-mode-connecting", "Connecting duplex voice…");
    if (currentMode === "duplex") {
      if (p === "listening") return tr("voice-mode-live-listening", "Live voice — speak to interrupt");
      if (p === "thinking") return tr("voice-mode-thinking", "Thinking…");
      if (p === "speaking") return tr("voice-mode-live-speaking", "Live voice — speaking (interrupt anytime)");
      return tr("voice-mode-live-ready", "Live voice ready");
    }
    if (p === "listening") {
      return tr("voice-mode-fallback-listening", "Turn-based voice (duplex unavailable) — listening…");
    }
    if (p === "thinking") {
      return tr("voice-mode-fallback-thinking", "Turn-based voice (duplex unavailable) — thinking…");
    }
    if (p === "speaking") {
      return tr("voice-mode-fallback-speaking", "Turn-based voice (duplex unavailable) — speaking…");
    }
    return tr("voice-mode-fallback-idle", "Turn-based voice (duplex unavailable)");
  }

  function build() {
    if (built) return;
    built = true;
    var overlay = document.createElement("div");
    overlay.id = "gbVoiceMode";
    overlay.className = "gb-voice-mode";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.innerHTML =
      '<div class="gb-voice-mode-card">' +
      '<button type="button" class="gb-voice-mode-close">' +
      (window.GBIcons ? window.GBIcons.html("close", 16) : "") + '</button>' +
      '<div class="gb-voice-mode-eyebrow"></div>' +
      '<div class="gb-voice-mode-wave" aria-hidden="true"></div>' +
      '<div class="gb-voice-mode-status" role="status" aria-live="polite"></div>' +
      '<div class="gb-voice-mode-transcript"></div>' +
      '<button type="button" class="gb-voice-mode-end"></button></div>';
    var endLabel = tr("voice-mode-end", "End voice conversation");
    overlay.querySelector(".gb-voice-mode-close").setAttribute("aria-label", endLabel);
    overlay.querySelector(".gb-voice-mode-end").textContent = endLabel;
    overlay.querySelector(".gb-voice-mode-eyebrow").textContent = tr("voice-mode-title", "Voice conversation");
    document.body.appendChild(overlay);

    var wave = overlay.querySelector(".gb-voice-mode-wave");
    for (var i = 0; i < BAR_COUNT; i++) {
      var bar = document.createElement("span");
      bar.className = "gb-voice-mode-bar";
      wave.appendChild(bar);
      bars.push(bar);
    }

    function end() {
      if (window.GBVoice && GBVoice.setDuplex) GBVoice.setDuplex(false);
      close();
    }
    overlay.querySelector(".gb-voice-mode-close").addEventListener("click", end);
    overlay.querySelector(".gb-voice-mode-end").addEventListener("click", end);
    overlay.addEventListener("click", function (event) {
      if (event.target === overlay) end();
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && overlay.classList.contains("visible")) end();
    });
  }

  function updateTranscript(text) {
    var overlay = document.getElementById("gbVoiceMode");
    if (!overlay || !overlay.classList.contains("visible")) return;
    var value = typeof text === "string" ? text.trim() : "";
    transcript = value.length > 280 ? value.slice(0, 280) + "…" : value;
    overlay.querySelector(".gb-voice-mode-transcript").textContent = transcript;
  }

  function paint() {
    var overlay = document.getElementById("gbVoiceMode");
    if (!overlay || !overlay.classList.contains("visible")) return;
    var p = phase();
    var currentMode = mode();
    var status = overlay.querySelector(".gb-voice-mode-status");
    var label = labelFor(p, currentMode);
    if (status.textContent !== label) status.textContent = label;
    overlay.dataset.phase = p;
    overlay.dataset.mode = currentMode;
    var level = window.GBVoice && GBVoice.getLevel ? GBVoice.getLevel() : 0;
    var t = performance.now() / 1000;
    for (var i = 0; i < bars.length; i++) {
      var value;
      if (p === "listening") {
        value = 0.26 + Math.max(level, 0.22) * (0.45 + 0.55 * Math.abs(Math.sin(t * 4.2 + i * 0.55)));
      } else if (p === "speaking") {
        value = 0.40 + 0.52 * Math.abs(Math.sin(t * 7.5 + i * 0.8));
      } else if (p === "thinking" || p === "connecting") {
        value = 0.16 + 0.14 * Math.abs(Math.sin(t * 2.2 + i * 0.35));
      } else {
        value = 0.12;
      }
      bars[i].style.transform = "scaleY(" + Math.min(1, value).toFixed(3) + ")";
    }
    frame = requestAnimationFrame(paint);
  }

  function open() {
    build();
    var overlay = document.getElementById("gbVoiceMode");
    if (!overlay) return;
    overlay.classList.add("visible");
    if (!frame) frame = requestAnimationFrame(paint);
  }

  function close() {
    var overlay = document.getElementById("gbVoiceMode");
    if (overlay) {
      overlay.classList.remove("visible");
      transcript = "";
      overlay.querySelector(".gb-voice-mode-transcript").textContent = "";
    }
    if (frame) {
      cancelAnimationFrame(frame);
      frame = null;
    }
  }

  window.addEventListener("gb-voice-duplex", function (event) {
    if (event.detail && event.detail.enabled) open();
    else close();
  });

  window.addEventListener("gb-voice-transcript", function (event) {
    updateTranscript(event.detail?.text);
  });
  window.addEventListener("gb-chat-bot-complete", function (event) {
    updateTranscript(event.detail?.content);
  });
  window.addEventListener("gb:session:cleared", close);
  window.addEventListener("gb:auth:logout", close);

  window.GBVoiceMode = { open: open, close: close };
})();
