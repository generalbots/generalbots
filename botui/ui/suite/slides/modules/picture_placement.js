"use strict";
(function (root) {
  var sequence = 0;
  var MAX = 8 * 1024 * 1024;
  function unavailable() { return new Error(siT("slides-stm-status-failed", "Could not save; change kept locally.")); }
  function headers() {
    var result = { "Content-Type": "application/json" };
    if (root.GBSecurity && root.GBSecurity.buildAuthHeaders) result = root.GBSecurity.buildAuthHeaders(result);
    return typeof slidesCsrfHeaders === "function" ? slidesCsrfHeaders(result) : result;
  }
  function myFilesLocation() {
    var drive = root.DriveModule;
    var location = drive && drive.myFilesLocation && drive.myFilesLocation();
    if (location) return location;
    var meta = root.gbSlidesDeckMeta && root.gbSlidesDeckMeta();
    var source = meta && meta.source;
    if (meta && (!source || !source.path) && meta.saveTarget && meta.saveTarget.in_place) {
      source = meta.saveTarget;
    }
    var match = source && /^(?:(?:[^/]+\.gbai)\/)?users\.gbdrive\/[^/]+(?=\/)/.exec(source.path || "");
    return match && source.bucket ? { bucket: source.bucket, path: match[0], scope: "bot" } : null;
  }
  function driveSource(options) {
    var path = options.drivePath.trim().replace(/^\/+|\/+$/g, "");
    var bucket = options.bucket || "";
    var scope = options.scope;
    var projection = /^(?:([^/]+)\.gbai\/)?users\.gbdrive\//.exec(path);
    if (projection) {
      var location = myFilesLocation();
      bucket = bucket || (projection[1] ? projection[1] + ".gborg" : (location && location.bucket) || "");
      scope = scope || "bot";
    } else if (!scope && !bucket && path && !path.startsWith("users/")) {
      var rootLocation = myFilesLocation();
      if (rootLocation) {
        bucket = rootLocation.bucket;
        scope = rootLocation.scope;
        path = rootLocation.path + "/" + path;
      }
    }
    return { bucket: bucket, path: path, scope: scope || "user" };
  }
  async function imageBytes(options, source) {
    if (!source && /^data:image\/png;base64,/.test(options.src || "")) {
      if (options.src.length > MAX * 4 / 3 + 100) throw unavailable();
      var decoded = atob(options.src.slice(options.src.indexOf(",") + 1));
      return Uint8Array.from(decoded, function (c) { return c.charCodeAt(0); });
    }
    if (!source) throw unavailable();
    var response = await fetch("/api/slides/picture/preview", {
      method: "POST", credentials: "same-origin", headers: headers(),
      body: JSON.stringify(source)
    });
    if (!response.ok) {
      var body = await response.json().catch(function () { return null; });
      if (body && body.code) throw new Error(body.code);
      throw unavailable();
    }
    if (!response.ok || Number(response.headers.get("Content-Length")) > MAX) throw unavailable();
    // Bound the stream before allocating a whole file. An absent length never
    // permits an unlimited response, including from a chunked Drive download.
    if (!response.body || !response.body.getReader) throw unavailable();
    var reader = response.body.getReader(), parts = [], length = 0;
    try {
      while (true) {
        var next = await reader.read();
        if (next.done) break;
        length += next.value.length;
        if (length > MAX) throw unavailable();
        parts.push(next.value);
      }
    } finally { await reader.cancel(); }
    var bytes = new Uint8Array(length), offset = 0;
    parts.forEach(function (part) { bytes.set(part, offset); offset += part.length; });
    return bytes;
  }
  function pngDataUrl(bytes) {
    var binary = "";
    for (var i = 0; i < bytes.length; i += 8192) {
      binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
    }
    return "data:image/png;base64," + btoa(binary);
  }
  async function previewDrive(options) {
    var source = driveSource(options);
    return { src: pngDataUrl(await imageBytes(options, source)), source: source };
  }
  async function place(item, options, at) {
    var placer = root.SlidesInsertPlace;
    await placer.ensureDeckSaved();
    var deck = placer.deck(), slide = placer.slide(), ticket = ++sequence;
    var loaded = await fetch("/api/slides/load?id=" + encodeURIComponent(deck), {
      credentials: "same-origin", headers: { Accept: "application/json" }
    });
    if (!loaded.ok) throw unavailable();
    var snapshot = await loaded.json();
    var revision = Date.parse(snapshot.updated_at);
    var activeSlide = snapshot.slides && snapshot.slides[slide];
    if (!Number.isSafeInteger(revision) || !activeSlide || !activeSlide.id) throw unavailable();
    var source = options.drivePath ? driveSource(options) : undefined;
    var bytes = await imageBytes(options, source);
    if (bytes.length > MAX || !root.GBSlidesCore) throw unavailable();
    var point = placer.point(item, at);
    var input = { header: Array.from(bytes.slice(0, 33)), byte_len: bytes.length,
      slide_width: typeof SLIDE_W === "number" ? SLIDE_W : 960,
      slide_height: typeof SLIDE_H === "number" ? SLIDE_H : 540,
      bounds: { x: point.x, y: point.y, width: options.width || item.w || 200,
        height: options.height || item.h || 120 }, exact: false };
    var plan = await root.GBSlidesCore.preview("picture", input,
      { sessionId: deck, revision: revision, sequence: ticket });
    if (ticket !== sequence || placer.deck() !== deck || placer.slide() !== slide) throw unavailable();
    var element = { id: placer.newId(), element_type: "image", x: plan.x / 12700, y: plan.y / 12700,
      width: plan.cx / 12700, height: plan.cy / 12700, rotation: 0,
      content: { src: source ? null : pngDataUrl(bytes), alt: options.alt || "" },
      style: {}, animations: [], z_index: 2147483647, locked: false };
    var result = await placer.post("/api/slides/element/add", { presentation_id: deck,
      slide_index: slide, source_revision: revision, source_slide_id: activeSlide.id,
      drive_source: source, element: element });
    // A preview never reaches this success path: only an acknowledged server
    // write may refresh the editor or register an insertion undo action.
    if (typeof siInsertRecordUndo === "function") siInsertRecordUndo({ type: "element",
      elementId: element.id, slideIndex: slide, deck: deck });
    placer.refresh();
    return result;
  }
  root.SlidesPicturePlacement = {
    place: place, previewDrive: previewDrive, myFilesLocation: myFilesLocation,
    cancel: function () { sequence += 1; }
  };
  root.addEventListener("gb:logout", function () { sequence += 1; });
})(window);
