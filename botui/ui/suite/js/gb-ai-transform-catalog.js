/*
 * #4159 — field transform catalog + pure text layer.
 *
 * The action vocabulary, the field-semantics allowlist, policy resolution,
 * pre-egress redaction, output sanitization and deterministic local fallbacks.
 * The bus (gb-ai-transform.js) is the only caller; the wizard calls the same
 * catalog through GB.ai so every app filters actions identically.
 */
(function (window) {
  "use strict";

  var MAX_OUTPUT = 12000;
  var POLICY_SCOPES = { "local-only": 1, redacted: 1, cloud: 1 };

  var ACTIONS = [
    { id: "fix", key: "field-wizard-action-fix", label: "Fix", local: true },
    { id: "improve", key: "field-wizard-action-improve", label: "Rewrite", local: false },
    { id: "shorten", key: "field-wizard-action-shorten", label: "Shorten", local: false },
    { id: "expand", key: "field-wizard-action-expand", label: "Expand", local: false },
    { id: "formal", key: "field-wizard-action-formal", label: "Formal", local: false },
    { id: "casual", key: "field-wizard-action-casual", label: "Casual", local: false },
    { id: "translate", key: "field-wizard-action-translate", label: "Translate to…", local: false },
    { id: "fix-casing", key: "field-wizard-action-fix-casing", label: "Fix casing", local: true },
    { id: "list", key: "field-wizard-action-list", label: "Turn into list", local: true },
    { id: "table", key: "field-wizard-action-table", label: "Turn into table", local: true },
    { id: "summarize", key: "field-wizard-action-summarize", label: "Summarize", local: true },
    { id: "explain", key: "field-wizard-action-explain", label: "Explain", local: false },
    { id: "custom", key: "field-wizard-action-custom", label: "Custom instruction…", local: false },
    { id: "format", key: "field-wizard-action-format", label: "Format", local: true },
  ];

  var FULL = ["fix", "improve", "shorten", "expand", "formal", "casual", "translate",
    "fix-casing", "list", "table", "summarize", "explain", "custom"];
  var SEMANTICS = {
    prose: FULL,
    markdown: FULL,
    "person-name": ["fix", "fix-casing"],
    email: ["fix", "fix-casing"],
    url: ["fix", "fix-casing"],
    address: ["fix", "fix-casing"],
    currency: ["format"],
    date: ["format"],
    number: ["format"],
    code: ["fix", "fix-casing", "summarize", "explain"],
    identifier: [],
    secret: [],
    unknown: ["fix", "fix-casing"],
  };
  var ALIASES = { rewrite: "improve", tone: "improve", casing: "fix-casing", bullet: "list" };

  function actionById(name) {
    var id = ALIASES[name] || name;
    for (var i = 0; i < ACTIONS.length; i += 1) if (ACTIONS[i].id === id) return ACTIONS[i];
    return null;
  }

  function knownSemantics(name) {
    return Object.prototype.hasOwnProperty.call(SEMANTICS, name) ? name : "";
  }

  function attr(el, name) {
    if (!el || !el.getAttribute) return "";
    return String(el.getAttribute(name) || "").trim();
  }

  function ancestorMatches(el, pattern) {
    var node = el;
    while (node) {
      if (node.className && pattern.test(" " + String(node.className) + " ")) return true;
      if (node.getAttribute && node.getAttribute("data-gb-ai") === "off") return true;
      if (node.getAttribute && node.getAttribute("data-gb-secret") != null) return true;
      node = node.parentNode;
    }
    return false;
  }

  function isExcluded(el) {
    if (!el || !el.tagName) return false;
    if (ancestorMatches(el, /(^|\s)(gb-composer-inner|gb-composer-card)(\s|$)/)) return true;
    if (attr(el, "data-gb-ai").toLowerCase() === "off") return true;
    if (attr(el, "data-gb-secret") !== "" || attr(el, "data-gb-field") === "secret") return true;
    var tag = String(el.tagName).toLowerCase();
    if (tag === "input") {
      var type = (attr(el, "type") || "text").toLowerCase();
      if (/^(password|file|date|datetime-local|month|week|time|color|range|hidden|submit|button|reset|checkbox|radio|image)$/.test(type)) return true;
    }
    var meta = [attr(el, "name"), attr(el, "id"), attr(el, "autocomplete")].join(" ").toLowerCase();
    if (/one-time-code|otp|2fa|verification-code/.test(meta)) return true;
    if (attr(el, "autocomplete").toLowerCase() === "one-time-code") return true;
    return false;
  }

  /*
   * Semantics come from declarative metadata (type/name/autocomplete/
   * inputmode/aria-label/data attributes), never from the field's content.
   */
  function semanticsOf(el) {
    var explicit = knownSemantics(attr(el, "data-gb-field"));
    if (explicit) return explicit;
    if (!el || !el.tagName) return "prose";
    var tag = String(el.tagName).toLowerCase();
    if (isExcluded(el) && (attr(el, "data-gb-secret") !== "" || (attr(el, "type") || "").toLowerCase() === "password")) return "secret";
    var type = (attr(el, "type") || "").toLowerCase();
    var meta = [type, attr(el, "name"), attr(el, "id"), attr(el, "autocomplete"),
      attr(el, "inputmode"), attr(el, "aria-label"), attr(el, "data-gb-field-name")].join(" ").toLowerCase();
    if (/password|one-time-code|otp|2fa|secret|token/.test(meta)) return "secret";
    if (/cpf|cnpj|tax|ssn|passport|\brg\b|iban|swift|account|username|handle|slug/.test(meta)) return "identifier";
    if (type === "url" || /website|\blink\b|\burl\b/.test(meta)) return "url";
    if (type === "email" || /e-?mail/.test(meta)) return "email";
    if (/currency|amount|price|valor|preco|preço|money|salary|cost|total/.test(meta)) return "currency";
    if (/^(date|datetime-local|month|week|time)$/.test(type) || /date|data|birthday|nascimento|due/.test(meta)) return "date";
    if (type === "number" || /qty|quantity|count|number|numero|número/.test(meta)) return "number";
    if (/address|street|rua|city|cidade|zip|cep|postal|country|estado/.test(meta)) return "address";
    if (/first-name|last-name|full-?name|person-name|\bname\b|nome/.test(meta)) return "person-name";
    if (/code|codigo|código|sku|serial|reference/.test(meta)) return "code";
    if (/markdown|body|content|description|notes|message|comment|summary|bio|prose/.test(meta)) return "markdown";
    if (type === "search" || tag === "textarea" || (el.hasAttribute ? el.hasAttribute("contenteditable") : (el.getAttribute && el.getAttribute("contenteditable") != null))) return "prose";
    return "unknown";
  }

  function allowedActions(semantic) {
    var allowed = SEMANTICS[semantic] || SEMANTICS.unknown;
    return ACTIONS.filter(function (action) { return allowed.indexOf(action.id) >= 0; });
  }

  function actionsFor(el) {
    if (isExcluded(el)) return [];
    return allowedActions(semanticsOf(el));
  }

  function resolvePolicy(el, options) {
    var opts = options || {};
    var explicit = opts.scope || (el && (attr(el, "data-gb-ai-scope") || (el.dataset && el.dataset.gbAiScope))) || "";
    var global = "redacted";
    try {
      global = (window.localStorage && window.localStorage.getItem("gb.ai.scope")) || global;
    } catch (error) { /* default stays */ }
    var chosen = String(explicit || global || "redacted").toLowerCase();
    return { scope: POLICY_SCOPES[chosen] ? chosen : "redacted" };
  }

  // Redaction runs before egress; returned records carry kinds/lengths only.
  function redact(text) {
    var value = String(text == null ? "" : text);
    var redactions = [];
    function mask(pattern, kind, replacement) {
      value = value.replace(pattern, function (match) {
        redactions.push({ kind: kind, length: match.length });
        return replacement;
      });
    }
    mask(/[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}/gi, "email", "[EMAIL]");
    mask(/\b\d{3}\.\d{3}\.\d{3}-\d{2}\b/g, "cpf", "[CPF]");
    mask(/\b\d{2}\.\d{3}\.\d{3}\/\d{4}-\d{2}\b/g, "cnpj", "[CNPJ]");
    mask(/\b(?:\d[ -]*?){13,19}\b/g, "card", "[CARD]");
    mask(/(?:\+?55\s*)?\(?\d{2}\)?\s*\d{4,5}[-\s]?\d{4}\b/g, "phone", "[PHONE]");
    mask(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, "ip", "[IP]");
    return { text: value, redactions: redactions };
  }

  function sanitize(text) {
    return String(text == null ? "" : text)
      .replace(/<script[\s\S]*?<\/script>/gi, "")
      .replace(/<style[\s\S]*?<\/style>/gi, "")
      .replace(/<[^>]*>/g, " ")
      .replace(/&lt;/g, "<").replace(/&gt;/g, ">")
      .replace(/&amp;/g, "&").replace(/&nbsp;/g, " ")
      .replace(/[ \t]+\n/g, "\n")
      .slice(0, MAX_OUTPUT);
  }

  function tidy(value) {
    var lines = String(value).replace(/\r\n/g, "\n").split("\n").map(function (line) {
      return line.replace(/[ \t]+/g, " ").trim();
    });
    var text = lines.join("\n").trim();
    if (!text) return text;
    text = text.charAt(0).toUpperCase() + text.slice(1);
    if (!/[.!?…:;]$/.test(text)) text += ".";
    return text;
  }

  function titleCase(value) {
    return String(value).toLowerCase().replace(/(^|[\s'-])([a-zà-ÿ])/g, function (match, lead, letter) {
      return lead + letter.toUpperCase();
    });
  }

  function basicNumber(number, style, locale) {
    try {
      if (style === "currency") {
        return new Intl.NumberFormat(locale || "pt-BR", { style: "currency", currency: "BRL" }).format(number);
      }
      return new Intl.NumberFormat(locale || "pt-BR").format(number);
    } catch (error) {
      return String(number);
    }
  }

  function localFormat(value, locale, semantic) {
    var features = window.AIFeatures;
    if (features && typeof features.applyFormat === "function") {
      try {
        var detected = semantic || features.detectFormat(value);
        var formatted = features.applyFormat(value, detected, locale);
        if (formatted && formatted !== value) return formatted;
      } catch (error) { /* built-in below */ }
    }
    var raw = String(value).trim();
    if (semantic === "date") {
      var date = raw.match(/^(\d{1,4})[\/.-](\d{1,2})[\/.-](\d{1,4})$/);
      if (date && window.Intl) {
        var year = date[1].length === 4 ? Number(date[1]) : Number(date[3]);
        var month = Number(date[2]) - 1;
        var day = date[1].length === 4 ? Number(date[3]) : Number(date[1]);
        try {
          return new Intl.DateTimeFormat(locale || "pt-BR", { day: "2-digit", month: "2-digit", year: "numeric" })
            .format(new Date(Date.UTC(year, month, day)));
        } catch (error) { return raw; }
      }
      return raw;
    }
    if (semantic === "currency" || semantic === "number") {
      var numeric = raw.replace(/[^\d,.-]/g, "");
      if (numeric.indexOf(",") >= 0) numeric = numeric.replace(/\./g, "").replace(",", ".");
      else numeric = numeric.replace(/,/g, "");
      var number = Number(numeric);
      if (isFinite(number) && numeric !== "") return basicNumber(number, semantic === "currency" ? "currency" : "number", locale);
    }
    return raw;
  }

  function rowsOf(value) {
    return String(value).replace(/\r\n/g, "\n").split("\n").filter(function (line) {
      return line.trim();
    }).map(function (line) {
      if (line.indexOf("\t") >= 0) return line.split("\t");
      if (line.indexOf("|") >= 0) return line.split("|").filter(function (cell) { return cell.trim() !== ""; });
      return line.split(",");
    });
  }

  /*
   * Deterministic local layer. It reuses AIFeatures for CPF/CNPJ/phone/date/
   * currency formatting and the trigram summarizer; it never pretends to be
   * model output (the bus reports model: "local").
   */
  function localTransform(action, text, params) {
    var value = String(text == null ? "" : text);
    var p = params || {};
    if (action === "fix") return tidy(value);
    if (action === "fix-casing") {
      if (p.semantics === "email") return value.trim().toLowerCase();
      if (p.semantics === "code") return value.trim().toUpperCase();
      return titleCase(value.trim());
    }
    if (action === "format") return localFormat(value, p.locale, p.semantics);
    if (action === "summarize") {
      var features = window.AIFeatures;
      if (features && typeof features.summarizeText === "function") return features.summarizeText(value, 3);
      var sentences = value.split(/(?<=[.!?])\s+/).filter(function (part) { return part.trim(); });
      return sentences.slice(0, 3).join(" ").trim();
    }
    if (action === "list") {
      var items = value.split(/\n|;|,(?=\s)/).map(function (item) { return item.trim(); }).filter(Boolean);
      if (!items.length) return "";
      return items.map(function (item) { return "• " + item; }).join("\n");
    }
    if (action === "table") {
      var rows = rowsOf(value);
      if (rows.length < 2) return "";
      var tools = window.GBAiTools;
      if (tools && typeof tools.markdownTable === "function") return tools.markdownTable(rows);
      return "";
    }
    return null;
  }

  function localSupports(action, semantic) {
    var item = actionById(action);
    if (!item || !item.local) return false;
    if (action === "format") return ["currency", "date", "number"].indexOf(semantic) >= 0;
    return true;
  }

  window.GBAiCatalog = {
    MAX_OUTPUT: MAX_OUTPUT,
    ACTIONS: ACTIONS,
    SEMANTICS: SEMANTICS,
    actionById: actionById,
    isExcluded: isExcluded,
    semanticsOf: semanticsOf,
    allowedActions: allowedActions,
    actionsFor: actionsFor,
    resolvePolicy: resolvePolicy,
    redact: redact,
    sanitize: sanitize,
    localTransform: localTransform,
    localSupports: localSupports,
  };
})(window);
