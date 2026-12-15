"use strict";

SlidesInsertHub.onCardKey = function (event, card) {
  var cards = this.cards();
  var at = cards.indexOf(card);
  if (event.key === "ArrowDown" || event.key === "ArrowRight") {
    event.preventDefault();
    if (cards[at + 1]) cards[at + 1].focus();
  } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
    event.preventDefault();
    if (cards[at - 1]) cards[at - 1].focus();
  } else if (event.key === "Home") {
    event.preventDefault();
    if (cards[0]) cards[0].focus();
  } else if (event.key === "End") {
    event.preventDefault();
    if (cards.length) cards[cards.length - 1].focus();
  } else if (event.key === "Enter" || event.key === " ") {
    event.preventDefault();
    this.select(card.dataset.itemId);
  }
};

SlidesInsertHub.findItem = function (id) {
  if (!id) return null;
  if (id.indexOf("reuse-") === 0) {
    return this.reuseItems.filter(function (item) { return item.id === id; })[0] || null;
  }
  return siFind(id);
};

SlidesInsertHub.activeSource = function (item) {
  if (this.mediaSourceChoice) return this.mediaSourceChoice;
  return item && item.mediaSource ? item.mediaSource : "";
};

SlidesInsertHub.stagedSrc = function (item) {
  var source = this.activeSource(item);
  var cache = this.optionCache;
  if (source === "url") return this.optionValue("url");
  if (source === "drive" || source === "file") {
    return cache && cache.source === source ? cache.src || "" : "";
  }
  return (cache && cache.src) || this.optionValue("url") || "";
};

SlidesInsertHub.clearOtherSources = function (keep) {
  var self = this;
  var names = { url: ["drivePath", "file"], drive: ["url", "file"], file: ["url", "drivePath"] }[keep] || [];
  names.forEach(function (name) {
    var field = self.options.querySelector('[data-si-name="' + name + '"]');
    if (field) field.value = "";
  });
};

SlidesInsertHub.stageSource = function (source, src) {
  this.mediaGeneration += 1;
  this.mediaSourceChoice = source;
  this.optionCache = src ? { source: source, src: src } : null;
  this.clearOtherSources(source);
};

// #3810 — the slide media model only plays these containers; a link to
// anything else would be stored as a broken "video".
SlidesInsertHub.supportedVideo = function (src) {
  return /\.(mp4|m4v|webm|mov|ogv)(?:[?#].*)?$/i.test(String(src || "").trim());
};

// Insert stays disabled until the *current* choice resolves: a typed Drive
// path only counts once it produced a link, and a video link only once its
// extension is playable. This keeps a slow/failed A from being submitted
// while B is being chosen.
SlidesInsertHub.isSelectionReady = function (item) {
  if (!item) return false;
  var source = this.activeSource(item);
  if (!source) return true;
  if (source === "url") {
    var src = this.optionValue("url").trim();
    if (!src) return false;
    return item.kind === "video" ? this.supportedVideo(src) : true;
  }
  if (source === "drive") return this.stagedSrc(item) !== "";
  if (source === "file") return this.stagedSrc(item) !== "";
  return true;
};

SlidesInsertHub.syncInsertState = function (item) {
  if (!this.insertBtn) return false;
  var ready = this.isSelectionReady(item);
  this.insertBtn.disabled = !ready;
  return ready;
};

SlidesInsertHub.resetMedia = function () {
  this.optionCache = null;
  this.mediaGeneration += 1;
  this.mediaSourceChoice = "";
  this.cancelDriveResolve();
  if (this.preview) this.preview.textContent = "";
  if (this.insertBtn) this.insertBtn.disabled = true;
};

SlidesInsertHub.cancelDriveResolve = function () {
  if (this._driveTimer && typeof window.clearTimeout === "function") {
    window.clearTimeout(this._driveTimer);
  }
  this._driveTimer = null;
};

// A source switch starts from nothing: the previous picture, preview and
// resolved link are all dropped before the new choice is resolved.
SlidesInsertHub.beginDrivePick = function (item, path) {
  this.mediaSourceChoice = "drive";
  this.mediaGeneration += 1;
  this.optionCache = null;
  this.clearOtherSources("drive");
  if (this.preview) this.preview.textContent = "";
  if (this.insertBtn) this.insertBtn.disabled = true;
  this.renderPreview(item);
  this.syncInsertState(item);
  return this.scheduleDriveResolve(item, path);
};

SlidesInsertHub.scheduleDriveResolve = function (item, path) {
  var self = this;
  var generation = this.mediaGeneration;
  var wanted = String(path || "").trim();
  this.cancelDriveResolve();
  if (!wanted) {
    this.setStatus(siT("slides-insert-drive-required", "Choose a file from Drive."));
    return Promise.resolve("");
  }
  var run = function () {
    self._driveTimer = null;
    if (generation !== self.mediaGeneration || !self.dialog) return Promise.resolve("");
    return self.pickDriveItem(item, wanted, generation);
  };
  if (typeof window.setTimeout !== "function") return Promise.resolve(run());
  return new Promise(function (resolve) {
    self._driveTimer = window.setTimeout(function () {
      Promise.resolve(run()).then(resolve, resolve);
    }, 300);
  });
};

// Resolves the Drive item the person chose and stages that item only. A failed
// or late resolution never leaves a previous picture staged.
SlidesInsertHub.pickDriveItem = function (item, path, generation) {
  var self = this;
  var wanted = String(path || "").trim();
  return SlidesInsertPlace.resolveDrive(wanted).then(function (url) {
    if (generation !== self.mediaGeneration || !self.dialog || self.selectedId !== item.id) return "";
    if (!url) throw new Error(siT("slides-insert-drive-link-failed", "Could not create a Drive link for this file."));
    self.optionCache = { source: "drive", src: url };
    var field = self.options.querySelector('[data-si-name="drivePath"]');
    if (field) field.value = wanted;
    self.renderPreview(item);
    self.syncInsertState(item);
    self.setStatus(siT("slides-insert-drive-attached", "Drive file attached."));
    return wanted;
  }).catch(function () {
    if (generation !== self.mediaGeneration || !self.dialog) return "";
    self.optionCache = null;
    self.renderPreview(item);
    self.syncInsertState(item);
    self.setStatus(siT("slides-insert-drive-link-failed", "Could not create a Drive link for this file."));
    return "";
  });
};

SlidesInsertHub.select = function (id) {
  var item = this.findItem(id);
  if (!item) return;
  // Every card selection starts a new choice: a re-click must not keep a
  // resolved A behind an empty form.
  this.resetMedia();
  this.selectedId = id;
  this.mediaSourceChoice = item.mediaSource || "";
  this.markSelected(id);
  this.renderOptions(item);
  this.renderPreview(item);
  this.syncInsertState(item);
  this.setStatus(siT("slides-insert-status-selected", "{name} selected", {
    name: item.kind === "reuse" ? siT(item.key, item.fallback) : siLabel(item),
  }));
};

SlidesInsertHub.optionValues = function () {
  var values = {};
  Array.prototype.forEach.call(this.options.querySelectorAll("[data-si-name]"), function (field) {
    values[field.dataset.siName] = field.value;
  });
  var item = this.findItem(this.selectedId);
  var source = this.activeSource(item);
  var cache = this.optionCache;
  if (!source) return Object.assign(values, cache || {});
  delete values.url;
  delete values.drivePath;
  delete values.file;
  if (source === "url") {
    if (this.optionValue("url").trim()) values.src = this.optionValue("url");
  } else if (cache && cache.source === source && cache.src) {
    values.src = cache.src;
  }
  if (source === "drive" && this.optionValue("drivePath").trim()) {
    values.drivePath = this.optionValue("drivePath");
  }
  return values;
};

SlidesInsertHub.doInsert = function () {
  var self = this;
  var item = this.findItem(this.selectedId);
  if (!item) {
    this.setStatus(siT("slides-insert-status-ready", "Choose an item to preview"));
    return;
  }
  if (!this.syncInsertState(item)) {
    this.setStatus(siT("slides-insert-status-ready", "Choose an item to preview"));
    return;
  }
  var options = this.optionValues();
  // #3810 — re-validate the chosen kind at commit: a video link must still be
  // a playable container and must never fall through to the image payload.
  if (item.kind === "video" && !this.supportedVideo(options.src)) {
    this.setStatus(siT("slides-insert-video-unsupported", "This link is not a supported video. Use MP4, WebM or MOV."));
    return;
  }
  this.insertBtn.disabled = true;
  this.setStatus(siT("slides-insert-inserting", "Inserting…"));
  SlidesInsertPlace.place(item, options).then(function () {
    siRemember(item.id);
    var name = item.kind === "reuse" ? siT(item.key, item.fallback) : siLabel(item);
    self.close();
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(siT("slides-insert-title", "Insert"),
        siT("slides-insert-status-inserted", "{name} inserted", { name: name }), "success");
    }
  }).catch(function (error) {
    self.insertBtn.disabled = false;
    self.setStatus(siT("slides-insert-status-failed", "Insert failed: {error}", { error: error.message }));
  });
};

SlidesInsertHub.focusables = function () {
  if (!this.dialog) return [];
  return Array.prototype.filter.call(
    this.dialog.querySelectorAll("button:not([disabled]), input, textarea, select, [tabindex]:not([tabindex='-1'])"),
    function (node) { return node.offsetParent !== null || node === document.activeElement; }
  );
};

SlidesInsertHub.onKeyDown = function (event) {
  if (event.key === "Escape") {
    event.preventDefault();
    this.close();
    return;
  }
  if (event.key !== "Tab") return;
  var nodes = this.focusables();
  if (!nodes.length) return;
  var first = nodes[0];
  var last = nodes[nodes.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
};

// A drag payload can arrive from a browser DataTransfer in several shapes:
// a plain array of MIME types, a DOMStringList (`.contains`, no `.indexOf`)
// or a DataTransferItemList. `types` is also unavailable during some
// synthetic/dragend events, and `getData` returns "" for custom MIME types in
// browsers that strip them. These helpers normalize the event and fall back to
// `text/plain` or the payload remembered at dragstart so a drop is never lost.
SlidesInsertHub.transferTypes = function (transfer) {
  var types = transfer && transfer.types;
  var out = [];
  if (!types) return out;
  if (typeof types.length === "number") {
    for (var i = 0; i < types.length; i += 1) {
      if (types[i]) out.push(String(types[i]).toLowerCase());
    }
    return out;
  }
  if (typeof types.forEach === "function") {
    types.forEach(function (type) {
      if (type) out.push(String(type).toLowerCase());
    });
  }
  return out;
};

SlidesInsertHub.hasTransferType = function (transfer, name) {
  return this.transferTypes(transfer).indexOf(String(name).toLowerCase()) >= 0;
};

SlidesInsertHub.transferData = function (transfer, name) {
  if (!transfer || typeof transfer.getData !== "function") return "";
  try {
    return String(transfer.getData(name) || "");
  } catch (e) {
    return "";
  }
};

SlidesInsertHub.rememberDrag = function (payload) {
  this._dragPayload = payload || null;
};

SlidesInsertHub.clearDrag = function () {
  this._dragPayload = null;
};

// Resolves the usable payload of a drop. Custom insert/drive MIME types win;
// then a prefixed or JSON `text/plain`; then the dragstart cache.
SlidesInsertHub.dropPayload = function (transfer) {
  var rawInsert = this.transferData(transfer, "application/x-slides-insert");
  var rawDrive = this.transferData(transfer, "application/x-gb-drive-file");
  var rawText = this.transferData(transfer, "text/plain");
  var text = "";
  if (!rawInsert && !rawDrive && rawText) {
    if (rawText.indexOf("slides-insert:") === 0) {
      rawInsert = rawText.slice("slides-insert:".length);
    } else {
      var parsed = null;
      try { parsed = JSON.parse(rawText); } catch (e) { parsed = null; }
      if (parsed && typeof parsed === "object") {
        if (parsed.slidesInsert) rawInsert = String(parsed.slidesInsert);
        else if (parsed.path) rawDrive = rawText;
      } else {
        text = rawText;
      }
    }
  }
  if (!rawInsert && !rawDrive && !text && this._dragPayload) {
    if (this._dragPayload.kind === "insert") rawInsert = this._dragPayload.id || "";
    else if (this._dragPayload.kind === "drive") {
      rawDrive = JSON.stringify(this._dragPayload.data || {});
    }
  }
  return { insert: rawInsert, drive: rawDrive, text: text };
};

SlidesInsertHub.bindCanvasDrop = function () {
  if (SlidesInsertHub._dropBound) return;
  SlidesInsertHub._dropBound = true;
  document.addEventListener("dragover", function (event) {
    if (!event.target.closest || !event.target.closest("#slide-canvas")) return;
    var transfer = event.dataTransfer;
    if (!transfer) return;
    var accepted = SlidesInsertHub.hasTransferType(transfer, "application/x-slides-insert") ||
      SlidesInsertHub.hasTransferType(transfer, "application/x-gb-drive-file") ||
      SlidesInsertHub.hasTransferType(transfer, "text/plain") ||
      !!SlidesInsertHub._dragPayload;
    if (accepted) {
      event.preventDefault();
      transfer.dropEffect = "copy";
    }
  });
  document.addEventListener("drop", function (event) {
    var canvas = event.target.closest && event.target.closest("#slide-canvas");
    if (!canvas) return;
    var resolved = SlidesInsertHub.dropPayload(event.dataTransfer);
    if (!resolved.insert && !resolved.drive && !resolved.text) return;
    event.preventDefault();
    var scale = (window.SlideCanvas && window.SlideCanvas.scale) || 1;
    var rect = canvas.getBoundingClientRect();
    var at = { x: (event.clientX - rect.left) / scale, y: (event.clientY - rect.top) / scale };
    var options = {};
    var item;
    if (resolved.insert) {
      item = SlidesInsertHub.findItem(resolved.insert);
    } else if (resolved.drive) {
      var data = {};
      try { data = JSON.parse(resolved.drive); } catch (e) { return; }
      if (!data.path || data.type === "folder") return;
      item = siFind("media-image");
      options.drivePath = data.path;
    } else {
      item = siFind("text-body");
      options.text = resolved.text;
    }
    if (!item) return;
    SlidesInsertHub.clearDrag();
    if (SlidesInsertHub.dialog) SlidesInsertHub.close();
    SlidesInsertPlace.place(item, options, at).catch(function (error) {
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(siT("slides-insert-title", "Insert"), error.message, "error");
      }
    });
  });
  document.addEventListener("dragend", function () { SlidesInsertHub.clearDrag(); });
};

SlidesInsertHub.adoptLegacy = function () {
  Array.prototype.forEach.call(
    document.querySelectorAll('#slides-content [hx-post="/suite/slides/modals/insert-element"]'),
    function (button) {
      if (button.dataset.siAdopted) return;
      button.dataset.siAdopted = "1";
      button.removeAttribute("hx-post");
      button.removeAttribute("hx-vals");
      button.textContent = siT("slides-insert-open", "Insert");
      button.addEventListener("click", function (event) {
        event.preventDefault();
        event.stopPropagation();
        SlidesInsertHub.open(button);
      });
    }
  );
};

(function () {
  function init() {
    var toolbar = document.getElementById("slidesInsertBtn");
    if (toolbar && !toolbar.dataset.siBound) {
      toolbar.dataset.siBound = "1";
      toolbar.addEventListener("click", function () { SlidesInsertHub.open(toolbar); });
    }
    SlidesInsertHub.adoptLegacy();
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = event.target;
      if (target && target.id === "slides-content") {
        SlidesInsertHub.adoptLegacy();
        SlidesInsertPlace.applyImageExtras();
      }
    });
    document.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || !event.altKey) return;
      if (event.key !== "i" && event.key !== "I") return;
      event.preventDefault();
      if (SlidesInsertHub.dialog) SlidesInsertHub.close();
      else SlidesInsertHub.open(document.getElementById("slidesInsertBtn"));
    });
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
