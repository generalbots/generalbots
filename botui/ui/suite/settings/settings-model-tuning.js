"use strict";

// Settings → Model: sampling temperature, the response cache and the read-only
// engine values (#3236).
//
// Everything here reads and writes GET/PUT /api/ui/settings/model, the panel
// endpoint shaped like Settings → Knowledge (#3237): the bot is resolved under
// the caller's verified branch, and a value the runtime would silently replace
// comes back as 422 {error, field} instead of being stored. The model,
// endpoint and API key stay on /api/llm/config — the key lives in Vault.
(function () {
  var state = { data: null, busy: false };

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function json(path, options) {
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) headers.Authorization = "Bearer " + value;
    return fetch(path, Object.assign({ headers: headers }, options || {})).then(function (response) {
      return response
        .json()
        .catch(function () {
          return {};
        })
        .then(function (body) {
          if (!response.ok) {
            var err = new Error(body.error || "HTTP " + response.status);
            err.status = response.status;
            err.field = body.field || "";
            throw err;
          }
          return body;
        });
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function say(message, isError) {
    var node = document.getElementById("mdl-tuning-status");
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.textContent = message || "";
  }

  function el(id) {
    return document.getElementById(id);
  }

  function limits(data) {
    return (data && data.limits) || {
      min_temperature: 0,
      max_temperature: 2,
      min_cache_threshold: 0.01,
      max_cache_threshold: 1,
      min_cache_ttl: 60,
      max_cache_ttl: 2592000
    };
  }

  function valueText(value) {
    return value == null ? "—" : String(value);
  }

  function sourceLabel(code) {
    if (code === "host") return t("mdl-derived-source-host", "this computer");
    if (code === "model") return t("mdl-derived-source-model", "the model file");
    if (code === "limits") return t("mdl-derived-source-limits", "run limits");
    if (code === "stack") return t("mdl-derived-source-stack", "installer stack layout");
    return t("mdl-derived-source-engine", "installed engine");
  }

  // Every value the panel shows, in one place: a save returns the same body the
  // read did, so the form always reflects what the store now holds.
  function fill(data) {
    var settings = (data && data.settings) || {};
    var cache = settings.cache || {};
    var defaults = (data && data.defaults) || {};
    var cacheDefaults = defaults.cache || {};
    var range = limits(data);
    var temperature = el("mdl-temperature");
    if (temperature) {
      temperature.value = valueText(settings.temperature);
      temperature.min = String(range.min_temperature);
      temperature.max = String(range.max_temperature);
    }
    var enabled = el("mdl-cache-enabled");
    if (enabled) enabled.checked = cache.enabled === true;
    var semantic = el("mdl-cache-semantic");
    if (semantic) semantic.checked = cache.semantic === true;
    var threshold = el("mdl-cache-threshold");
    if (threshold) {
      threshold.value = valueText(cache.threshold);
      threshold.min = String(range.min_cache_threshold);
      threshold.max = String(range.max_cache_threshold);
    }
    var ttl = el("mdl-cache-ttl");
    if (ttl) {
      ttl.value = valueText(cache.ttl);
      ttl.min = String(range.min_cache_ttl);
      ttl.max = String(range.max_cache_ttl);
    }
    var tempHint = el("mdl-temp-hint");
    if (tempHint) {
      tempHint.textContent = t(
        "mdl-temp-hint",
        "0 keeps answers close to the source, 2 makes them vary more (default %v). The chat request still sends the provider default until the pipeline reads this value."
      ).replace("%v", valueText(defaults.temperature));
    }
    var cacheHint = el("mdl-cache-threshold-hint");
    if (cacheHint) {
      cacheHint.textContent = t(
        "mdl-cache-threshold-hint",
        "A question at least this similar to a cached one reuses its answer. Default: %v."
      ).replace("%v", valueText(cacheDefaults.threshold));
    }
    renderDerived(data);
  }

  function renderDerived(data) {
    var wrap = el("mdl-derived-rows");
    if (!wrap) return;
    var engine = (data && data.engine) || {};
    var rows = engine.rows || [];
    var html = "";
    for (var i = 0; i < rows.length; i++) {
      var row = rows[i] || {};
      // A null value means the engine build chose it; the source is the answer.
      var value = row.value ? String(row.value) : sourceLabel(row.source);
      html +=
        '<div class="mdl-derived-row"><code>' +
        esc(row.key || "") +
        '</code><span class="mdl-derived-value">' +
        esc(value) +
        '</span><span class="mdl-muted">' +
        esc(sourceLabel(row.source)) +
        "</span></div>";
    }
    wrap.innerHTML = html;
  }

  function failure(error) {
    var range = limits(state.data);
    if (error && error.status === 422) {
      if (error.field === "temperature") {
        return t("mdl-temp-invalid", "The temperature must be between 0 and 2.");
      }
      if (error.field === "cache_threshold") {
        return t("mdl-cache-invalid-threshold", "The threshold must be above 0 and at most 1.");
      }
      if (error.field === "cache_ttl") {
        return t(
          "mdl-cache-invalid-ttl",
          "The lifetime must be between %min and %max seconds."
        )
          .replace("%min", String(range.min_cache_ttl))
          .replace("%max", String(range.max_cache_ttl));
      }
    }
    if (error && (error.status === 401 || error.status === 403)) {
      return t("mdl-admin-only", "Only the administrator can change the model.");
    }
    return t("mdl-test-fail", "Failed: %e").replace(
      "%e",
      (error && error.message) || String(error)
    );
  }

  function save(body, button, doneMessage) {
    if (state.busy) return;
    state.busy = true;
    if (button) button.disabled = true;
    say(t("mdl-saving", "Saving…"));
    json("/api/ui/settings/model", { method: "PUT", body: JSON.stringify(body) })
      .then(function (data) {
        state.data = data;
        fill(data);
        say(doneMessage);
      })
      .catch(function (error) {
        say(failure(error), true);
      })
      .then(function () {
        state.busy = false;
        if (button) button.disabled = false;
      });
  }

  function between(value, low, high) {
    return typeof value === "number" && isFinite(value) && value >= low && value <= high;
  }

  function saveTemperature() {
    var range = limits(state.data);
    var field = el("mdl-temperature");
    var value = field ? parseFloat(field.value) : NaN;
    if (!between(value, range.min_temperature, range.max_temperature)) {
      say(t("mdl-temp-invalid", "The temperature must be between 0 and 2."), true);
      return;
    }
    save(
      { temperature: value },
      el("mdl-temp-save"),
      t("mdl-temp-saved", "Generation saved.")
    );
  }

  function saveCache() {
    var range = limits(state.data);
    var thresholdField = el("mdl-cache-threshold");
    var ttlField = el("mdl-cache-ttl");
    var threshold = thresholdField ? parseFloat(thresholdField.value) : NaN;
    var ttl = ttlField ? parseInt(ttlField.value, 10) : NaN;
    if (!between(threshold, range.min_cache_threshold, range.max_cache_threshold)) {
      say(
        t("mdl-cache-invalid-threshold", "The threshold must be above 0 and at most 1."),
        true
      );
      return;
    }
    if (!between(ttl, range.min_cache_ttl, range.max_cache_ttl)) {
      say(
        t("mdl-cache-invalid-ttl", "The lifetime must be between %min and %max seconds.")
          .replace("%min", String(range.min_cache_ttl))
          .replace("%max", String(range.max_cache_ttl)),
        true
      );
      return;
    }
    var enabled = el("mdl-cache-enabled");
    var semantic = el("mdl-cache-semantic");
    save(
      {
        cache_enabled: !!(enabled && enabled.checked),
        cache_semantic: !!(semantic && semantic.checked),
        cache_threshold: threshold,
        cache_ttl: ttl
      },
      el("mdl-cache-save"),
      t("mdl-cache-saved", "Cache saved. Takes effect from the next message.")
    );
  }

  function load() {
    say(t("mdl-tuning-loading", "Loading…"));
    return json("/api/ui/settings/model")
      .then(function (data) {
        state.data = data;
        fill(data);
        say("");
      })
      .catch(function (error) {
        if (error && error.status === 404) {
          say(
            t("mdl-tuning-unavailable", "This server does not expose the model settings API."),
            true
          );
          return;
        }
        say(failure(error), true);
      });
  }

  function bind() {
    var temp = el("mdl-temp-save");
    if (temp && !temp.dataset.bound) {
      temp.dataset.bound = "1";
      temp.addEventListener("click", saveTemperature);
    }
    var cache = el("mdl-cache-save");
    if (cache && !cache.dataset.bound) {
      cache.dataset.bound = "1";
      cache.addEventListener("click", saveCache);
    }
  }

  window.loadModelTuning = function () {
    if (!el("mdl-temp-card")) return Promise.resolve();
    bind();
    return load();
  };

  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try {
        previousHook(section);
      } catch {
        // A failing earlier hook must not keep this card from loading.
      }
    }
    if (section === "model") window.loadModelTuning();
  };

  bind();
  if (window.location.hash === "#model") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", window.loadModelTuning);
    } else {
      window.loadModelTuning();
    }
  }
})();
