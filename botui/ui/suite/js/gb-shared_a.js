(function () {
  "use strict";

  if (window.GBShared && window.GBShared.html && window.GBShared.auth) return;

  var HTML_ESCAPES = {
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;"
  };

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return HTML_ESCAPES[ch];
    });
  }

  function storeGet(key, fallback) {
    var raw;
    try {
      raw = window.localStorage.getItem(key);
    } catch (error) {
      return fallback;
    }
    if (raw === null || raw === "") return fallback;
    try {
      var parsed = JSON.parse(raw);
      return parsed === null ? fallback : parsed;
    } catch (error) {
      try {
        window.localStorage.removeItem(key);
      } catch (dropError) {
      }
      if (window.console && window.console.warn) {
        window.console.warn("[gb-shared] dropped unreadable localStorage key:", key);
      }
      return fallback;
    }
  }

  function copyText(text) {
    var value = String(text == null ? "" : text);
    if (navigator.clipboard && navigator.clipboard.writeText) {
      var write = navigator.clipboard.writeText(value).then(
        function () {
          return true;
        },
        function () {
          return legacyCopy(value);
        }
      );
      var timeout = new Promise(function (resolve) {
        window.setTimeout(function () {
          resolve(false);
        }, 1200);
      });
      return Promise.race([write, timeout]).then(function (result) {
        return result === true ? true : legacyCopy(value);
      });
    }
    return Promise.resolve(legacyCopy(value));
  }

  function legacyCopy(value) {
    var area = document.createElement("textarea");
    area.value = value;
    area.setAttribute("readonly", "readonly");
    area.setAttribute("aria-hidden", "true");
    area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
    document.body.appendChild(area);
    area.select();
    var copied = false;
    try {
      copied = document.execCommand("copy");
    } catch (error) {
      copied = false;
    }
    area.remove();
    return copied;
  }

  function printHtml(html) {
    var frame = document.createElement("iframe");
    frame.setAttribute("aria-hidden", "true");
    frame.setAttribute("title", (typeof window.gbT === "function" ? window.gbT("docs-layout-print-preview", "Print preview") : "Print preview"));
    frame.setAttribute("sandbox", "allow-scripts allow-forms allow-modals");
    frame.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0;";
    frame.addEventListener(
      "load",
      function () {
        try {
          frame.contentWindow.focus();
          frame.contentWindow.print();
        } catch (error) {
          if (window.console && window.console.warn) {
            window.console.warn("[gb-shared] print failed:", error);
          }
        }
        window.setTimeout(function () {
          frame.remove();
        }, 60000);
      },
      { once: true }
    );
    frame.srcdoc = String(html == null ? "" : html);
    document.body.appendChild(frame);
    return frame;
  }

  function format(command, value) {
    if (typeof document.execCommand !== "function") return false;
    try {
      if (command === "styleWithCSS") {
        document.execCommand("styleWithCSS", false, Boolean(value));
        return true;
      }
      return document.execCommand(command, false, value === undefined ? null : value);
    } catch (error) {
      if (window.console && window.console.warn) {
        window.console.warn("[gb-shared] format command failed:", command, error);
      }
      return false;
    }
  }

  function read(storage, key) {
    try {
      return (storage && storage.getItem(key)) || "";
    } catch (error) {
      return "";
    }
  }

  function runtimeToken() {
    try {
      if (window.GBSession && typeof window.GBSession.token === "function") {
        var sessionToken = window.GBSession.token();
        if (sessionToken) return sessionToken;
      }
      return (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) || "";
    } catch (error) {
      return "";
    }
  }

  /* #SSO — the HttpOnly `gb-access-token` cookie is the credential; the page
   * cannot read it, so "no localStorage token" does not mean signed out. The
   * boot probe records the server's answer in `__GB_COOKIE_SESSION__`, and the
   * core session (when present) is authoritative. */
  function isAuthenticated() {
    try {
      if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
          window.GBSession.isAuthenticated()) {
        return true;
      }
    } catch (error) {
      /* fall through to the cookie-session flag */
    }
    return !!(token() || window.__GB_COOKIE_SESSION__);
  }

  function token(options) {
    var opts = options || {};
    var found = runtimeToken();
    if (found) return found;

    if (opts.legacy) {
      found = read(window.localStorage, "token") || read(window.localStorage, "id_token");
      if (found) return found;
    }

    found = read(window.localStorage, "gb-access-token");
    if (found) return found;

    if (opts.management) {
      found = read(window.localStorage, "management_token");
      if (found) return found;
    }

    return read(window.sessionStorage, "gb-access-token");
  }

  function headers(extra, options) {
    var out = {};
    var key;
    var source = extra || {};
    for (key in source) {
      if (Object.prototype.hasOwnProperty.call(source, key)) out[key] = source[key];
    }
    var found = token(options);
    if (found) out.Authorization = "Bearer " + found;
    return out;
  }

  /* #SSO — one place for suite apps to ask "is there a session?" without
   * requiring a JS-readable JWT. `window.GBSession` (when the core bootstrap
   * provides it) is authoritative; otherwise a stored token or the boot-time
   * cookie probe decides. `headers()` only emits Authorization for a real
   * non-empty token, and same-origin fetches carry the HttpOnly cookie. */
  var sessionCompat = {
    token: function () {
      return runtimeToken() || token();
    },
    isAuthenticated: function () {
      return isAuthenticated();
    },
    headers: function (extra, options) {
      return headers(extra, options);
    },
    fetch: function (input, init) {
      try {
        if (window.GBSession && typeof window.GBSession.fetch === "function") {
          return window.GBSession.fetch(input, init);
        }
      } catch (error) {
        /* fall through to plain fetch with same-origin credentials */
      }
      var options = {};
      var key;
      var source = init || {};
      for (key in source) {
        if (Object.prototype.hasOwnProperty.call(source, key)) options[key] = source[key];
      }
      options.credentials = options.credentials || "same-origin";
      options.headers = headers(options.headers);
      return window.fetch(input, options);
    }
  };
  window.GBSessionCompat = window.GBSessionCompat || sessionCompat;

  function tauriBridge() {
    var tauri = window.GBTAURI;
    if (tauri && tauri.core && typeof tauri.core.invoke === "function") {
      return tauri.core;
    }
    if (tauri && tauri.available && typeof tauri.invoke === "function") {
      return tauri;
    }
    var internals = window.__TAURI_INTERNALS__;
    if (internals && typeof internals.invoke === "function") {
      return internals;
    }
    return null;
  }

  function isDesktop() {
    return !!tauriBridge();
  }

  function tauriInvoke(command, args) {
    var bridge = tauriBridge();
    if (bridge) {
      return bridge.invoke(command, args);
    }
    return Promise.reject(new Error("Tauri invoke is not available"));
  }

  function absoluteUrl(url) {
    try {
      return new URL(String(url || ""), window.location.href).href;
    } catch (error) {
      return String(url || "");
    }
  }

  function notify(message, kind) {
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show("Download", message, kind);
    } else if (kind === "error") {
      console.error(message);
    }
  }

  function anchorDownload(url, fileName) {
    var link = document.createElement("a");
    link.href = url;
    link.download = fileName || "";
    link.rel = "noopener";
    document.body.appendChild(link);
    link.click();
    link.remove();
  }

  function reportSaved(saved, fileName) {
    if (!saved) return null;
    notify(fileName + " saved to " + saved, "success");
    return saved;
  }

  function download(url, fileName) {
    var name = fileName || "";
    if (!isDesktop()) {
      anchorDownload(url, name);
      return Promise.resolve(null);
    }
    return tauriInvoke("save_download", {
      fileName: name,
      url: absoluteUrl(url),
      bytes: null,
    })
      .then(function (saved) {
        return reportSaved(saved, name);
      })
      .catch(function (error) {
        notify(
          "Download failed: " +
            (error && error.message ? error.message : String(error)),
          "error"
        );
        throw error;
      });
  }

  function saveBlob(blob, fileName) {
    var name = fileName || "";
    if (!isDesktop()) {
      var objectUrl = URL.createObjectURL(blob);
      anchorDownload(objectUrl, name);
      setTimeout(function () {
        URL.revokeObjectURL(objectUrl);
      }, 1000);
      return Promise.resolve(null);
    }
    return blob
      .arrayBuffer()
      .then(function (buffer) {
        return tauriInvoke("save_download", {
          fileName: name,
          url: null,
          bytes: Array.from(new Uint8Array(buffer)),
        });
      })
      .then(function (saved) {
        return reportSaved(saved, name);
      })
      .catch(function (error) {
        notify(
          "Download failed: " +
            (error && error.message ? error.message : String(error)),
          "error"
        );
        throw error;
      });
  }



  var _I = window.__GBSharedInternal = window.__GBSharedInternal || {};
  [
    "escapeHtml", "storeGet", "copyText", "legacyCopy", "printHtml", "format", "read",
    "runtimeToken", "token", "isAuthenticated", "headers", "isDesktop", "tauriInvoke", "absoluteUrl",
    "notify", "anchorDownload", "reportSaved", "download", "saveBlob"
  ].forEach(function (k) {
    try {
      if (typeof eval(k) !== "undefined") _I[k] = eval(k);
    } catch (_e) { window.gbLogError ? gbLogError(_e, "gbFormatCurrency") : console.error("gbFormatCurrency", _e); }
  });
})();

