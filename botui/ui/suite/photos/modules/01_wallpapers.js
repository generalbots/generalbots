"use strict";
(function (window) {
  if (window.GBPhotosWallpapers) return;
  var WALLPAPERS = [
    { id: "default", key: "photos-wallpaper-default", fallback: "Default",
      css: "radial-gradient(ellipse at 12% 0%, var(--id-accent-soft) 0%, transparent 55%), radial-gradient(ellipse at 88% 8%, var(--id-accent-glow) 0%, transparent 50%), linear-gradient(165deg, var(--id-paper) 0%, color-mix(in srgb, var(--id-paper) 92%, var(--id-accent)) 55%, color-mix(in srgb, var(--id-paper) 85%, var(--id-ink)) 100%)" },
    { id: "mountains", key: "photos-wallpaper-mountains", fallback: "Mountains",
      css: "linear-gradient(180deg, var(--palette-7ea8d8) 0%, var(--palette-b8d4ef) 35%, var(--palette-6b96c9) 70%, var(--palette-3b5a8c) 100%)" },
    { id: "clean", key: "photos-wallpaper-clean", fallback: "Clean",
      css: "linear-gradient(160deg, var(--palette-f5f7fa) 0%, var(--palette-e8ecf1) 55%, var(--palette-d6dde6) 100%)" },
    { id: "ocean", key: "photos-wallpaper-ocean", fallback: "Ocean",
      css: "radial-gradient(ellipse at 50% 120%, color-mix(in srgb, var(--palette-0b3d91) 55%, transparent) 0%, transparent 60%), linear-gradient(180deg, var(--palette-0a2e4d) 0%, var(--palette-0d4470) 45%, var(--palette-061c30) 100%)" },
    { id: "forest", key: "photos-wallpaper-forest", fallback: "Forest",
      css: "linear-gradient(180deg, var(--palette-102b1a) 0%, var(--palette-1d4d2e) 40%, var(--palette-0f2a19) 75%, var(--palette-081a0f) 100%)" },
    { id: "sunset", key: "photos-wallpaper-sunset", fallback: "Sunset",
      css: "radial-gradient(circle at 50% 85%, var(--palette-ffd166) 0%, var(--palette-ff9e5e) 22%, var(--palette-ef476f) 48%, var(--palette-6a4c93) 75%, var(--palette-2d2440) 100%)" },
    { id: "night", key: "photos-wallpaper-night", fallback: "Night Sky",
      css: "radial-gradient(circle at 18% 22%, color-mix(in srgb, var(--palette-ffffff) 90%, transparent) 0 1px, transparent 2px), radial-gradient(circle at 70% 15%, color-mix(in srgb, var(--palette-ffffff) 80%, transparent) 0 1px, transparent 2px), linear-gradient(180deg, var(--palette-0b1026) 0%, var(--palette-131a3a) 50%, var(--palette-0a0e22) 100%)" },
    { id: "aurora", key: "photos-wallpaper-aurora", fallback: "Aurora",
      css: "radial-gradient(ellipse at 30% 20%, color-mix(in srgb, var(--palette-6ee7b7) 35%, transparent) 0%, transparent 45%), radial-gradient(ellipse at 70% 30%, color-mix(in srgb, var(--palette-38bdf8) 30%, transparent) 0%, transparent 45%), linear-gradient(180deg, var(--palette-060a1a) 0%, var(--palette-0d1530) 55%, var(--palette-0a0e22) 100%)" },
    { id: "retro", key: "photos-wallpaper-retro", fallback: "Retro",
      css: "repeating-linear-gradient(45deg, color-mix(in srgb, var(--palette-ffffff) 3%, transparent) 0 14px, transparent 14px 28px), linear-gradient(180deg, var(--palette-f72585) 0%, var(--palette-7209b7) 45%, var(--palette-3a0ca3) 75%, var(--palette-190c38) 100%)" },
    { id: "paper", key: "photos-wallpaper-paper", fallback: "Paper",
      css: "radial-gradient(circle at 25% 25%, color-mix(in srgb, var(--palette-000000) 4.5%, transparent) 0 1px, transparent 1.5px), radial-gradient(circle at 70% 40%, color-mix(in srgb, var(--palette-000000) 4%, transparent) 0 1px, transparent 1.5px), linear-gradient(180deg, var(--palette-fbfaf6) 0%, var(--palette-f4f1e8) 60%, var(--palette-eae5d8) 100%)" },
    { id: "desert", key: "photos-wallpaper-desert", fallback: "Desert",
      css: "radial-gradient(ellipse at 50% 110%, color-mix(in srgb, var(--palette-d98a3d) 35%, transparent) 0%, transparent 60%), linear-gradient(180deg, var(--palette-2a1a0a) 0%, var(--palette-8a4a1a) 45%, var(--palette-d98a3d) 75%, var(--palette-f0b060) 100%)" },
    { id: "sakura", key: "photos-wallpaper-sakura", fallback: "Sakura",
      css: "radial-gradient(circle at 15% 20%, color-mix(in srgb, var(--palette-efb8cc) 35%, transparent) 0 2px, transparent 2.5px), radial-gradient(circle at 45% 60%, color-mix(in srgb, var(--palette-fca5a5) 30%, transparent) 0 3px, transparent 3.5px), linear-gradient(180deg, var(--palette-fdf0f5) 0%, var(--palette-f8d8e4) 45%, var(--palette-efb8cc) 100%)" },
    { id: "mint", key: "photos-wallpaper-mint", fallback: "Mint",
      css: "linear-gradient(160deg, var(--palette-eafaf4) 0%, var(--palette-c8f0e0) 40%, var(--palette-a0e0c8) 75%, var(--palette-78c8a8) 100%)" },
    { id: "graphite", key: "photos-wallpaper-graphite", fallback: "Graphite",
      css: "repeating-linear-gradient(45deg, color-mix(in srgb, var(--palette-ffffff) 1.5%, transparent) 0 2px, transparent 2px 6px), linear-gradient(180deg, var(--palette-1a1d24) 0%, var(--palette-242830) 50%, var(--palette-16181e) 100%)" },
    { id: "nebula", key: "photos-wallpaper-nebula", fallback: "Nebula",
      css: "radial-gradient(ellipse at 25% 30%, color-mix(in srgb, var(--palette-8250df) 40%, transparent) 0%, transparent 45%), radial-gradient(ellipse at 75% 60%, color-mix(in srgb, var(--palette-3b78ea) 35%, transparent) 0%, transparent 50%), linear-gradient(180deg, var(--palette-0b0714) 0%, var(--palette-150d26) 55%, var(--palette-0a0612) 100%)" },
    { id: "coral", key: "photos-wallpaper-coral", fallback: "Coral",
      css: "radial-gradient(ellipse at 20% 80%, color-mix(in srgb, var(--palette-ff5f57) 40%, transparent) 0%, transparent 50%), radial-gradient(ellipse at 80% 20%, color-mix(in srgb, var(--palette-f5a882) 35%, transparent) 0%, transparent 50%), linear-gradient(160deg, var(--palette-fff4ec) 0%, var(--palette-ffd8c2) 45%, var(--palette-f5a882) 100%)" }
  ];
  var WALL_KEY = "gb-wallpaper";
  var OWNER_KEY = "gb-wallpaper-owner";
  var USER_PREFIX = "gb-photos-wallpaper:";
  var PHOTO_KEY = "gb-wallpaper-photo";
  var PREV_KEY = "gb-wallpaper-previous";
  var fit = false;
  var previewId = "default";
  var photoUrls = {};
  function t(key, fallback, params) {
    var raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (all, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }
  function logError(error, where) {
    if (window.gbLogError) window.gbLogError(error, where);
    else if (window.console && console.error) console.error(where, error);
  }
  function pruneRetainedUrls() {
    if (window.GBPhotosMedia && typeof window.GBPhotosMedia.pruneRetainedUrls === "function") {
      window.GBPhotosMedia.pruneRetainedUrls();
    }
  }
  function userScope() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.getUser === "function") {
        var u = window.GBAuthGuard.getUser();
        if (u && u.id) return String(u.id);
      }
      if (window.__GB_SESSION__ && window.__GB_SESSION__.user_id) return String(window.__GB_SESSION__.user_id);
      var raw = localStorage.getItem("gb-user-data");
      if (raw) {
        var data = JSON.parse(raw);
        var id = data && (data.id || data.sub || data.user_id);
        if (id) return String(id);
      }
    } catch (e) {   }
    return "anonymous";
  }
  function authorized() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.isAuthenticated === "function" &&
        window.GBAuthGuard.isAuthenticated()) return true;
      if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
        window.GBSession.isAuthenticated()) return true;
      if (window.__GB_COOKIE_SESSION__ === true) return true;
    } catch (e) { logError(e, "photos-auth"); }
    return false;
  }
  function userKey() { return USER_PREFIX + userScope(); }
  function find(id) {
    return WALLPAPERS.filter(function (w) { return w.id === id; })[0] || WALLPAPERS[0];
  }
  function label(item) { return t(item.key, item.fallback); }
  function storedWallpaper() {
    try { return localStorage.getItem(WALL_KEY) || "default"; }
    catch (e) { logError(e, "photos-wallpaper-read"); return "default"; }
  }
  function photoKey() { return PHOTO_KEY + ":" + userScope(); }
  function readPhoto() {
    try {
      var raw = localStorage.getItem(photoKey());
      if (!raw) return null;
      var parsed = JSON.parse(raw);
      return parsed && parsed.path ? parsed : null;
    } catch (e) { return null; }
  }
  function rememberPrevious(previous) {
    if (!previous) return;
    previous.owner = userScope();
    try { localStorage.setItem(PREV_KEY, JSON.stringify(previous)); } catch (e) { logError(e, "photos-wallpaper-previous"); }
  }
  function readPrevious() {
    var raw;
    try { raw = localStorage.getItem(PREV_KEY); } catch (e) { logError(e, "photos-wallpaper-previous"); return null; }
    try {
      var previous = raw ? JSON.parse(raw) : null;
      if (!previous) return null;
      // #3546 — another account's undo stack must never restore its wallpaper.
      if (previous.owner && previous.owner !== userScope()) return null;
      return previous;
    } catch (e) { logError(e, "photos-wallpaper-previous"); return null; }
  }
  function clearPrevious() {
    try { localStorage.removeItem(PREV_KEY); } catch (e) { logError(e, "photos-wallpaper-previous"); }
  }
  function undoVisible(visible) {
    ["photosWallpaperUndo", "photosLbUndo"].forEach(function (id) {
      var button = document.getElementById(id); if (button) button.hidden = !visible;
    });
  }
  function cachePhotoUrl(path, url) { if (path) photoUrls[String(path)] = String(url || ""); }
  function photoUrl(photo) {
    if (photo && photo.url) return Promise.resolve(photo.url);
    if (photo && photoUrls[photo.path]) return Promise.resolve(photoUrls[photo.path]);
    if (photo && photo.path && window.GBPhotos && typeof window.GBPhotos.blobUrlFor === "function") {
      return window.GBPhotos.blobUrlFor(photo.path, photo.name, "wallpaper");
    }
    return Promise.reject(new Error("photo-unavailable"));
  }
  function currentPreference() {
    var photo = readPhoto();
    return photo ? { kind: "photo", photo: photo } : { kind: "builtin", id: storedWallpaper() === "photo" ? "default" : storedWallpaper() };
  }
  function paintPhoto(photo) {
    if (!document.body || !document.body.style) return;
    document.body.style.backgroundImage = "url(\"" + photo.url + "\")";
    document.body.style.backgroundSize = photo.fit || "cover";
    document.body.style.backgroundPosition = photo.position || "center";
    document.body.style.backgroundRepeat = "no-repeat";
    document.body.setAttribute("data-wallpaper", "photo");
  }
  function clearPhotoPaint() {
    if (!document.body || !document.body.style) return;
    document.body.style.backgroundImage = "";
    document.body.style.backgroundSize = "";
    document.body.style.backgroundPosition = "";
    document.body.style.backgroundRepeat = "";
  }
  function applyWallpaper(id, opts) {
    var item = find(id);
    if (!item || item.id !== id || !authorized()) return false;
    var previous = currentPreference();
    try {
      localStorage.setItem(WALL_KEY, item.id);
      localStorage.setItem(OWNER_KEY, userScope());
      localStorage.setItem(userKey(), item.id);
      localStorage.removeItem(photoKey());
    } catch (e) {
      logError(e, "photos-wallpaper-write");
      if (!opts || !opts.quiet) setStatus(t("photos-wallpaper-storage",
        "Could not save the background preference on this device."), true);
      return false;
    }
    if (!opts || !opts.skipPrevious) rememberPrevious(previous);
    if (!opts || !(opts.quiet || opts.skipPrevious)) undoVisible(true);
    clearPhotoPaint();
    pruneRetainedUrls();
    if (document.body && document.body.setAttribute) document.body.setAttribute("data-wallpaper", item.id);
    try {
      window.dispatchEvent(new CustomEvent("gb-wallpaper-changed", { detail: { name: item.id } }));
    } catch (e) { logError(e, "photos-wallpaper-event"); }
    previewId = item.id;
    renderActive();
    setStatus(item.id === "default"
      ? t("photos-wallpaper-reset-done", "Background reset to Default.")
      : t("photos-wallpaper-applied", "Background set to { $name }.", { name: label(item) }));
    return true;
  }
  function writePhotoPreference(stored) {
    try {
      localStorage.setItem(photoKey(), JSON.stringify(stored));
      localStorage.setItem(WALL_KEY, "photo");
      localStorage.setItem(OWNER_KEY, userScope());
      localStorage.setItem(userKey(), "photo");
      return true;
    } catch (e) {
      logError(e, "photos-wallpaper-photo-write");
      return false;
    }
  }
  function commitPhoto(photo, opts) {
    if (!photo || !photo.path || !authorized()) return false;
    var previous = currentPreference();
    var stored = {
      path: String(photo.path),
      name: String(photo.name || photo.path),
      fit: photo.fit === "contain" ? "contain" : "cover",
      position: String(photo.position || "center"),
      updated_at: new Date().toISOString()
    };
    if (!writePhotoPreference(stored)) {
      if (!opts || !opts.quiet) setStatus(t("photos-wallpaper-storage",
        "Could not save the background preference on this device."), true);
      return false;
    }
    if (!opts || !opts.skipPrevious) rememberPrevious(previous);
    var url = photo.url || photoUrls[stored.path] || "";
    if (url) {
      cachePhotoUrl(stored.path, url);
      paintPhoto({ url: url, fit: stored.fit, position: stored.position });
      pruneRetainedUrls();
    } else {
      photoUrl(photo).then(function (resolved) {
        cachePhotoUrl(stored.path, resolved);
        paintPhoto({ url: resolved, fit: stored.fit, position: stored.position });
        pruneRetainedUrls();
      }).catch(function (e) {
        logError(e, "photos-wallpaper-photo-restore");
        setStatus(t("photos-wallpaper-photo-missing",
          "Your saved photo is unavailable. Choose another image."), true);
      });
    }
    try {
      window.dispatchEvent(new CustomEvent("gb-wallpaper-changed", { detail: { name: "photo" } }));
    } catch (e) { logError(e, "photos-wallpaper-event"); }
    if (!opts || !(opts.quiet || opts.skipPrevious)) undoVisible(true);
    if (!opts || !opts.quiet) {
      setStatus(t("photos-wallpaper-photo-applied", "Your photo is now the desktop background."));
    }
    return true;
  }
  function setPhoto(photo, opts) {
    if (!photo || !photo.url) return false;
    return commitPhoto(photo, opts);
  }
  function undoLast() {
    if (!authorized()) return false;
    var previous = readPrevious();
    if (!previous) return false;
    clearPrevious();
    var ok = previous.kind === "photo" && previous.photo
      ? commitPhoto(previous.photo, { quiet: true, skipPrevious: true })
      : applyWallpaper(previous.id || "default", { quiet: true, skipPrevious: true });
    if (ok) {
      undoVisible(false);
      setStatus(t("photos-wallpaper-undone", "The previous background was restored."));
    }
    return ok;
  }
  function setStatus(message, isError) {
    var status = document.getElementById("photosWallpaperStatus");
    if (!status) return;
    status.textContent = message || "";
    status.classList.toggle("is-error", Boolean(isError));
  }
  function updatePreview() {
    var canvas = document.getElementById("photosWallpaperCanvas");
    var name = document.getElementById("photosWallpaperName");
    var item = find(previewId);
    if (canvas) {
      canvas.style.background = item.css;
      canvas.style.backgroundSize = fit ? "contain" : "cover";
      canvas.style.backgroundPosition = "center";
      canvas.style.backgroundRepeat = "no-repeat";
      canvas.setAttribute("data-fit", fit ? "true" : "false");
    }
    if (name) name.textContent = label(item);
    var crop = document.getElementById("photosWallpaperCrop");
    var fitBtn = document.getElementById("photosWallpaperFit");
    if (crop) crop.setAttribute("aria-pressed", fit ? "false" : "true");
    if (fitBtn) fitBtn.setAttribute("aria-pressed", fit ? "true" : "false");
    renderActive();
  }
  function renderActive() {
    var grid = document.getElementById("photosWallpaperGrid");
    if (!grid) return;
    var current = storedWallpaper();
    Array.prototype.forEach.call(grid.querySelectorAll("[data-wallpaper-id]"), function (btn) {
      var selected = btn.getAttribute("data-wallpaper-id") === previewId;
      var applied = btn.getAttribute("data-wallpaper-id") === current;
      btn.classList.toggle("is-preview", selected);
      btn.classList.toggle("is-applied", applied);
      btn.setAttribute("aria-pressed", selected ? "true" : "false");
      btn.setAttribute("aria-current", applied ? "true" : "false");
    });
  }
  function preview(id) {
    previewId = find(id).id;
    updatePreview();
    setStatus(t("photos-wallpaper-selected", "Previewing { $name }.", { name: label(find(previewId)) }));
  }
  function renderGrid() {
    var grid = document.getElementById("photosWallpaperGrid");
    if (!grid) return;
    grid.textContent = "";
    WALLPAPERS.forEach(function (item) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "photos-wallpaper-tile";
      btn.setAttribute("data-wallpaper-id", item.id);
      btn.setAttribute("aria-label", label(item));
      btn.title = label(item);
      var swatch = document.createElement("span");
      swatch.className = "photos-wallpaper-swatch";
      swatch.style.background = item.css;
      swatch.setAttribute("aria-hidden", "true");
      var caption = document.createElement("span");
      caption.className = "photos-wallpaper-name";
      caption.textContent = label(item);
      btn.appendChild(swatch);
      btn.appendChild(caption);
      btn.addEventListener("click", function () { preview(item.id); });
      grid.appendChild(btn);
    });
  }
  function restoreForUser() {
    if (!authorized()) return;
    var scope = userScope();
    var owner = null;
    var mine = null;
    try {
      owner = localStorage.getItem(OWNER_KEY);
      mine = localStorage.getItem(userKey());
    } catch (e) { logError(e, "photos-wallpaper-restore"); return; }
    if (!mine) {
      // #3546 — never adopt (or offer undo for) another account's background.
      if (owner && owner !== scope) applyWallpaper("default", { quiet: true, skipPrevious: true });
      return;
    }
    if (owner === scope && storedWallpaper() === mine) return;
    var photo = mine === "photo" ? readPhoto() : null;
    var restored = photo
      ? commitPhoto(photo, { quiet: true, skipPrevious: true })
      : applyWallpaper(mine === "photo" ? "default" : mine, { quiet: true, skipPrevious: true });
    if (restored && owner && owner !== scope && mine !== "photo") {
      setStatus(t("photos-wallpaper-restored", "Restored your saved background: { $name }.",
        { name: label(find(mine)) }));
    }
  }
  function bindRestore() {
    if (bindRestore.bound || typeof window.addEventListener !== "function") return;
    bindRestore.bound = true;
    window.addEventListener("focus", function () {
      restoreForUser();
      previewId = storedWallpaper() === "photo" ? "default" : storedWallpaper();
      updatePreview();
    });
    window.addEventListener("storage", function (event) {
      var key = event && event.key;
      if (key === WALL_KEY || key === OWNER_KEY || (key && key.indexOf(USER_PREFIX) === 0)) {
        restoreForUser();
        previewId = storedWallpaper() === "photo" ? "default" : storedWallpaper();
        updatePreview();
      }
    });
  }
  function restorePhoto() {
    var photo = readPhoto();
    if (!photo || !authorized()) return;
    if (photoUrls[photo.path]) {
      paintPhoto({ url: photoUrls[photo.path], fit: photo.fit, position: photo.position });
      return;
    }
    if (!window.GBPhotos || typeof window.GBPhotos.blobUrlFor !== "function") return;
    window.GBPhotos.blobUrlFor(photo.path, photo.name, "wallpaper").then(function (url) {
      cachePhotoUrl(photo.path, url);
      paintPhoto({ url: url, fit: photo.fit, position: photo.position });
      pruneRetainedUrls();
    }).catch(function (e) {
      logError(e, "photos-wallpaper-photo-restore");
      setStatus(t("photos-wallpaper-photo-missing",
        "Your saved photo is unavailable. Choose another image."), true);
    });
  }
  function init() {
    var grid = document.getElementById("photosWallpaperGrid");
    if (!grid || grid.dataset.gbWallpaperInit === "1") return;
    grid.dataset.gbWallpaperInit = "1";
    renderGrid();
    restoreForUser();
    bindRestore();
    previewId = storedWallpaper() === "photo" ? "default" : storedWallpaper();
    updatePreview();
    undoVisible(Boolean(readPrevious()));
    var crop = document.getElementById("photosWallpaperCrop");
    var fitBtn = document.getElementById("photosWallpaperFit");
    if (crop) crop.addEventListener("click", function () { fit = false; updatePreview(); });
    if (fitBtn) fitBtn.addEventListener("click", function () { fit = true; updatePreview(); });
    var apply = document.getElementById("photosWallpaperSet");
    if (apply) {
      apply.addEventListener("click", function () { applyWallpaper(previewId); });
      if (!authorized()) {
        apply.disabled = true;
        apply.setAttribute("aria-disabled", "true");
        setStatus(t("photos-wallpaper-auth", "Sign in to change the desktop background."), true);
      }
    }
    var reset = document.getElementById("photosWallpaperReset");
    if (reset) reset.addEventListener("click", function () { applyWallpaper("default"); });
    var undo = document.getElementById("photosWallpaperUndo");
    if (undo) undo.addEventListener("click", function () { if (undoLast()) undoVisible(false); });
    restorePhoto();
    setStatus(t("photos-wallpaper-selected", "Previewing { $name }.", { name: label(find(previewId)) }));
  }
  function activePhotoUrl() {
    var photo = readPhoto();
    return photo && photo.path && photoUrls[photo.path] ? photoUrls[photo.path] : "";
  }
  window.GBPhotosWallpapers = {
    init: init,
    activePhotoUrl: activePhotoUrl,
    list: function () { return WALLPAPERS.slice(); },
    current: storedWallpaper,
    preview: preview,
    apply: applyWallpaper,
    setPhoto: setPhoto,
    undoLast: undoLast,
    reset: function () { return applyWallpaper("default"); },
  };
})(window);
