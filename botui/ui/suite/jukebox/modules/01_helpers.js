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

  function owner() {
    return JSON.stringify([window.GBSession?.credentialVersion?.(),
      window.__GB_SESSION__?.user_id, window.__GB_SESSION__?.bot_id]);
  }

  function csrfToken() {
    try {
      var match = String((window.document && window.document.cookie) || "")
        .match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      return "";
    }
  }

  function request(url, options) {
    var opts = options || {};
    var method = String(opts.method || "GET").toUpperCase();
    var headers = Object.assign({}, opts.headers || {});
    if (method !== "GET" && method !== "HEAD" &&
        !headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var token = csrfToken();
      if (token) headers["X-CSRF-Token"] = token;
    }
    var init = Object.assign({}, opts, {
      headers: headers,
      mode: "same-origin", credentials: "same-origin", cache: "no-store", redirect: "error"
    });
    return window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init);
  }

  function abortError() {
    var error = new Error("Aborted");
    error.name = "AbortError";
    return error;
  }

  function isAbort(error, signal, cancel) {
    return !!(signal && signal.aborted) || !!(cancel && cancel.aborted) ||
      !!(error && error.name === "AbortError");
  }

  function waitForRetry(delay, signal, cancel) {
    return new Promise(function (resolve, reject) {
      var timer = null;
      function aborted() {
        return !!(signal && signal.aborted) || !!(cancel && cancel.aborted);
      }
      function cleanup() {
        if (timer !== null) clearTimeout(timer);
        if (signal) signal.removeEventListener("abort", onAbort);
        if (cancel && typeof cancel.removeEventListener === "function") {
          cancel.removeEventListener("abort", onAbort);
        }
      }
      function onAbort() {
        cleanup();
        reject(abortError());
      }
      if (aborted()) { reject(abortError()); return; }
      timer = setTimeout(function () {
        cleanup();
        resolve();
      }, delay);
      if (signal) signal.addEventListener("abort", onAbort, { once: true });
      if (cancel && typeof cancel.addEventListener === "function") {
        cancel.addEventListener("abort", onAbort, { once: true });
      }
    });
  }

  function createRequestScope() {
    var entries = [];
    var seq = 0;
    function make() {
      var entry = {
        id: (seq += 1),
        aborted: false,
        listeners: [],
        controller: typeof AbortController === "function" ? new AbortController() : null
      };
      entry.signal = entry.controller ? entry.controller.signal : undefined;
      entry.addEventListener = function (type, fn) {
        if (type !== "abort") return;
        if (entry.aborted) { fn(); return; }
        entry.listeners.push(fn);
      };
      entry.removeEventListener = function (type, fn) {
        if (type !== "abort") return;
        var index = entry.listeners.indexOf(fn);
        if (index !== -1) entry.listeners.splice(index, 1);
      };
      entry.abort = function () {
        if (entry.aborted) return;
        entry.aborted = true;
        if (entry.controller) {
          try { entry.controller.abort(); } catch (error) { /* already aborted */ }
        }
        var handlers = entry.listeners.slice();
        entry.listeners = [];
        handlers.forEach(function (fn) {
          try { fn(); } catch (error) { /* abort listener failed */ }
        });
      };
      entries.push(entry);
      return entry;
    }
    function drop(entry) {
      if (!entry) return;
      var index = entries.indexOf(entry);
      if (index !== -1) entries.splice(index, 1);
    }
    function abortAll() {
      entries.slice().forEach(function (entry) {
        try { entry.abort(); } catch (error) { /* already aborted */ }
      });
      entries = [];
    }
    return { make: make, drop: drop, abortAll: abortAll };
  }

  async function apiFetch(url, options) {
    options = options || {};
    options.headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    var active = owner();
    var response = await request(url, options);
    var body = await response.json().catch(function () { return {}; });
    if (active !== owner()) throw abortError();
    if (!response.ok) throw new Error(body.detail || body.error || "Request failed (" + response.status + ")");
    return body;
  }

  async function audioBlob(path, options) {
    var signal = options && options.signal;
    var cancel = options && options.cancel;
    var active = owner();
    var url = "/api/jukebox/audio?path=" + encodeURIComponent(path);
    var lastError = null;
    function aborted() {
      return active !== owner() || !!(signal && signal.aborted) || !!(cancel && cancel.aborted);
    }
    for (var attempt = 0; attempt < 3; attempt += 1) {
      if (aborted()) throw abortError();
      try {
        var response = await request(url, { signal: signal });
        if (!response.ok) {
          var body = await response.json().catch(function () { return {}; });
          var responseError = new Error(body.detail || body.error || "Generated audio is unavailable");
          if (aborted()) throw abortError();
          if (response.status < 500 || attempt === 2) {
            responseError.permanent = true;
            throw responseError;
          }
          lastError = responseError;
        } else {
          if (aborted()) throw abortError();
          var blob = await response.blob();
          if (aborted()) throw abortError();
          return blob;
        }
      } catch (error) {
        if (isAbort(error, signal, cancel)) throw error && error.name === "AbortError" ? error : abortError();
        lastError = error;
        if (error?.permanent || attempt === 2) throw error;
      }
      if (aborted()) throw abortError();
      try {
        await waitForRetry(400 * (attempt + 1), signal, cancel);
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

  function wantsFixture(search) {
    return /[?&]fixture=1(?:[&#]|$)/.test(String(search || ""));
  }

  function withFixture(url, fixture) {
    if (!fixture) return url;
    return url + (url.indexOf("?") === -1 ? "?" : "&") + "fixture=1";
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

  // #4748 — mode normalization lives in 05_studio_helpers.js, but this module
  // also runs in the focused #4365 regression sandbox without that module.
  function normalizeMode(value) {
    var raw = String(value == null ? "" : value).trim().toLowerCase().replace(/[-\s]+/g, "_");
    if (/^(instrumental|inst|radio|music_only|instrumental_radio)$/.test(raw)) return "instrumental";
    if (/^(vocal_variation|vocalvariation|variation|vocal_variant|remix_vocal)$/.test(raw)) return "vocal_variation";
    if (/^(song|full|vocal|vocals|complete|lyrics)$/.test(raw)) return "song";
    return "";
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
    var rawMode = normalizeMode(track && track.mode) || normalizeMode(pending && pending.mode);
    var instrumental = track && typeof track.instrumental === "boolean"
      ? track.instrumental
      : pending && typeof pending.instrumental === "boolean" ? pending.instrumental : rawMode === "instrumental";
    var mode = rawMode || (instrumental ? "instrumental" : "song");
    return {
      path: track.audio_path,
      title: String(track.title || (pending && pending.title) || ""),
      genre: pending && pending.genre,
      fixture: !!(track && (track.fixture === true || track.source === "fixture")),
      id: "track-" + requestId + "-" + String(sourceId || index || 0),
      meta: trackMeta(track),
      mode: mode,
      instrumental: mode === "instrumental",
      vocals: mode !== "instrumental",
      brief: String((pending && pending.brief) || (track && track.brief) || ""),
      lyrics: String((pending && pending.lyrics) || (track && track.lyrics) || ""),
      vocalStyle: String((pending && pending.vocalStyle) || (track && track.vocal_style) || ""),
      variationOf: String((pending && pending.variationOf) || (track && track.variation_of) || ""),
      duration: track && Number.isFinite(track.duration) && track.duration > 0 ? track.duration : null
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
    createRequestScope: createRequestScope,
    apiFetch: apiFetch,
    audioBlob: audioBlob,
    escapeHtml: escapeHtml,
    formatTime: formatTime,
    buildPayload: buildPayload,
    loadGenre: loadGenre,
    saveGenre: saveGenre,
    wantsFixture: wantsFixture,
    withFixture: withFixture,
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
