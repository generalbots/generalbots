"use strict";

/* Per-agent model toggles for the AI accounts panel (#3260).
   GET/PUT /api/ai-accounts/:provider/models — the same contract the
   assistant uses (assistant/modules/10g_settings_agents.js:132-212).
   "Use in chat" writes the same preference key the chat reads when it
   boots (assistant/modules/05b_model_picker.js:203-210).

   Four states, and what each one shows:
     linked                  writable switches, "N of T on", the Default chip
     unlinked, catalogue     the agent's models read-only, with the reason
     linked, empty catalogue "The agent reported no models."
     read failed             the server's reason, no fake rows */

(function () {
  var MODEL_KEY = "gb-model-preference";
  var SAVE_DEBOUNCE_MS = 400;
  var models = {};

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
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
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (!response.ok) {
          throw new Error(body.error || body.detail || body.message || "HTTP " + response.status);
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

  /* Substitutes "{name}" / "{ $name }" when gbT is unavailable and the
     fallback string reaches the DOM untouched. */
  function fill(text, params) {
    return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  /* The account status decides whether a switch may write. Everything that
     is not "linked" renders the agent's catalogue read-only: the server
     accepts the PUT anyway (routes/ai_accounts/models.rs:65-87), but nothing
     reaches the chat menu until the row is "linked"
     (core/ai_accounts/models.rs:217), so a writable switch there would report
     "Saved." and change nothing. */
  function isLinked(state) {
    return state.status === "linked";
  }

  function hintText(linked) {
    return linked
      ? t("settings-ai-models-off-hint", "A model switched off leaves the chat menu; a conversation that still has it selected is refused as switched off and points back here.")
      : t("settings-ai-models-preview-hint", "Read-only for now: the chat menu only lists models of a connected agent. These are the models it will offer once you connect it above.");
  }

  function stateOf(provider) {
    var state = models[provider];
    if (!state) {
      state = models[provider] = {
        status: "",
        list: [],
        on: {},
        savedOn: {},
        loaded: false,
        loading: false,
        saving: false,
        pending: false,
        timer: null,
        error: "",
      };
    }
    return state;
  }

  function box(provider) {
    return document.querySelector('[data-ai-models="' + provider + '"]');
  }

  function onCount(state) {
    return state.list.filter(function (model) { return !!state.on[model.id]; }).length;
  }

  function message(provider, kind, text) {
    var node = document.querySelector('[data-ai-models-msg="' + provider + '"]');
    if (!node) return;
    var warn = kind === "warn";
    node.setAttribute("data-kind", kind || "info");
    node.setAttribute("role", warn ? "alert" : "status");
    node.setAttribute("aria-live", warn ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
    node.style.color = warn ? "var(--id-danger-text)" : kind === "ok" ? "var(--id-success-text)" : "var(--id-muted)";
    node.textContent = text || "";
  }

  function paintModels(provider) {
    var state = stateOf(provider);
    var node = box(provider);
    if (!node) return;
    var count = node.querySelector("[data-ai-models-count]");
    if (count) {
      var total = state.list.length;
      var active = onCount(state);
      /* While the account is unlinked the switches are a preview: an "N of T
         on" reading next to an empty chat menu would contradict itself. */
      count.textContent = total && isLinked(state)
        ? fill(t("settings-ai-models-count", "{on} of {total} on", { on: active, total: total }), { on: active, total: total })
        : "";
    }
    node.querySelectorAll("input[data-ai-model-id]").forEach(function (input) {
      input.checked = !!state.on[input.getAttribute("data-ai-model-id")];
    });
  }

  function modelRows(state, provider, readOnly) {
    return state.list.map(function (model) {
      var id = model.id || "";
      var name = id === "default" ? t("settings-ai-models-agent-default", "Agent default") : (model.label || id);
      var locked = readOnly ? ' disabled aria-disabled="true"' : "";
      return '<div class="setting-row" data-ai-model-row="' + esc(provider) + "/" + esc(id) + '">' +
        '<div class="setting-info"><span class="setting-title">' + esc(name) + "</span>" +
        (model["default"] ? ' <span class="badge">' + esc(t("settings-ai-models-default-chip", "Default")) + "</span>" : "") +
        "</div>" +
        '<label class="toggle"><input type="checkbox" data-ai-model-provider="' + esc(provider) + '" data-ai-model-id="' + esc(id) + '" aria-label="' + esc(name) + '"' + (state.on[id] ? " checked" : "") + locked + " />" +
        '<span class="toggle-slider"></span></label></div>';
    }).join("");
  }

  function bodyHtml(state, provider) {
    var desc = function (text) {
      return '<p class="setting-desc">' + esc(text) + "</p>";
    };
    if (state.loading && !state.list.length) {
      return desc(t("settings-ai-models-loading", "Reading the agent's models…"));
    }
    if (state.error) {
      return '<p class="setting-desc" style="color:var(--id-danger-text)">' + esc(t("settings-ai-models-read-failed", "Could not read the agent's models:")) + " " + esc(state.error) + "</p>";
    }
    if (!state.list.length) {
      return desc(isLinked(state)
        ? t("settings-ai-models-empty", "The agent reported no models.")
        : t("settings-ai-models-not-linked", "No account is linked for this agent yet. Connect it above and its models will appear here."));
    }
    return modelRows(state, provider, !isLinked(state));
  }

  function shell(node, provider) {
    if (node.querySelector("[data-ai-models-body]")) return;
    node.innerHTML =
      '<div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-top:12px;padding-top:10px;border-top:1px solid var(--id-line)">' +
        '<span class="setting-title" data-ai-models-title>' + esc(t("settings-ai-models-title", "Models in the chat menu")) + "</span>" +
        '<span class="setting-desc" data-ai-models-count></span>' +
      "</div>" +
      '<p class="setting-desc" data-ai-models-tip>' + esc(t("settings-ai-models-tip", "Switch on the models of this agent that should appear in the chat menu.")) + "</p>" +
      '<p class="setting-desc" data-ai-models-off-hint>' + esc(hintText(true)) + "</p>" +
      '<p class="setting-desc" data-ai-models-preview-hint>' + esc(hintText(false)) + "</p>" +
      '<div data-ai-models-body role="group" aria-label="' + esc(t("settings-ai-models-title", "Models in the chat menu")) + '"></div>' +
      '<p class="setting-desc" data-ai-models-msg="' + esc(provider) + '" role="status" aria-live="polite" aria-atomic="true"></p>';
  }

  function paintShell(node, provider) {
    var state = stateOf(provider);
    var linked = isLinked(state);
    var title = node.querySelector("[data-ai-models-title]");
    if (title) {
      title.textContent = linked
        ? t("settings-ai-models-title", "Models in the chat menu")
        : t("settings-ai-models-preview-title", "Models this agent offers");
    }
    var tip = node.querySelector("[data-ai-models-tip]");
    if (tip) {
      tip.textContent = linked
        ? t("settings-ai-models-tip", "Switch on the models of this agent that should appear in the chat menu.")
        : t("settings-ai-models-preview-tip", "Connect the account above to choose which of these models appear in the chat menu.");
    }
    /* Both explanations live in the card; only the one that matches the
       account state is shown, so a reading user never gets the wrong rule. */
    var off = node.querySelector("[data-ai-models-off-hint]");
    if (off) off.hidden = !linked;
    var preview = node.querySelector("[data-ai-models-preview-hint]");
    if (preview) preview.hidden = linked;
    /* The group's accessible name must match the title the reader sees. */
    var group = node.querySelector("[data-ai-models-body]");
    if (group && title) group.setAttribute("aria-label", title.textContent);
  }

  function bindInputs(provider) {
    var node = box(provider);
    if (!node) return;
    node.querySelectorAll("input[data-ai-model-id]").forEach(function (input) {
      input.addEventListener("change", function () {
        var state = stateOf(provider);
        /* Belt and braces: the input is rendered disabled while unlinked, and
           this guard keeps a programmatic change from writing too. */
        if (!isLinked(state)) {
          paintModels(provider);
          return;
        }
        state.on[input.getAttribute("data-ai-model-id")] = input.checked;
        paintModels(provider);
        scheduleSave(provider);
      });
    });
  }

  function draw(provider) {
    var state = stateOf(provider);
    var node = box(provider);
    if (!node) return;
    shell(node, provider);
    paintShell(node, provider);
    var body = node.querySelector("[data-ai-models-body]");
    if (body) {
      body.innerHTML = bodyHtml(state, provider);
      body.setAttribute("data-ai-models-readonly", isLinked(state) ? "false" : "true");
    }
    bindInputs(provider);
    paintModels(provider);
  }

  function scheduleSave(provider) {
    var state = stateOf(provider);
    clearTimeout(state.timer);
    /* Zero writes while the account is not connected — see isLinked(). */
    if (!isLinked(state)) return;
    if (state.saving) {
      state.pending = true;
      return;
    }
    state.timer = setTimeout(function () { save(provider); }, SAVE_DEBOUNCE_MS);
  }

  function apply(data, state, snapshot) {
    state.savedOn = snapshot;
    if (data && Array.isArray(data.models) && data.models.length) {
      state.list = data.models;
      state.on = {};
      state.savedOn = {};
      state.list.forEach(function (model) {
        state.on[model.id] = !!model.enabled;
        state.savedOn[model.id] = !!model.enabled;
      });
    }
  }

  function save(provider) {
    var state = stateOf(provider);
    if (!isLinked(state)) return;
    state.saving = true;
    message(provider, "info", t("settings-ai-models-saving", "Saving…"));
    var enabled = state.list.filter(function (model) { return state.on[model.id]; }).map(function (model) { return model.id; });
    var snapshot = {};
    state.list.forEach(function (model) { snapshot[model.id] = !!state.on[model.id]; });
    json("/api/ai-accounts/" + encodeURIComponent(provider) + "/models", {
      method: "PUT",
      body: JSON.stringify({ enabled: enabled }),
    })
      .then(function (data) {
        apply(data, state, snapshot);
        draw(provider);
        message(provider, "ok", t("settings-ai-models-saved", "Saved."));
      })
      .catch(function (error) {
        state.on = {};
        state.list.forEach(function (model) { state.on[model.id] = !!state.savedOn[model.id]; });
        draw(provider);
        message(provider, "warn", t("settings-ai-models-save-failed", "Could not save:") + " " + error.message);
      })
      .then(function () {
        state.saving = false;
        if (state.pending) {
          state.pending = false;
          scheduleSave(provider);
        }
      });
  }

  function load(provider) {
    var state = stateOf(provider);
    state.loading = true;
    state.error = "";
    draw(provider);
    json("/api/ai-accounts/" + encodeURIComponent(provider) + "/models")
      .then(function (data) {
        state.list = (data && data.models) || [];
        state.on = {};
        state.savedOn = {};
        state.list.forEach(function (model) {
          state.on[model.id] = !!model.enabled;
          state.savedOn[model.id] = !!model.enabled;
        });
        state.loading = false;
        state.loaded = true;
        draw(provider);
      })
      .catch(function (error) {
        state.loading = false;
        state.error = error.message;
        draw(provider);
      });
  }

  function preference() {
    try { return localStorage.getItem(MODEL_KEY) || ""; } catch (e) { return ""; }
  }

  function picksAgent(provider) {
    var value = preference();
    return value === "sub:" + provider || value.indexOf("sub:" + provider + "/") === 0;
  }

  function paintUseInChat() {
    document.querySelectorAll("[data-ai-use-chat]").forEach(function (button) {
      button.setAttribute("aria-pressed", String(picksAgent(button.getAttribute("data-ai-use-chat"))));
    });
  }

  /* Same mechanism as the assistant's pickEngine: the chat reads the
     "gb-model-preference" key when it boots, so new conversations start with
     the chosen subscription agent (and the Agent switch turns on). */
  function useInChat(provider) {
    var value = picksAgent(provider) ? preference() : "sub:" + provider;
    try {
      localStorage.setItem(MODEL_KEY, value);
    } catch (error) {
      message(provider, "warn", t("settings-ai-use-chat-failed", "Could not set the chat model:") + " " + error.message);
      return;
    }
    paintUseInChat();
    message(provider, "ok", t("settings-ai-use-chat-done", "In use in the chat: new conversations start with this agent, and the Agent switch turns on."));
  }

  window.GBSettingsAgentModels = {
    /* `status` is the account status the panel already knows ("linked",
       "unlinked", "connecting", …). The catalogue is shown in every state —
       GET /api/ai-accounts/:provider/models answers it without a link check
       (routes/ai_accounts/models.rs:47-58) — but only a linked account gets
       writable switches. */
    mount: function (provider, status) {
      var state = stateOf(provider);
      var next = status || "unlinked";
      if (state.status !== next) {
        /* A status change invalidates the list: a just-linked agent may answer
           with its live list where the preview had the curated one. */
        state.loaded = false;
        if (!state.loading) state.error = "";
      }
      state.status = next;
      if (!state.loaded && !state.loading) load(provider);
      else draw(provider);
    },
    forget: function (provider) {
      delete models[provider];
    },
    paintUseInChat: paintUseInChat,
    useInChat: useInChat,
  };
})();
