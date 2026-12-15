/* #4060 — reviewed alternative text for a product photo.
 *
 * The draft is a suggestion, never an answer: it is bound to the selected file
 * (a delayed response for an older file is discarded), it is always editable,
 * and copying reads only the reviewed textarea — never the prompt, backend
 * metadata or the filename. Manual writing stays available when the caption
 * service is missing or fails, and a retry never replaces a human edit without
 * an explicit comparison step.
 */
(function (global) {
  "use strict";

  var DESCRIBE_API = "/api/botmodels/api/vision/describe";

  var STYLES = {
    concise: {
      key: "vision-alt-style-concise",
      fallback: "Concise description",
      prompt: "Describe this image in one short sentence for use as alternative text."
    },
    detailed: {
      key: "vision-alt-style-detailed",
      fallback: "Longer caption",
      prompt: "Describe this image in two or three sentences for use as a caption."
    }
  };

  // Only English is offered as available: the caption backend answers in
  // English, and the selector must say so instead of pretending otherwise.
  var LANGUAGES = [
    { code: "en", key: "vision-alt-language-english", fallback: "English", supported: true },
    { code: "pt-BR", key: "vision-alt-language-portuguese", fallback: "Portuguese (Brazil)", supported: false },
    { code: "es", key: "vision-alt-language-spanish", fallback: "Spanish", supported: false }
  ];

  var PURPOSE_TEXT = {
    "product-listing": "It appears in a product listing.",
    "catalog": "It appears in a product catalog.",
    "support": "It appears in a customer support reply."
  };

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

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function clean(value) {
    var text = String(value == null ? "" : value).replace(/\s+/g, " ").trim();
    return text.replace(/^["'\u201c\u201d]+/, "").replace(/["'\u201c\u201d]+$/, "").trim();
  }

  function languageSupported(code) {
    return LANGUAGES.some(function (entry) {
      return entry.code === code && entry.supported;
    });
  }

  function buildPrompt(style, purpose) {
    var entry = STYLES[style] || STYLES.concise;
    var context = PURPOSE_TEXT[purpose] || "";
    return entry.prompt + (context ? " " + context : "") +
      " Do not guess brands, prices or text you cannot see.";
  }

  function buildFormData(file, options) {
    var opts = options || {};
    var form = new global.FormData();
    // The multipart filename stays transport metadata; it never reaches the
    // textarea or the clipboard.
    form.append("file", file, file && file.name ? file.name : "image");
    form.append("prompt", buildPrompt(opts.style, opts.purpose));
    return form;
  }

  function readDescription(payload) {
    if (!payload || typeof payload !== "object") return null;
    var text = typeof payload.description === "string" ? clean(payload.description) : "";
    if (!text) return null;
    return {
      text: text,
      backend: typeof payload.backend === "string" ? payload.backend : ""
    };
  }

  function defaultDescribe(file, options) {
    return global.fetch(DESCRIBE_API, {
      method: "POST",
      body: buildFormData(file, options)
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    });
  }

  function createController(options) {
    var deps = options || {};
    var describe = typeof deps.describe === "function" ? deps.describe : defaultDescribe;
    var clipboard = typeof deps.clipboard === "function" ? deps.clipboard : null;
    var state = {
      file: null, style: "concise", language: "en", purpose: deps.purpose || "",
      decorative: false, draft: "", text: "", manual: false, pending: "",
      status: "idle", requestId: 0, calls: 0, backend: "", message: ""
    };

    function snapshot() {
      return {
        file: state.file, style: state.style, language: state.language,
        purpose: state.purpose, decorative: state.decorative, draft: state.draft,
        text: state.text, manual: state.manual, pending: state.pending,
        status: state.status, calls: state.calls, backend: state.backend,
        message: state.message, languageSupported: languageSupported(state.language)
      };
    }

    function setFile(file) {
      state.file = file || null;
      state.requestId += 1;
      state.draft = "";
      state.text = "";
      state.pending = "";
      state.manual = false;
      state.decorative = false;
      state.backend = "";
      state.message = "";
      state.status = "idle";
      return snapshot();
    }

    function setText(value) {
      state.text = String(value == null ? "" : value);
      state.manual = clean(state.text) !== clean(state.draft);
      if (state.status === "compare" && !state.manual) state.pending = "";
      return snapshot();
    }

    function setStyle(style) {
      if (STYLES[style]) state.style = style;
      return snapshot();
    }

    function setLanguage(code) {
      state.language = String(code || "en");
      if (!languageSupported(state.language)) {
        state.status = "language-unavailable";
      } else if (state.status === "language-unavailable") {
        state.status = clean(state.text) ? "ready" : "idle";
      }
      return snapshot();
    }

    function setDecorative(on) {
      state.decorative = Boolean(on);
      state.pending = "";
      if (state.decorative) {
        state.status = "decorative";
      } else if (state.status === "decorative") {
        state.status = clean(state.text) ? "ready" : "idle";
      }
      return snapshot();
    }

    function suggest() {
      if (!state.file) {
        state.status = "manual";
        return Promise.resolve(snapshot());
      }
      if (state.decorative) {
        state.status = "decorative";
        return Promise.resolve(snapshot());
      }
      if (!languageSupported(state.language)) {
        state.status = "language-unavailable";
        return Promise.resolve(snapshot());
      }
      var requestId = ++state.requestId;
      state.calls += 1;
      state.status = "loading";
      state.message = "";
      return describe(state.file, {
        style: state.style, language: state.language, purpose: state.purpose
      }).then(function (payload) {
        if (requestId !== state.requestId) {
          state.status = "stale";
          return snapshot();
        }
        var parsed = readDescription(payload);
        if (!parsed) {
          state.status = "failed";
          state.manual = true;
          state.message = "empty";
          return snapshot();
        }
        state.backend = parsed.backend;
        if (state.manual && clean(state.text) !== clean(state.draft)) {
          // Keep the human wording; the caller offers the comparison.
          state.pending = parsed.text;
          state.status = "compare";
          return snapshot();
        }
        state.draft = parsed.text;
        state.text = parsed.text;
        state.manual = false;
        state.status = "ready";
        return snapshot();
      }).catch(function () {
        if (requestId !== state.requestId) {
          state.status = "stale";
          return snapshot();
        }
        state.status = "failed";
        state.manual = true;
        state.message = "failed";
        return snapshot();
      });
    }

    function copy() {
      if (state.decorative) {
        if (!clipboard) return Promise.resolve({ ok: false, reason: "clipboard" });
        return Promise.resolve(clipboard("")).then(function () {
          state.status = "decorative-copied";
          return { ok: true, text: "", decorative: true };
        }).catch(function () {
          return { ok: false, reason: "clipboard" };
        });
      }
      // Copy reads only what the reviewer left in the textarea.
      var value = String(state.text == null ? "" : state.text).trim();
      if (!value) {
        state.status = "empty-copy";
        return Promise.resolve({ ok: false, reason: "empty" });
      }
      if (!clipboard) return Promise.resolve({ ok: false, reason: "clipboard", text: value });
      return Promise.resolve(clipboard(value)).then(function () {
        state.status = state.pending ? "compare" : "copied";
        return { ok: true, text: value };
      }).catch(function () {
        return { ok: false, reason: "clipboard", text: value };
      });
    }

    function useSuggestion() {
      if (state.pending) {
        state.draft = state.pending;
        state.text = state.pending;
        state.pending = "";
        state.manual = false;
        state.status = "ready";
      }
      return snapshot();
    }

    function keepMine() {
      state.pending = "";
      state.status = clean(state.text) ? "ready" : "idle";
      return snapshot();
    }

    return {
      setFile: setFile, setText: setText, setStyle: setStyle,
      setLanguage: setLanguage, setDecorative: setDecorative,
      suggest: suggest, copy: copy, useSuggestion: useSuggestion,
      keepMine: keepMine, snapshot: snapshot,
      text: function () { return state.text; },
      providerCalls: function () { return state.calls; }
    };
  }


  global.GBVisionAltText = {
    API: DESCRIBE_API,
    LANGUAGES: LANGUAGES,
    STYLES: STYLES,
    label: function () { return t("vision-alt-tab", "Write alternative text"); },
    languageSupported: languageSupported,
    buildPrompt: buildPrompt,
    buildFormData: buildFormData,
    readDescription: readDescription,
    clean: clean,
    createController: createController
  };
})(window);
