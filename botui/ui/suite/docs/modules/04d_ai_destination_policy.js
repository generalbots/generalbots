"use strict";

/*
 * #3720 — pure policy for the Docs AI destination notice.
 *
 * Kept separate from the notice DOM so the decision can be tested without a
 * page and the notice file stays under the project's size limit.
 *
 * Fail closed: an undeclared classification may not leave the editor, and an
 * unconfirmed destination (missing or unreadable scope) always wins.
 */
(function (window, document) {
  var LEVELS = ["public", "internal", "confidential", "restricted"];
  var POLICY = {
    public: ["machine", "network", "external"],
    internal: ["machine", "network", "external"],
    confidential: ["machine", "network"],
    restricted: ["machine"],
  };
  var grants = [];

  function t(key, fallback, params) {
    var text = fallback;
    try {
      if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    } catch (error) {
      text = fallback;
    }
    if (!text || text === key) text = fallback;
    if (!params) return String(text);
    return String(text).replace(/\{\s*\$?(\w+)\s*\}/g, function (_, name) {
      return params[name] === undefined || params[name] === null ? "" : String(params[name]);
    });
  }

  function normalizeLevel(value) {
    var level = String(value || "").trim().toLowerCase();
    return LEVELS.indexOf(level) >= 0 ? level : "unclassified";
  }

  function normalizeScope(value) {
    var scope = String(value || "").trim().toLowerCase();
    return scope === "machine" || scope === "network" || scope === "external"
      ? scope
      : "unknown";
  }

  function parseDestination(raw) {
    if (!raw) return null;
    try {
      var parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" ? parsed : null;
    } catch (error) {
      return null;
    }
  }

  function fallbackDestination() {
    var configured = window.GBDocsAiDestination;
    return configured && typeof configured === "object" ? configured : null;
  }

  function destinationFor(form) {
    var parsed = parseDestination(form && form.getAttribute ? form.getAttribute("data-docs-ai-destination") : "");
    if (!parsed) parsed = fallbackDestination();
    if (!parsed) return { scope: "unknown", host: "", provider: "", region: "", model: "" };
    return {
      scope: normalizeScope(parsed.scope),
      host: String(parsed.host || ""),
      provider: String(parsed.provider || ""),
      region: String(parsed.region || ""),
      model: String(parsed.model || ""),
    };
  }

  function declaredClassification() {
    var article = document.querySelector ? document.querySelector("article[data-doc-id]") : null;
    var value = "";
    if (article && article.getAttribute) value = article.getAttribute("data-classification");
    if (!value && document.body && document.body.getAttribute) {
      value = document.body.getAttribute("data-doc-classification");
    }
    if (!value) value = window.GBDocsClassification;
    var level = normalizeLevel(value);
    return level === "unclassified" ? "" : level;
  }

  function classificationFor(form) {
    var declared = form && form.getAttribute ? form.getAttribute("data-docs-ai-classification") : "";
    var level = normalizeLevel(declared);
    if (level !== "unclassified") return level;
    return declaredClassification() || "unclassified";
  }

  function decide(destination, classification) {
    var level = normalizeLevel(classification);
    var dest = destination || { scope: "unknown" };
    var scope = normalizeScope(dest.scope);
    if (scope === "unknown") {
      return { state: "unknown", allowed: false, level: level, destination: dest };
    }
    var allowed = POLICY[level] || [];
    if (allowed.indexOf(scope) < 0) {
      return { state: "blocked", allowed: false, level: level, destination: dest };
    }
    return { state: "allowed", allowed: true, level: level, destination: dest };
  }

  function levelLabel(level) {
    var key = "docs-ai-destination-class-" + level;
    var fallbacks = {
      public: "Public",
      internal: "Internal",
      confidential: "Confidential",
      restricted: "Restricted",
      unclassified: "Unclassified"
    };
    return t(key, fallbacks[level] || fallbacks.unclassified);
  }

  function destinationLabel(destination) {
    var host = destination.host || destination.provider || "";
    if (destination.scope === "machine") {
      return t("docs-ai-destination-machine", "This computer");
    }
    if (destination.scope === "network") {
      return host
        ? t("docs-ai-destination-network", "Your network ({ $host })", { host: host })
        : t("docs-ai-destination-network-plain", "Your network");
    }
    if (destination.scope === "external") {
      return host
        ? t("docs-ai-destination-external", "External provider ({ $host })", { host: host })
        : t("docs-ai-destination-external-plain", "External provider");
    }
    return t("docs-ai-destination-unknown-destination", "Unknown destination");
  }

  function regionLabel(destination) {
    if (destination.region) return destination.region;
    if (destination.scope === "machine") {
      return t("docs-ai-destination-machine", "This computer");
    }
    if (destination.scope === "network") {
      return t("docs-ai-destination-network-plain", "Your network");
    }
    if (destination.scope === "external") {
      return t("docs-ai-destination-external-plain", "External provider");
    }
    return t("docs-ai-destination-unknown-destination", "Unknown destination");
  }

  function sourceText(form) {
    var source = form.querySelector
      ? form.querySelector("textarea[data-docs-ai-source], textarea[name='selected_text']")
      : null;
    return source ? String(source.value || "") : "";
  }

  function selectionInfo(form) {
    var text = sourceText(form);
    var actions = window.DocsAiActions && window.DocsAiActions.state;
    var selected = Boolean(actions && actions.liveSelection);
    var scope = selected && text.trim() ? "selection" : "document";
    return { scope: scope, count: text.length };
  }

  function selectionLabel(form) {
    var info = selectionInfo(form);
    if (info.scope === "selection") {
      return t("docs-ai-destination-selection", "Selected passage · { $count } characters", {
        count: info.count
      });
    }
    return t("docs-ai-destination-document", "Whole document · { $count } characters", {
      count: info.count
    });
  }

  function consentLabel(decision) {
    var provider = decision.destination.provider || decision.destination.model
      || t("docs-ai-destination-provider-unknown", "the configured model");
    var where = destinationLabel(decision.destination);
    if (decision.destination.scope === "external") {
      return t("docs-ai-destination-consent-external",
        "I understand the selected text leaves my organization's network and will be processed by { $provider } at { $destination }.",
        { provider: provider, destination: where });
    }
    return t("docs-ai-destination-consent",
      "I understand the selected text will be processed by { $provider } at { $destination }.",
      { provider: provider, destination: where });
  }

  function statusFor(decision) {
    if (decision.state === "unknown") {
      return t("docs-ai-destination-unknown",
        "The AI destination could not be confirmed, so the selected text will not be sent.");
    }
    if (decision.state === "blocked") {
      return t("docs-ai-destination-blocked",
        "{ $classification } content cannot be sent to { $destination }. Choose a closer model or ask an administrator.",
        { classification: levelLabel(decision.level), destination: destinationLabel(decision.destination) });
    }
    return t("docs-ai-destination-allowed",
      "This destination is allowed for { $classification } content.",
      { classification: levelLabel(decision.level) });
  }

  function grantKey(destination, level, documentId) {
    return [destination.scope, destination.host, destination.provider, level, documentId].join("|");
  }

  function grant(destination, level, documentId) {
    var key = grantKey(destination, level, documentId);
    if (grants.indexOf(key) < 0) grants.push(key);
    return key;
  }

  function hasGrant(key) {
    return grants.indexOf(key) >= 0;
  }

  window.DocsAiDestination = {
    levels: LEVELS,
    policy: POLICY,
    t: t,
    declaredClassification: declaredClassification,
    classificationFor: classificationFor,
    destinationFor: destinationFor,
    decide: decide,
    levelLabel: levelLabel,
    destinationLabel: destinationLabel,
    regionLabel: regionLabel,
    selectionInfo: selectionInfo,
    selectionLabel: selectionLabel,
    consentLabel: consentLabel,
    statusFor: statusFor,
    grantKey: grantKey,
    grant: grant,
    hasGrant: hasGrant,
    grants: grants
  };
})(window, document);
