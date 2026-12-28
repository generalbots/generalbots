"use strict";
(function () {
  if (window.GBPhotoEditor) return;

  var states = {};

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params || undefined) : fallback;
    if (text === null || text === undefined || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = String(text).split("{ $" + name + " }").join(String(params[name]));
      text = String(text).split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function authHeaders() {
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    return security && typeof security.buildAuthHeaders === "function"
      ? security.buildAuthHeaders(headers) : headers;
  }

  function extensionOf(path) {
    var match = /\.([a-z0-9]+)$/i.exec(String(path || ""));
    return match ? match[1].toLowerCase() : "";
  }

  function mimeForExtension(ext) {
    if (ext === "png") return "image/png";
    if (ext === "jpg" || ext === "jpeg") return "image/jpeg";
    if (ext === "webp") return "image/webp";
    return "";
  }

  function rootFor(winId) {
    return winId ? document.getElementById("window-body-" + winId) : null;
  }
  function q(root, id) {
    if (root && root.querySelector) {
      var el = root.querySelector("#" + id);
      if (el) return el;
    }
    return document.getElementById(id);
  }

  function historyDeps() {
    return { rootFor: rootFor, q: q, t: t, renderState: renderState, setStatus: setStatus };
  }

  function resetControls(st) {
    var root = rootFor(st.winId);
    st.rotation = 0;
    st.flipH = false;
    st.flipV = false;
    st.crop = false;
    [
      ["peBrightness", "peBrightnessVal", "100"],
      ["peContrast", "peContrastVal", "100"],
      ["peSaturation", "peSaturationVal", "100"],
      ["peBlur", "peBlurVal", "0"],
    ].forEach(function (field) {
      var input = q(root, field[0]);
      var value = q(root, field[1]);
      if (input) input.value = field[2];
      if (value) value.textContent = field[2];
    });
    ["peGrayscale", "peSepia", "peInvert"].forEach(function (id) {
      var input = q(root, id);
      if (input) input.checked = false;
    });
    var crop = q(root, "peCropBtn");
    if (crop) crop.setAttribute("aria-pressed", "false");
  }
  function resolveState(winId) {
    if (winId && states[winId]) return states[winId];
    var keys = Object.keys(states);
    if (keys.length === 1) return states[keys[0]];
    var ae = document.activeElement;
    if (ae && ae.closest) {
      var w = ae.closest('[id^="window-body-photo-editor"]');
      if (w && states[w.dataset.windowId || w.id.replace("window-body-", "")]) {
        return states[w.dataset.windowId || w.id.replace("window-body-", "")];
      }
    }
    return states[keys[keys.length - 1]] || null;
  }

  function filterCss(st) {
    var root = rootFor(st.winId);
    var parts = [];
    var b = q(root, "peBrightness"), c = q(root, "peContrast"), s = q(root, "peSaturation"), bl = q(root, "peBlur");
    if (b) parts.push("brightness(" + b.value + "%)");
    if (c) parts.push("contrast(" + c.value + "%)");
    if (s) parts.push("saturate(" + s.value + "%)");
    if (bl && parseFloat(bl.value) > 0) parts.push("blur(" + bl.value + "px)");
    if (q(root, "peGrayscale") && q(root, "peGrayscale").checked) parts.push("grayscale(1)");
    if (q(root, "peSepia") && q(root, "peSepia").checked) parts.push("sepia(0.8)");
    if (q(root, "peInvert") && q(root, "peInvert").checked) parts.push("invert(1)");
    return parts.join(" ");
  }

  function renderState(st) {
    if (!st || !st.img) return;
    var root = rootFor(st.winId);
    var cv = q(root, "peCanvas");
    if (!cv) return;
    var ctx = cv.getContext("2d");
    var original = !!st.showOriginal;
    var rot = original ? 0 : st.rotation % 360;
    var swap = rot === 90 || rot === 270;
    var cropSize = Math.min(st.img.naturalWidth, st.img.naturalHeight);
    cv.width = st.crop ? cropSize : (swap ? st.img.naturalHeight : st.img.naturalWidth);
    cv.height = st.crop ? cropSize : (swap ? st.img.naturalWidth : st.img.naturalHeight);
    ctx.save();
    ctx.translate(cv.width / 2, cv.height / 2);
    if (rot === 90) ctx.rotate(Math.PI / 2);
    else if (rot === 180) ctx.rotate(Math.PI);
    else if (rot === 270) ctx.rotate(-Math.PI / 2);
    ctx.scale(original ? 1 : (st.flipH ? -1 : 1), original ? 1 : (st.flipV ? -1 : 1));
    try { ctx.filter = original ? "none" : (filterCss(st) || "none"); } catch (e) {   }
    if (st.crop) {
      var cropX = (st.img.naturalWidth - cropSize) / 2;
      var cropY = (st.img.naturalHeight - cropSize) / 2;
      ctx.drawImage(st.img, cropX, cropY, cropSize, cropSize, -cropSize / 2, -cropSize / 2, cropSize, cropSize);
    } else {
      ctx.drawImage(st.img, -st.img.naturalWidth / 2, -st.img.naturalHeight / 2);
    }
    ctx.restore();
    var meta = q(root, "peMeta");
    if (meta) meta.textContent = cv.width + "×" + cv.height;
  }

  function setStatus(st, t) {
    var root = rootFor(st && st.winId);
    var el = q(root, "peStatus");
    if (el) el.textContent = t;
  }

  function toBlobState(st, type, cb) {
    var cv = q(rootFor(st.winId), "peCanvas");
    if (!cv || typeof cv.toBlob !== "function") { cb(null); return; }
    cv.toBlob(function (blob) { cb(blob); }, type || "image/png", 0.92);
  }

  function saveAsState(st, savePath) {
    if (!st || st.saving || !savePath) return;
    if (!st.img || !st.img.naturalWidth || !st.img.naturalHeight) {
      setStatus(st, t("photo-editor-decode-failed", "This browser could not decode the image pixels."));
      return;
    }
    var ext = extensionOf(savePath);
    if (!ext) {
      savePath += ".png";
      ext = "png";
    }
    var targetType = mimeForExtension(ext);
    if (!targetType) {
      setStatus(st, t("photo-editor-save-unsupported",
        "This browser cannot save { $extension } files; use Save As with a .png name.", { extension: ext }));
      return;
    }
    st.saving = true;
    setStatus(st, "Saving…");
    toBlobState(st, targetType, function (blob) {
      if (!blob) {
        st.saving = false;
        setStatus(st, t("photo-editor-save-failed", "Save failed: the canvas produced no image."));
        return;
      }
      if (blob.type !== targetType) {
        st.saving = false;
        setStatus(st, t("photo-editor-save-unsupported",
          "This browser cannot save { $extension } files; use Save As with a .png name.", { extension: ext }));
        return;
      }
      var fr = new FileReader();
      fr.onload = function () {
        var base64 = String(fr.result).split(",")[1] || "";
        fetch("/api/files/write", {
          method: "POST",
          headers: authHeaders(),
          credentials: "same-origin",
          body: JSON.stringify({ bucket: st.bucket, path: savePath, content: base64, scope: st.scope || "user" }),
        })
          .then(function (r) { return r.json().then(function (d) { return { ok: r.ok, d: d }; }); })
          .then(function (res) {
            st.saving = false;
            if (res.ok) {
              setStatus(st, "Saved: " + savePath);
              st.path = savePath;
              if (typeof st.onSaved === "function") {
                try { st.onSaved(savePath, st); } catch (e) { /* UI callback must not break save */ }
              }
            } else {
              setStatus(st, "Save failed: " + ((res.d && res.d.error) || "unknown"));
            }
          })
          .catch(function (e) { st.saving = false; setStatus(st, "Save failed: " + e.message); });
      };
      fr.readAsDataURL(blob);
    });
  }

  function saveAsDialogState(st) {
    if (!st || !st.path) return;
    var base = st.path.replace(/\.[^.]+$/, "");
    var suggested = base + "-edited.png";
    var title = "Save copy as (Drive path):";
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
      window.GBModal.prompt(title, suggested, function (input) {
        if (input && String(input).trim()) saveAsState(st, String(input).trim());
      });
      return;
    }
    if (typeof window.prompt === "function") {
      var input = window.prompt(title, suggested);
      if (input && input.trim()) saveAsState(st, input.trim());
    }
  }

  function bindAdjust(st) {
    if (st.adjustmentsBound) return;
    st.adjustmentsBound = true;
    var root = rootFor(st.winId);
    var history = window.GBPhotoEditorHistory;
    var deps = historyDeps();
    var rangeKeys = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"];
    history.rangeFields.forEach(function (field) {
      var el = q(root, field.id);
      if (!el) return;
      el.addEventListener("pointerdown", function () { history.begin(st, deps); });
      el.addEventListener("focus", function () { history.begin(st, deps); });
      el.addEventListener("keydown", function (event) {
        if (rangeKeys.indexOf(event.key) !== -1) {
          history.begin(st, deps);
          st.keyboardGesture = true;
        }
      });
      el.addEventListener("keyup", function (event) {
        if (st.keyboardGesture && rangeKeys.indexOf(event.key) !== -1) {
          st.keyboardGesture = false;
          history.commit(st, field.action, deps);
        }
      });
      el.addEventListener("input", function () {
        var v = q(root, field.valueId);
        if (v) v.textContent = el.value;
        renderState(st);
      });
      el.addEventListener("change", function () { history.commit(st, field.action, deps); });
      el.addEventListener("blur", function () {
        if (!st.keyboardGesture) history.commit(st, field.action, deps);
      });
    });
    history.checkboxFields.forEach(function (field) {
      var el = q(root, field.id);
      if (!el) return;
      el.addEventListener("pointerdown", function () { history.begin(st, deps); });
      el.addEventListener("focus", function () { history.begin(st, deps); });
      el.addEventListener("keydown", function (event) {
        if (event.key === " " || event.key === "Enter") history.begin(st, deps);
      });
      el.addEventListener("change", function () {
        renderState(st);
        history.commit(st, field.action, deps);
      });
    });
    var r = q(root, "peRotateBtn");
    if (r) r.addEventListener("click", function () {
      history.begin(st, deps);
      st.rotation = (st.rotation + 90) % 360;
      renderState(st);
      history.commit(st, "rotate", deps);
    });
    var fh = q(root, "peFlipHBtn");
    if (fh) fh.addEventListener("click", function () {
      history.begin(st, deps);
      st.flipH = !st.flipH;
      renderState(st);
      history.commit(st, "flipH", deps);
    });
    var fv = q(root, "peFlipVBtn");
    if (fv) fv.addEventListener("click", function () {
      history.begin(st, deps);
      st.flipV = !st.flipV;
      renderState(st);
      history.commit(st, "flipV", deps);
    });
    var crop = q(root, "peCropBtn");
    if (crop) crop.addEventListener("click", function () {
      history.begin(st, deps);
      st.crop = !st.crop;
      crop.setAttribute("aria-pressed", st.crop ? "true" : "false");
      renderState(st);
      history.commit(st, "crop", deps);
    });
    var reset = q(root, "peResetBtn");
    if (reset) reset.addEventListener("click", function () {
      history.begin(st, deps);
      resetControls(st);
      renderState(st);
      history.commit(st, "reset", deps);
      setStatus(st, t("photo-editor-reset-done", "Reverted."));
    });
    var undoButton = q(root, "peUndoBtn");
    if (undoButton) undoButton.addEventListener("click", function () { history.undo(st, deps); });
    var redoButton = q(root, "peRedoBtn");
    if (redoButton) redoButton.addEventListener("click", function () { history.redo(st, deps); });
    var compare = q(root, "peCompareBtn");
    if (compare) {
      function showOriginal() {
        if (st.showOriginal) return;
        st.showOriginal = true;
        compare.setAttribute("aria-pressed", "true");
        renderState(st);
        setStatus(st, t("photo-editor-showing-original", "Showing original"));
      }
      function restoreEdit() {
        if (!st.showOriginal) return;
        st.showOriginal = false;
        compare.setAttribute("aria-pressed", "false");
        renderState(st);
        setStatus(st, t("photo-editor-showing-edit", "Showing edit"));
      }
      compare.addEventListener("pointerdown", function (event) {
        if (compare.setPointerCapture && event.pointerId !== undefined) compare.setPointerCapture(event.pointerId);
        showOriginal();
      });
      compare.addEventListener("pointerup", restoreEdit);
      compare.addEventListener("pointercancel", restoreEdit);
      compare.addEventListener("lostpointercapture", restoreEdit);
      compare.addEventListener("keydown", function (event) {
        if (event.key === " " || event.key === "Enter") {
          event.preventDefault();
          showOriginal();
        }
      });
      compare.addEventListener("keyup", function (event) {
        if (event.key === " " || event.key === "Enter") {
          event.preventDefault();
          restoreEdit();
        }
      });
      compare.addEventListener("blur", restoreEdit);
    }
    if (!st.keyboardBound) {
      st.keyboardBound = true;
      root.addEventListener("keydown", function (event) {
        if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
        var key = String(event.key || "").toLowerCase();
        if (key === "z" && !event.shiftKey) {
          event.preventDefault();
          history.undo(st, deps);
        } else if (key === "y" || (key === "z" && event.shiftKey)) {
          event.preventDefault();
          history.redo(st, deps);
        }
      });
    }
    history.updateUi(st, deps);
  }

  function loadState(st) {
    var root = rootFor(st.winId);
    var nameEl = q(root, "peFileName");
    if (nameEl) nameEl.textContent = (st.path || "").split("/").pop() || "image";
    if (!st.path) {
      var l = q(root, "peLoading");
      if (l) l.textContent = "No file specified — open an image from Drive.";
      return;
    }
    fetch("/api/files/download-inline", {
      method: "POST",
      headers: authHeaders(),
      credentials: "same-origin",
      body: JSON.stringify({ bucket: st.bucket, path: st.path, scope: st.scope || "user" }),
    })
      .then(function (r) { if (!r.ok) throw new Error("HTTP " + r.status); return r.blob(); })
      .then(function (blob) {
        var ext = extensionOf(st.path);
        var expected = mimeForExtension(ext);
        var mimeWarning = "";
        if (expected && blob.type && blob.type !== "application/octet-stream" && blob.type !== expected) {
          mimeWarning = t("photo-editor-mime-mismatch",
            "The file content ({ $actual }) does not match its extension ({ $expected }).",
            { actual: blob.type, expected: expected });
        }
        var url = URL.createObjectURL(blob);
        var img = new Image();
        img.onload = function () {
          URL.revokeObjectURL(url);
          if (!img.naturalWidth || !img.naturalHeight) {
            var failed = q(root, "peLoading");
            if (failed) failed.textContent = t("photo-editor-decode-failed", "This browser could not decode the image pixels.");
            setStatus(st, t("photo-editor-decode-failed", "This browser could not decode the image pixels."));
            return;
          }
          st.img = img;
          var l = q(root, "peLoading");
          if (l) l.remove();
          renderState(st);
          setStatus(st, mimeWarning || "Ready");
        };
        img.onerror = function () {
          URL.revokeObjectURL(url);
          var l = q(root, "peLoading");
          if (l) l.textContent = "Could not decode this image.";
        };
        img.src = url;
      })
      .catch(function (e) {
        var l = q(root, "peLoading");
        if (l) l.textContent = "Load failed: " + e.message;
        setStatus(st, "Load failed");
      });
  }

  function init(winId) {
    var root = rootFor(winId);
    var ds = root && root.dataset || {};
    var map = (window.__PHOTO_FILE_CTX && window.__PHOTO_FILE_CTX[winId]) ||
      (window.__GB_WINDOW_FILE_CTX && window.__GB_WINDOW_FILE_CTX[winId]) || {};
    var st = states[winId] || {
      bucket: null, path: null, scope: null, img: null, rotation: 0, flipH: false, flipV: false, crop: false,
      saving: false, showOriginal: false, gestureStart: null, history: window.GBPhotoEditorHistory.create(), winId: winId,
    };
    st.winId = winId;
    st.bucket = ds.gbFileBucket || map.bucket || window.__PHOTO_FILE_BUCKET || st.bucket;
    st.path = ds.gbFilePath || map.path || window.__PHOTO_FILE_PATH || st.path;
    st.scope = ds.gbFileScope || map.scope || window.__PHOTO_FILE_SCOPE || st.scope;
    st.onSaved = typeof map.onSaved === "function" ? map.onSaved : null;
    try {
      var qp = new URLSearchParams(window.location.search);
      if (!st.bucket && qp.get("bucket")) st.bucket = qp.get("bucket");
      if (!st.path && qp.get("path")) st.path = qp.get("path");
      if (!st.scope && qp.get("scope")) st.scope = qp.get("scope");
    } catch (e) {   }
    var nextSource = window.GBPhotoEditorHistory.sourceKey(st);
    if (st.sourceKey && st.sourceKey !== nextSource) {
      st.img = null;
      st.showOriginal = false;
      st.gestureStart = null;
      st.history = window.GBPhotoEditorHistory.create();
      resetControls(st);
    }
    st.sourceKey = nextSource;
    states[winId] = st;
    var sb = q(root, "peSaveBtn");
    if (sb && !sb.dataset.peBound) { sb.dataset.peBound = "1"; sb.addEventListener("click", function () { saveAsState(st, st.path); }); }
    var sas = q(root, "peSaveAsBtn");
    if (sas && !sas.dataset.peBound) { sas.dataset.peBound = "1"; sas.addEventListener("click", function () { saveAsDialogState(st); }); }
    bindAdjust(st);
    loadState(st);
  }

  window.GBPhotoEditor = {
    init: init,
    render: function () { var st = resolveState(); if (st) renderState(st); },
    save: function () { var st = resolveState(); if (st) saveAsState(st, st.path); },
    usesUrl: function (url) {
      if (!url) return false;
      var keys = Object.keys(states);
      for (var i = 0; i < keys.length; i++) {
        var st = states[keys[i]];
        if (st && st.img && st.img.src === url) return true;
      }
      return false;
    },
  };
})();
