"use strict";

(function () {
  var MAX = 1500;
  // #3261 — persona identity. Same icon ids and payload the assistant shell
  // uses (settings-instructions.js there: 09c_settings_instructions.js).
  var ICONS = [
    ["robot", "M12 8V4H8M4 8h16v12H4zM2 14h2M20 14h2M9 13v2M15 13v2"],
    ["spark", "M12 3l1.9 5.8L20 10l-6.1 1.2L12 17l-1.9-5.8L4 10l6.1-1.2z"],
    ["building", "M3 22h18M6 18v-7M10 18v-7M14 18v-7M18 18v-7M12 2l8 5H4z"],
    ["book", "M2 4h6a4 4 0 0 1 4 4v13a3 3 0 0 0-3-3H2zM22 4h-6a4 4 0 0 0-4 4v13a3 3 0 0 1 3-3h7z"],
    ["shield", "M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6z"],
    ["feather", "M20.24 12.24a6 6 0 0 0-8.49-8.49L5 10.5V19h8.5zM16 8 2 22M17.5 15H9"],
    ["leaf", "M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10zM2 21c0-3 1.85-5.36 5.08-6"],
    ["compass", "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zM16.24 7.76l-2.12 6.36-6.36 2.12 2.12-6.36z"]
  ];
  // Full keys (no dynamic prefix) so the i18n gate sees real catalogue names.
  var STYLE_KEYS = {
    professional: "persona-style-professional-text",
    friendly: "persona-style-friendly-text",
    direct: "persona-style-direct-text",
    teaching: "persona-style-teaching-text",
    technical: "persona-style-technical-text"
  };
  var state = {
    data: { about: "", response: "", enabled: true, name: "", icon: "", photo: "" },
    busy: false
  };
  var photoRevision = 0;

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
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (!response.ok) {
          var err = new Error(body.error || "HTTP " + response.status);
          err.status = response.status;
          throw err;
        }
        return body;
      });
    });
  }

  function say(message, isError) {
    var node = document.getElementById("instr-status");
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.textContent = message || "";
  }

  function setCounter(id, value) {
    var node = document.getElementById(id);
    if (node) node.textContent = value.length + " / " + MAX;
  }

  function iconSvg(id, size) {
    var icon = ICONS.find(function (entry) { return entry[0] === id; }) || ICONS[0];
    return '<svg aria-hidden="true" width="' + size + '" height="' + size +
      '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" ' +
      'stroke-linecap="round" stroke-linejoin="round"><path d="' + icon[1] + '"/></svg>';
  }

  function safePhoto(photo) {
    return typeof photo === "string" && photo.length <= 262144 &&
      /^data:image\/(png|jpeg|webp);base64,[a-z0-9+/=]+$/i.test(photo) ? photo : "";
  }

  function styleText(id) {
    return STYLE_KEYS[id] ? t(STYLE_KEYS[id], "") : "";
  }

  function paintPersona() {
    var name = document.getElementById("persona-name");
    var face = document.getElementById("persona-face");
    var label = document.getElementById("persona-photo-label");
    if (name) name.value = state.data.name || "";
    if (face) {
      face.innerHTML = state.data.photo
        ? '<img alt="" src="' + state.data.photo + '" style="width:100%;height:100%;object-fit:cover;">'
        : iconSvg(state.data.icon || "robot", 26);
    }
    if (label) {
      label.textContent = state.data.photo
        ? t("persona-photo-change", "Change photo")
        : t("persona-photo-upload", "Upload photo");
    }
    var icons = document.querySelectorAll("[data-persona-icon]");
    for (var i = 0; i < icons.length; i++) {
      var on = !state.data.photo && icons[i].getAttribute("data-persona-icon") === (state.data.icon || "robot");
      icons[i].setAttribute("aria-pressed", on ? "true" : "false");
      icons[i].classList.toggle("btn-primary", on);
      icons[i].classList.toggle("btn-secondary", !on);
    }
    var response = document.getElementById("instr-response");
    var current = response ? response.value.trim() : "";
    var styles = document.querySelectorAll("[data-persona-style]");
    for (var j = 0; j < styles.length; j++) {
      var match = current !== "" && current === styleText(styles[j].getAttribute("data-persona-style")).trim();
      styles[j].setAttribute("aria-pressed", match ? "true" : "false");
    }
  }

  function paint() {
    var about = document.getElementById("instr-about");
    var response = document.getElementById("instr-response");
    var enabled = document.getElementById("instr-enabled");
    var fields = document.getElementById("instr-fields");
    if (about) about.value = state.data.about || "";
    if (response) response.value = state.data.response || "";
    if (enabled) enabled.checked = state.data.enabled !== false;
    if (fields) {
      fields.style.opacity = state.data.enabled === false ? "0.5" : "";
      fields.style.pointerEvents = state.data.enabled === false ? "none" : "";
    }
    setCounter("instr-about-count", state.data.about || "");
    setCounter("instr-response-count", state.data.response || "");
    paintPersona();
  }

  function save() {
    if (state.busy) return;
    var about = document.getElementById("instr-about");
    var response = document.getElementById("instr-response");
    var enabled = document.getElementById("instr-enabled");
    var name = document.getElementById("persona-name");
    var button = document.getElementById("instr-save");
    var payload = {
      about: about ? about.value : state.data.about,
      response: response ? response.value : state.data.response,
      enabled: enabled ? enabled.checked : state.data.enabled,
      name: name ? name.value.trim() : state.data.name,
      icon: state.data.icon || "",
      photo: state.data.photo || ""
    };
    state.busy = true;
    if (button) button.disabled = true;
    say(t("instr-saving", "Saving…"));
    json("/api/settings/custom-instructions", {
      method: "PUT",
      body: JSON.stringify(payload)
    })
      .then(function () {
        state.data = Object.assign({}, state.data, payload);
        say(t("instr-saved", "Saved."));
        paint();
      })
      .catch(function (error) {
        say(t("instr-save-failed", "Could not save: %e").replace("%e", error.message || String(error)), true);
      })
      .then(function () {
        state.busy = false;
        if (button) button.disabled = false;
      });
  }

  function applyStyle(id) {
    var response = document.getElementById("instr-response");
    if (!response) return;
    var text = styleText(id);
    if (!text) return;
    response.value = text;
    setCounter("instr-response-count", text);
    paintPersona();
  }

  async function readPhoto(file) {
    if (!/^image\/(png|jpeg|webp)$/.test(file.type) || file.size > 10 * 1024 * 1024) {
      throw new Error("invalid image");
    }
    var bitmap = await createImageBitmap(file);
    try {
      var edge = Math.min(bitmap.width, bitmap.height);
      var canvas = document.createElement("canvas");
      canvas.width = canvas.height = 192;
      canvas.getContext("2d").drawImage(
        bitmap,
        (bitmap.width - edge) / 2,
        (bitmap.height - edge) / 2,
        edge,
        edge,
        0,
        0,
        canvas.width,
        canvas.height
      );
      var photo = safePhoto(canvas.toDataURL("image/webp", 0.86));
      if (!photo) throw new Error("invalid image");
      return photo;
    } finally {
      bitmap.close();
    }
  }

  function bind() {
    var about = document.getElementById("instr-about");
    var response = document.getElementById("instr-response");
    var enabled = document.getElementById("instr-enabled");
    var button = document.getElementById("instr-save");
    var name = document.getElementById("persona-name");
    var picker = document.getElementById("persona-photo");
    if (about && about.dataset.bound) return;
    if (about) about.dataset.bound = "1";
    if (about) {
      about.addEventListener("input", function () {
        setCounter("instr-about-count", about.value);
      });
    }
    if (response) {
      response.addEventListener("input", function () {
        setCounter("instr-response-count", response.value);
        paintPersona();
      });
    }
    if (enabled) {
      enabled.addEventListener("change", function () {
        state.data.enabled = enabled.checked;
        paint();
        save();
      });
    }
    if (name) {
      name.addEventListener("input", function () {
        state.data.name = name.value;
      });
    }
    var icons = document.querySelectorAll("[data-persona-icon]");
    for (var i = 0; i < icons.length; i++) {
      icons[i].addEventListener("click", function () {
        photoRevision++;
        state.data.icon = this.getAttribute("data-persona-icon");
        state.data.photo = "";
        paintPersona();
      });
    }
    var styles = document.querySelectorAll("[data-persona-style]");
    for (var j = 0; j < styles.length; j++) {
      styles[j].addEventListener("click", function () {
        applyStyle(this.getAttribute("data-persona-style"));
      });
    }
    if (picker) {
      picker.addEventListener("change", async function () {
        var file = picker.files[0];
        if (!file) return;
        var revision = ++photoRevision;
        try {
          var photo = await readPhoto(file);
          if (revision !== photoRevision) return;
          state.data.photo = photo;
          paintPersona();
        } catch (error) {
          say(t("persona-photo-invalid", "Choose a PNG, JPEG or WebP image up to 10 MB."), true);
        } finally {
          picker.value = "";
        }
      });
    }
    if (button) button.addEventListener("click", save);
  }

  function load() {
    if (!document.getElementById("instructions-section")) return Promise.resolve();
    say(t("instr-loading", "Loading…"));
    return json("/api/settings/custom-instructions")
      .then(function (data) {
        state.data = {
          about: typeof data.about === "string" ? data.about : "",
          response: typeof data.response === "string" ? data.response : "",
          enabled: data.enabled !== false,
          name: typeof data.name === "string" ? data.name : "",
          icon: typeof data.icon === "string" ? data.icon : "",
          photo: safePhoto(data.photo)
        };
        paint();
        bind();
        say("");
      })
      .catch(function (error) {
        paint();
        bind();
        if (error && error.status === 404) {
          say(t("instr-unavailable", "This server does not expose custom instructions."), true);
        } else {
          say(t("instr-load-failed", "Could not load: %e").replace("%e", error.message || String(error)), true);
        }
      });
  }

  window.loadInstructionsPanel = load;

  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try {
        previousHook(section);
      } catch (e) {
      }
    }
    if (section === "instructions") window.loadInstructionsPanel();
  };

  if (window.location.hash === "#instructions") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", load);
    } else {
      load();
    }
  }
})();
