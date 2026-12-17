"use strict";

/* #4410 — owned media handles for the Photos gallery. One store per gallery
   owns its aborts, queued reads, thumbnail/preview URLs and temporary preview
   URLs, and releases only the URLs no live consumer (such as the desktop
   wallpaper) still uses. */
(function (window) {
  if (window.GBPhotosMedia) return;

  function authHeaders() {
    const headers = { "Content-Type": "application/json" };
    const security = window.GBSecurity;
    return security && typeof security.buildAuthHeaders === "function"
      ? security.buildAuthHeaders(headers) : headers;
  }

  function mimeFromName(name) {
    const n = String(name || "").toLowerCase();
    if (n.endsWith(".png")) return "image/png";
    if (n.endsWith(".jpg") || n.endsWith(".jpeg")) return "image/jpeg";
    if (n.endsWith(".gif")) return "image/gif";
    if (n.endsWith(".webp")) return "image/webp";
    if (n.endsWith(".bmp")) return "image/bmp";
    if (n.endsWith(".svg")) return "image/svg+xml";
    if (n.endsWith(".avif")) return "image/avif";
    return "application/octet-stream";
  }

  function base64ToBlob(base64, mime) {
    const clean = String(base64 || "").replace(/\s/g, "");
    const binary = atob(clean);
    const len = binary.length;
    const bytes = new Uint8Array(len);
    for (let i = 0; i < len; i++) bytes[i] = binary.charCodeAt(i);
    return new Blob([bytes], { type: mime || "application/octet-stream" });
  }

  function abortError() {
    const error = new Error("Aborted");
    error.name = "AbortError";
    return error;
  }

  function retainedUrl(url) {
    if (!url) return false;
    const wallpapers = window.GBPhotosWallpapers;
    if (wallpapers && typeof wallpapers.activePhotoUrl === "function" && wallpapers.activePhotoUrl() === url) {
      return true;
    }
    const body = document.body;
    const background = body && body.style ? String(body.style.backgroundImage || "") : "";
    return !!background && background.indexOf(url) !== -1;
  }

  async function fetchImageBlob(path, name, signal) {
    const resp = await fetch("/api/files/download", {
      method: "POST",
      headers: authHeaders(),
      credentials: "same-origin",
      body: JSON.stringify({ path: path, scope: "user" }),
      signal: signal || undefined,
    });
    if (!resp.ok) throw new Error("HTTP " + resp.status);
    const contentType = (resp.headers.get("content-type") || "").toLowerCase();
    if (contentType.indexOf("application/json") !== -1) {
      const data = await resp.json();
      if (!data || !data.content) throw new Error("No image content");
      const mime = data.mime || data.mime_type || data.content_type || mimeFromName(name || path);
      return base64ToBlob(data.content, mime);
    }
    const blob = await resp.blob();
    if (blob && blob.type) return blob;
    return new Blob([blob], { type: mimeFromName(name || path) });
  }

  function createStore() {
    const urls = new Map();
    const pending = new Map();
    const tempUrls = new Set();
    const controllers = new Set();
    const revoked = new Set();

    function revokeUrl(url) {
      if (!url || revoked.has(url)) return;
      revoked.add(url);
      try { URL.revokeObjectURL(url); } catch (_) {
        window.gbLogError ? window.gbLogError(_, "revokeUrl") : console.error("revokeUrl", _);
      }
    }

    function makeController() {
      if (typeof AbortController !== "function") return null;
      const controller = new AbortController();
      controllers.add(controller);
      return controller;
    }

    function releaseController(controller) {
      if (controller) controllers.delete(controller);
    }

    function abortAll() {
      pending.clear();
      controllers.forEach(function (controller) {
        try { controller.abort(); } catch (_) { /* already aborted */ }
      });
      controllers.clear();
    }

    function setUrl(key, url) {
      if (!key || !url) return url;
      const previous = urls.get(key);
      if (previous && previous !== url && !retainedUrl(previous)) revokeUrl(previous);
      urls.set(key, url);
      return url;
    }

    function getUrl(key) {
      return key && urls.has(key) ? urls.get(key) : "";
    }

    function revokeUrlFor(key) {
      if (!key || !urls.has(key)) return;
      const url = urls.get(key);
      urls.delete(key);
      if (!retainedUrl(url)) revokeUrl(url);
    }

    function clearUrls() {
      urls.forEach(function (url) {
        if (!retainedUrl(url)) revokeUrl(url);
      });
      urls.clear();
    }

    function addTempUrl(url) {
      if (url) tempUrls.add(url);
    }

    function releaseTempUrl(url) {
      if (!url || !tempUrls.has(url)) return;
      tempUrls.delete(url);
      revokeUrl(url);
    }

    function clearTempUrls() {
      tempUrls.forEach(revokeUrl);
      tempUrls.clear();
    }

    function urlFor(key, name, generation, isCurrent) {
      key = String(key || "");
      if (!key) return Promise.reject(new Error("No image path"));
      if (urls.has(key)) return Promise.resolve(urls.get(key));
      const existingPending = pending.get(key);
      if (existingPending && existingPending.generation === generation) return existingPending.promise;
      const controller = makeController();
      const record = { generation: generation, controller: controller };
      const promise = (async function () {
        try {
          const blob = await fetchImageBlob(key, name || key, controller ? controller.signal : undefined);
          if (typeof isCurrent === "function" && !isCurrent(generation)) throw abortError();
          const existing = urls.get(key);
          if (existing) return existing;
          const url = URL.createObjectURL(blob);
          if (typeof isCurrent === "function" && !isCurrent(generation)) {
            revokeUrl(url);
            throw abortError();
          }
          const previous = urls.get(key);
          if (previous && previous !== url) revokeUrl(previous);
          urls.set(key, url);
          return url;
        } finally {
          releaseController(controller);
          if (pending.get(key) === record) pending.delete(key);
        }
      })();
      record.promise = promise;
      pending.set(key, record);
      return promise;
    }

    return {
      fetchImageBlob: fetchImageBlob,
      makeController: makeController,
      releaseController: releaseController,
      abortAll: abortAll,
      setUrl: setUrl,
      getUrl: getUrl,
      revokeUrlFor: revokeUrlFor,
      clearUrls: clearUrls,
      addTempUrl: addTempUrl,
      releaseTempUrl: releaseTempUrl,
      clearTempUrls: clearTempUrls,
      urlFor: urlFor,
      isRetained: retainedUrl,
    };
  }

  function bindDispose(node, handler) {
    if (!window.GBAppLifecycle || typeof handler !== "function") return false;
    let key = typeof window.GBAppLifecycle.instanceId === "function"
      ? window.GBAppLifecycle.instanceId(node) : "";
    if (!key && typeof window.GBAppLifecycle.hostInstance === "function") {
      key = window.GBAppLifecycle.hostInstance();
    }
    if (key && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(key, handler);
      return true;
    }
    if (!key && typeof window.GBAppLifecycle.onCleanup === "function") {
      window.GBAppLifecycle.onCleanup("photos", handler);
      return true;
    }
    return false;
  }

  window.GBPhotosMedia = {
    createStore: createStore,
    fetchImageBlob: fetchImageBlob,
    authHeaders: authHeaders,
    bindDispose: bindDispose,
  };
})(window);
