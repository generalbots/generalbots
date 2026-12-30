"use strict";

// #3822 — fields and validation for the Insert hub. Kept beside the dialog
// module so the option pane, the reveal step and the readiness rules can be
// reasoned about together without growing 11_insert_dialog.js past its cap.

SlidesInsertHub.optionValue = function (name) {
  var field = this.options.querySelector('[data-si-name="' + name + '"]');
  return field ? field.value : "";
};

// #3822 — on a narrow sheet the options pane sits above the item grid, so the
// tap that selects a card can leave the freshly rendered fields above the
// scrollport. The body is the only scroll owner: bring the pane's top into
// view, but only when it actually scrolls (desktop keeps its own two panes).
SlidesInsertHub.revealOptions = function () {
  if (!this.dialog || !this.options) return;
  var body = this.dialog.querySelector(".sl-insert-body");
  if (!body || typeof body.getBoundingClientRect !== "function") return;
  if (typeof body.scrollHeight !== "number" || body.scrollHeight <= body.clientHeight) return;
  if (this.shell && !this.shell.classList.contains("sl-insert-has-fields")) return;
  var rect = this.options.getBoundingClientRect();
  // No fields means the pane is collapsed: never scroll on an empty selection.
  if (!rect.height) return;
  var delta = rect.top - body.getBoundingClientRect().top;
  var top = Math.max(0, body.scrollTop + delta - 8);
  var max = body.scrollHeight - body.clientHeight;
  body.scrollTop = Math.min(top, Math.max(0, max));
};

SlidesInsertHub.tableDimensions = function () {
  var rows = this.options.querySelector('[data-si-name="rows"]');
  var cols = this.options.querySelector('[data-si-name="cols"]');
  if (!rows || !cols) return null;
  var whole = function (value) {
    var number = Number(value);
    return isFinite(number) && Math.floor(number) === number ? number : null;
  };
  var rowCount = whole(rows.value);
  var colCount = whole(cols.value);
  if (rowCount === null || colCount === null) return null;
  var minRows = Number(rows.min) || 1;
  var maxRows = Number(rows.max) || 20;
  var minCols = Number(cols.min) || 1;
  var maxCols = Number(cols.max) || 10;
  if (rowCount < minRows || rowCount > maxRows) return null;
  if (colCount < minCols || colCount > maxCols) return null;
  return { rows: rowCount, cols: colCount };
};

// #3822 — nothing is inserted by substitution: a cleared row/column field
// disables Insert and explains the expected value instead of silently falling
// back to the 3 x 3 default the user no longer sees.
SlidesInsertHub.validation = function (item) {
  if (!item) return null;
  if (item.kind === "table" && !this.tableDimensions()) {
    return ["slides-insert-table-invalid", "Enter 1–20 rows and 1–10 columns."];
  }
  if (item.kind === "image" || item.kind === "video") {
    var source = this.activeSource ? this.activeSource(item) : "";
    if (source === "url") {
      var url = this.optionValue("url").trim();
      if (url && !this.validMediaUrl(url, item.kind)) {
        return item.kind === "video"
          ? ["slides-insert-video-url-invalid", "Enter a valid video URL (http:// or https://)."]
          : ["slides-insert-url-invalid", "Enter a valid image URL (http:// or https://)."];
      }
      if (url && item.kind === "video" && !this.supportedVideo(url)) {
        return ["slides-insert-video-unsupported", "This link is not a supported video. Use MP4, WebM or MOV."];
      }
    }
  }
  return null;
};

SlidesInsertHub.selectedStatus = function (item) {
  return siT("slides-insert-status-selected", "{name} selected", {
    name: item.kind === "reuse" ? siT(item.key, item.fallback) : siLabel(item),
  });
};

SlidesInsertHub.resetMedia = function () {
  this.optionCache = null;
  this.mediaGeneration += 1;
  this.mediaSourceChoice = "";
  this._invalidStatus = false;
  if (this.preview) this.preview.textContent = "";
  if (this.insertBtn) this.insertBtn.disabled = true;
};

// #3881 — the grid and the selection are one state. A category switch or a
// search that no longer lists the chosen item must take its preview, fields,
// highlight and armed Insert with it; otherwise the next commit inserts the
// hidden item the user cannot see any more.
SlidesInsertHub.listedItem = function (items, id) {
  if (!id) return null;
  for (var i = 0; i < items.length; i += 1) {
    if (items[i].id === id) return items[i];
  }
  return null;
};

SlidesInsertHub.visibleItem = function (items) {
  return this.listedItem(items, this.selectedId);
};

SlidesInsertHub.clearSelection = function () {
  if (this.clearPendingApply) this.clearPendingApply(false);
  if (this.clearApplyAction) this.clearApplyAction();
  this.resetMedia();
  this.selectedId = null;
  this.markSelected(null);
  if (this.options) this.options.textContent = "";
  if (this.shell) this.shell.classList.remove("sl-insert-has-fields");
};

SlidesInsertHub.reconcileSelection = function (items) {
  // A card dragged from a list that no longer exists must not survive as the
  // canvas drop fallback either.
  var drag = this._dragPayload;
  if (drag && drag.kind === "insert" && !this.listedItem(items, drag.id)) this.clearDrag();
  if (this.selectedId) {
    if (this.visibleItem(items)) {
      this.markSelected(this.selectedId);
      return;
    }
    this.clearSelection();
  }
  if (items.length) this.setStatus(siT("slides-insert-status-ready", "Choose an item to preview"));
  else this.setStatus(this.emptyStatus ? this.emptyStatus()
    : ((this.query || "").trim() ? siT("slides-insert-empty", "No matches. Try a different search.")
      : siT("slides-insert-status-ready", "Choose an item to preview")));
};

SlidesInsertHub.fieldPreview = function (item) {
  if (item.field === "slide-number") return String(SlidesInsertPlace.slide() + 1);
  if (item.field === "date") return typeof window.gbFormatDate === "function" ? window.gbFormatDate(new Date()) : "";
  return siT(item.valueKey, item.fallback);
};

SlidesInsertHub.cssVar = function (node, name, value) {
  if (!node || !node.style || !value) return;
  if (typeof node.style.setProperty === "function") node.style.setProperty(name, value);
  else node.style[name] = value;
};

SlidesInsertHub.layoutSample = function (item) {
  var sample = {};
  if (!this.options) return sample;
  var title = this.options.querySelector('[data-si-name="title"]');
  var body = this.options.querySelector('[data-si-name="body"]');
  if (title && String(title.value || "").trim()) sample.title = String(title.value).trim();
  if (body && String(body.value || "").trim()) sample.body = String(body.value).trim();
  return sample;
};

// #4196 — the miniature and the larger preview are both generated from the
// same layout definition with absolute placeholder geometry, sample text and
// theme-aware fills (CSS variables fall back to the identity tokens).
SlidesInsertHub.layoutMiniature = function (item, className, options) {
  options = options || {};
  var def = siLayoutDefinition(item.layout);
  var root = this.el("div", "sl-insert-mini-layout sl-insert-mini-" + item.layout + (className ? " " + className : ""));
  root.setAttribute("data-layout", item.layout);
  root.setAttribute("data-page-w", String(def.page.w));
  root.setAttribute("data-page-h", String(def.page.h));
  root.setAttribute("data-ratio", (def.page.w / def.page.h).toFixed(4));
  root.style.aspectRatio = def.page.w + " / " + def.page.h;
  var theme = def.theme || {};
  this.cssVar(root, "--sl-insert-theme-bg", theme.bg);
  this.cssVar(root, "--sl-insert-theme-accent", theme.accent);
  this.cssVar(root, "--sl-insert-theme-accent-soft", theme.accentSoft);
  this.cssVar(root, "--sl-insert-theme-accent-text", theme.accentText);
  this.cssVar(root, "--sl-insert-theme-ink", theme.ink);
  this.cssVar(root, "--sl-insert-theme-muted", theme.muted);
  if (!def.roles.length) root.className += " sl-insert-mini-blank";
  var sample = options.sample || {};
  var legacy = String(options.legacy || "").split(/\s+/).filter(Boolean);
  var self = this;
  def.roles.forEach(function (role, index) {
    var cls = "sl-insert-mini-element sl-insert-mini-role-" + role.role;
    if (index === 0) cls += " sl-insert-mini-a";
    else if (index === 1) cls += " sl-insert-mini-b";
    else if (index === 2) cls += " sl-insert-mini-c";
    if (legacy[index]) cls += " " + legacy[index];
    if (role.align === "center") cls += " sl-insert-mini-align-center";
    if (role.fill === "image") cls += " sl-insert-mini-fill-image";
    if (role.tone === "muted") cls += " sl-insert-mini-tone-muted";
    if (role.bold) cls += " sl-insert-mini-bold";
    var node = self.el("div", cls);
    node.setAttribute("data-role", role.role);
    node.setAttribute("data-x", String(role.x));
    node.setAttribute("data-y", String(role.y));
    node.setAttribute("data-w", String(role.w));
    node.setAttribute("data-h", String(role.h));
    node.setAttribute("data-font-size", String(role.fontSize || 18));
    node.style.left = ((role.x / def.page.w) * 100).toFixed(3) + "%";
    node.style.top = ((role.y / def.page.h) * 100).toFixed(3) + "%";
    node.style.width = ((role.w / def.page.w) * 100).toFixed(3) + "%";
    node.style.height = ((role.h / def.page.h) * 100).toFixed(3) + "%";
    node.style.textAlign = role.align || "left";
    self.cssVar(node, "--sl-mini-font", String(role.fontSize || 18));
    var text = "";
    if (role.role === "title") text = sample.title || siT(role.sampleKey, role.sampleFallback);
    else if (role.role === "subtitle" || role.role === "body") text = sample.body || siT(role.sampleKey, role.sampleFallback);
    else if (role.role === "left" || role.role === "right") text = sample.body || siT(role.sampleKey, role.sampleFallback);
    else text = siT(role.sampleKey, role.sampleFallback);
    node.textContent = text;
    if (options.interactive) {
      node.tabIndex = 0;
      node.setAttribute("tabindex", "0");
      node.addEventListener("click", function (event) {
        if (self.focusPreviewField(role.role)) {
          if (event && event.stopPropagation) event.stopPropagation();
        }
      });
      node.addEventListener("keydown", function (event) {
        if (event.key !== "Enter" && event.key !== " ") return;
        if (event.preventDefault) event.preventDefault();
        if (self.focusPreviewField(role.role) && event.stopPropagation) event.stopPropagation();
      });
    }
    root.appendChild(node);
  });
  return root;
};

SlidesInsertHub.focusPreviewField = function (role) {
  if (!this.options) return false;
  var name = role === "title" ? "title" : "body";
  var field = this.options.querySelector('[data-si-name="' + name + '"]');
  if (!field && role !== "title") field = this.options.querySelector('[data-si-name="title"]');
  if (!field || !field.focus) return false;
  field.focus();
  if (typeof field.setSelectionRange === "function") {
    var len = String(field.value || "").length;
    try { field.setSelectionRange(len, len); } catch (e) {   }
  }
  return true;
};

SlidesInsertHub.clearApplyAction = function () {
  if (this.applyBtn && this.applyBtn.remove) this.applyBtn.remove();
  this.applyBtn = null;
  if (this.insertBtn) {
    this.insertBtn.className = String(this.insertBtn.className || "")
      .split(/\s+/).filter(function (name) { return name && name !== "sl-insert-new-slide"; }).join(" ");
    this.insertBtn.removeAttribute("data-action");
    this.insertBtn.textContent = siT("slides-insert-insert", "Insert");
  }
};

SlidesInsertHub.setLayoutActions = function (item) {
  if (!this.insertBtn) return;
  this.clearApplyAction();
  if (!item || item.kind !== "layout") return;
  var self = this;
  this.insertBtn.className = String(this.insertBtn.className || "") + " sl-insert-new-slide";
  this.insertBtn.setAttribute("data-action", "new-slide");
  this.insertBtn.textContent = siT("slides-insert-new-slide", "New slide");
  var apply = this.el("button", "sl-insert-apply-layout", siT("slides-masters-apply-layout", "Apply layout"));
  apply.type = "button";
  apply.setAttribute("data-action", "apply-layout");
  apply.addEventListener("click", function () { self.requestApplyLayout(item); });
  if (this.footer) {
    this.footer.appendChild(apply);
    this.footer.appendChild(this.insertBtn);
  }
  this.applyBtn = apply;
};

SlidesInsertHub.placeTextOnStage = function (item) {
  if (!item) return false;
  var text = item.kind === "text" ? this.optionValue("text") : "";
  this.close();
  return siInsertArmTextBox(item, { text: text });
};

SlidesInsertHub.renderOptions = function (item) {
  var self = this;
  this.options.textContent = "";
  this.setLayoutActions(item);
  var list = item.options || [];
  list.forEach(function (option) {
    var wrap = self.el("label", "sl-insert-field");
    wrap.appendChild(self.el("span", "sl-insert-field-label", siT(option.key, option.fallback)));
    var field;
    if (option.type === "textarea") {
      field = self.el("textarea", "sl-insert-input");
      field.rows = 3;
    } else if (option.type === "select") {
      field = self.el("select", "sl-insert-input");
      option.choices.forEach(function (choice) {
        var opt = self.el("option", "", siT(choice[1], choice[2]));
        opt.value = choice[0];
        field.appendChild(opt);
      });
      field.value = option.value;
    } else if (option.type === "file") {
      field = self.el("input", "sl-insert-input");
      field.type = "file";
      field.accept = "image/png,image/jpeg,image/gif,image/webp";
    } else {
      field = self.el("input", "sl-insert-input");
      field.type = option.type === "number" ? "number" : option.type === "url" ? "url" : "text";
      if (option.min !== undefined) field.min = option.min;
      if (option.max !== undefined) field.max = option.max;
      if (option.value !== undefined) field.value = option.value;
    }
    field.dataset.siName = option.name;
    if (option.placeholderKey) {
      field.setAttribute("placeholder", siT(option.placeholderKey, option.placeholderFallback));
    }
    if (option.type === "file") {
      field.addEventListener("change", function () {
        var file = field.files && field.files[0];
        if (!file) {
          // A cancelled pick clears the previous local image instead of
          // leaving it staged behind an empty file input.
          self.stageSource("file", "");
          self.renderPreview(item);
          self.syncInsertState(item);
          return;
        }
        self.stageSource("file", "");
        if (file.size > 1024 * 1024) {
          self.setStatus(siT("slides-insert-file-too-large", "Images larger than 1 MB cannot be inserted offline."));
          field.value = "";
          self.renderPreview(item);
          self.syncInsertState(item);
          return;
        }
        var generation = self.mediaGeneration;
        var reader = new FileReader();
        reader.onload = function () {
          if (generation !== self.mediaGeneration || !self.dialog) return;
          self.optionCache = { source: "file", src: String(reader.result || "") };
          self.renderPreview(item);
          self.syncInsertState(item);
        };
        reader.readAsDataURL(file);
      });
    } else {
      field.addEventListener("input", function () {
        self.syncInsertState(item);
        if (option.type === "drive") {
          self.stageSource("drive", "");
          self.renderPreview(item);
          self.syncInsertState(item);
          return;
        }
        if (option.name === "url" || option.name === "src") {
          self.stageSource("url", field.value);
          self.renderPreview(item);
          self.syncInsertState(item);
          return;
        }
        if (item.kind === "layout") self.renderPreview(item);
      });
    }
    wrap.appendChild(field);
    self.options.appendChild(wrap);
    if (option.type === "drive") {
      var resolve = self.el("button", "sl-insert-resolve", siT("slides-insert-resolve-drive", "Attach Drive file"));
      resolve.type = "button";
      resolve.addEventListener("click", function () {
        var generation = self.mediaGeneration;
        var preview = item.kind === "image" && window.SlidesPicturePlacement
          ? window.SlidesPicturePlacement.previewDrive({ drivePath: field.value })
          : SlidesInsertPlace.resolveDrive(field.value);
        preview.then(function (result) {
          if (generation !== self.mediaGeneration || !self.dialog || self.selectedId !== item.id) return;
          var url = typeof result === "string" ? result : result.src;
          if (!url) throw new Error("missing link");
          self.stageSource("drive", url);
          if (result.source) self.optionCache.driveSource = result.source;
          self.renderPreview(item);
          self.syncInsertState(item);
          self.setStatus(siT("slides-insert-drive-attached", "Drive file attached."));
        }).catch(function () {
          if (generation !== self.mediaGeneration || !self.dialog) return;
          self.setStatus(item.kind === "image"
            ? siT("slides-stm-status-failed", "Could not save; change kept locally.")
            : siT("slides-insert-drive-link-failed", "Could not create a Drive link for this file."));
        });
      });
      self.options.appendChild(resolve);
    }
  });
  if (item.kind === "layout") {
    this.options.appendChild(this.el("p", "sl-insert-layout-note",
      siT("slides-insert-insert-after", "New slides are added after the current slide.")));
  } else if (!list.length) {
    this.options.appendChild(this.el("p", "sl-insert-layout-note",
      siT("slides-insert-drop-hint", "Drop the card on the slide to place it at the pointer.")));
  }
  // #3822 — explicit state instead of :has(): the narrow sheet hides the pane
  // until the selected item really has fields (or a layout preview/guidance),
  // then reveals it.
  if (this.shell) this.shell.classList.toggle("sl-insert-has-fields", list.length > 0 || item.kind === "layout");
};
