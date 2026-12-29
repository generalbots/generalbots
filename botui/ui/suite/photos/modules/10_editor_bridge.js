"use strict";

/* #4763 — keep the editor in the Photos journey instead of leaving it as an
 * unreachable Drive-only window. The editor still owns canvas/save behavior;
 * this bridge only supplies the source context and returns a saved copy to the
 * lightbox so wallpaper never changes before the user explicitly applies it. */
(function (window) {
  var root = document.querySelector(".gb-photos");
  if (!root || root.gbPhotosEditorBridge) return;
  var WIN_ID = "photos-inline-editor";
  var latestSaved = null;
  var activeContext = null;

  function el(id) { return root.querySelector("#" + id); }
  function t(key, fallback, params) {
    var raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (all, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }
  function setVisible(visible) {
    var overlay = el("photosEditorOverlay");
    if (!overlay) return;
    overlay.hidden = !visible;
    overlay.setAttribute("aria-hidden", visible ? "false" : "true");
  }
  function setStatus(message, isError) {
    var node = el("photosEditorStatus");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", !!isError);
  }
  function wallpaperButton() {
    var button = el("photosEditorWallpaper");
    if (!button) return;
    button.disabled = !latestSaved;
    button.setAttribute("aria-disabled", latestSaved ? "false" : "true");
  }
  function discard() {
    window.GBPhotoEditor?.discard?.(WIN_ID);
    if (window.__PHOTO_FILE_CTX) delete window.__PHOTO_FILE_CTX[WIN_ID];
    var body = el("window-body-" + WIN_ID);
    if (body) {
      delete body.dataset.gbFilePath;
      delete body.dataset.gbFileBucket;
    }
    activeContext = latestSaved = null;
    setVisible(false);
    setStatus("");
    wallpaperButton();
  }
  function closeEditor() {
    var lightbox = root.gbPhotosLightbox;
    var next = latestSaved || activeContext;
    discard();
    if (next && lightbox && typeof lightbox.open === "function") {
      lightbox.open({ path: next.path, name: next.name });
    }
  }
  function openEditor() {
    var context = root.gbPhotosLightbox && root.gbPhotosLightbox.getContext
      ? root.gbPhotosLightbox.getContext() : null;
    if (!context || !context.path) return false;
    activeContext = { path: String(context.path), name: String(context.name || context.path) };
    if (root.gbPhotosLightbox && typeof root.gbPhotosLightbox.close === "function") {
      root.gbPhotosLightbox.close();
    }
    latestSaved = null;
    wallpaperButton();
    var body = el("window-body-" + WIN_ID);
    if (!body) return false;
    body.dataset.gbFileBucket = context.bucket || "";
    body.dataset.gbFilePath = context.path;
    body.dataset.gbFileScope = "user";
    window.__PHOTO_FILE_CTX = window.__PHOTO_FILE_CTX || {};
    window.__PHOTO_FILE_CTX[WIN_ID] = {
      bucket: context.bucket || "",
      path: context.path,
      scope: "user",
      onSaved: function (path) {
        latestSaved = { path: String(path), name: String(path).split("/").pop() || "image" };
        wallpaperButton();
        setStatus(t("photos-editor-saved", "Saved. You can now set the saved image as your background."));
      },
    };
    setVisible(true);
    if (window.GBPhotoEditor && typeof window.GBPhotoEditor.init === "function") {
      window.GBPhotoEditor.init(WIN_ID);
      return true;
    }
    setStatus(t("photos-editor-unavailable", "The photo editor is unavailable. Try refreshing."), true);
    return false;
  }
  function setSavedWallpaper() {
    if (!latestSaved || !root.gbPhotosLightbox || !root.gbPhotos ||
        typeof root.gbPhotos.blobUrlFor !== "function") return false;
    var button = el("photosEditorWallpaper");
    if (button) button.disabled = true;
    setStatus(t("photos-editor-wallpaper-saving", "Applying the saved image as your background…"));
    // Each save creates a new object, even when the user reuses a path.
    var requested = latestSaved;
    return root.gbPhotos.blobUrlFor(latestSaved.path, latestSaved.name, "wallpaper")
      .then(function (url) {
        if (requested !== latestSaved) return false;
        var wallpapers = window.GBPhotosWallpapers;
        var applied = wallpapers && typeof wallpapers.setPhoto === "function"
          ? wallpapers.setPhoto({ path: latestSaved.path, name: latestSaved.name, url: url }) : false;
        if (!applied) throw new Error("wallpaper-preference-not-saved");
        var saved = { path: latestSaved.path, name: latestSaved.name };
        discard();
        root.gbPhotosLightbox.open(saved);
        var lightboxStatus = el("photosLbStatus");
        if (lightboxStatus) {
          lightboxStatus.textContent = t("photos-editor-wallpaper-applied",
            "Saved image applied as your background. The Drive source was not changed.");
          lightboxStatus.classList.remove("is-error");
        }
        return true;
      })
      .catch(function (error) {
        if (requested !== latestSaved) return false;
        if (button) button.disabled = false;
        setStatus(t("photos-editor-wallpaper-failed",
          "Could not apply the saved image as your background. Your saved copy is unchanged."), true);
        if (window.gbLogError) window.gbLogError(error, "photos-editor-wallpaper");
        return false;
      });
  }

  var edit = el("photosLbEdit");
  if (edit) edit.addEventListener("click", openEditor);
  var close = el("photosEditorClose");
  if (close) close.addEventListener("click", closeEditor);
  var wallpaper = el("photosEditorWallpaper");
  if (wallpaper) wallpaper.addEventListener("click", setSavedWallpaper);
  root.gbPhotosEditorBridge = { open: openEditor, close: closeEditor, discard: discard };
})(window);
