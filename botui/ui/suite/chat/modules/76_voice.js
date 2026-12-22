"use strict";

(function () {
  var MAX_RECORD_MS = 30000;
  var NO_SPEECH_MS = 12000;
  var SILENCE_MS = 1200;
  var SPEECH_RMS = 0.018;
  var SILENCE_RMS = 0.010;
  var requestSeq = 0;
  var state = {
    recorder: null,
    stream: null,
    chunks: [],
    mime: "",
    recording: false,
    starting: false,
    duplex: false,
    speechSeen: false,
    silenceTicks: 0,
    monitoring: false,
    tickTimer: null,
    audioCtx: null,
    analyser: null,
    maxTimer: null,
    noSpeechTimer: null,
    restartTimer: null,
    level: 0,
    phase: "idle",
    mode: "turn_based",
    fallbackReason: "",
    fallbackNotified: false,
    liveNotified: false,
    prevAutoSpeak: null,
    startedAt: 0,
  };

  function setPhase(phase) {
    if (state.phase === phase) return;
    state.phase = phase;
    try {
      window.dispatchEvent(new CustomEvent("gb-voice-state", {
        detail: { phase: phase, mode: state.mode, duplex: state.duplex },
      }));
    } catch (e) {   }
  }

  function tr(key, fallback) {
    if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key);
      return value === key ? fallback : value;
    }
    return fallback;
  }

  function notify(message, level) {
    var title = level === "error"
      ? tr("chat-voice", "Voice")
      : tr("chat-voice", "Voice");
    if (window.GBToasts && typeof GBToasts.show === "function") {
      GBToasts.show(title, message, level || "info");
    } else if (typeof window.showToast === "function") {
      window.showToast(message, level || "info");
    } else if (level === "error") {
      console.warn("voice:", message);
    }
  }
  function supported() {
    return !!(
      navigator.mediaDevices &&
      navigator.mediaDevices.getUserMedia &&
      window.MediaRecorder
    );
  }
  function pickMime() {
    if (!window.MediaRecorder || !MediaRecorder.isTypeSupported) return "";
    var candidates = [
      "audio/webm;codecs=opus",
      "audio/webm",
      "audio/ogg;codecs=opus",
      "audio/mp4",
    ];
    for (var i = 0; i < candidates.length; i++) {
      if (MediaRecorder.isTypeSupported(candidates[i])) return candidates[i];
    }
    return "";
  }
  function micButton() { return document.getElementById("voiceBtn"); }
  function duplexButton() { return document.getElementById("voiceDuplexBtn"); }

  function paint() {
    var mic = micButton();
    if (mic) {
      mic.classList.toggle("is-recording", state.recording);
      mic.setAttribute("aria-pressed", state.recording ? "true" : "false");
      var label = state.recording
        ? tr("chat-voice-stop", "Stop recording and send")
        : tr("chat-voice-input", "Voice input — click to speak");
      mic.title = label;
      mic.setAttribute("aria-label", label);
    }
    var duplex = duplexButton();
    if (duplex) {
      duplex.classList.toggle("active", state.duplex);
      duplex.setAttribute("aria-pressed", state.duplex ? "true" : "false");
      var duplexLabel;
      if (!state.duplex) {
        duplexLabel = tr("chat-voice-duplex-off", "Continuous voice — speak and listen hands-free.");
      } else if (state.mode === "duplex") {
        duplexLabel = tr("chat-voice-duplex-live", "Live voice on — speak anytime to interrupt. Click to stop.");
      } else {
        duplexLabel = tr("chat-voice-duplex-fallback", "Turn-based voice (duplex unavailable) — replies are spoken and the mic re-arms. Click to stop.");
      }
      duplex.title = duplexLabel;
      duplex.setAttribute("aria-label", duplexLabel);
    }
  }

  function cleanupStream() {
    if (state.tickTimer) {
      clearInterval(state.tickTimer);
      state.tickTimer = null;
    }
    if (state.maxTimer) {
      clearTimeout(state.maxTimer);
      state.maxTimer = null;
    }
    if (state.noSpeechTimer) {
      clearTimeout(state.noSpeechTimer);
      state.noSpeechTimer = null;
    }
    if (state.stream) {
      state.stream.getTracks().forEach(function (track) { track.stop(); });
      state.stream = null;
    }
    if (state.audioCtx) {
      try { state.audioCtx.close(); } catch (e) {   }
      state.audioCtx = null;
    }
    state.analyser = null;
    state.monitoring = false;
    state.recorder = null;
  }

  function monitorSilence(stream, recorder) {
    var Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return false;
    try {
      state.audioCtx = new Ctx();
      var source = state.audioCtx.createMediaStreamSource(stream);
      state.analyser = state.audioCtx.createAnalyser();
      state.analyser.fftSize = 512;
      source.connect(state.analyser);
    } catch (e) {
      state.analyser = null;
      return false;
    }
    if (state.audioCtx.state === "suspended" && typeof state.audioCtx.resume === "function") {
      state.audioCtx.resume().catch(function () {   });
    }
    var buffer = new Uint8Array(state.analyser.fftSize);
    var ticksPerSecond = 10;
    var silenceLimit = Math.round(SILENCE_MS / 1000 * ticksPerSecond);
    state.tickTimer = setInterval(function () {
      if (!state.analyser || recorder.state !== "recording") return;
      state.analyser.getByteTimeDomainData(buffer);
      var sum = 0;
      for (var i = 0; i < buffer.length; i++) {
        var v = (buffer[i] - 128) / 128;
        sum += v * v;
      }
      var rms = Math.sqrt(sum / buffer.length);
      state.level = Math.min(1, rms * 8);
      if (rms >= SPEECH_RMS) {
        state.speechSeen = true;
        state.silenceTicks = 0;
      } else if (state.speechSeen && rms <= SILENCE_RMS) {
        state.silenceTicks += 1;
        if (state.silenceTicks >= silenceLimit) stop();
      } else {
        state.silenceTicks = 0;
      }
    }, 100);
    return true;
  }

  function start() {
    if (state.recording || state.starting || document.hidden) return;
    if (!supported()) {
      notify(tr("chat-voice-unsupported", "Voice input needs microphone access, which the desktop app does not provide."), "error");
      return;
    }
    var request = ++requestSeq;
    state.starting = true;
    state.speechSeen = false;
    state.silenceTicks = 0;
    state.monitoring = false;
    navigator.mediaDevices
      .getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
      .then(function (stream) {
        if (request !== requestSeq || document.hidden) {
          stream.getTracks().forEach(function (track) { track.stop(); });
          if (request === requestSeq) state.starting = false;
          return;
        }
        state.stream = stream;
        state.mime = pickMime();
        var recorder;
        try {
          recorder = state.mime
            ? new MediaRecorder(stream, { mimeType: state.mime })
            : new MediaRecorder(stream);
        } catch (e) {
          notify(tr("chat-voice-unsupported", "This desktop app cannot record audio."), "error");
          cleanupStream();
          state.starting = false;
          return;
        }
        state.discard = false;
        state.recorder = recorder;
        state.chunks = [];
        recorder.ondataavailable = function (event) {
          if (state.recorder === recorder && event.data && event.data.size) state.chunks.push(event.data);
        };
        recorder.onstop = function () { if (state.recorder === recorder) finish(); };
        recorder.start();
        state.recording = true;
        state.starting = false;
        state.startedAt = Date.now();
        setPhase("listening");
        paint();
        state.monitoring = monitorSilence(stream, recorder);
        state.maxTimer = setTimeout(function () {
          if (state.recording) stop();
        }, MAX_RECORD_MS);
        if (state.monitoring) {
          state.noSpeechTimer = setTimeout(function () {
            if (state.recording && !state.speechSeen) {
              stop(true);
            }
          }, NO_SPEECH_MS);
        }
      })
      .catch(function (error) {
        if (request !== requestSeq) return;
        state.starting = state.recording = false;
        cleanupStream();
        var denied = error && (error.name === "NotAllowedError" || error.name === "SecurityError");
        notify(
          denied
            ? tr("chat-voice-denied", "Microphone permission was denied. Allow microphone access for the desktop app in your system settings to use voice.")
            : tr("chat-voice-error", "Could not start the microphone."),
          "error",
        );
      });
  }

  function stop(discard) {
    if (state.starting) { requestSeq++; state.starting = false; }
    if (!state.recording || !state.recorder) return;
    state.discard = state.discard || discard === true;
    if (state.recorder.state !== "inactive") {
      try { state.recorder.stop(); } catch (e) { finish(); }
    }
  }
  function extensionFor(mime) {
    if (mime.indexOf("mp4") !== -1) return "m4a";
    if (mime.indexOf("ogg") !== -1) return "ogg";
    return "webm";
  }

  function finish() {
    var chunks = state.chunks;
    var mime = state.mime || "audio/webm";
    var sawSpeech = state.speechSeen || !state.monitoring;
    var discard = state.discard === true || !sawSpeech;
    state.discard = false;
    state.recording = false;
    state.level = 0;
    state.startedAt = 0;
    state.chunks = [];
    cleanupStream();
    if (state.phase === "listening") setPhase("idle");
    paint();
    if (discard) {
      if (!state.duplex && !sawSpeech) {
        notify(tr("chat-voice-empty", "No speech was detected. Try again."), "warning");
      }
      if (state.duplex) scheduleNext();
      return;
    }
    var blob = new Blob(chunks, { type: mime });
    if (blob.size < 1200) {
      notify(tr("chat-voice-empty", "No speech was detected. Try again."), "warning");
      if (state.duplex) scheduleNext();
      return;
    }
    var file = new File([blob], "voice-" + Date.now() + "." + extensionFor(mime), { type: mime });
    var input = document.getElementById("messageFile");
    if (!input) return;
    try {
      var transfer = new DataTransfer();
      transfer.items.add(file);
      input.files = transfer.files;
    } catch (e) {
      notify(tr("chat-voice-error", "Could not attach the recording."), "error");
      return;
    }
    try {
      input.dispatchEvent(new Event("change", { bubbles: true }));
    } catch (e) {   }
    notify(
      tr("chat-voice-attached", "Voice message attached. Review it and press Send."),
      "success",
    );
  }

  function scheduleNext() {
    if (!state.duplex || state.mode === "duplex") return;
    if (state.restartTimer) clearTimeout(state.restartTimer);
    setPhase(window.speechSynthesis && window.speechSynthesis.speaking ? "speaking" : "listening");
    var waited = 0;
    (function waitForSpeech() {
      if (!state.duplex || state.mode === "duplex") return;
      var speaking = window.speechSynthesis && window.speechSynthesis.speaking;
      if (speaking && waited < 20000) {
        waited += 250;
        state.restartTimer = setTimeout(waitForSpeech, 250);
        return;
      }
      state.restartTimer = setTimeout(function () {
        if (state.duplex && state.mode !== "duplex" && !state.recording) start();
      }, 350);
    })();
  }
  window.GBVoiceCore = {
    state: state,
    setPhase: setPhase,
    paint: paint,
    notify: notify,
    tr: tr,
    startOneShot: start,
    stopOneShot: stop,
  };
  function setDuplex(enabled) {
    if (window.GBVoiceDuplex && typeof window.GBVoiceDuplex.control === "function") {
      window.GBVoiceDuplex.control(enabled === true);
      return;
    }
    state.duplex = enabled === true;
    state.mode = "turn_based";
    state.fallbackReason = "";
    if (state.duplex) {
      if (window.TTSState) window.TTSState.autoSpeak = true;
      paint();
      if (!state.recording && !state.starting) start();
    } else {
      if (state.restartTimer) {
        clearTimeout(state.restartTimer);
        state.restartTimer = null;
      }
      if (state.recording) stop();
      if (window.speechSynthesis) window.speechSynthesis.cancel();
      setPhase("idle");
      paint();
    }
    try {
      window.dispatchEvent(new CustomEvent("gb-voice-duplex", {
        detail: { enabled: state.duplex, mode: state.mode },
      }));
    } catch (e) {   }
  }
  function onVoiceClick(event) {
    var target = event.target;
    if (!target || typeof target.closest !== "function") return;
    if (target.closest("#voiceBtn")) {
      if (state.duplex) {
        setDuplex(false);
        return;
      }
      if (state.recording) stop();
      else start();
      return;
    }
    if (target.closest("#voiceDuplexBtn")) {
      setDuplex(!state.duplex);
    }
  }

  function bind() {
    if (!document.documentElement.dataset.gbVoiceBound) {
      document.documentElement.dataset.gbVoiceBound = "1";
      document.addEventListener("click", onVoiceClick, false);
    }
    paint();
  }
  window.addEventListener("gb-chat-ready", bind);
  window.addEventListener("gb-chat-bot-complete", function () {
    if (state.duplex && state.mode !== "duplex") scheduleNext();
  });
  /* #3708 — leaving the window is an explicit privacy boundary: discard an
     unfinished one-shot recording and stop a live session so no device track
     keeps running in the background. */
  function stopForPrivacy() {
    requestSeq++;
    state.starting = false;
    if (state.recording) {
      stop(true);
      state.recording = false;
      state.chunks = [];
      cleanupStream();
      state.startedAt = state.level = 0;
      setPhase("idle");
      paint();
    }
    if (state.duplex) setDuplex(false);
    else if (window.__GBVoiceDuplexInternal?.d?.active) window.GBVoiceDuplex?.stop();
  }
  document.addEventListener("visibilitychange", function () {
    if (document.hidden || document.visibilityState === "hidden") stopForPrivacy();
  });
  window.addEventListener("pagehide", stopForPrivacy);
  ["gb:auth:logout", "gb:session:cleared", "gb-chat-session-changed", "gb-tab-focused", "gb-bot-changed"]
    .forEach(function (name) { window.addEventListener(name, stopForPrivacy); });
  document.addEventListener("gb-window-close", function (event) {
    if (event.detail?.id === "chat") stopForPrivacy();
  });
  window.GBVoice = {
    start: start,
    stop: function () { stop(); },
    setDuplex: setDuplex,
    isRecording: function () { return state.recording; },
    isDuplex: function () { return state.duplex; },
    getMode: function () { return state.mode === "duplex" ? "duplex" : "turn_based"; },
    getLevel: function () {
      if (state.mode === "duplex" && window.GBVoiceDuplex && GBVoiceDuplex.getLevel) {
        return GBVoiceDuplex.getLevel();
      }
      return state.level;
    },
    getPhase: function () { return state.phase; },
    getElapsedMs: function () {
      return state.recording && state.startedAt ? Date.now() - state.startedAt : 0;
    },
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})();
