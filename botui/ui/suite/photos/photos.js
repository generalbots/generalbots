"use strict";
(function () {
  const root = document.currentScript?.parentElement?.querySelector(".gb-photos") ||
    document.querySelector(".gb-photos");
  if (!root || root.gbPhotos) return;
  const element = function (id) { return root.querySelector("#" + id); };
  const IMG_EXT = /\.(png|jpe?g|gif|webp|bmp|svg|avif)$/i;
  const CONCURRENCY = 4;
  const PAGE_SIZE = 100;
  let allImages = [];
  let imageListLoaded = false;
  let renderedCount = 0;
  let observer = null;
  let activeLoads = 0;
  let loadQueue = [];
  const inFlight = new Set();
  const media = window.GBPhotosMedia && typeof window.GBPhotosMedia.createStore === "function"
    ? window.GBPhotosMedia.createStore()
    : {
        authHeaders: function () {
          const security = window.GBSecurity;
          const headers = { "Content-Type": "application/json" };
          return security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders(headers) : headers;
        },
        makeController: function () { return typeof AbortController === "function" ? new AbortController() : null; },
        releaseController: function () {}, abortAll: function () {},
        trackUrl: function () {}, getUrl: function () { return ""; },
        setUrl: function (key, url) { return url; }, revokeUrl: function () {},
        revokeUrlFor: function () {}, clearUrls: function () {},
        addTempUrl: function () {}, releaseTempUrl: function () {}, clearTempUrls: function () {},
        fetchImageBlob: function (path, name, signal) {
          return fetch("/api/files/download", {
            method: "POST", headers: this.authHeaders(), credentials: "same-origin",
            body: JSON.stringify({ path: path, scope: "user" }), signal: signal || undefined,
          }).then(function (resp) {
            if (!resp.ok) throw new Error("HTTP " + resp.status);
            return resp.blob();
          });
        },
        urlFor: function (path, name, root, isCurrent) {
          return media.fetchImageBlob(path, name).then(function (blob) {
            if (typeof isCurrent === "function" && !isCurrent(root)) {
              const error = new Error("Aborted");
              error.name = "AbortError";
              throw error;
            }
            return URL.createObjectURL(blob);
          });
        },
      };
  let listingGeneration = 0;
  let disposed = false;
  function bindGalleryDispose() {
    const grid = element("photosGrid");
    if (grid && window.GBPhotosMedia && typeof window.GBPhotosMedia.bindDispose === "function") {
      window.GBPhotosMedia.bindDispose(grid, disposeGallery);
    }
  }
  function releaseTempPreview() {
    const img = element("photosLbImg");
    if (!img) return;
    const tempUrl = img.dataset.tempUrl;
    if (!tempUrl) return;
    delete img.dataset.tempUrl;
    img.removeAttribute("src");
    media.releaseTempUrl(tempUrl);
  }
  function ownsTile(tile, generation) {
    return !!tile && tile.isConnected !== false && root.contains(tile) &&
      tile.dataset.gbPhotosGeneration === String(generation);
  }
  function disposeGallery() {
    if (disposed) return;
    disposed = true;
    listingGeneration += 1;
    imageListLoaded = false;
    teardownObserver();
    loadQueue = [];
    inFlight.clear();
    activeLoads = 0;
    allImages = [];
    renderedCount = 0;
    media.abortAll("gallery");
    if (root.gbPhotosLightbox) root.gbPhotosLightbox.close();
    releaseTempPreview();
    media.clearTempUrls();
    const grid = element("photosGrid");
    if (grid) grid.textContent = "";
    const img = element("photosLbImg");
    if (img) img.removeAttribute("src");
    media.clearUrls();
    if (typeof media.retire === "function") media.retire();
    if (window.GBPhotos === root.gbPhotos) {
      const sibling = Array.from(document.querySelectorAll(".gb-photos")).find(function (gallery) {
        return gallery !== root && gallery.gbPhotos;
      });
      window.GBPhotos = sibling?.gbPhotos;
    }
    delete root.gbPhotos;
  }
  function t(key, fallback, params) {
    const raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (_, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }
  function load() {
    const grid = element("photosGrid");
    if (!grid || !root.isConnected) return;
    bindGalleryDispose();
    disposed = false;
    const generation = ++listingGeneration;
    media.abortAll("gallery");
    imageListLoaded = false;
    teardownObserver();
    allImages = [];
    renderedCount = 0;
    loadQueue = [];
    activeLoads = 0;
    inFlight.clear();
    grid.innerHTML = '<div class="photos-empty" role="status" aria-live="polite">' +
      escapeHtml(t("photos-loading", "Loading your images from Drive…")) + "</div>";
    media.clearUrls();
    if (root.gbPhotosGallery) {
      // #4010 — a refresh replaces the tiles, never the selection.
      root.gbPhotosGallery.resetChecks();
      root.gbPhotosGallery.sync();
    }
    const count = element("photosCount");
    if (count) count.textContent = "";
    const controller = media.makeController("gallery");
    // Drive lists immediate children. Search by extension separator to find
    // image candidates in nested folders while keeping their full Drive paths.
    fetch("/api/files/search?scope=user&query=.&content=false", {
      headers: media.authHeaders(),
      credentials: "same-origin",
      cache: "no-store",
      signal: controller ? controller.signal : undefined,
    })
      .then(function (r) {
        if (!r.ok) throw r;
        return r.json();
      })
      .then(function (payload) {
        if (disposed || generation !== listingGeneration) return;
        const items = Array.isArray(payload) ? payload : payload && (payload.files || payload.items);
        if (!Array.isArray(items) || payload.error || payload.success === false) throw new Error();
        const images = items.filter(function (f) {
          return f && !f.is_dir && IMG_EXT.test(f.name || f.path || "");
        });
        allImages = images;
        imageListLoaded = true;
        if (typeof window.GBPhotosSampleFixtureSeed === "function") {
          window.GBPhotosSampleFixtureSeed();
        }
        if (window.GBPhotosAlbums && typeof window.GBPhotosAlbums.seedSampleAlbum === "function") {
          window.GBPhotosAlbums.seedSampleAlbum(images);
        }
        if (!images.length) {
          grid.innerHTML = '<div class="photos-empty" role="status" aria-live="polite">' +
            escapeHtml(t("photos-empty", "No images found in your Drive yet. Upload some and refresh.")) + "</div>";
          return;
        }
        if (count) {
          count.textContent = images.length === 1
            ? t("photos-count-one", "1 photo", { count: 1 })
            : t("photos-count-many", "{count} photos", { count: images.length });
        }
        renderNextPage(generation);
      })
      .catch(function (err) {
        if (!disposed && generation === listingGeneration && !(err && err.name === "AbortError")) {
          const denied = err && (err.status === 401 || err.status === 403);
          renderError(denied
            ? t("photos-access-denied", "You do not have permission to view these photos.")
            : t("photos-drive-error", "Could not reach your Drive."), !denied);
        }
      })
      .finally(function () { media.releaseController(controller); });
  }
  function renderNextPage(generation) {
    if (disposed || (generation !== undefined && generation !== listingGeneration)) return;
    generation = generation === undefined ? listingGeneration : generation;
    const grid = element("photosGrid");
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
        if (root.gbPhotosGallery && root.gbPhotosGallery.handleTileClick(event, f)) return;
        openLightbox(tile, f);
      });
      cell.appendChild(tile);
      if (root.gbPhotosGallery) root.gbPhotosGallery.decorate(cell, tile, f);
      frag.appendChild(cell);
    });
    grid.appendChild(frag);
    renderedCount += next.length;
    bindLazyLoading(generation);
    maybeAddLoadMore(generation);
    if (root.gbPhotosGallery) root.gbPhotosGallery.sync();
  }
  function maybeAddLoadMore(generation) {
    const grid = element("photosGrid");
    if (!grid) return;
    if (disposed || generation !== listingGeneration) return;
    const existing = element("photosLoadMore");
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
    if (disposed || (generation !== undefined && generation !== listingGeneration)) return;
    generation = generation === undefined ? listingGeneration : generation;
    const tiles = Array.from(root.querySelectorAll(".photo-tile:not([data-observed])"));
    if (!tiles.length) return;
    if (!("IntersectionObserver" in window)) {
      tiles.forEach(function (tile) { tile.dataset.observed = "1"; enqueueTile(tile, generation); });
      pumpQueue();
      return;
    }
    if (!observer) {
      observer = new IntersectionObserver(function (entries) {
        if (disposed) return;
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          const tile = entry.target;
          const tileGeneration = Number(tile.dataset.gbPhotosGeneration);
          if (!ownsTile(tile, tileGeneration) || tileGeneration !== listingGeneration) return;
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
    generation = generation === undefined ? Number(tile && tile.dataset.gbPhotosGeneration) : generation;
    if (disposed || generation !== listingGeneration || !ownsTile(tile, generation) ||
        tile.dataset.loaded || tile.dataset.loading || tile.dataset.queued) return;
    tile.dataset.queued = "1";
    loadQueue.push({ tile: tile, generation: generation });
  }
  function pumpQueue() {
    if (disposed) { loadQueue = []; return; }
    while (activeLoads < CONCURRENCY && loadQueue.length) {
      const queued = loadQueue.shift();
      const tile = queued && queued.tile;
      const generation = queued && queued.generation;
      if (disposed || generation !== listingGeneration || !ownsTile(tile, generation) ||
          tile.dataset.loaded || tile.dataset.loading) continue;
      tile.dataset.queued = "";
      loadTile(tile, generation);
    }
  }
  async function loadTile(tile, generation) {
    const path = tile.getAttribute("data-path") || "";
    const requestKey = String(generation) + "\u0000" + path;
    if (disposed || generation !== listingGeneration || !ownsTile(tile, generation) || !path ||
        tile.dataset.loaded || tile.dataset.loading || inFlight.has(requestKey)) {
      if (!disposed && generation === listingGeneration) pumpQueue();
      return;
    }
    inFlight.add(requestKey);
    tile.dataset.loading = "1";
    activeLoads++;
    const controller = media.makeController("gallery");
    try {
      const name = tile.getAttribute("title") || path;
      const blob = await media.fetchImageBlob(path, name, controller ? controller.signal : undefined);
      if (disposed || generation !== listingGeneration || !ownsTile(tile, generation)) return;
      const url = URL.createObjectURL(blob);
      if (typeof media.trackUrl === "function") media.trackUrl(url);
      if (disposed || generation !== listingGeneration || !ownsTile(tile, generation)) {
        if (typeof media.revokeUrl === "function") media.revokeUrl(url);
        else URL.revokeObjectURL(url);
        return;
      }
      media.setUrl(path, url, generation);
      if (disposed || generation !== listingGeneration || !ownsTile(tile, generation)) {
        media.revokeUrlFor(path, generation);
        return;
      }
      tile.innerHTML = "";
      const img = document.createElement("img");
      img.loading = "lazy";
      img.decoding = "async";
      img.alt = name;
      img.onerror = function () {
        if (markTileUnavailable(tile, path, generation)) media.revokeUrlFor(path, generation);
      };
      img.onload = function () {
        if (img.naturalWidth && img.naturalHeight) return;
        if (markTileUnavailable(tile, path, generation)) media.revokeUrlFor(path, generation);
      };
      img.src = url;
      tile.appendChild(img);
      tile.dataset.loaded = "1";
    } catch (err) {
      if (!disposed && generation === listingGeneration && ownsTile(tile, generation) &&
          !(err && err.name === "AbortError")) markTileUnavailable(tile, path, generation);
    } finally {
      delete tile.dataset.loading;
      delete tile.dataset.queued;
      media.releaseController(controller);
      inFlight.delete(requestKey);
      if (!disposed && generation === listingGeneration) {
        activeLoads = Math.max(0, activeLoads - 1);
        pumpQueue();
      }
    }
  }
  function markTileUnavailable(tile, path, generation) {
    if (!ownsTile(tile, generation) || tile.dataset.warned) return false;
    tile.dataset.warned = "1";
    tile.dataset.loaded = "";
    const label = tile.getAttribute("title") || path;
    const unavailable = t("photos-preview-unavailable", "{name} — preview unavailable", { name: label });
    tile.title = unavailable;
    tile.setAttribute("aria-label", unavailable);
    tile.innerHTML = '<div class="photo-tile-placeholder" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("image", 26) : "🖼") + '</div>';
    return true;
  }
  async function openLightbox(tile, file) {
    const path = (tile && tile.getAttribute("data-path")) || (file && file.path) || "";
    const name = (file && file.name) || path;
    if (root.gbPhotosLightbox) {
      root.gbPhotosLightbox.open({ path: path, name: name, trigger: tile });
      return;
    }
    const lightbox = element("photosLightbox");
    const img = element("photosLbImg");
    if (!lightbox || !img || disposed) return;
    const generation = listingGeneration;
    const controller = media.makeController("gallery");
    try {
      const existing = path ? media.getUrl(path, generation) : "";
      if (existing) {
        img.src = existing;
      } else {
        const blob = await media.fetchImageBlob(path, name, controller ? controller.signal : undefined);
        if (disposed || generation !== listingGeneration || (tile && tile.isConnected === false)) return;
        const url = URL.createObjectURL(blob);
        if (typeof media.trackUrl === "function") media.trackUrl(url);
        media.addTempUrl(url);
        if (disposed || generation !== listingGeneration) {
          media.releaseTempUrl(url);
          return;
        }
        img.dataset.tempUrl = url;
        img.src = url;
      }
      lightbox.style.display = "flex";
    } catch (err) {
      if (!disposed && generation === listingGeneration && !(err && err.name === "AbortError")) {
        renderError(t("photos-load-failed", "This image could not be loaded from Drive."));
      }
    } finally {
      media.releaseController(controller);
    }
  }
  async function blobUrlFor(path, name, owner) {
    const persistent = !!owner;
    const root = persistent ? String(owner) : listingGeneration;
    const scope = persistent ? String(owner) : "gallery";
    return media.urlFor(path, name, root, function (value) {
      return persistent ? true : (!disposed && value === listingGeneration);
    }, scope);
  }
  function renderError(msg, showHint) {
    teardownObserver();
    const grid = element("photosGrid");
    if (!grid) return;
    if (root.gbPhotosGallery) root.gbPhotosGallery.resetChecks();
    grid.innerHTML =
      '<div class="photos-empty photos-error" role="alert">' +
      "<p>" + escapeHtml(msg) + "</p>" +
      (showHint ? '<p class="photos-hint">' + escapeHtml(t("photos-error-hint", "Connect a Drive to see your images here. If your Drive is connected, try refreshing.")) + "</p>" : "") +
      '<button class="photos-retry" id="photosRetry" type="button">' + escapeHtml(t("photos-retry", "Retry")) + "</button>" +
      "</div>";
    const retry = element("photosRetry");
    if (retry) retry.addEventListener("click", load);
    const count = element("photosCount");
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
    if (!root.isConnected) return;
    bindGalleryDispose();
    window.GBPhotosSession?.watch(root, load);
    if (window.GBPhotosWallpapers && typeof window.GBPhotosWallpapers.init === "function") {
      window.GBPhotosWallpapers.init();
    }
    if (root.gbPhotosGallery && typeof root.gbPhotosGallery.init === "function") {
      root.gbPhotosGallery.init();
    }
    const lbImg = element("photosLbImg");
    if (lbImg) lbImg.alt = t("photos-preview-alt", "Preview");
    const refresh = element("photosRefresh");
    if (refresh && !refresh.dataset.gbPhotosInit) {
      refresh.dataset.gbPhotosInit = "1";
      refresh.addEventListener("click", load);
    }
    const close = element("photosLbClose");
    if (close && !close.dataset.gbPhotosInit) {
      close.dataset.gbPhotosInit = "1";
      close.addEventListener("click", function () {
        const lbEl = element("photosLightbox");
        releaseTempPreview();
        if (lbEl) lbEl.style.display = "none";
      });
    }
    const lb = element("photosLightbox");
    if (lb && !lb.dataset.gbPhotosInit) {
      lb.dataset.gbPhotosInit = "1";
      lb.addEventListener("click", function (e) {
        if (e.target === lb) {
          releaseTempPreview();
          lb.style.display = "none";
        }
      });
    }
    load();
  }
  function openLocalFile(file) {
    if (!file) return false;
    var lightbox = element("photosLightbox");
    var img = element("photosLbImg");
    if (!lightbox || !img) return false;
    releaseTempPreview();
    var url = URL.createObjectURL(file);
    img.dataset.tempUrl = url;
    img.alt = file.name || t("photos-preview-alt", "Preview");
    img.src = url;
    lightbox.style.display = "flex";
    document.dispatchEvent(new CustomEvent("gb-desktop-local-preview", {
      detail: { fileName: file.name || "", source: "local-device", uploaded: false }
    }));
    return true;
  }
  root.gbPhotos = {
    load: load,
    blobUrlFor: blobUrlFor,
    releaseTempUrl: releaseTempPreview,
    openLocalFile: openLocalFile,
    images: function () { return allImages.slice(); },
    imagesLoaded: function () { return imageListLoaded; },
    rendered: function () { return renderedCount; },
  };
  window.gbPhotosOpenLocalFile = openLocalFile;
  window.GBPhotos = root.gbPhotos;
  const ready = function () { Promise.resolve(window.GBPhotosSession?.ready).then(bootPhotos); };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ready, { once: true });
  } else {
    ready();
  }
})();
