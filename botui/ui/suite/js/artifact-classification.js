"use strict";
/**
 * #3718 — one classification policy for derived Office artifacts.
 *
 * Previews, thumbnails, search excerpts, attachments, versions and exports are
 * derived artifacts. This module mirrors the server rule
 * (`botserver/crates/botsecurity-core/src/artifact_classification.rs`) so the
 * UI never invents a weaker outcome than the service:
 *
 *  - a missing classification is refused (`classification_missing`);
 *  - a confidential/restricted artifact needs its authored label;
 *  - export, print, download and reshare are independent permissions;
 *  - a hosted preview past its expiry is refused;
 *  - a control that cannot be represented (the watermark on a thumbnail) is
 *    surfaced as a downgrade, never silently dropped.
 *
 * It emits classifier fields only: no document body, recipient address, token
 * or storage path.
 */
(function (window) {
  var LEVELS = ["public", "internal", "confidential", "restricted"];
  var RANK = { public: 0, internal: 1, confidential: 2, restricted: 3 };
  var LABELS = {
    public: "Public",
    internal: "Internal",
    confidential: "Confidential",
    restricted: "Restricted"
  };
  // Stable refusal -> catalog key plus the English fallback. The explanation
  // and its approved alternative are user-visible, so every one is translated.
  var TEXTS = {
    classification_missing: ["artifact-classification-missing", "The source document has no classification; the artifact was not produced."],
    classification_unknown: ["artifact-classification-unknown", "The source classification is not recognised; the artifact was not produced."],
    artifact_view_denied: ["artifact-classification-view-denied", "You do not have permission to view this document."],
    artifact_preview_expired: ["artifact-classification-expired", "This hosted preview has expired. Reopen the source document for a fresh preview."],
    artifact_expiry_missing: ["artifact-classification-expiry-missing", "A temporary export needs an expiry policy before it can be produced."],
    classification_label_missing: ["artifact-classification-label-missing", "The source classification label is missing; the artifact was not produced."],
    artifact_search_excerpt_denied: ["artifact-classification-search-excerpt", "A search excerpt would strip the required label and watermark."],
    artifact_reshare_denied: ["artifact-classification-reshare-policy", "The source policy does not allow resharing this derivative."],
    artifact_print_denied: ["artifact-classification-print-denied", "Printing is a separate permission from viewing or exporting."],
    artifact_download_denied: ["artifact-classification-download-denied", "A durable copy requires explicit download permission."],
    artifact_export_denied: ["artifact-classification-export-denied", "Export is a separate permission from viewing, printing or resharing."],
    artifact_export_policy_denied: ["artifact-classification-export-policy", "The source classification policy does not authorize export."]
  };
  var ALTERNATIVES = {
    classification_label_missing: ["artifact-classification-label-missing-alt", "Ask the document owner to set the classification label, then retry."],
    artifact_search_excerpt_denied: ["artifact-classification-search-excerpt-alt", "Open the labeled preview instead of indexing an excerpt."],
    artifact_export_policy_denied: ["artifact-classification-export-policy-alt", "Ask the document owner for an export-approved copy."]
  };
  var HOSTED = ["thumbnail", "preview", "pdf", "presentation_preview"];
  var DURABLE = ["attachment", "version", "export"];
  var LABELLED = [
    "thumbnail", "preview", "pdf", "presentation_preview",
    "attachment", "version", "export"
  ];
  var WATERMARKED = ["pdf", "export", "temporary_export"];

  function parseLevel(value) {
    if (value === null || value === undefined) return null;
    var normalised = String(value).trim().toLowerCase()
      .replace(/_/g, " ").replace(/-/g, " ");
    if (normalised === "unclassified" || normalised === "open") return "public";
    if (normalised === "shareable") return "public";
    if (normalised === "general" || normalised === "company" ||
        normalised === "company internal") return "internal";
    if (normalised === "private" || normalised === "secret" ||
        normalised === "company confidential") return "confidential";
    if (normalised === "highly confidential" ||
        normalised === "top secret" || normalised === "top secret restricted") return "restricted";
    return LEVELS.indexOf(normalised) === -1 ? null : normalised;
  }

  function t(key, fallback, params) {
    var text = fallback;
    try {
      if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    } catch (error) {
      text = fallback;
    }
    if (!text || text === key) text = fallback;
    if (!params) return String(text);
    return String(text).replace(/\{\s*\$?(\w+)\s*\}/g, function (all, name) {
      return params[name] === undefined || params[name] === null ? all : String(params[name]);
    });
  }

  function labelFor(level) {
    return t("artifact-classification-level-" + level, LABELS[level] || String(level || ""));
  }

  function coded(key, code, fallback, alternativeKey, alternativeFallback) {
    return {
      outcome: "deny",
      code: code,
      explanation: t(key, fallback),
      alternative: alternativeKey ? t(alternativeKey, alternativeFallback) : null
    };
  }

  /** Localized explanation for a refusal code returned by the service. */
  function messageForCode(code) {
    var entry = TEXTS[code];
    return entry ? t(entry[0], entry[1]) : null;
  }

  /** Localized approved alternative for a refusal code, when one exists. */
  function alternativeForCode(code) {
    var entry = ALTERNATIVES[code];
    return entry ? t(entry[0], entry[1]) : null;
  }

  function text(value) {
    return typeof value === "string" && value.trim() ? value.trim() : null;
  }

  function bool(value) {
    return value === true;
  }

  function list(value) {
    if (Array.isArray(value)) {
      return value.map(text).filter(Boolean);
    }
    if (typeof value === "string") {
      return value.split(/[,;]/).map(text).filter(Boolean);
    }
    return [];
  }

  function normalize(input) {
    if (input === null || input === undefined || input === "") {
      return { missing: true, code: "classification_missing" };
    }
    var source = typeof input === "string" ? input : input;
    if (source && typeof source === "object" && source.classification &&
        typeof source.classification === "object") {
      source = source.classification;
    }
    if (typeof source === "string") {
      var direct = parseLevel(source);
      if (!direct) {
        return { missing: false, code: "classification_unknown", level: null };
      }
      return {
        missing: false,
        level: direct,
        label: labelFor(direct),
        watermark: null,
        exportAuthorized: false,
        shareable: false,
        audience: [],
        expiresAt: null,
        sourceRevision: null,
        storageOwner: null,
        cleanupRule: null
      };
    }
    if (!source || typeof source !== "object") {
      return { missing: true, code: "classification_missing" };
    }
    var rawLevel = text(source.level) || text(source.classificationLevel) ||
      text(source.sensitivity) || text(source.sensitivityLevel) ||
      text(source.classification) || text(source.label);
    var level = parseLevel(rawLevel);
    if (!level) {
      return {
        missing: rawLevel === null,
        code: rawLevel === null ? "classification_missing" : "classification_unknown",
        level: null
      };
    }
    // A confidential/restricted source must carry its own authored label. An
    // explicit empty label is not replaced by the generic level name; only a
    // public/internal source may display the level label by default.
    var authoredLabel = text(source.label) || text(source.displayName) ||
      text(source.classificationLabel) || text(source.sensitivityLabel);
    if (!authoredLabel && RANK[level] < RANK.confidential) authoredLabel = labelFor(level);
    var exportAuthorized = bool(source.exportAuthorized) || bool(source.export_authorized);
    if (!exportAuthorized && typeof source.exportPolicy === "string") {
      exportAuthorized = source.exportPolicy.toLowerCase() === "allow";
    }
    var shareable = bool(source.shareable) || bool(source.allowShare);
    if (!shareable && typeof source.externalShare === "string") {
      shareable = source.externalShare.toLowerCase() === "allow";
    }
    return {
      missing: false,
      level: level,
      label: authoredLabel,
      watermark: text(source.watermark) || text(source.watermarkText),
      exportAuthorized: exportAuthorized,
      shareable: shareable,
      audience: list(source.audience),
      expiresAt: text(source.expiresAt) || text(source.expires_at),
      sourceRevision: text(source.sourceRevision) || text(source.revision),
      storageOwner: text(source.storageOwner) || text(source.owner),
      cleanupRule: text(source.cleanupRule)
    };
  }

  function denyCode(code) {
    var entry = TEXTS[code];
    var alternative = ALTERNATIVES[code];
    return coded(
      entry[0],
      code,
      entry[1],
      alternative ? alternative[0] : null,
      alternative ? alternative[1] : null
    );
  }

  function metadataFor(artifact, classification, downgraded) {
    return {
      artifact: artifact,
      classification: classification.level,
      label: classification.label || labelFor(classification.level),
      watermark: classification.watermark || null,
      sourceRevision: classification.sourceRevision || null,
      audience: classification.audience || [],
      expiresAt: classification.expiresAt || null,
      storageOwner: classification.storageOwner || null,
      cleanupRule: classification.cleanupRule || null,
      durable: DURABLE.indexOf(artifact) !== -1,
      downgraded: !!downgraded
    };
  }

  function expired(classification, now) {
    if (!classification.expiresAt) return false;
    var deadline = Date.parse(classification.expiresAt);
    if (isNaN(deadline)) return true;
    return deadline <= (now instanceof Date ? now.getTime() : Number(now || Date.now()));
  }

  function evaluateOptions(options) {
    var opts = options || {};
    var artifact = String(opts.artifact || "preview");
    var grant = opts.grant || {};
    var now = opts.now || new Date();
    var classification = opts.classification;
    if (!classification || classification.missing) {
      return denyCode("classification_missing");
    }
    if (classification.code === "classification_unknown") {
      return denyCode("classification_unknown");
    }
    if (!grant.view) {
      return denyCode("artifact_view_denied");
    }
    if (HOSTED.indexOf(artifact) !== -1 && expired(classification, now)) {
      return denyCode("artifact_preview_expired");
    }
    if (artifact === "temporary_export" && !classification.expiresAt) {
      return denyCode("artifact_expiry_missing");
    }
    if (LABELLED.indexOf(artifact) !== -1 &&
        RANK[classification.level] >= RANK.confidential &&
        !text(classification.label)) {
      return denyCode("classification_label_missing");
    }
    if (artifact === "search_excerpt" && RANK[classification.level] >= RANK.confidential) {
      return denyCode("artifact_search_excerpt_denied");
    }
    if (artifact === "reshare" && (!grant.reshare || !classification.shareable)) {
      return denyCode("artifact_reshare_denied");
    }
    if (artifact === "reshare" && !(classification.audience || []).length) {
      return coded("artifact-classification-reshare-audience", "artifact_reshare_denied",
        "The source policy records no approved audience for this derivative.");
    }
    if (artifact === "pdf" && !grant.print) {
      return denyCode("artifact_print_denied");
    }
    if ((artifact === "attachment" || artifact === "version") && !grant.download) {
      return denyCode("artifact_download_denied");
    }
    if (artifact === "export" || artifact === "temporary_export") {
      if (!grant.export) {
        return denyCode("artifact_export_denied");
      }
      if (!classification.exportAuthorized) {
        return denyCode("artifact_export_policy_denied");
      }
    }
    if (artifact === "thumbnail" && RANK[classification.level] >= RANK.confidential &&
        classification.watermark) {
      return { outcome: "downgrade", metadata: metadataFor(artifact, classification, true) };
    }
    return { outcome: "allow", metadata: metadataFor(artifact, classification, false) };
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function bannerHtml(metadata, options) {
    if (!metadata) return "";
    var opts = options || {};
    var watermark = metadata.watermark
      ? '<span class="gb-artifact-classification-watermark">' + escapeHtml(metadata.watermark) + "</span>"
      : "";
    var downgradeText = opts.downgradeText;
    if (!downgradeText) {
      var fallback = "Label shown; the full watermark applies to the preview and export.";
      downgradeText = typeof window.gbT === "function"
        ? window.gbT("artifact-classification-downgrade", fallback)
        : fallback;
    }
    var downgrade = metadata.downgraded
      ? '<span class="gb-artifact-classification-downgrade">' +
        escapeHtml(downgradeText) + "</span>"
      : "";
    return '<div class="gb-artifact-classification" role="status" aria-live="polite"' +
      ' data-artifact-classified="1"' +
      ' data-classification="' + escapeHtml(metadata.classification) + '"' +
      ' data-artifact="' + escapeHtml(metadata.artifact) + '">' +
      '<span class="gb-artifact-classification-badge">' + escapeHtml(metadata.label) + "</span>" +
      downgrade + watermark + "</div>";
  }

  /**
   * Decorate thumbnails that carry a classification in their dataset. The
   * server template only adds the attribute when the source policy exists, so
   * a missing classification never becomes a visible "Internal" default.
   */
  function decorateThumbnails(root) {
    var scope = root || (typeof document !== "undefined" ? document : null);
    if (!scope || !scope.querySelectorAll) return 0;
    var nodes = scope.querySelectorAll("[data-classification]");
    var decorated = 0;
    for (var index = 0; index < nodes.length; index++) {
      var node = nodes[index];
      if (node.getAttribute("data-artifact-classified") === "1") continue;
      var classification = normalize({
        level: node.getAttribute("data-classification"),
        label: node.getAttribute("data-classification-label"),
        watermark: node.getAttribute("data-watermark")
      });
      var decision = evaluateOptions({
        artifact: "thumbnail",
        classification: classification,
        grant: { view: true }
      });
      if (decision.outcome === "deny") continue;
      var html = bannerHtml(decision.metadata, { compact: true });
      if (node.insertAdjacentHTML) node.insertAdjacentHTML("afterbegin", html);
      node.setAttribute("data-artifact-classified", "1");
      decorated++;
    }
    return decorated;
  }

  function readResponse(response) {
    if (!response || !response.headers || typeof response.headers.get !== "function") {
      return null;
    }
    var raw = response.headers.get("x-gb-artifact-metadata");
    if (!raw) return null;
    try {
      return normalize(JSON.parse(raw));
    } catch (error) {
      return { missing: true, code: "classification_invalid" };
    }
  }

  /** Raw classifier metadata from an export response, for the save notice. */
  function metadataFromResponse(response) {
    if (!response || !response.headers || typeof response.headers.get !== "function") {
      return null;
    }
    var raw = response.headers.get("x-gb-artifact-metadata");
    if (!raw) return null;
    try {
      var parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" ? parsed : null;
    } catch (error) {
      return null;
    }
  }

  function decodeAttribute(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&#x27;/g, "'")
      .replace(/&lt;/g, "<").replace(/&gt;/g, ">")
      .replace(/&amp;/g, "&");
  }

  /**
   * Read the banner attributes out of a rendered Office preview fragment. A
   * server preview only emits them when the source policy exists; a fragment
   * without them stays unclassified and is never decorated with a default.
   */
  function classificationFromHtml(html) {
    var source = String(html === null || html === undefined ? "" : html);
    var level = /data-classification="([^"]*)"/.exec(source);
    if (!level) return null;
    var label = /data-classification-label="([^"]*)"/.exec(source);
    var watermark = /data-watermark="([^"]*)"/.exec(source);
    var classification = normalize({
      level: decodeAttribute(level[1]),
      label: label ? decodeAttribute(label[1]) : null,
      watermark: watermark ? decodeAttribute(watermark[1]) : null
    });
    return classification && classification.level ? classification : null;
  }

  var api = {
    LEVELS: LEVELS,
    parseLevel: parseLevel,
    labelFor: labelFor,
    normalize: normalize,
    evaluate: evaluateOptions,
    bannerHtml: bannerHtml,
    decorateThumbnails: decorateThumbnails,
    readResponse: readResponse,
    metadataFromResponse: metadataFromResponse,
    classificationFromHtml: classificationFromHtml,
    messageForCode: messageForCode,
    alternativeForCode: alternativeForCode
  };
  window.GBArtifactClassification = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
