"use strict";

// #3100 — translation workspace inside Docs.
// Contracts (#3096), verified against
// `botserver/src/main_module/translation/handlers.rs`:
//   POST /api/translation/detect            {text}
//   GET  /api/translation/glossaries        {glossaries:[{id,name,…}]}
//   POST /api/translation/jobs              {text,target_language,source_language?,glossary_ids[]}
//   POST /api/translation/jobs/:id/translate
//   POST /api/translation/jobs/:id/approve
//   PATCH /api/translation/segments/:id     {target}
//   GET  /api/translation/jobs/:id/versions
// The start body field is `text` (not `source_text`) and the glossary list is
// `glossary_ids` (plural, ids — never a glossary name).
(function translationWorkspaceInit() {
  var host = document.getElementById("docs-translation-workspace");
  var openButton = document.getElementById("docsTranslationBtn");
  if (!host) return;

  var state = { jobId: null, segments: [] };

  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  var say = function (message) {
    var status = document.getElementById("gbTranslationStatus");
    if (status) status.textContent = message;
  };

  var accessToken = function () {
    var token = "";
    if (typeof window.getGBAccessToken === "function") {
      token = window.getGBAccessToken() || "";
    }
    if (!token && window.localStorage) {
      token =
        window.localStorage.getItem("gb-access-token") ||
        window.localStorage.getItem("gb_token") ||
        "";
    }
    return token;
  };

  var headers = function () {
    var base = { "Content-Type": "application/json" };
    var token = accessToken();
    if (token) base.Authorization = "Bearer " + token;
    return base;
  };

  function element(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function labelled(labelKey, labelText, control) {
    var group = element("div", "gb-translation-field");
    var label = element("label", "gb-translation-label", t(labelKey, labelText));
    label.setAttribute("for", control.id);
    group.append(label, control);
    return group;
  }

  function inputField(labelKey, labelText, id, placeholderKey, placeholderText) {
    var input = element("input", "gb-translation-input");
    input.id = id;
    input.setAttribute("data-i18n-placeholder", placeholderKey);
    input.placeholder = t(placeholderKey, placeholderText);
    return labelled(labelKey, labelText, input);
  }

  function loadGlossaries(select) {
    fetch("/api/translation/glossaries", { credentials: "include", headers: headers() })
      .then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then(function (payload) {
        var glossaries = payload && payload.glossaries ? payload.glossaries : [];
        select.textContent = "";
        var none = element("option", "gb-translation-option", t("docs-translation-glossary-none", "No glossary"));
        none.value = "";
        select.append(none);
        glossaries.forEach(function (glossary) {
          var option = element("option", "gb-translation-option", glossary.name || glossary.id);
          option.value = glossary.id || "";
          select.append(option);
        });
      })
      .catch(function () {
        select.textContent = "";
        var none = element("option", "gb-translation-option", t("docs-translation-glossary-none", "No glossary"));
        none.value = "";
        select.append(none);
      });
  }

  function renderSegments() {
    var list = document.getElementById("gbTranslationSegments");
    if (!list) return;
    list.textContent = "";
    if (!state.segments.length) {
      list.append(element("p", "gb-translation-empty", t("docs-translation-no-segments", "No segment yet.")));
      return;
    }
    state.segments.forEach(function (segment) {
      var row = element("div", "gb-translation-segment");
      var source = element("p", "gb-translation-source", segment.source || "");
      var target = element("p", "gb-translation-target", segment.target || "");
      var edit = element("input", "gb-translation-edit");
      edit.value = segment.target || "";
      edit.id = "gbTranslationSegment_" + segment.id;
      edit.setAttribute("aria-label", t("docs-translation-segment-edit", "Edit segment"));
      var apply = element("button", "gb-translation-btn gb-translation-apply", t("docs-translation-apply", "Apply"));
      apply.type = "button";
      apply.addEventListener("click", function () {
        var value = edit.value.trim();
        if (!value) {
          say(t("docs-translation-segment-empty", "The segment cannot be empty."));
          return;
        }
        fetch("/api/translation/segments/" + encodeURIComponent(segment.id), {
          method: "PATCH",
          credentials: "include",
          headers: headers(),
          body: JSON.stringify({ target: value }),
        })
          .then(function (response) {
            if (!response.ok) throw new Error(String(response.status));
            return response.json();
          })
          .then(function (payload) {
            // The glossary pass re-runs server-side, so the saved text may
            // differ from what was typed: show what was actually stored.
            var saved = payload && payload.segment ? payload.segment.target : value;
            segment.target = saved;
            target.textContent = saved;
            say(t("docs-translation-segment-saved", "Segment saved."));
          })
          .catch(function () {
            say(t("docs-translation-segment-error", "The segment could not be saved."));
          });
      });
      row.append(source, target, edit, apply);
      list.append(row);
    });
  }

  function renderVersions(history) {
    var box = document.getElementById("gbTranslationVersions");
    if (!box) return;
    box.textContent = "";
    if (!history || !history.length) {
      box.append(element("p", "gb-translation-empty", t("docs-translation-no-versions", "No version yet.")));
      return;
    }
    history.forEach(function (version) {
      var label = t("docs-translation-version-label", "Version {number} · {count} segments · {note}")
        .replace("{number}", String(version.version == null ? "" : version.version))
        .replace("{count}", String(version.segment_count == null ? "" : version.segment_count))
        .replace("{note}", String(version.note || ""));
      box.append(element("p", "gb-translation-version", label));
    });
  }

  function loadVersions() {
    if (!state.jobId) return;
    fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/versions", {
      credentials: "include",
      headers: headers(),
    })
      .then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then(function (payload) {
        renderVersions(payload.versions || payload || []);
      })
      .catch(function () {
        renderVersions([]);
      });
  }

  function read(id) {
    var node = document.getElementById(id);
    return node && node.value ? node.value.trim() : "";
  }

  function buildPanel() {
    host.textContent = "";
    var form = element("form", "gb-translation-form");

    var sourceText = element("textarea", "gb-translation-input gb-translation-text");
    sourceText.id = "gbTranslationText";
    sourceText.rows = 5;
    sourceText.setAttribute("data-i18n-placeholder", "docs-translation-source-placeholder");
    sourceText.placeholder = t("docs-translation-source-placeholder", "Text to translate");
    form.append(labelled("docs-translation-source-text", "Text to translate", sourceText));

    form.append(
      inputField(
        "docs-translation-target-language",
        "Target language",
        "gbTranslationTarget",
        "docs-translation-target-placeholder",
        "e.g. en",
      ),
    );

    var glossarySelect = element("select", "gb-translation-input");
    glossarySelect.id = "gbTranslationGlossary";
    form.append(labelled("docs-translation-glossary", "Glossary", glossarySelect));
    loadGlossaries(glossarySelect);

    var detect = element("button", "gb-translation-btn", t("docs-translation-detect", "Detect language"));
    detect.type = "button";
    detect.id = "gbTranslationDetect";
    var submit = element("button", "gb-translation-btn gb-translation-primary", t("docs-translation-create", "Create draft"));
    submit.type = "submit";
    var status = element("p", "gb-translation-status");
    status.id = "gbTranslationStatus";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    form.append(detect, submit, status);

    var segments = element("div", "gb-translation-segments");
    segments.id = "gbTranslationSegments";
    var versions = element("div", "gb-translation-versions");
    versions.id = "gbTranslationVersions";
    var actions = element("div", "gb-translation-actions");
    var translate = element("button", "gb-translation-btn", t("docs-translation-run", "Translate"));
    translate.type = "button";
    translate.id = "gbTranslationRun";
    var approve = element("button", "gb-translation-btn", t("docs-translation-approve", "Approve"));
    approve.type = "button";
    approve.id = "gbTranslationApprove";
    actions.append(translate, approve);
    host.append(form, segments, actions, versions);

    detect.addEventListener("click", function () {
      var text = read("gbTranslationText");
      if (!text) {
        say(t("docs-translation-need-text", "Write the text to detect."));
        return;
      }
      fetch("/api/translation/detect", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify({ text: text }),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var detected = payload.language || payload.detected || "";
          say(t("docs-translation-detected", "Detected language: {language}").replace("{language}", String(detected)));
        })
        .catch(function () {
          say(t("docs-translation-detect-error", "The language could not be detected."));
        });
    });

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var payload = {
        text: read("gbTranslationText"),
        target_language: read("gbTranslationTarget"),
      };
      var glossaryId = read("gbTranslationGlossary");
      if (glossaryId) payload.glossary_ids = [glossaryId];
      if (!payload.text || !payload.target_language) {
        say(t("docs-translation-need-fields", "Write the text and the target language."));
        return;
      }
      say(t("docs-translation-creating", "Creating the draft…"));
      fetch("/api/translation/jobs", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify(payload),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var draft = payload && payload.draft ? payload.draft : {};
          state.jobId = draft.id || "";
          state.segments = draft.segments || [];
          renderSegments();
          loadVersions();
          var detected = payload && payload.detected ? payload.detected.label : "";
          var message = t("docs-translation-draft-ready", "Draft ready with {count} segments.").replace("{count}", String(state.segments.length));
          if (detected) message += " " + t("docs-translation-detected-inline", "Detected: {language}").replace("{language}", String(detected));
          say(message);
        })
        .catch(function () {
          say(t("docs-translation-create-error", "The draft could not be created."));
        });
    });

    translate.addEventListener("click", function () {
      if (!state.jobId) {
        say(t("docs-translation-no-job", "Create a draft first."));
        return;
      }
      say(t("docs-translation-translating", "Translating…"));
      fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/translate", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify({}),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var draft = payload && payload.draft ? payload.draft : {};
          state.segments = draft.segments || state.segments;
          renderSegments();
          say(t("docs-translation-translated", "Translation complete."));
        })
        .catch(function () {
          say(t("docs-translation-translate-error", "The translation was refused."));
        });
    });

    approve.addEventListener("click", function () {
      if (!state.jobId) {
        say(t("docs-translation-no-job", "Create a draft first."));
        return;
      }
      fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/approve", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify({}),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function () {
          say(t("docs-translation-approved", "Draft approved."));
          loadVersions();
        })
        .catch(function () {
          say(t("docs-translation-approve-error", "The approval was refused."));
        });
    });
  }

  if (openButton) {
    openButton.addEventListener("click", function () {
      host.hidden = !host.hidden;
      if (!host.hidden && !host.childElementCount) buildPanel();
    });
  }
})();
