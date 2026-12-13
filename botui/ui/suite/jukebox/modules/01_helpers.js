"use strict";

// #3520 — transport helpers for the JukeBox app. Kept in a module so the
// interaction file stays under the 450-line limit.
(function (window) {
  if (window.GBJukeboxHelpers) return;

  var VOLUME_KEY = "gb_jukebox_volume_v1";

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

  async function audioBlob(path) {
    var headers = {};
    var token = getToken();
    if (token) headers.Authorization = "Bearer " + token;
    var url = "/api/jukebox/audio?path=" + encodeURIComponent(path);
    var lastError = null;
    for (var attempt = 0; attempt < 3; attempt += 1) {
      try {
        var response = await fetch(url, { headers: headers, cache: "no-store" });
        if (!response.ok) {
          var body = await response.json().catch(function () { return {}; });
          var responseError = new Error(body.detail || body.error || "Generated audio is unavailable");
          if (response.status < 500 || attempt === 2) throw responseError;
          lastError = responseError;
        } else {
          return await response.blob();
        }
      } catch (error) {
        lastError = error;
        if (attempt === 2) throw error;
      }
      await new Promise(function (resolve) { setTimeout(resolve, 400 * (attempt + 1)); });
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

  window.GBJukeboxHelpers = {
    resizeHostWindow: resizeHostWindow,
    loadVolume: loadVolume,
    saveVolume: saveVolume,
    apiFetch: apiFetch,
    audioBlob: audioBlob,
    escapeHtml: escapeHtml,
    formatTime: formatTime,
    buildPayload: buildPayload,
    loadGenre: loadGenre,
    saveGenre: saveGenre
  };
})(window);
