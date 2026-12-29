"use strict";
(function () {
  if (window.GBPhotoEditorHistory) return;

  var LIMIT = 50;
  var RANGE_FIELDS = [
    { id: "peBrightness", valueId: "peBrightnessVal", key: "brightness", action: "brightness" },
    { id: "peContrast", valueId: "peContrastVal", key: "contrast", action: "contrast" },
    { id: "peSaturation", valueId: "peSaturationVal", key: "saturation", action: "saturation" },
    { id: "peBlur", valueId: "peBlurVal", key: "blur", action: "blur" },
  ];
  var CHECKBOX_FIELDS = [
    { id: "peGrayscale", key: "grayscale", action: "grayscale" },
    { id: "peSepia", key: "sepia", action: "sepia" },
    { id: "peInvert", key: "invert", action: "invert" },
  ];
  var KEYS = [
    "rotation", "flipH", "flipV", "crop", "brightness", "contrast", "saturation", "blur",
    "grayscale", "sepia", "invert",
  ];

  function sourceKey(st) {
    return [st.bucket || "", st.scope || "user", st.path || ""].join("\u0000");
  }

  function create() {
    return { past: [], future: [] };
  }

  function read(st, deps) {
    var root = deps.rootFor(st.winId);
    var snapshot = {
      rotation: st.rotation || 0,
      flipH: !!st.flipH,
      flipV: !!st.flipV,
      crop: !!st.crop,
    };
    RANGE_FIELDS.forEach(function (field) {
      var el = deps.q(root, field.id);
      snapshot[field.key] = el ? Number(el.value) : 0;
    });
    CHECKBOX_FIELDS.forEach(function (field) {
      var el = deps.q(root, field.id);
      snapshot[field.key] = !!(el && el.checked);
    });
    return snapshot;
  }

  function same(a, b) {
    return !!a && !!b && KEYS.every(function (key) { return a[key] === b[key]; });
  }

  function label(action, deps) {
    var fallbacks = {
      brightness: "photo-editor-action-brightness", contrast: "photo-editor-action-contrast", saturation: "photo-editor-action-saturation", blur: "photo-editor-action-blur",
      grayscale: "photo-editor-action-grayscale", sepia: "photo-editor-action-sepia", invert: "photo-editor-action-invert", rotate: "photo-editor-action-rotate",
      flipH: "photo-editor-action-flip-h", flipV: "photo-editor-action-flip-v", crop: "photo-editor-action-crop", reset: "photo-editor-action-reset",
    };
    return deps.t(fallbacks[action] || "photo-editor-action-adjustment");
  }

  function updateUi(st, deps) {
    var root = deps.rootFor(st.winId);
    var past = st.history && st.history.past || [];
    var future = st.history && st.history.future || [];
    var undo = deps.q(root, "peUndoBtn");
    var redo = deps.q(root, "peRedoBtn");
    if (undo) {
      undo.disabled = !past.length;
      var undoText = past.length
        ? deps.t("photo-editor-undo-title", "Undo { $action }", { action: past[past.length - 1].label })
        : deps.t("photo-editor-undo-empty", "Nothing to undo");
      undo.title = undoText;
      undo.setAttribute("aria-label", undoText);
    }
    if (redo) {
      redo.disabled = !future.length;
      var redoText = future.length
        ? deps.t("photo-editor-redo-title", "Redo { $action }", { action: future[future.length - 1].label })
        : deps.t("photo-editor-redo-empty", "Nothing to redo");
      redo.title = redoText;
      redo.setAttribute("aria-label", redoText);
    }
  }

  function apply(st, snapshot, deps) {
    var root = deps.rootFor(st.winId);
    st.rotation = snapshot.rotation;
    st.flipH = snapshot.flipH;
    st.flipV = snapshot.flipV;
    st.crop = !!snapshot.crop;
    var crop = deps.q(root, "peCropBtn");
    if (crop) crop.setAttribute("aria-pressed", st.crop ? "true" : "false");
    RANGE_FIELDS.forEach(function (field) {
      var el = deps.q(root, field.id);
      var value = deps.q(root, field.valueId);
      if (el) el.value = snapshot[field.key];
      if (el && value) value.textContent = el.value;
    });
    CHECKBOX_FIELDS.forEach(function (field) {
      var el = deps.q(root, field.id);
      if (el) el.checked = snapshot[field.key];
    });
    deps.renderState(st);
  }

  function begin(st, deps) {
    if (!st.gestureStart) st.gestureStart = read(st, deps);
  }

  function commit(st, action, deps) {
    var before = st.gestureStart;
    st.gestureStart = null;
    if (!before) return;
    var after = read(st, deps);
    if (same(before, after)) {
      updateUi(st, deps);
      return;
    }
    if (!st.history) st.history = create();
    st.history.past.push({ snapshot: before, label: label(action, deps) });
    if (st.history.past.length > LIMIT) st.history.past.shift();
    st.history.future = [];
    updateUi(st, deps);
  }

  function undo(st, deps) {
    var entry = st.history && st.history.past.pop();
    if (!entry) {
      deps.setStatus(st, deps.t("photo-editor-undo-empty", "Nothing to undo"));
      return;
    }
    st.history.future.push({ snapshot: read(st, deps), label: entry.label });
    apply(st, entry.snapshot, deps);
    updateUi(st, deps);
    deps.setStatus(st, deps.t("photo-editor-undone", "Undid { $action }", { action: entry.label }));
  }

  function redo(st, deps) {
    var entry = st.history && st.history.future.pop();
    if (!entry) {
      deps.setStatus(st, deps.t("photo-editor-redo-empty", "Nothing to redo"));
      return;
    }
    st.history.past.push({ snapshot: read(st, deps), label: entry.label });
    if (st.history.past.length > LIMIT) st.history.past.shift();
    apply(st, entry.snapshot, deps);
    updateUi(st, deps);
    deps.setStatus(st, deps.t("photo-editor-redone", "Redid { $action }", { action: entry.label }));
  }

  function bindControls(st, root, deps) {
    var history = window.GBPhotoEditorHistory;
    var q = deps.q, renderState = deps.renderState, setStatus = deps.setStatus, t = deps.t;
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
  }

  window.GBPhotoEditorHistory = {
    bindControls: bindControls,
    rangeFields: RANGE_FIELDS,
    checkboxFields: CHECKBOX_FIELDS,
    sourceKey: sourceKey,
    create: create,
    read: read,
    updateUi: updateUi,
    begin: begin,
    commit: commit,
    undo: undo,
    redo: redo,
  };
})();
