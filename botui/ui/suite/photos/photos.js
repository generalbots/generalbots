"use strict";

(function () {
  if (window.GBPhotos) return;

  const IMG_EXT = /\.(png|jpe?g|gif|webp|bmp|svg|avif)$/i;
  const CONCURRENCY = 4;
  const PAGE_SIZE = 100;

  let allImages = [];
  let renderedCount = 0;
  let observer = null;
  let activeLoads = 0;
  let loadQueue = [];
  const inFlight = new Set();
  const objectUrls = new Map();  
  let listingGeneration = 0;

  function t(key, fallback, params) {
    const raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (_, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }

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

  function revokeUrlFor(path) {
    if (objectUrls.has(path)) {
      try { URL.revokeObjectURL(objectUrls.get(path)); } catch (_) { window.gbLogError ? gbLogError(_, "revokeUrlFor") : console.error("revokeUrlFor", _); }
      objectUrls.delete(path);
    }
  }

  function clearObjectUrls() {
    objectUrls.forEach(function (u) {
      try { URL.revokeObjectURL(u); } catch (_) { window.gbLogError ? gbLogError(_, "clearObjectUrls") : console.error("clearObjectUrls", _); }
    });
    objectUrls.clear();
  }

  function base64ToBlob(base64, mime) {
    const clean = String(base64 || "").replace(/\s/g, "");
    const binary = atob(clean);
    const len = binary.length;
    const bytes = new Uint8Array(len);
    for (let i = 0; i < len; i++) bytes[i] = binary.charCodeAt(i);
    return new Blob([bytes], { type: mime || "application/octet-stream" });
  }

  function load() {
    const grid = document.getElementById("photosGrid");
    if (!grid) return;
    const generation = ++listingGeneration;
    teardownObserver();
    clearObjectUrls();
    allImages = [];
    renderedCount = 0;
    loadQueue = [];
    activeLoads = 0;
    inFlight.clear();
    grid.innerHTML = '<div class="photos-empty" role="status" aria-live="polite">' +
      escapeHtml(t("photos-loading", "Loading your images from Drive…")) + "</div>";
    if (window.GBPhotosGallery) {
      // #4010 — a refresh replaces the tiles, never the selection.
      window.GBPhotosGallery.resetChecks();
      window.GBPhotosGallery.sync();
    }
    const count = document.getElementById("photosCount");
    if (count) count.textContent = "";

    fetch("/api/files/list?scope=user&_=" + Date.now(), {
      headers: authHeaders(),
      credentials: "same-origin",
    })
      .then(function (r) {
        if (!r.ok) throw new Error("Drive listing failed (HTTP " + r.status + ")");
        return r.json();
      })
      .then(function (payload) {
        if (generation !== listingGeneration) return;
        const items = Array.isArray(payload) ? payload : (payload && (payload.files || payload.items)) || [];
        const images = items.filter(function (f) {
          return f && !f.is_dir && IMG_EXT.test(f.name || f.path || "");
        });
        if (!images.length) {
          grid.innerHTML = '<div class="photos-empty" role="status" aria-live="polite">' +
            escapeHtml(t("photos-empty", "No images found in your Drive yet. Upload some and refresh.")) + "</div>";
          return;
        }
        allImages = images;
        if (count) {
          count.textContent = images.length === 1
            ? t("photos-count-one", "1 photo", { count: 1 })
            : t("photos-count-many", "{count} photos", { count: images.length });
        }
        renderNextPage(generation);
      })
      .catch(function (err) {
        if (generation === listingGeneration) renderError(err, generation);
      });
  }

  function renderNextPage(generation) {
    if (generation !== undefined && generation !== listingGeneration) return;
    generation = generation === undefined ? listingGeneration : generation;
    const grid = document.getElementById("photosGrid");
    if (!grid) return;
    const next = allImages.slice(renderedCount, renderedCount + PAGE_SIZE);
    if (!next.length) return;
    if (renderedCount === 0) grid.innerHTML = "";
    const frag = document.createDocumentFragment();
    next.forEach(function (f) {
      const cell = document.createElement("div");
      cell.className = "photo-tile-cell";
      const tile = document.createElement("button");
      tile.type = "button";
      tile.className = "photo-tile";
      tile.dataset.path = f.path || "";
      tile.dataset.gbPhotosGeneration = String(generation);
      const name = f.name || f.path || "";
      tile.title = name;
      tile.setAttribute("aria-label", name);
      tile.innerHTML = '<div class="photo-tile-placeholder" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("image", 26) : "🖼") + '</div>';
      tile.addEventListener("click", function (event) {
        // #4010 — in Select mode the tile toggles the stable reference; the
        // lightbox still opens normally when Select is off.
        if (window.GBPhotosGallery && window.GBPhotosGallery.handleTileClick(event, f)) return;
        openLightbox(tile, f);
      });
      cell.appendChild(tile);
      if (window.GBPhotosGallery) window.GBPhotosGallery.decorate(cell, tile, f);
      frag.appendChild(cell);
    });
    grid.appendChild(frag);
    renderedCount += next.length;
    bindLazyLoading(generation);
    maybeAddLoadMore(generation);
    if (window.GBPhotosGallery) window.GBPhotosGallery.sync();
  }

  function maybeAddLoadMore(generation) {
    const grid = document.getElementById("photosGrid");
    if (!grid) return;
    const existing = document.getElementById("photosLoadMore");
    if (existing) existing.remove();
    if (renderedCount >= allImages.length) return;
    const wrap = document.createElement("div");
    wrap.id = "photosLoadMore";
    wrap.style.cssText = "grid-column:1/-1;display:flex;justify-content:center;padding:12px;";
    const btn = document.createElement("button");
    btn.className = "photos-retry";
    btn.type = "button";
    btn.textContent = t("photos-load-more", "Load more ({remaining} remaining)", {
      remaining: allImages.length - renderedCount,
    });
    btn.addEventListener("click", function () { renderNextPage(generation); });
    wrap.appendChild(btn);
    grid.appendChild(wrap);
  }

  function teardownObserver() {
    if (observer) {
      try { observer.disconnect(); } catch (_) { window.gbLogError ? gbLogError(_, "teardownObserver") : console.error("teardownObserver", _); }
      observer = null;
    }
  }

  function bindLazyLoading(generation) {
    if (generation !== undefined && generation !== listingGeneration) return;
    generation = generation === undefined ? listingGeneration : generation;
    const tiles = Array.from(document.querySelectorAll(".photo-tile:not([data-observed])"));
    if (!tiles.length) return;
    if (!("IntersectionObserver" in window)) {
      tiles.forEach(function (tile) { tile.dataset.observed = "1"; enqueueTile(tile, generation); });
      pumpQueue();
      return;
    }
    if (!observer) {
      observer = new IntersectionObserver(function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          const tile = entry.target;
          const tileGeneration = Number(tile.dataset.gbPhotosGeneration);
          if (tileGeneration !== listingGeneration) return;
          observer.unobserve(tile);
          if (tile.dataset.loaded || tile.dataset.loading) return;
          enqueueTile(tile, tileGeneration);
        });
        pumpQueue();
      }, { rootMargin: "200px 0px" });
    }
    tiles.forEach(function (tile) {
      tile.dataset.observed = "1";
      observer.observe(tile);
    });
  }

  function enqueueTile(tile, generation) {
    if (!tile || tile.dataset.loaded || tile.dataset.loading || tile.dataset.queued) return;
    generation = generation === undefined ? Number(tile.dataset.gbPhotosGeneration) : generation;
    if (generation !== listingGeneration) return;
    tile.dataset.queued = "1";
    loadQueue.push({ tile: tile, generation: generation });
  }

  function pumpQueue() {
    while (activeLoads < CONCURRENCY && loadQueue.length) {
      const queued = loadQueue.shift();
      const tile = queued && queued.tile;
      const generation = queued && queued.generation;
      if (generation !== listingGeneration || !tile || tile.dataset.loaded || tile.dataset.loading) continue;
      tile.dataset.queued = "";
      loadTile(tile, generation);
    }
  }

  async function fetchImageBlob(path, name) {
    const resp = await fetch("/api/files/download", {
      method: "POST",
      headers: authHeaders(),
      credentials: "same-origin",
      body: JSON.stringify({ path: path, scope: "user" }),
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

  async function loadTile(tile, generation) {
    const path = tile.getAttribute("data-path") || "";
    const requestKey = String(generation) + "\u0000" + path;
    if (generation !== listingGeneration || !path || tile.dataset.loaded || tile.dataset.loading || inFlight.has(requestKey)) {
      pumpQueue();
      return;
    }
    inFlight.add(requestKey);
    tile.dataset.loading = "1";
    activeLoads++;
    try {
      const name = tile.getAttribute("title") || path;
      const blob = await fetchImageBlob(path, name);
      if (generation !== listingGeneration || tile.dataset.gbPhotosGeneration !== String(generation)) return;
      revokeUrlFor(path);
      const url = URL.createObjectURL(blob);
      objectUrls.set(path, url);
      if (tile.isConnected) {
        tile.innerHTML = "";
        const img = document.createElement("img");
        img.loading = "lazy";
        img.decoding = "async";
        img.alt = name;
        img.src = url;
        tile.appendChild(img);
        tile.dataset.loaded = "1";
      } else {
        revokeUrlFor(path);
      }
    } catch (err) {
      if (generation === listingGeneration && tile.isConnected && !tile.dataset.warned) {
        tile.dataset.warned = "1";
        const label = tile.getAttribute("title") || path;
        const unavailable = t("photos-preview-unavailable", "{name} — preview unavailable", { name: label });
        tile.title = unavailable;
        tile.setAttribute("aria-label", unavailable);
        tile.innerHTML = '<div class="photo-tile-placeholder" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("image", 26) : "🖼") + '</div>';
      }
    } finally {
      delete tile.dataset.loading;
      inFlight.delete(requestKey);
      if (generation === listingGeneration) {
        activeLoads = Math.max(0, activeLoads - 1);
        pumpQueue();
      }
    }
  }

  async function openLightbox(tile, file) {
    const path = (tile && tile.getAttribute("data-path")) || (file && file.path) || "";
    const name = (file && file.name) || path;
    if (window.GBPhotosLightbox) {
      window.GBPhotosLightbox.open({ path: path, name: name, trigger: tile });
      return;
    }
    const lightbox = document.getElementById("photosLightbox");
    const img = document.getElementById("photosLbImg");
    if (!lightbox || !img) return;
    const existing = path ? objectUrls.get(path) : null;
    try {
      if (existing) {
        img.src = existing;
      } else {
        const blob = await fetchImageBlob(path, name);
        const url = URL.createObjectURL(blob);
        img.dataset.tempUrl = url;
        img.src = url;
      }
      lightbox.style.display = "flex";
    } catch (_) {
      renderError(new Error(t("photos-load-failed", "This image could not be loaded from Drive.")));
    }
  }

  async function blobUrlFor(path, name) {
    const key = String(path || "");
    if (!key) throw new Error("No image path");
    if (objectUrls.has(key)) return objectUrls.get(key);
    const blob = await fetchImageBlob(key, name || key);
    const url = URL.createObjectURL(blob);
    objectUrls.set(key, url);
    return url;
  }

  function renderError(err) {
    teardownObserver();
    const grid = document.getElementById("photosGrid");
    if (!grid) return;
    if (window.GBPhotosGallery) window.GBPhotosGallery.resetChecks();
    const msg = (err && err.message) ? err.message : t("photos-drive-error", "Could not reach your Drive.");
    grid.innerHTML =
      '<div class="photos-empty photos-error" role="alert">' +
      "<p>" + escapeHtml(msg) + "</p>" +
      '<p class="photos-hint">' + escapeHtml(t("photos-error-hint", "Connect a Drive to see your images here. If your Drive is connected, try refreshing.")) + "</p>" +
      '<button class="photos-retry" id="photosRetry" type="button">' + escapeHtml(t("photos-retry", "Retry")) + "</button>" +
      "</div>";
    const retry = document.getElementById("photosRetry");
    if (retry) retry.addEventListener("click", load);
    const count = document.getElementById("photosCount");
    if (count) count.textContent = "";
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function bootPhotos() {
    if (window.GBPhotosWallpapers && typeof window.GBPhotosWallpapers.init === "function") {
      window.GBPhotosWallpapers.init();
    }
    if (window.GBPhotosGallery && typeof window.GBPhotosGallery.init === "function") {
      window.GBPhotosGallery.init();
    }
    const lbImg = document.getElementById("photosLbImg");
    if (lbImg) lbImg.alt = t("photos-preview-alt", "Preview");
    const refresh = document.getElementById("photosRefresh");
    if (refresh && !refresh.dataset.gbPhotosInit) {
      refresh.dataset.gbPhotosInit = "1";
      refresh.addEventListener("click", load);
    }
    const close = document.getElementById("photosLbClose");
    if (close && !close.dataset.gbPhotosInit) {
      close.dataset.gbPhotosInit = "1";
      close.addEventListener("click", function () {
        const lbEl = document.getElementById("photosLightbox");
        const img = document.getElementById("photosLbImg");
        if (img && img.dataset.tempUrl) {
          try { URL.revokeObjectURL(img.dataset.tempUrl); } catch (_) { window.gbLogError ? gbLogError(_, "bootPhotos") : console.error("bootPhotos", _); }
          delete img.dataset.tempUrl;
          img.removeAttribute("src");
        }
        if (lbEl) lbEl.style.display = "none";
      });
    }
    const lb = document.getElementById("photosLightbox");
    if (lb && !lb.dataset.gbPhotosInit) {
      lb.dataset.gbPhotosInit = "1";
      lb.addEventListener("click", function (e) {
        if (e.target === lb) {
          const img = document.getElementById("photosLbImg");
          if (img && img.dataset.tempUrl) {
            try { URL.revokeObjectURL(img.dataset.tempUrl); } catch (_) { window.gbLogError ? gbLogError(_, "bootPhotos") : console.error("bootPhotos", _); }
            delete img.dataset.tempUrl;
            img.removeAttribute("src");
          }
          lb.style.display = "none";
        }
      });
    }
    load();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootPhotos, { once: true });
  } else {
    bootPhotos();
  }

  window.GBPhotos = {
    load: load,
    blobUrlFor: blobUrlFor,
    images: function () { return allImages.slice(); },
    rendered: function () { return renderedCount; },
  };
})();
