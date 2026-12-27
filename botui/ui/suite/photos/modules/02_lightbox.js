"use strict";

/* #3546 — personal-photo lightbox.
 *
 * Shows a desktop preview with fit/fill and positioning, and keeps "Set as
 * background" separate from editing or overwriting the source image. The
 * source file is never modified; only a local wallpaper preference is stored. */
(function (window) {
  var root = document.currentScript?.parentElement?.querySelector(".gb-photos") ||
    document.querySelector(".gb-photos");
  if (!root || root.gbPhotosLightbox) return;
  var state = { path: "", name: "", url: "", fit: "cover", position: "center", temp: false, trigger: null };
  var previewRequest = 0;

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function el(id) { return root.querySelector("#" + id); }

  function pruneRetainedUrls() {
    if (window.GBPhotosMedia && typeof window.GBPhotosMedia.pruneRetainedUrls === "function") {
      window.GBPhotosMedia.pruneRetainedUrls();
    }
  }

  function setStatus(message, isError) {
    var node = el("photosLbStatus");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", !!isError);
  }

  function applyPreview() {
    var img = el("photosLbImg");
    if (img) {
      img.style.objectFit = state.fit;
      img.style.objectPosition = state.position;
    }
    var fit = el("photosLbFit");
    var fill = el("photosLbFill");
    if (fit) fit.setAttribute("aria-pressed", state.fit === "contain" ? "true" : "false");
    if (fill) fill.setAttribute("aria-pressed", state.fit === "cover" ? "true" : "false");
    var pos = el("photosLbPosition");
    if (pos) pos.value = state.position;
  }

  async function open(context) {
    var lightbox = el("photosLightbox");
    var img = el("photosLbImg");
    if (!lightbox || !img) return;
    var request = ++previewRequest;
    state.url = "";
    img.removeAttribute("src");
    pruneRetainedUrls();
    state.path = context.path || "";
    state.name = context.name || state.path;
    state.trigger = context.trigger || document.activeElement;
    state.fit = "cover";
    state.position = "center";
    state.temp = false;
    lightbox.style.display = "flex";
    lightbox.setAttribute("aria-hidden", "false");
    var closeBtn = el("photosLbClose");
    if (closeBtn) closeBtn.focus();
    setStatus(t("photos-lb-preview-hint",
      "Preview only. The desktop stays unchanged until you choose Set as background."));
    try {
      var url = root.gbPhotos && root.gbPhotos.blobUrlFor
        ? await root.gbPhotos.blobUrlFor(state.path, state.name)
        : "";
      if (request !== previewRequest || !lightbox.isConnected) return;
      if (!url) throw new Error("no-url");
      state.url = url;
      img.src = url;
      img.alt = state.name;
      applyPreview();
    } catch (err) {
      if ((err && err.name === "AbortError") || request !== previewRequest || !lightbox.isConnected) return;
      setStatus(t("photos-load-failed", "This image could not be loaded from Drive."), true);
    }
  }

  function close() {
    previewRequest += 1;
    var lightbox = el("photosLightbox");
    var img = el("photosLbImg");
    var trigger = state.trigger;
    if (lightbox) {
      lightbox.style.display = "none";
      lightbox.setAttribute("aria-hidden", "true");
    }
    if (img) {
      img.removeAttribute("src");
      img.style.objectFit = "";
      img.style.objectPosition = "";
    }
    if (root.gbPhotos && typeof root.gbPhotos.releaseTempUrl === "function") {
      root.gbPhotos.releaseTempUrl();
    }
    pruneRetainedUrls();
    state.url = "";
    setStatus("");
    state.trigger = null;
    if (trigger && trigger.isConnected !== false && typeof trigger.focus === "function") trigger.focus();
  }

  function applyBackground() {
    if (!state.url) return;
    var ok = window.GBPhotosWallpapers && typeof window.GBPhotosWallpapers.setPhoto === "function"
      ? window.GBPhotosWallpapers.setPhoto({
          path: state.path,
          name: state.name,
          url: state.url,
          fit: state.fit,
          position: state.position
        })
      : false;
    if (!ok) {
      setStatus(t("photos-wallpaper-storage",
        "Could not save the background preference. The previous background is unchanged."), true);
      return;
    }
    setStatus(t("photos-lb-applied", "Background applied. The source image was not changed."));
    var undo = el("photosLbUndo");
    if (undo) undo.hidden = false;
  }

  function undo() {
    var ok = window.GBPhotosWallpapers && typeof window.GBPhotosWallpapers.undoLast === "function"
      ? window.GBPhotosWallpapers.undoLast()
      : false;
    if (ok) setStatus(t("photos-wallpaper-undone", "The previous background was restored."));
  }

  function getContext() {
    var lightbox = el("photosLightbox");
    if (!lightbox || lightbox.style.display === "none" ||
        lightbox.getAttribute("aria-hidden") !== "false") return null;
    return { path: state.path, name: state.name };
  }

  function bind() {
    var lightbox = el("photosLightbox");
    if (!lightbox || lightbox.dataset.gbLbInit === "1") return;
    lightbox.dataset.gbLbInit = "1";
    var closeBtn = el("photosLbClose");
    if (closeBtn) closeBtn.addEventListener("click", close);
    var fit = el("photosLbFit");
    if (fit) fit.addEventListener("click", function () { state.fit = "contain"; applyPreview(); });
    var fill = el("photosLbFill");
    if (fill) fill.addEventListener("click", function () { state.fit = "cover"; applyPreview(); });
    var pos = el("photosLbPosition");
    if (pos) pos.addEventListener("change", function () {
      state.position = pos.value || "center";
      applyPreview();
    });
    var apply = el("photosLbApply");
    if (apply) apply.addEventListener("click", applyBackground);
    var undoBtn = el("photosLbUndo");
    if (undoBtn) undoBtn.addEventListener("click", undo);
    lightbox.addEventListener("click", function (event) {
      if (event.target === lightbox) close();
    });
    var onKeydown = function (event) {
      if (lightbox.style.display === "none") return;
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      } else if (event.key === "f" || event.key === "F") {
        event.preventDefault();
        state.fit = "contain";
        applyPreview();
      } else if (event.key === "c" || event.key === "C") {
        event.preventDefault();
        state.fit = "cover";
        applyPreview();
      }
    };
    document.addEventListener("keydown", onKeydown);
    if (window.GBPhotosMedia && typeof window.GBPhotosMedia.bindDispose === "function") {
      window.GBPhotosMedia.bindDispose(lightbox, function () {
        document.removeEventListener("keydown", onKeydown);
        close();
      });
    }
  }

  bind();

  root.gbPhotosLightbox = { open: open, close: close, getContext: getContext };
})(window);
