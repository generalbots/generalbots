/* #3999 — the area math behind Vision's pre-OCR selection.
 *
 * One rectangle in normalised source space (0..1 over the displayed,
 * orientation-corrected image) becomes whole source pixels only when a read is
 * requested. These helpers are DOM-free so the crop can be verified offline.
 */
(function (global) {
  "use strict";

  var MIN_EDGE = 0.01;
  var EPSILON = 0.000001;
  var DEFAULT_REGION = { left: 0.2, top: 0.2, width: 0.6, height: 0.6 };

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function clamp(value, low, high) {
    if (!Number.isFinite(value)) return low;
    return Math.min(high, Math.max(low, value));
  }

  function round(value) {
    return Math.round(value * 10000) / 10000;
  }

  /* Out-of-bounds values are preserved so validation can refuse them; negative
   * widths/heights are normalised into a positive rectangle. */
  function normalizeRegion(raw) {
    if (!raw || typeof raw !== "object") return null;
    var left = Number(raw.left);
    var top = Number(raw.top);
    var width = Number(raw.width);
    var height = Number(raw.height);
    if (![left, top, width, height].every(function (value) { return Number.isFinite(value); })) return null;
    if (width < 0) { left += width; width = -width; }
    if (height < 0) { top += height; height = -height; }
    return { left: round(left), top: round(top), width: round(width), height: round(height) };
  }

  function validRegion(region) {
    if (!region) return false;
    return region.width >= MIN_EDGE - EPSILON && region.height >= MIN_EDGE - EPSILON &&
      region.left >= -EPSILON && region.top >= -EPSILON &&
      region.left + region.width <= 1 + EPSILON && region.top + region.height <= 1 + EPSILON;
  }

  function regionFromPoints(ax, ay, bx, by) {
    var x1 = clamp(Math.min(Number(ax), Number(bx)), 0, 1);
    var y1 = clamp(Math.min(Number(ay), Number(by)), 0, 1);
    var x2 = clamp(Math.max(Number(ax), Number(bx)), 0, 1);
    var y2 = clamp(Math.max(Number(ay), Number(by)), 0, 1);
    return normalizeRegion({ left: x1, top: y1, width: x2 - x1, height: y2 - y1 });
  }

  function signature(region) {
    var normal = normalizeRegion(region);
    if (!normal) return "";
    return [normal.left, normal.top, normal.width, normal.height].map(function (value) {
      return value.toFixed(4);
    }).join(",");
  }

  /* Normalised edges become whole source pixels. Both edges are clamped, so a
   * region at the border cannot read a row or column outside the image. */
  function pixelRect(region, width, height) {
    var normal = normalizeRegion(region);
    if (!validRegion(normal)) return null;
    if (!(Number(width) > 0) || !(Number(height) > 0)) return null;
    var x1 = clamp(Math.floor(normal.left * width), 0, width);
    var y1 = clamp(Math.floor(normal.top * height), 0, height);
    /* A rounded edge (0.1 + 0.3) can land a hair past the pixel; subtracting
     * an epsilon keeps the next whole pixel from being included. */
    var x2 = clamp(Math.ceil((normal.left + normal.width) * width - 0.000001), 0, width);
    var y2 = clamp(Math.ceil((normal.top + normal.height) * height - 0.000001), 0, height);
    if (x2 - x1 < 1 || y2 - y1 < 1) return null;
    return { left: x1, top: y1, width: x2 - x1, height: y2 - y1 };
  }

  function createCanvas(width, height, opts) {
    var factory = opts && opts.createCanvas;
    if (typeof factory === "function") return factory(width, height);
    if (!global.document || typeof global.document.createElement !== "function") return null;
    var canvas = global.document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    return canvas;
  }

  function cropToCanvas(source, region, opts) {
    if (!source || source.drawable == null) return null;
    var rect = pixelRect(region, Number(source.width), Number(source.height));
    if (!rect) return null;
    var canvas = createCanvas(rect.width, rect.height, opts);
    if (!canvas || typeof canvas.getContext !== "function") return null;
    var context = canvas.getContext("2d");
    if (!context || typeof context.drawImage !== "function") return null;
    context.drawImage(source.drawable, rect.left, rect.top, rect.width, rect.height, 0, 0, rect.width, rect.height);
    return { canvas: canvas, rect: rect };
  }

  function dataUrlBlob(dataUrl) {
    var text = String(dataUrl || "");
    var comma = text.indexOf(",");
    if (comma < 0) return null;
    var binary = global.atob ? global.atob(text.slice(comma + 1)) : "";
    var bytes = new Uint8Array(binary.length);
    for (var index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
    return new Blob([bytes], { type: "image/png" });
  }

  function canvasBlob(canvas) {
    if (typeof canvas.toBlob === "function") {
      return new Promise(function (resolve) {
        canvas.toBlob(function (blob) { resolve(blob || null); }, "image/png");
      });
    }
    return Promise.resolve(dataUrlBlob(canvas.toDataURL("image/png")));
  }

  function decodeSource(file, opts) {
    var createBitmap = (opts && opts.createBitmap) || global.createImageBitmap;
    if (typeof createBitmap === "function") {
      return Promise.resolve(createBitmap.call(global, file, { imageOrientation: "from-image" }))
        .then(function (bitmap) {
          return {
            drawable: bitmap,
            width: bitmap.width,
            height: bitmap.height,
            release: function () { if (typeof bitmap.close === "function") bitmap.close(); }
          };
        })
        .catch(function () { return decodeImage(file, opts); });
    }
    return decodeImage(file, opts);
  }

  function decodeImage(file, opts) {
    var factory = (opts && opts.createObjectUrl) || function (value) {
      return global.URL.createObjectURL(value);
    };
    var url = factory(file);
    return new Promise(function (resolve, reject) {
      var image = new global.Image();
      image.onload = function () {
        resolve({
          drawable: image,
          width: image.naturalWidth || image.width,
          height: image.naturalHeight || image.height,
          release: function () { global.URL.revokeObjectURL(url); }
        });
      };
      image.onerror = function () {
        global.URL.revokeObjectURL(url);
        reject(new Error(t("vision-read-failed", "Could not read the image")));
      };
      image.src = url;
    });
  }

  /* Crop on read: the decoded bitmap is orientation-corrected, so a rotated
   * label keeps the same normalised coordinates the user framed. */
  function cropFile(file, region, opts) {
    var normal = normalizeRegion(region);
    if (!validRegion(normal)) {
      return Promise.reject(new Error(t("vision-selection-invalid",
        "The area must stay inside the image and be at least 1% wide and tall.")));
    }
    return decodeSource(file, opts).then(function (source) {
      var crop = cropToCanvas(source, normal, opts);
      source.release();
      if (!crop) {
        return Promise.reject(new Error(t("vision-selection-invalid",
          "The area must stay inside the image and be at least 1% wide and tall.")));
      }
      var dataUrl = crop.canvas.toDataURL("image/png");
      return canvasBlob(crop.canvas).then(function (blob) {
        return {
          dataUrl: dataUrl,
          blob: blob,
          width: crop.rect.width,
          height: crop.rect.height,
          region: normal,
          signature: signature(normal)
        };
      });
    });
  }

  global.GBVisionSelectionCore = {
    MIN_EDGE: MIN_EDGE,
    DEFAULT_REGION: DEFAULT_REGION,
    t: t,
    clamp: clamp,
    normalizeRegion: normalizeRegion,
    validRegion: validRegion,
    regionFromPoints: regionFromPoints,
    signature: signature,
    pixelRect: pixelRect,
    cropToCanvas: cropToCanvas,
    cropFile: cropFile
  };
})(window);
