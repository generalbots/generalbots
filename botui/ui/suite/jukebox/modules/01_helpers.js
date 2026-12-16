"use strict";

// #3520 — transport helpers for the JukeBox app. Kept in a module so the
// interaction file stays under the 450-line limit.
(function (window) {
  if (window.GBJukeboxHelpers) return;

  var VOLUME_KEY = "gb_jukebox_volume_v1";
  var GENRES = {
    ambient: { label: "Ambient", prompt: "spacious ambient soundscape, evolving analog pads, soft piano fragments, subtle field textures, slow meditative movement" },
    lofi: { label: "Lo-fi Hip Hop", prompt: "dusty lo-fi hip hop beat, warm vinyl texture, mellow Rhodes chords, relaxed drums, gentle bass groove" },
    jazz: { label: "Jazz", prompt: "intimate modern jazz quartet, expressive piano, upright bass, brushed drums, lyrical saxophone improvisation" },
    classical: { label: "Classical", prompt: "contemporary classical chamber ensemble, expressive strings and piano, elegant development, natural concert hall acoustics" },
    electronic: { label: "Electronic", prompt: "modern electronic groove, crisp programmed drums, layered synthesizers, deep bass, evolving melodic hooks" },
    synthwave: { label: "Synthwave", prompt: "retro synthwave drive, analog arpeggios, gated drums, neon bass line, cinematic 1980s atmosphere" },
    bossa: { label: "Brazilian Bossa", prompt: "Brazilian bossa nova ensemble, nylon guitar, subtle percussion, acoustic bass, warm Rhodes, relaxed sophisticated harmony" },
    cinematic: { label: "Cinematic", prompt: "cinematic orchestral score, patient strings, restrained percussion, atmospheric synth layers, broad emotional final lift" },
    acoustic: { label: "Acoustic", prompt: "warm acoustic guitar composition, fingerpicked patterns, gentle piano, light hand percussion, organic intimate recording" },
    chillhouse: { label: "Chill House", prompt: "sunset chill house, soft four-on-the-floor groove, rounded bass, airy synth chords, understated melodic lead" }
  };

  function resizeHostWindow(root) {
    var host = root.closest(".window-element-glass");
    if (!host) return;
    var width = Math.min(430, Math.max(340, window.innerWidth - 28));
    var height = Math.min(590, Math.max(480, window.innerHeight - 72));
    host.style.width = width + "px";
    host.style.height = height + "px";
    host.style.maxWidth = "calc(100vw - 16px)";
    host.style.maxHeight = "calc(100vh - 54px)";
  }

  function loadVolume() {
    try {
      var stored = Number(localStorage.getItem(VOLUME_KEY));
      return Number.isFinite(stored) && stored >= 0 && stored <= 100 ? stored : 70;
    } catch (error) {
      return 70;
    }
  }

  function saveVolume(value) {
    try { localStorage.setItem(VOLUME_KEY, String(value)); }
    catch (error) { /* ignore blocked storage */ }
  }

  function getToken() {
    return (typeof window.getAccessToken === "function" && window.getAccessToken()) ||
      sessionStorage.getItem("gb_access_token") || localStorage.getItem("gb_access_token");
  }

  function abortError() {
    var error = new Error("Aborted");
    error.name = "AbortError";
    return error;
  }

  function isAbort(error, signal) {
    return !!(signal && signal.aborted) || !!(error && error.name === "AbortError");
  }

  function waitForRetry(delay, signal) {
    return new Promise(function (resolve, reject) {
      if (signal && signal.aborted) { reject(abortError()); return; }
      var timer = setTimeout(function () {
        if (signal) signal.removeEventListener("abort", onAbort);
        resolve();
      }, delay);
      function onAbort() {
        clearTimeout(timer);
        reject(abortError());
      }
      if (signal) signal.addEventListener("abort", onAbort, { once: true });
    });
  }

  async function apiFetch(url, options) {
    options = options || {};
    options.headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    var token = getToken();
    if (token) options.headers.Authorization = "Bearer " + token;
    var response = await fetch(url, options);
    var body = await response.json().catch(function () { return {}; });
    if (!response.ok) throw new Error(body.detail || body.error || "Request failed (" + response.status + ")");
    return body;
  }

  async function audioBlob(path, options) {
    var signal = options && options.signal;
    var headers = {};
    var token = getToken();
    if (token) headers.Authorization = "Bearer " + token;
    var url = "/api/jukebox/audio?path=" + encodeURIComponent(path);
    var lastError = null;
    for (var attempt = 0; attempt < 3; attempt += 1) {
      if (signal && signal.aborted) throw abortError();
      try {
        var response = await fetch(url, { headers: headers, cache: "no-store", signal: signal });
        if (!response.ok) {
          var body = await response.json().catch(function () { return {}; });
          var responseError = new Error(body.detail || body.error || "Generated audio is unavailable");
          if (response.status < 500 || attempt === 2) throw responseError;
          lastError = responseError;
        } else {
          return await response.blob();
        }
      } catch (error) {
        if (isAbort(error, signal)) throw error && error.name === "AbortError" ? error : abortError();
        lastError = error;
        if (attempt === 2) throw error;
      }
      try {
        await waitForRetry(400 * (attempt + 1), signal);
      } catch (error) {
        throw error;
      }
    }
    throw lastError || new Error("Generated audio is unavailable");
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (character) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[character];
    });
  }

  function formatTime(seconds) {
    var value = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
    return String(Math.floor(value / 60)).padStart(2, "0") + ":" + String(value % 60).padStart(2, "0");
  }

  function loadGenre(key) {
    try { return localStorage.getItem(key) || "ambient"; }
    catch (error) { return "ambient"; }
  }

  function saveGenre(key, value) {
    try { localStorage.setItem(key, value); }
    catch (error) { /* ignore blocked storage */ }
  }

  function buildPayload(genre, sequence) {
    return {
      title: genre.label + " Radio " + String(sequence).padStart(2, "0"),
      simple_mode: false,
      prompt: genre.prompt + ". Instrumental music only. No vocals, no singing, no spoken word, no voice, no choir, and no vocal samples.",
      description: "",
      lyrics: "",
      instrumental: true,
      duration: 60,
      batch_size: 1,
      inference_steps: sequence === 1 ? 4 : 2,
      thinking: false,
      enhance: false,
      audio_format: "wav"
    };
  }

  // Real metadata from the ACE-Step job, when the engine reports it.
  function trackMeta(track) {
    if (!track) return null;
    var parts = [];
    if (Number.isFinite(track.duration) && track.duration > 0) parts.push(formatTime(track.duration));
    if (Number.isFinite(track.bpm) && track.bpm > 0) parts.push(track.bpm + " BPM");
    if (track.key_scale) parts.push(String(track.key_scale));
    if (track.time_signature) parts.push(String(track.time_signature) + "/4");
    return parts.length ? { parts: parts, line: parts.join(" · ") } : null;
  }

  function trackFromResult(track, pending, index) {
    var sourceId = track && (track.track_id || track.id || track.audio_path);
    var requestId = pending && pending.id ? pending.id : "generated";
    return {
      path: track.audio_path,
      title: String(track.title || (pending && pending.title) || ""),
      genre: pending.genre,
      id: "track-" + requestId + "-" + String(sourceId || index || 0),
      meta: trackMeta(track)
    };
  }

  function trackDetail(track) {
    return track && track.meta ? track.meta.line : "";
  }

  function queueMarkup(entries, translate) {
    var t = typeof translate === "function"
      ? translate
      : function (key, fallback) { return fallback; };
    return entries.slice(0, 7).map(function (entry, index) {
      var number = String(index + 1).padStart(2, "0");
      var detail = entry.status + (entry.detail ? " · " + entry.detail : "");
      var actions = entry.ready && entry.trackId
        ? '<div class="track-actions" role="group" aria-label="' +
          escapeHtml(t("jukebox-queue-actions", "Track actions")) + '">' +
          '<button type="button" class="track-action" data-queue-action="play-next" data-track-id="' +
          escapeHtml(entry.trackId) + '" data-i18n="jukebox-play-next" data-i18n-aria-label="jukebox-play-next-label" aria-label="' +
          escapeHtml(t("jukebox-play-next-label", "Play this track next")) + '">' +
          escapeHtml(t("jukebox-play-next", "Play next")) + '</button>' +
          '<button type="button" class="track-action" data-queue-action="remove" data-track-id="' +
          escapeHtml(entry.trackId) + '" data-i18n="jukebox-remove-from-queue" data-i18n-aria-label="jukebox-remove-from-queue-label" aria-label="' +
          escapeHtml(t("jukebox-remove-from-queue-label", "Remove this track from the queue")) + '">' +
          escapeHtml(t("jukebox-remove-from-queue", "Remove")) + '</button>' +
          '</div>'
        : "";
      return '<li data-number="' + number + '" class="' +
        (entry.current ? "current " : "") + (entry.pending ? "pending" : "") + '">' +
        '<i class="jukebox-vinyl" aria-hidden="true"><b>' + number + "</b></i>" +
        '<strong title="' + escapeHtml(entry.title) + '">' + escapeHtml(entry.title) + "</strong>" +
        '<span title="' + escapeHtml(detail) + '">' + escapeHtml(detail) + "</span>" + actions + "</li>";
    }).join("");
  }

  function nowPlayingText(current, playing, stopped, t) {
    if (!current) return t("jukebox-now-playing-none", "NOT PLAYING");
    var prefix = playing
      ? t("jukebox-now-playing", "NOW PLAYING")
      : stopped ? t("jukebox-stopped", "STOPPED") : t("jukebox-paused", "PAUSED");
    return prefix + ": " + current.title;
  }

  function genreOptions() {
    return Object.keys(GENRES).map(function (key) { return GENRES[key].label; }).join(", ");
  }

  function chatContext(station, options, t) {
    return t("jukebox-chat-context",
      "Selected station: {station}. Supported stations: {stations}.",
      { station: station, stations: options });
  }

  function previewText(station, playing, active, t) {
    return playing
      ? t("jukebox-preview-differs",
        "Preview: {station}. {playing} keeps playing until you tune.",
        { station: station, playing: active })
      : t("jukebox-preview-ready",
        "Preview: {station}. Press play to start this station.",
        { station: station });
  }

  window.GBJukeboxHelpers = {
    GENRES: GENRES,
    resizeHostWindow: resizeHostWindow,
    loadVolume: loadVolume,
    saveVolume: saveVolume,
    apiFetch: apiFetch,
    audioBlob: audioBlob,
    escapeHtml: escapeHtml,
    formatTime: formatTime,
    buildPayload: buildPayload,
    loadGenre: loadGenre,
    saveGenre: saveGenre,
    trackMeta: trackMeta,
    trackFromResult: trackFromResult,
    trackDetail: trackDetail,
    queueMarkup: queueMarkup,
    nowPlayingText: nowPlayingText,
    genreOptions: genreOptions,
    chatContext: chatContext,
    previewText: previewText
  };
})(window);
