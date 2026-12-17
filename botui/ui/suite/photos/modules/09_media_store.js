"use strict";

/* #4410 — owned media handles for the Photos gallery. One store per gallery
   owns its aborts, queued reads, thumbnail/preview URLs and temporary preview
   URLs, and releases only the URLs no live consumer (such as the desktop
   wallpaper or a live preview/editor) still uses. URLs are scoped by root so
   a late result can never revoke a replacement belonging to another root. */
(function (window) {
  if (window.GBPhotosMedia) return;

  const DEFAULT_SCOPE = "gallery";
  const externalConsumers = new Map();
  const liveStores = new Set();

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

  function retainUrl(url, owner) {
    if (!url) return;
    const key = String(url);
    const id = String(owner || "default");
    let owners = externalConsumers.get(key);
    if (!owners) {
      owners = new Map();
      externalConsumers.set(key, owners);
    }
    owners.set(id, (owners.get(id) || 0) + 1);
  }

  function releaseUrl(url, owner) {
    if (!url) return;
    const key = String(url);
    const owners = externalConsumers.get(key);
    if (!owners) return;
    const id = String(owner || "default");
    const count = owners.get(id) || 0;
    if (count > 1) owners.set(id, count - 1);
    else owners.delete(id);
    if (!owners.size) externalConsumers.delete(key);
    pruneRetainedUrls();
  }

  function externalRetained(url) {
    const owners = externalConsumers.get(String(url));
    return !!(owners && owners.size);
  }

  function elementUsesUrl(node, url) {
    if (!node || node.isConnected === false) return false;
    if (node.closest && node.closest("#photosGrid")) return false;
    const src = node.getAttribute ? node.getAttribute("src") : "";
    if (src === url) return true;
    const style = node.style || {};
    const background = String(style.backgroundImage || "");
    return !!background && background.indexOf(url) !== -1;
  }

  function documentUsesUrl(url) {
    if (!url || typeof document === "undefined" || !document.querySelectorAll) return false;
    const nodes = document.querySelectorAll("img, video, audio, source, iframe, [style]");
    for (let i = 0; i < nodes.length; i++) {
      if (elementUsesUrl(nodes[i], url)) return true;
    }
    return false;
  }

  function retainedUrl(url) {
    if (!url) return false;
    if (externalRetained(url)) return true;
    const wallpapers = window.GBPhotosWallpapers;
    if (wallpapers && typeof wallpapers.activePhotoUrl === "function" &&
        wallpapers.activePhotoUrl() === url) return true;
    const editor = window.GBPhotoEditor;
    if (editor && typeof editor.usesUrl === "function" && editor.usesUrl(url)) return true;
    const body = typeof document !== "undefined" ? document.body : null;
    const background = body && body.style ? String(body.style.backgroundImage || "") : "";
    if (background && background.indexOf(url) !== -1) return true;
    return documentUsesUrl(url);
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

  function pruneRetainedUrls() {
    liveStores.forEach(function (store) {
      if (store && typeof store.pruneRetained === "function") store.pruneRetained();
    });
  }

  function createStore() {
    const urls = new Map();
    const pending = new Map();
    const tempUrls = new Set();
    const controllers = new Map();
    const owned = new Set();
    const retained = new Set();
    const persistentUrls = new Set();
    const revoked = new Set();
    let retired = false;

    function rootKey(root) {
      return root === undefined || root === null ? "" : String(root);
    }

    function scopeKey(owner) {
      return owner === undefined || owner === null ? DEFAULT_SCOPE : String(owner);
    }

    function trackUrl(url) {
      if (!url) return;
      if (!owned.has(url)) {
        owned.add(url);
        revoked.delete(url);
      }
    }

    function revokeUrl(url) {
      if (!url) return;
      if (revoked.has(url) && !owned.has(url)) return;
      revoked.add(url);
      owned.delete(url);
      retained.delete(url);
      tempUrls.delete(url);
      persistentUrls.delete(url);
      try { URL.revokeObjectURL(url); } catch (_) {
        window.gbLogError ? window.gbLogError(_, "revokeUrl") : console.error("revokeUrl", _);
      }
    }

    function releaseOrRetain(url) {
      if (!url) return;
      if (retainedUrl(url)) {
        if (!revoked.has(url)) retained.add(url);
        return;
      }
      revokeUrl(url);
    }

    function removeUrlFromMaps(url) {
      urls.forEach(function (roots, name) {
        roots.forEach(function (value, rk) {
          if (value === url) roots.delete(rk);
        });
        if (!roots.size) urls.delete(name);
      });
    }

    function retire() {
      retired = true;
      pruneRetained();
    }

    function pruneRetained() {
      retained.forEach(function (url) {
        if (!retainedUrl(url)) {
          retained.delete(url);
          revokeUrl(url);
        }
      });
      Array.from(persistentUrls).forEach(function (url) {
        if (retainedUrl(url)) return;
        persistentUrls.delete(url);
        removeUrlFromMaps(url);
        revokeUrl(url);
      });
      if (retired && !owned.size && !controllers.size) liveStores.delete(store);
    }

    function makeController(owner) {
      if (typeof AbortController !== "function") return null;
      const controller = new AbortController();
      controllers.set(controller, scopeKey(owner));
      return controller;
    }

    function releaseController(controller) {
      if (controller) controllers.delete(controller);
      if (retired) pruneRetained();
    }

    function abortAll(owner) {
      const scoped = owner !== undefined && owner !== null;
      const ownerKey = scoped ? String(owner) : "";
      pending.forEach(function (roots, key) {
        roots.forEach(function (record, rk) {
          if (!scoped || record.owner === ownerKey) {
            record.active = false;
            roots.delete(rk);
          }
        });
        if (!roots.size) pending.delete(key);
      });
      controllers.forEach(function (controllerOwner, controller) {
        if (scoped && controllerOwner !== ownerKey) return;
        try { controller.abort(); } catch (_) { /* already aborted */ }
        controllers.delete(controller);
      });
    }

    function getUrl(key, root) {
      const name = String(key || "");
      if (!name) return "";
      const roots = urls.get(name);
      if (!roots || !roots.size) return "";
      if (root === undefined || root === null) {
        const unscoped = roots.get("");
        if (unscoped) return unscoped;
        if (roots.size === 1) return roots.values().next().value;
        return "";
      }
      return roots.get(rootKey(root)) || "";
    }

    function setUrl(key, url, root) {
      const name = String(key || "");
      if (!name || !url) return url;
      const rk = rootKey(root);
      let roots = urls.get(name);
      if (!roots) {
        roots = new Map();
        urls.set(name, roots);
      }
      const previous = roots.get(rk);
      if (previous && previous !== url) {
        persistentUrls.delete(previous);
        releaseOrRetain(previous);
      }
      roots.set(rk, url);
      retained.delete(url);
      trackUrl(url);
      return url;
    }

    function revokeUrlFor(key, root) {
      const name = String(key || "");
      if (!name) return;
      const roots = urls.get(name);
      if (!roots) return;
      if (root === undefined || root === null) {
        const entries = new Set(roots.values());
        roots.clear();
        urls.delete(name);
        entries.forEach(function (url) {
          persistentUrls.delete(url);
          releaseOrRetain(url);
        });
        return;
      }
      const rk = rootKey(root);
      if (!roots.has(rk)) return;
      const url = roots.get(rk);
      roots.delete(rk);
      if (!roots.size) urls.delete(name);
      persistentUrls.delete(url);
      releaseOrRetain(url);
    }

    function clearUrls() {
      const entries = [];
      urls.forEach(function (roots) {
        roots.forEach(function (url) { entries.push(url); });
      });
      urls.clear();
      persistentUrls.clear();
      entries.forEach(releaseOrRetain);
    }

    function addTempUrl(url) {
      if (!url) return;
      tempUrls.add(url);
      retained.delete(url);
      trackUrl(url);
    }

    function releaseTempUrl(url) {
      if (!url || !tempUrls.has(url)) return;
      tempUrls.delete(url);
      releaseOrRetain(url);
    }

    function clearTempUrls() {
      const entries = Array.from(tempUrls);
      tempUrls.clear();
      entries.forEach(releaseOrRetain);
    }

    function urlFor(key, name, root, isCurrent, owner) {
      key = String(key || "");
      if (!key) return Promise.reject(new Error("No image path"));
      const rk = rootKey(root);
      const scope = scopeKey(owner);
      if (typeof isCurrent === "function" && !isCurrent(root)) return Promise.reject(abortError());
      const existing = getUrl(key, root);
      if (existing) return Promise.resolve(existing);
      let roots = pending.get(key);
      if (!roots) {
        roots = new Map();
        pending.set(key, roots);
      }
      const pendingKey = rk + "\u0000" + scope;
      const existingPending = roots.get(pendingKey);
      if (existingPending && existingPending.active) return existingPending.promise;
      const controller = makeController(scope);
      const record = { generation: root, owner: scope, controller: controller, active: true };
      const promise = (async function () {
        try {
          const blob = await fetchImageBlob(key, name || key, controller ? controller.signal : undefined);
          if (!record.active) throw abortError();
          if (typeof isCurrent === "function" && !isCurrent(root)) throw abortError();
          const currentExisting = getUrl(key, root);
          if (currentExisting) return currentExisting;
          const url = URL.createObjectURL(blob);
          trackUrl(url);
          if (!record.active) {
            revokeUrl(url);
            throw abortError();
          }
          if (typeof isCurrent === "function" && !isCurrent(root)) {
            revokeUrl(url);
            throw abortError();
          }
          setUrl(key, url, root);
          if (scope !== DEFAULT_SCOPE) persistentUrls.add(url);
          return url;
        } finally {
          releaseController(controller);
          if (roots.get(pendingKey) === record) {
            roots.delete(pendingKey);
            if (!roots.size && pending.get(key) === roots) pending.delete(key);
          }
        }
      })();
      record.promise = promise;
      roots.set(pendingKey, record);
      return promise;
    }

    const store = {
      authHeaders: authHeaders,
      fetchImageBlob: fetchImageBlob,
      makeController: makeController,
      releaseController: releaseController,
      abortAll: abortAll,
      trackUrl: trackUrl,
      setUrl: setUrl,
      getUrl: getUrl,
      revokeUrl: revokeUrl,
      revokeUrlFor: revokeUrlFor,
      clearUrls: clearUrls,
      addTempUrl: addTempUrl,
      releaseTempUrl: releaseTempUrl,
      clearTempUrls: clearTempUrls,
      urlFor: urlFor,
      pruneRetained: pruneRetained,
      retire: retire,
      isRetained: retainedUrl,
    };
    liveStores.add(store);
    return store;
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
    retainUrl: retainUrl,
    releaseUrl: releaseUrl,
    pruneRetainedUrls: pruneRetainedUrls,
    isRetainedUrl: retainedUrl,
  };
})(window);
